use crate::editor_tests::{key, pdf, texts, window, Fixed};
use crate::reader_window::comments31::Nowhere;
use crate::reader_window::ReaderRequest;
use crate::{EditTool, EditorWindow, Input, Key};
use bo_pdfread::{MarkupKind, PdfDocument};

fn open(w: &mut EditorWindow, name: &str) {
    let doc = PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, name, None);
}

/// `a.pdf` in front, `b.pdf` beside it: the same pages, so the same object numbers.
fn two() -> EditorWindow {
    let mut w = window(1);
    open(&mut w, "a.pdf");
    open(&mut w, "b.pdf");
    w.r.close_tab_now(0);
    press_tab(&mut w, 0);
    assert_eq!(front(&w), "a.pdf");
    w
}

fn front(w: &EditorWindow) -> String {
    let i = w.r.active_tab();
    w.r.doc_tab_name(i).unwrap_or_default().to_owned()
}

fn click(w: &mut EditorWindow, x: f32, y: f32) {
    let (count, shift) = (1, false);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
}

fn press_tab(w: &mut EditorWindow, i: usize) {
    w.paint(&mut Nowhere);
    let r = w.r.doc_tab_rects9().1[i];
    click(w, r[0] + 12.0, r[1] + r[3] / 2.0);
}

/// Click the first line of the first page.
fn click_line(w: &mut EditorWindow) {
    let v = w.view_mut().expect("view");
    let objs = v.doc_mut().page_objects(0).expect("objects");
    let line = bo_pdfread::text_lines(&objs).remove(0);
    let r = v.doc_rect_to_window(0, line.bbox).expect("on screen");
    let (x, y) = (r[0] + 3.0, r[1] + r[3] / 2.0);
    w.handle(Input::Move { x, y }, &Fixed);
    click(w, x, y);
}

#[test]
fn typing_ends_in_the_document_it_began_in() {
    let mut w = two();
    w.run("ed.editText", &Fixed);
    click_line(&mut w);
    assert!(w.edit.typing.is_some());
    w.handle(Input::Text("Z".into()), &Fixed);
    press_tab(&mut w, 1);
    assert_eq!(front(&w), "b.pdf");
    assert!(w.edit.typing.is_none());
    w.handle(Input::Text("Q".into()), &Fixed);
    key(&mut w, Key::Backspace, false, false);
    assert_eq!(texts(&mut w), ["Page 1", "Page 2"]);
    assert!(!w.view().expect("view").modified());
    press_tab(&mut w, 0);
    assert!(texts(&mut w)[0].contains('Z'));
}

#[test]
fn delete_does_not_take_the_same_object_of_the_other_document() {
    let mut w = two();
    w.run("ed.editObject", &Fixed);
    click_line(&mut w);
    assert_eq!(w.edit.selected.len(), 1);
    press_tab(&mut w, 1);
    key(&mut w, Key::Delete, false, false);
    assert_eq!(texts(&mut w), ["Page 1", "Page 2"]);
    press_tab(&mut w, 0);
    key(&mut w, Key::Delete, false, false);
    assert_eq!(texts(&mut w), ["Page 1", "Page 2"]);
}

#[test]
fn redaction_marks_stay_with_their_document() {
    let mut w = two();
    w.run("prot.redact", &Fixed);
    assert_eq!(w.edit_tool(), Some(EditTool::Redact));
    w.x.marks.push((0, [0.0, 0.0, 612.0, 792.0]));
    press_tab(&mut w, 1);
    assert_eq!(w.x.marks.len(), 0);
    w.run("prot.applyRedact", &Fixed);
    assert_eq!(texts(&mut w), ["Page 1", "Page 2"]);
    // Opening another file does not lose them either.
    open(&mut w, "c.pdf");
    w.run("prot.applyRedact", &Fixed);
    assert_eq!(texts(&mut w), ["Page 1", "Page 2"]);
    press_tab(&mut w, 0);
    assert_eq!(w.x.marks.len(), 1);
    w.run("prot.applyRedact", &Fixed);
    assert_eq!(texts(&mut w), ["", "Page 2"]);
}

#[test]
fn redaction_marks_stay_on_their_page() {
    let mut w = two();
    w.run("prot.redact", &Fixed);
    w.x.marks.push((1, [0.0, 0.0, 612.0, 792.0]));
    // The page before goes, the marked one turns, and another document is looked at meanwhile.
    w.doc_edit(|d| d.move_pages(&[1], 0)).expect("move");
    w.after_doc_edit();
    assert_eq!(w.x.marks, [(0, [0.0, 0.0, 612.0, 792.0])]);
    press_tab(&mut w, 1);
    press_tab(&mut w, 0);
    w.doc_edit(|d| d.rotate_pages(&[0], 1)).expect("turn");
    w.after_doc_edit();
    assert_eq!(w.x.marks, [(0, [0.0, 0.0, 792.0, 612.0])]);
    w.x.marks.push((1, [0.0, 0.0, 10.0, 10.0]));
    w.doc_edit(|d| d.delete_pages(&[1])).expect("delete");
    w.after_doc_edit();
    assert_eq!(w.x.marks.len(), 1);
    w.run("prot.applyRedact", &Fixed);
    assert_eq!(texts(&mut w), [""]);
}

