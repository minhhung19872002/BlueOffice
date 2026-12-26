//! Round 31: Fill & Sign › Manage Signatures.
use super::super::super::ReaderRequest;
use super::*;
use crate::reader_tests::{pdf, Fixed, Rec};
use crate::{Input, Key, Mods};
use bo_pdfread::PdfDocument;

fn window() -> ReaderWindow {
    let doc = PdfDocument::open(pdf(1), bo_pdfread::standard_fonts()).expect("pdf");
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    let (width, height) = (1500.0, 1100.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    w.open(doc, "test.pdf", None);
    w.run_command("prot.fillSign", &Fixed);
    w.run_command("fill.manage", &Fixed);
    w.paint(&mut Rec::default());
    w
}

fn key(w: &mut ReaderWindow, k: Key) {
    w.handle(Input::Key(k, Mods::default()), &Fixed);
}

/// Make a typed signature with the dialog's button.
fn make(w: &mut ReaderWindow, button: &'static str, name: &str) {
    w.button25(button);
    assert!(w.ids25.dlg.is_empty() && w.eleven.dialog.is_some());
    w.handle(Input::Text(name.into()), &Fixed);
    key(w, Key::Enter);
}

fn names(w: &ReaderWindow) -> Vec<String> {
    w.eleven.sigs.iter().map(|s| w.sig_name31(s)).collect()
}

#[test]
fn signatures_are_made_moved_and_deleted_in_the_dialog() {
    let mut w = window();
    assert_eq!(w.sig_chosen31(), None);
    make(&mut w, "create", "Ann Lee");
    // Back in the list, with nothing waiting to be placed on the page.
    assert_eq!(w.sig_chosen31(), Some(0));
    assert_eq!(w.eleven.placing, None);
    make(&mut w, "initials", "AL");
    assert_eq!(names(&w), ["AL (initials)", "Ann Lee"]);
    w.paint(&mut Rec::default());
    w.button25("down");
    assert_eq!(names(&w), ["Ann Lee", "AL (initials)"]);
    assert_eq!(w.sig_chosen31(), Some(1));
    // The end of the list: nothing moves.
    w.button25("down");
    assert_eq!(names(&w), ["Ann Lee", "AL (initials)"]);
    w.take_requests();
    w.button25("delete");
    assert_eq!(names(&w), ["Ann Lee"]);
    assert!(w.take_requests().iter().any(
        |r| matches!(r, ReaderRequest::Command(c) if c.starts_with("host.sigs11:") && !c.contains("|AL"))
    ));
    w.button25("cancel");
    assert!(w.ids25.dlg.is_empty());
}

#[test]
fn escape_in_create_signature_comes_back_to_the_list() {
    let mut w = window();
    w.button25("create");
    key(&mut w, Key::Escape);
    assert_eq!(w.ids25.dlg.len(), 1);
    // Opened from the ribbon it does not.
    w.button25("cancel");
    w.run_command("fill.newSig", &Fixed);
    key(&mut w, Key::Escape);
    assert!(w.ids25.dlg.is_empty());
}

#[test]
fn flatten_on_save_is_kept_when_the_dialog_closes() {
    let mut w = window();
    let (f, _) = w.ids25.dlg.last_mut().expect("dialog");
    f.set("flatten", Val::Pick(1));
    key(&mut w, Key::Escape);
    assert!(w.ids25.dlg.is_empty());
    assert!(w.eleven.flatten_on_save);
}
