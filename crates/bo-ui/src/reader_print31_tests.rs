//! Round 31: the Print dialog before, and after, the printers' drivers answer.
use super::*;
use crate::editor_window::EditorWindow;
use crate::reader_tests::{pdf, Fixed, Rec};
use crate::reader_window::{ReaderRequest, ReaderWindow};
use crate::{Input, Key, Mods, PdfWindow};
use bo_pdfread::PdfDocument;

const A4: Paper = Paper {
    size: (595.0, 842.0),
    area: [18.0, 18.0, 577.0, 824.0],
    one_sided: false,
    uncollated: false,
};

fn dialog() -> PrintDialog {
    let mut d = PrintDialog::new(vec!["A".into(), "B".into()], None, 3, 0);
    d.layout(&Fixed, (1600.0, 1000.0), 1.25);
    d
}

fn centre(d: &PrintDialog, part: Part) -> (f32, f32) {
    let r = d.rect(part);
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

#[test]
fn ok_and_properties_wait_for_the_printer() {
    let mut d = dialog();
    d.set_answer("A", PaperAnswer::Asking);
    d.set_answer("nobody", PaperAnswer::Known(A4));
    for part in [Part::Ok, Part::Properties] {
        let (x, y) = centre(&d, part);
        assert!(d.press(x, y).is_none());
    }
    assert!(d.key(Key::Enter, Mods::default()).is_none());
    // Another printer has not been asked: the host is told to.
    assert!(!d.wants_paper31());
    d.printer = 1;
    assert!(d.wants_paper31());
    d.printer = 0;
    // The paper has come.
    d.set_answer("A", PaperAnswer::Known(A4));
    assert_eq!(d.known_paper31(), Some(A4));
    let (x, y) = centre(&d, Part::Ok);
    assert!(d.press(x, y).is_some());
}

#[test]
fn a_silent_printer_does_not_stop_the_dialog() {
    let mut d = dialog();
    d.set_answer("A", PaperAnswer::Asking);
    d.set_answer("A", PaperAnswer::Silent);
    assert_eq!(d.known_paper31(), None);
    let (x, y) = centre(&d, Part::Ok);
    assert!(d.press(x, y).is_some());
}

fn doc() -> PdfDocument {
    PdfDocument::open(pdf(3), bo_pdfread::standard_fonts()).expect("pdf")
}

fn texts(w: &mut dyn PdfWindow) -> Vec<String> {
    let mut rec = Rec::default();
    w.paint(&mut rec);
    rec.texts
}

/// Both apps show the dialog at once, say what they wait for, and take an answer that comes
/// after the dialog was closed.
fn asks_then_closes(w: &mut dyn PdfWindow) {
    w.handle(Input::Scale(1.25), &Fixed);
    let (width, height) = (1500.0, 1100.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    assert!(w.open_print(vec!["A".into()], Some("A"), &Fixed));
    assert_eq!(w.print_printer().as_deref(), Some("A"));
    w.set_print_answer("A", PaperAnswer::Asking);
    let asking = |t: &[String]| t.iter().any(|t| t.starts_with("Asking the printer"));
    assert!(asking(&texts(w)));
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
    assert_eq!(w.print_printer().as_deref(), Some("A"));
    w.set_print_answer("A", PaperAnswer::Known(A4));
    assert!(!asking(&texts(w)));
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    assert_eq!(w.print_printer(), None);
    w.set_print_answer("A", PaperAnswer::Known(A4));
    assert_eq!(w.print_printer(), None);
}

#[test]
fn the_reader_opens_the_dialog_before_the_answer() {
    let mut w = ReaderWindow::new("en-US");
    w.open(doc(), "test.pdf", None);
    asks_then_closes(&mut w);
}

#[test]
fn the_editor_opens_at_the_files_own_page() {
    let bytes = String::from_utf8(pdf(3)).expect("text");
    let kids = bytes.split("/Kids [").nth(1).expect("kids");
    let second = kids.split(" 0 R").nth(1).expect("page").trim().to_owned();
    let bytes = bytes.replacen(
        "/Pages 2 0 R >>",
        &format!("/Pages 2 0 R /OpenAction [{second} 0 R /FitH 792] >>"),
        1,
    );
    let doc = PdfDocument::open(bytes.into_bytes(), bo_pdfread::standard_fonts()).expect("pdf");
    let mut w = EditorWindow::new("en-US");
    w.open(doc, "test.pdf", None);
    assert_eq!(w.view().expect("view").current_page(), 1);
}

#[test]
fn the_editor_has_the_same_dialog() {
    let mut w = EditorWindow::new("en-US");
    w.open(doc(), "test.pdf", None);
    asks_then_closes(&mut w);
    // OK hands the settings to the host.
    assert!(PdfWindow::open_print(
        &mut w,
        vec!["A".into()],
        Some("A"),
        &Fixed
    ));
    w.take_requests();
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
    assert!(w
        .take_requests()
        .iter()
        .any(|r| matches!(r, ReaderRequest::PrintPages(s) if s.printer == "A")));
}

#[test]
fn the_editor_marks_selected_text_and_its_select_button_has_two_halves() {
    let mut w = EditorWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    let (width, height) = (1500.0, 1100.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    w.open(doc(), "test.pdf", None);
    w.paint(&mut Rec::default());
    let r = w.r.control_rect("ed.selectMenu").expect("select");
    let mut click = |part: f32| {
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] * part);
        let (count, shift) = (1, false);
        w.handle(Input::Move { x, y }, &Fixed);
        w.handle(Input::Press { x, y, count, shift }, &Fixed);
        w.handle(Input::Release { x, y }, &Fixed);
        texts(&mut w).iter().any(|t| t == "Select Annotation")
    };
    assert!(!click(0.3));
    assert!(click(0.7));
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    w.view_mut().expect("view").find("hello", false, false);
    w.run("tool.highlight", &Fixed);
    let list = w.view().expect("view").doc().annotations();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].contents, "hello");
}
