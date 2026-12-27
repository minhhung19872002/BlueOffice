use crate::reader_tests::{pdf, Fixed};
use crate::reader_window::comments31::Nowhere;
use crate::reader_window::{ReaderRequest, ReaderWindow};
use crate::{Input, Key, Mods};
use bo_pdfread::{AnnotKind, PdfDocument};

fn open(w: &mut ReaderWindow, pages: usize, name: &str) {
    let doc = PdfDocument::open(pdf(pages), bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, name, None);
}

fn window(names: &[&str]) -> ReaderWindow {
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.0), &Fixed);
    let (width, height) = (1400.0, 1000.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    for n in names {
        open(&mut w, 2, n);
    }
    w
}

fn front(w: &ReaderWindow) -> String {
    w.doc_tab_name(w.active_tab())
        .unwrap_or_default()
        .to_owned()
}

fn press_tab(w: &mut ReaderWindow, i: usize) {
    w.paint(&mut Nowhere);
    let r = w.doc_tab_rects9().1[i];
    let (x, y) = (r[0] + 12.0, r[1] + r[3] / 2.0);
    let (count, shift) = (1, false);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
}

fn notes(w: &ReaderWindow) -> usize {
    w.view().expect("view").doc().annotations().len()
}

fn note(w: &mut ReaderWindow) {
    let rect = vec![[100.0, 100.0, 120.0, 120.0]];
    w.add_annot(AnnotKind::Note, 0, rect, [255, 237, 0], "x".to_owned());
}

#[test]
fn delete_does_not_reach_the_other_document() {
    let mut w = window(&["a.pdf", "b.pdf"]);
    note(&mut w);
    press_tab(&mut w, 0);
    note(&mut w);
    w.extra.selected = w.view().expect("view").doc().annotations().pop();
    w.selected_outline = Some(vec![0]);
    press_tab(&mut w, 1);
    assert_eq!(front(&w), "b.pdf");
    assert!(w.extra.selected.is_none() && w.selected_outline.is_none());
    w.handle(Input::Key(Key::Delete, Mods::default()), &Fixed);
    assert_eq!(notes(&w), 1);
    press_tab(&mut w, 0);
    assert_eq!(notes(&w), 1);
}

#[test]
fn closing_an_earlier_tab_keeps_the_one_in_front() {
    let mut w = window(&["a.pdf", "b.pdf", "c.pdf"]);
    w.select_tab(1);
    w.close_tab_now(0);
    assert_eq!(front(&w), "b.pdf");
    w.close_tab_now(1);
    assert_eq!(front(&w), "b.pdf");
    w.close_tab_now(0);
    assert_eq!(w.tab_count(), 0);
}

#[test]
fn a_dialog_brings_its_document_back() {
    let mut w = window(&["a.pdf"]);
    w.open_print(vec!["P".to_owned()], None, &Fixed);
    // Another program opens a file meanwhile.
    open(&mut w, 1, "b.pdf");
    assert_eq!(front(&w), "b.pdf");
    let (x, y) = (5.0, 5.0);
    w.handle(Input::Move { x, y }, &Fixed);
    assert_eq!(front(&w), "b.pdf");
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
    assert_eq!(front(&w), "a.pdf");
    let asked = w.take_requests();
    let prints = |r: &ReaderRequest| matches!(r, ReaderRequest::PrintPages(_));
    assert!(asked.iter().any(prints), "{asked:?}");
}
