use crate::editor_window::EditorWindow;
use crate::reader_tests::{pdf, Fixed, Rec};
use crate::reader_window::{ReaderRequest, ReaderWindow};
use crate::{Input, Key, Mods, PdfWindow};
use bo_pdfread::PdfDocument;
use std::path::PathBuf;

fn doc() -> PdfDocument {
    PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf")
}

fn sized(mut w: Box<dyn PdfWindow>) -> Box<dyn PdfWindow> {
    let (width, height) = (1500.0, 1100.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    w
}

fn shown(w: &mut dyn PdfWindow) -> Vec<String> {
    let mut r = Rec::default();
    w.paint(&mut r);
    r.texts
}

fn both() -> [Box<dyn PdfWindow>; 2] {
    [
        sized(Box::new(ReaderWindow::new("en-US"))),
        sized(Box::new(EditorWindow::new("en-US"))),
    ]
}

#[test]
fn only_changed_documents_are_kept() {
    for mut w in both() {
        w.open(doc(), "one.pdf", Some("D:/x/one.pdf".into()));
        w.open(doc(), "two.pdf", None);
        assert_eq!(w.unsaved_docs(), []);
        let d = w.view_mut().expect("view").doc_mut();
        d.rotate_pages(&[0], 1).expect("rotates");
        let all = w.unsaved_docs();
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].name.as_str(), &all[0].path), ("two.pdf", &None));
        let kept = w.document(all[0].key).expect("there").snapshot();
        assert!(PdfDocument::open(kept.expect("copy"), bo_pdfread::standard_fonts()).is_ok());
        let d = w.view_mut().expect("view").doc_mut();
        d.rotate_pages(&[0], 1).expect("rotates");
        assert!(w.unsaved_docs()[0].edits > all[0].edits);
        let _ = w.view_mut().expect("view").doc_mut().save().expect("saved");
        assert_eq!(w.unsaved_docs(), []);
    }
}

#[test]
fn copies_are_offered_and_escape_keeps_them() {
    let names: Vec<String> = (0..8).map(|i| format!("n{i}.pdf")).collect();
    for mut w in both() {
        for (key, answer) in [(Key::Escape, None), (Key::Enter, Some(true))] {
            w.offer_recovery(&names);
            let t = shown(w.as_mut());
            assert!(t.iter().any(|t| t.contains("n5.pdf")), "{t:?}");
            assert!(!t.iter().any(|t| t.contains("n6.pdf")), "{t:?}");
            w.handle(Input::Key(key, Mods::default()), &Fixed);
            let got: Vec<_> = w.take_requests();
            let got: Vec<_> = (got.iter())
                .filter(|r| matches!(r, ReaderRequest::Recover(_)))
                .collect();
            let want = answer.map(ReaderRequest::Recover);
            assert_eq!(got, want.iter().collect::<Vec<_>>());
        }
    }
}

#[test]
fn an_opened_copy_asks_for_a_name_when_saved() {
    for mut w in both() {
        let path = PathBuf::from("D:/x/one.pdf");
        w.open_recovered(doc(), "one.pdf", Some(path.clone()), "", &Fixed);
        let all = w.unsaved_docs();
        assert_eq!((all.len(), all[0].path.as_ref()), (1, Some(&path)));
        assert!(w.view_mut().expect("view").doc().recovered());
        assert!(!w.close_requested());
    }
}

#[test]
fn text_still_being_typed_is_kept_too() {
    for boxed in [false, true] {
        let mut w = EditorWindow::new("en-US");
        PdfWindow::open(&mut w, doc(), "one.pdf", None);
        w.tw = Some(crate::editor_typewriter::TwDraft {
            page: 1,
            at: [30.5, 40.25],
            text: "first\nsecond 7".into(),
            boxed,
            ..Default::default()
        });
        let all = w.unsaved_docs();
        assert_eq!(all.len(), 1);
        let mut again = EditorWindow::new("en-US");
        again.open_recovered(doc(), "one.pdf", None, &all[0].typing, &Fixed);
        let d = again.tw.clone().expect("typing goes on");
        assert_eq!((d.page, d.at, d.boxed), (1, [30.5, 40.25], boxed));
        assert_eq!(d.text, "first\nsecond 7");
        again.tw_commit();
        let after = again.view_mut().expect("view").doc();
        assert_eq!(after.annotations().len(), 1);
        // Something else in its place does not stop the document from opening.
        for bad in ["", "7", "9 1 1 0\nx", "0 NaN 1 0\nx", "a b c d\nx"] {
            let mut w = EditorWindow::new("en-US");
            w.open_recovered(doc(), "one.pdf", None, bad, &Fixed);
            assert!(w.tw.is_none(), "{bad:?}");
        }
    }
}

#[test]
fn save_works_while_text_is_typed_on_the_page() {
    let mut w = EditorWindow::new("en-US");
    let (width, height) = (1500.0, 1100.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    PdfWindow::open(&mut w, doc(), "one.pdf", Some("D:/x/one.pdf".into()));
    w.tw_start(0, [50.0, 60.0]);
    w.handle(Input::Text("kept".into()), &Fixed);
    let mods = Mods {
        ctrl: true,
        ..Mods::default()
    };
    w.handle(Input::Key(Key::Letter('s'), mods), &Fixed);
    assert!(w.take_requests().contains(&ReaderRequest::Save));
    let after = w.view_mut().expect("view").doc();
    assert_eq!(after.annotations().len(), 1);
}
