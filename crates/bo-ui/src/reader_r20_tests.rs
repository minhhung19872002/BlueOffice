//! Round 20 in BlueReader: undo, the closed pane's strip, Create PDF from the clipboard, and
//! searching comments.
use super::super::{ReaderRequest, ReaderWindow, Tool};
use crate::reader_tests::{pdf, Fixed};
use crate::{Input, Key, Mods};
use bo_pdfread::PdfDocument;

fn open(w: &mut ReaderWindow, name: &str) {
    let doc = PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, name, None);
}

fn reader() -> ReaderWindow {
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    w.handle(
        Input::Resize {
            width: 1500.0,
            height: 1100.0,
        },
        &Fixed,
    );
    open(&mut w, "one.pdf");
    w
}

fn press(w: &mut ReaderWindow, x: f32, y: f32) {
    w.handle(
        Input::Press {
            x,
            y,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    w.handle(Input::Release { x, y }, &Fixed);
}

fn ctrl(w: &mut ReaderWindow, c: char) {
    let mods = Mods {
        ctrl: true,
        ..Mods::default()
    };
    w.handle(Input::Key(Key::Letter(c), mods), &Fixed);
}

/// Put a note with `text` on the page.
fn note(w: &mut ReaderWindow, text: &str) {
    w.run_command("tool.note", &Fixed);
    w.handle(Input::Tick, &Fixed);
    let r = w.view().and_then(|v| v.page_rect(0)).expect("page");
    press(w, r[0] + 200.0, r[1] + 200.0);
    w.handle(Input::Text(text.into()), &Fixed);
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
}

fn comments(w: &ReaderWindow) -> usize {
    w.view().map_or(0, |v| v.doc().annotations().len())
}

#[test]
fn comments_can_be_undone_and_redone() {
    let mut w = reader();
    assert!(!w.enabled("edit.undo") && !w.enabled("edit.redo"));
    note(&mut w, "Hi");
    assert_eq!(comments(&w), 1);
    assert!(w.enabled("edit.undo"));
    w.run_command("edit.undo", &Fixed);
    assert_eq!(comments(&w), 0);
    assert!(!w.enabled("edit.undo") && w.enabled("edit.redo"));
    ctrl(&mut w, 'y');
    assert_eq!(comments(&w), 1);
    ctrl(&mut w, 'z');
    assert_eq!(comments(&w), 0);
}

#[test]
fn a_closed_pane_leaves_a_strip_that_brings_it_back() {
    let mut w = reader();
    assert!(w.right_pane_rect()[2] <= 0.0, "no strip before the pane");
    w.run_command("tool.note", &Fixed);
    w.handle(Input::Tick, &Fixed);
    let pane = w.right_pane_rect();
    assert!(pane[2] > 100.0);
    // ×
    press(&mut w, pane[0] + 85.0 * 1.25, pane[1] + 17.6 * 1.25);
    let strip = w.right_pane_rect();
    assert!((strip[2] - 18.0).abs() < 0.1, "{strip:?}");
    // Neither another tool nor Note again opens the pane.
    for tool in ["tool.hand", "tool.note"] {
        w.run_command(tool, &Fixed);
        w.handle(Input::Tick, &Fixed);
        assert_eq!(w.right_pane_rect(), strip, "{tool}");
    }
    // Advanced Search has the place while it is open, then the strip is back.
    w.run_command("tool.hand", &Fixed);
    w.open_search9();
    w.handle(Input::Tick, &Fixed);
    assert!(w.right_pane_rect()[2] > 100.0);
    w.close_search9();
    w.handle(Input::Tick, &Fixed);
    assert_eq!(w.right_pane_rect(), strip);
    press(&mut w, strip[0] + 8.0, strip[1] + 200.0);
    assert_eq!(w.right_pane_rect(), pane);
    assert_eq!(w.current_tool(), Tool::Hand);
    // The pane's own strip folds it away again.
    press(&mut w, pane[0] + 6.0, pane[1] + 300.0);
    assert_eq!(w.right_pane_rect(), strip);
}

#[test]
fn a_selected_comment_stays_with_its_document() {
    let mut w = reader();
    note(&mut w, "Hi");
    let a = w
        .view()
        .and_then(|v| v.doc().annotations().first().cloned());
    w.extra.selected = a;
    w.handle(Input::Tick, &Fixed);
    assert!(w.extra.selected.is_some());
    open(&mut w, "two.pdf");
    w.handle(Input::Tick, &Fixed);
    assert!(w.extra.selected.is_none());
}

#[test]
fn create_pdf_takes_the_clipboard_picture() {
    let mut w = reader();
    w.run_command("create19.clipboard", &Fixed);
    let req = w.take_requests();
    assert!(
        matches!(&req[..], [ReaderRequest::Command(c)] if c == "host.clipboardImage"),
        "{req:?}"
    );
    // A 2 × 1 bottom-up 32-bit DIB, as the host hands it over.
    let mut dib = vec![0_u8; 40];
    dib[0] = 40;
    dib[4] = 2;
    dib[8] = 1;
    dib[12] = 1;
    dib[14] = 32;
    dib.extend_from_slice(&[0, 0, 255, 255, 255, 0, 0, 255]);
    let bmp = std::path::Path::new("c.bmp");
    assert!(w.file_picked19("clipboardImage", bmp, &dib));
    let req = w.take_requests();
    let [ReaderRequest::OpenDocument { name, bytes }] = &req[..] else {
        panic!("no document: {req:?}");
    };
    assert_eq!(name, "Clipboard.pdf");
    let doc = PdfDocument::open(bytes.clone(), bo_pdfread::standard_fonts()).expect("pdf");
    assert_eq!(doc.page_count(), 1);
    // Without a picture nothing opens and the status bar says why.
    assert!(w.file_picked19("clipboardImage", bmp, &[]));
    assert_eq!(w.take_requests().len(), 0);
    assert_ne!(w.status, "");
}

#[test]
fn find_reads_comments_when_asked() {
    let mut w = reader();
    note(&mut w, "needle");
    w.search_text = "needle".into();
    assert!(!w.find_wide19(), "plain find: page text only");
    w.run_command("find19.comments", &Fixed);
    assert!(w.find_wide19());
    while w.search9_busy() {
        w.handle(Input::Tick, &Fixed);
    }
    let found = w.search9_results();
    assert_eq!(found.iter().map(|d| d.count).sum::<usize>(), 1);
}

#[test]
fn ribbon_tabs_scroll_in_a_narrow_window() {
    let mut w = reader();
    let size = |w: &mut ReaderWindow, width: f32| {
        w.handle(
            Input::Resize {
                width,
                height: 900.0,
            },
            &Fixed,
        );
    };
    let shown = |w: &ReaderWindow| {
        let v: Vec<usize> = (0..w.tab_rects.len())
            .filter(|&i| w.tab_rects[i][2] > 0.0)
            .collect();
        for i in &v {
            assert!(w.tab_rects[*i][0] + w.tab_rects[*i][2] <= w.size.0);
        }
        v
    };
    let n = w.tab_rects.len();
    assert_eq!(shown(&w).len(), n);
    size(&mut w, 420.0);
    let few = shown(&w);
    assert!(few.len() < n && few[..2] == [0, 1], "{few:?}");
    assert!(w.control_rect("tabs20.on").is_some() && w.control_rect("tabs20.back").is_none());
    w.run_command("tabs20.on", &Fixed);
    assert_eq!(shown(&w)[..2], [0, 2]);
    for _ in 0..20 {
        w.run_command("tabs20.on", &Fixed);
    }
    assert_eq!(shown(&w).last(), Some(&(n - 1)));
    assert!(w.control_rect("tabs20.on").is_none());
    w.run_command("tabs20.back", &Fixed);
    assert!(w.control_rect("tabs20.on").is_some());
    // The selected tab is brought into view; a wide window shows them all again.
    w.tab_click18(1, 1, &Fixed);
    assert!(shown(&w).contains(&2));
    size(&mut w, 1500.0);
    assert_eq!(shown(&w).len(), n);
}

/// Drawing commands per stored image.
#[derive(Default)]
struct Counts(std::collections::HashMap<usize, usize>);

impl crate::PdfStore for Counts {
    fn update(
        &mut self,
        key: usize,
        list: &bo_render::PageList,
        _: &bo_text::FontManager,
        _: &std::collections::HashMap<String, std::sync::Arc<bo_pdfread::Image>>,
        _: f32,
    ) -> Result<(), String> {
        self.0.insert(key, list.commands.len());
        Ok(())
    }
    fn remove(&mut self, key: usize) {
        self.0.remove(&key);
    }
}

#[test]
fn the_print_preview_shows_what_prints() {
    use bo_pdfread::PrintWhat;
    let bytes = crate::editor_round7_tests::build(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [4 0 R] >>".to_owned(),
        "<< /FT /Tx /T (name) /V (x) /F 4 /Subtype /Widget /Rect [100 700 300 720] /P 3 0 R >>"
            .to_owned(),
    ]);
    let doc = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("pdf");
    let mut w = reader();
    w.open(doc, "form.pdf", None);
    let mut store = Counts::default();
    let v = w.view_mut().expect("view");
    v.set_field_tint(Some(bo_render::Rgba(220, 228, 255, 255)));
    let key = crate::reader_view::PREVIEW_KEY + 1;
    let mut count = |v: &mut crate::ReaderView, what: Option<PrintWhat>| {
        match what {
            Some(what) => v.want_printed(&[(0, 1.0)], (what, false)),
            None => v.want_previews(&[(0, 1.0)]),
        }
        v.prepare(&mut store, 1000);
        store.0[&key]
    };
    let screen = count(v, None);
    let printed = count(v, Some(PrintWhat::DocumentAndMarkups));
    // The highlight: a fill in its own group.
    assert_eq!(printed + 3, screen, "no highlight on paper");
    assert!(count(v, Some(PrintWhat::Document)) <= printed);
    assert_eq!(count(v, None), screen);
}

#[test]
fn closing_a_changed_document_asks_to_save_it() {
    use crate::Request;
    let mut w = reader();
    let labels = |w: &mut ReaderWindow| {
        let mut p = crate::reader_tests::Rec::default();
        w.paint(&mut p);
        p.texts
    };
    let question = "Do you want to save changes to 'one.pdf' before closing?";
    note(&mut w, "keep me");
    w.take_requests();
    // Cancel keeps it.
    ctrl(&mut w, 'w');
    assert!(labels(&mut w).iter().any(|t| t == question));
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    assert_eq!((w.tab_count(), comments(&w)), (1, 1));
    assert!(!labels(&mut w).iter().any(|t| t == question));
    // Yes saves; a failed save keeps the tab, a good one closes it.
    let mut store = Counts::default();
    for written in [false, true] {
        w.run_command("file.close", &Fixed);
        w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
        assert!(matches!(&w.take_requests()[..], [ReaderRequest::Save]));
        let doc = w.view_mut().expect("view").doc_mut();
        let bytes = doc.save().expect("saves");
        if !written {
            doc.save_failed();
        }
        let again = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("reads");
        assert_eq!(again.annotations().len(), 1);
        w.prepare(&mut store);
        assert_eq!(w.tab_count(), usize::from(!written));
    }
    // The window: No drops the changes and closes; nothing changed closes at once.
    open(&mut w, "one.pdf");
    // A new document can be saved before it changes, one read from a file only after.
    assert!(w.enabled("file.save"));
    w.set_path("one.pdf".into());
    assert!(!w.enabled("file.save"));
    assert!(w.close_requested());
    note(&mut w, "drop me");
    w.take_requests();
    assert!(!w.close_requested());
    w.handle(Input::Key(Key::Letter('n'), Mods::default()), &Fixed);
    assert!(matches!(
        &w.take_requests()[..],
        [ReaderRequest::Window(Request::Close)]
    ));
    assert!(w.close_requested());
}

#[test]
fn closing_a_document_made_here_asks_to_save_it() {
    let mut w = reader();
    let doc = PdfDocument::open(pdf(1), bo_pdfread::standard_fonts()).expect("pdf");
    w.open_new(doc, "Untitled.pdf");
    assert!(!w.close_requested());
    // The other tab was opened from a file and has no change.
    let mut w = reader();
    assert!(w.close_requested());
}

#[test]
fn a_new_note_is_typed_on_the_page_and_saved_with_a_shortcut() {
    let mut w = reader();
    w.run_command("tool.note", &Fixed);
    let r = w.view().and_then(|v| v.page_rect(0)).expect("page");
    press(&mut w, r[0] + 200.0, r[1] + 200.0);
    assert!(!w.modal_open());
    w.handle(Input::Text("Một".into()), &Fixed);
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
    w.handle(Input::Text("hai".into()), &Fixed);
    ctrl(&mut w, 's');
    let notes = w.view().expect("view").doc().annotations();
    assert_eq!(notes[0].contents, "Một\nhai");
    let saves = w.take_requests();
    assert!(saves.iter().any(ReaderRequest::reads_document));
    // Placing it and its first text are one step.
    ctrl(&mut w, 'z');
    assert_eq!(comments(&w), 0);
}
