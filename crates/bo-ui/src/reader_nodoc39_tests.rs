use crate::editor_tests::{pdf, Fixed};
use crate::{EditorWindow, Input, ReaderRequest, ReaderWindow};
use bo_pdfread::PdfDocument;
use std::path::PathBuf;

fn size() -> Input {
    Input::Resize {
        width: 1500.0,
        height: 1100.0,
    }
}

fn editor() -> EditorWindow {
    let mut w = EditorWindow::new("en-US");
    w.handle(size(), &Fixed);
    w.sync();
    w
}

fn doc() -> PdfDocument {
    PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf")
}

/// The usable rows of the menu of `id`.
fn usable(w: &mut EditorWindow, id: &str) -> Vec<String> {
    // Its button has to be on the ribbon.
    let on_tab = |w: &mut EditorWindow, i| {
        w.r.set_ribbon_tab(i, &Fixed);
        w.r.control_rect(id).is_some()
    };
    assert!((1..14).any(|i| on_tab(w, i)), "no button {id}");
    w.run(id, &Fixed);
    let menu = w.r.menu.take().unwrap_or_else(|| panic!("menu of {id}")).0;
    let on = menu.items().iter().filter(|i| !i.dim);
    on.map(|i| i.label.clone()).collect()
}

#[test]
fn menus_open_without_a_document_with_only_what_works() {
    let mut w = editor();
    for id in super::MENUS {
        if !matches!(id, "form.toSheet" | "prot.sign" | "menu.viewSetting") {
            assert!(w.r.enabled(id), "{id}");
            let n = usable(&mut w, id).len();
            let expected = match id {
                "form.toSheetMenu" | "prot.redactMenu" | "prot.secureMenu"
                | "prot.settingsMenu" => 1..=1,
                "prot.protRedactMenu" | "prot.restrictMenu" | "prot.sensMenu" => 0..=0,
                _ => 2..=2,
            };
            assert!(expected.contains(&n), "{id}: {n}");
        }
    }
    for id in super::FIRST {
        assert!(w.r.enabled(id), "{id}");
    }
    for id in [
        "prot.redact",
        "org.extract",
        "file.save",
        "share.manageShared",
    ] {
        assert!(!w.r.enabled(id), "{id}");
    }
}

#[test]
fn what_needs_no_document_runs_without_one() {
    let mut w = editor();
    w.run("prot.policies", &Fixed);
    assert_eq!(w.form8.len(), 1);
    let mut w = editor();
    w.run("cm.calculator", &Fixed);
    w.run("sign.ids", &Fixed);
    assert!(w.r.dialog_open25());
}

#[test]
fn a_command_asks_for_its_document_and_goes_on() {
    let mut w = editor();
    w.run("org8.add.watermark", &Fixed);
    let asked = w.take_requests();
    assert!(
        matches!(&asked[..], [ReaderRequest::PickFile { purpose, .. }] if purpose == super::PURPOSE)
    );
    assert!(w.form8.is_empty());
    let file = PathBuf::from("D:/x/one.pdf");
    w.file_picked(super::PURPOSE, &file, &[]);
    w.run("nothing", &Fixed);
    let asked = w.take_requests();
    assert!(matches!(&asked[..], [ReaderRequest::OpenWithPassword { path, .. }] if *path == file));
    w.handle(Input::Tick, &Fixed);
    assert!(w.form8.is_empty(), "not before the document is there");
    w.open(doc(), "one.pdf", Some(file));
    w.handle(Input::Tick, &Fixed);
    assert_eq!(w.form8.len(), 1, "the dialog of the watermark");
}

#[test]
fn another_document_does_not_get_the_command() {
    let mut w = editor();
    w.run("org8.remove.watermark", &Fixed);
    w.take_requests();
    // The file dialog was closed; later another document is opened.
    w.open(doc(), "two.pdf", Some("D:/x/two.pdf".into()));
    w.handle(Input::Tick, &Fixed);
    assert!(!w.r.view().expect("view").modified());
    // The one asked for did not open.
    let mut w = editor();
    w.run("org8.add.watermark", &Fixed);
    w.file_picked(super::PURPOSE, std::path::Path::new("D:/x/one.pdf"), &[]);
    w.open(doc(), "two.pdf", Some("D:/x/two.pdf".into()));
    w.handle(Input::Tick, &Fixed);
    assert!(w.form8.is_empty() && w.r.first39.opening.is_none());
}

#[test]
fn bluereader_without_a_document() {
    let mut w = ReaderWindow::new("en-US");
    w.handle(size(), &Fixed);
    for id in [
        "comment.searchHighlight",
        "menu.viewSetting",
        "form.toSheet",
        "prot.sign",
        "share.tracker",
    ] {
        assert!(w.enabled(id), "{id}");
    }
    for id in ["share.sharedReview", "file.save", "form.reset"] {
        assert!(!w.enabled(id), "{id}");
    }
    for (id, on) in [
        ("menu.viewSetting", 1),
        ("form.toSheet", 1),
        ("prot.sign", 2),
    ] {
        assert!(w.click24(id, [10.0, 10.0, 60.0, 80.0]), "{id}");
        let menu = w.menu.take().expect("menu").0;
        assert_eq!(menu.items().iter().filter(|i| !i.dim).count(), on, "{id}");
    }
    w.run_command("comment.searchHighlight", &Fixed);
    assert_eq!(w.take_requests().len(), 1);
}