/// The file saved after the first page was deleted and a mark on the third applied: the text
/// marked is gone from its bytes, and the page that took its number is whole.
#[test]
fn delete_a_page_then_apply_and_save() {
    let has = |b: &[u8], s: &[u8]| b.windows(s.len()).any(|w| w == s);
    let source = pdf(3);
    assert!(has(&source, b"(Page 3)"));
    let mut w = window(1);
    let doc = PdfDocument::open(source, bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, "three.pdf", None);
    w.run("prot.redact", &Fixed);
    w.x.marks.push((2, [0.0, 0.0, 612.0, 792.0]));
    w.doc_edit(|d| d.delete_pages(&[0])).expect("delete");
    w.after_doc_edit();
    w.run("prot.applyRedact", &Fixed);
    let saved = w.view_mut().expect("view").doc_mut().save().expect("save");
    assert!(!has(&saved, b"(Page 3)") && !has(&saved, b"(Page 1)"));
    let doc = PdfDocument::open(saved, bo_pdfread::standard_fonts()).expect("saved");
    w.open(doc, "saved.pdf", None);
    assert_eq!(texts(&mut w), ["Page 2", ""]);
}

#[test]
fn comments_pages_and_fields_chosen_are_forgotten() {
    let mut w = two();
    let add = |w: &mut EditorWindow| {
        let rect = [100.0, 100.0, 200.0, 150.0];
        w.add_comment(MarkupKind::Rectangle, 0, rect, Vec::new(), String::new());
        w.view().expect("view").doc().annotations().pop()
    };
    press_tab(&mut w, 1);
    add(&mut w);
    press_tab(&mut w, 0);
    let mine = add(&mut w);
    w.m17.sel = mine.into_iter().collect();
    w.m17.key = Some((
        w.r.key_base().expect("key"),
        w.view().expect("view").doc().edit_count(),
    ));
    w.org.select_range(1, 1);
    let was = w.doc_key33();
    press_tab(&mut w, 1);
    assert_ne!(w.doc_key33(), was);
    assert!(w.m17.sel.is_empty() && w.x.selected_comment.is_none());
    assert!(w.org.selected.is_empty());
    key(&mut w, Key::Delete, false, false);
    assert_eq!(w.view().expect("view").doc().annotations().len(), 1);
}

#[test]
fn the_fields_read_are_those_of_the_document_in_front() {
    let mut w = two();
    assert_eq!(w.fields().len(), 0);
    let form = crate::editor_fields12::tests::form_window(1);
    let bytes = form.view().expect("view").doc().snapshot().expect("bytes");
    let doc = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, "form.pdf", None);
    let n = w.fields().len();
    assert!(n > 0);
    w.f11.selected = w.fields();
    press_tab(&mut w, 0);
    assert!(w.fields().is_empty() && w.f11.selected.is_empty());
    press_tab(&mut w, 2);
    assert_eq!(w.fields().len(), n);
}

#[test]
fn a_report_is_not_shown_for_another_file_of_the_same_name() {
    let mut w = window(1);
    w.run("acc.check", &Fixed);
    w.form8.clear();
    assert!(w.c18_reported());
    open(&mut w, "test.pdf");
    assert!(!w.c18_reported());
}

#[test]
fn the_answer_goes_to_the_document_that_was_asked_about() {
    let mut w = two();
    w.run("org.delete", &Fixed);
    assert!(!w.form8.is_empty());
    // Another program opens a file meanwhile.
    open(&mut w, "c.pdf");
    key(&mut w, Key::Escape, false, false);
    assert_eq!(front(&w), "a.pdf");
    assert!(w.form8.is_empty());
}

fn change(w: &mut EditorWindow) {
    let rect = [100.0, 100.0, 200.0, 150.0];
    w.add_comment(MarkupKind::Rectangle, 0, rect, Vec::new(), String::new());
    assert!(w.view().expect("view").modified());
}

fn unsaved(w: &mut EditorWindow) -> Vec<bool> {
    (0..w.r.tab_count())
        .map(|i| w.r.tab_view_mut(i).is_some_and(|v| v.modified()))
        .collect()
}

#[test]
fn taking_the_bytes_of_a_changed_document_does_not_save_it() {
    let mut w = two();
    change(&mut w);
    press_tab(&mut w, 1);
    change(&mut w);
    assert_eq!(unsaved(&mut w), [true, true]);
    // Insert Pages › From Open Files.
    w.insert_tab9(0);
    w.form8.clear();
    // Save As Optimized writes another file.
    w.run("file.saveOptimized", &Fixed);
    let asked = w.take_requests();
    let other = |r: &ReaderRequest| matches!(r, ReaderRequest::SaveBytes { .. });
    assert!(asked.iter().any(other), "{asked:?}");
    // Combine Files with every open document.
    w.open_combine9();
    w.run("comb9.addOpen", &Fixed);
    assert_eq!(w.combine9.len(), 2);
    assert_eq!(unsaved(&mut w), [true, true]);
    // Closing still asks.
    w.run("comb9.cancel", &Fixed);
    w.run("ed.closeTab.0", &Fixed);
    assert!(w.close_box.is_some());
    assert_eq!(w.r.tab_count(), 2);
}
