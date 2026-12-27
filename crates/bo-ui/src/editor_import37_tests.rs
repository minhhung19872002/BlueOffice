use crate::editor_form8::Val;
use crate::editor_round7_tests::build;
use crate::editor_tests::{window, Fixed, Rec, Store};
use crate::{EditorWindow, ReaderRequest};
use std::path::Path;

/// 300 × 200 points with a bar on layer Marks.
fn source() -> Vec<u8> {
    let c = "/OC /a BDC 20 20 100 60 re f EMC";
    build(&[
        "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R] /D << >> >> >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 3 0 R] /Count 2 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents 4 0 R \
         /Resources << /Properties << /a 5 0 R >> >> >>"
            .to_owned(),
        format!("<< /Length {} >>\nstream\n{c}\nendstream", c.len()),
        "<< /Type /OCG /Name (Marks) >>".to_owned(),
    ])
}

fn texts(w: &mut EditorWindow) -> Vec<String> {
    let mut p = Rec::default();
    w.paint(&mut p);
    p.texts
}

fn names(w: &EditorWindow) -> Vec<String> {
    let v = w.view().expect("view");
    v.doc().layers().into_iter().map(|r| r.label).collect()
}

fn set(w: &mut EditorWindow, id: &'static str, v: Val) {
    w.form8.last_mut().expect("dialog").0.set(id, v);
}

fn open(w: &mut EditorWindow) {
    w.run("layers36.import", &Fixed);
    w.form8_button("browse");
    let asked = w.take_requests();
    assert!(
        matches!(&asked[..], [ReaderRequest::PickFile { purpose, .. }] if purpose == "layer37")
    );
    w.file_picked("layer37", Path::new("plan.pdf"), &source());
}

#[test]
fn a_page_of_another_file_is_seen_and_imported_as_a_layer() {
    let mut w = window(2);
    w.run("layers36.import", &Fixed);
    assert!(texts(&mut w)
        .iter()
        .any(|t| t == "<No source file selected>"));
    // Neither without a file nor without a name.
    w.form8_button("ok");
    assert!(texts(&mut w)
        .iter()
        .any(|t| t.contains("choose the source file")));
    w.form8_button("ok");
    w.form8_button("cancel");
    assert!(w.form8.is_empty());
    open(&mut w);
    assert!(texts(&mut w).iter().any(|t| t == "plan.pdf"));
    w.form8_button("ok");
    assert!(texts(&mut w).iter().any(|t| t.contains("enter a name")));
    w.form8_button("ok");
    // The preview is a picture of its own; the document is as it was.
    let mut store = Store::default();
    while w.prepare(&mut store) {}
    let key = w.import37.key.expect("key");
    assert!(store.keys.contains_key(&key));
    let mut p = Rec::default();
    w.paint(&mut p);
    assert!(p.pages.iter().any(|i| i.0 == key));
    assert_eq!(names(&w).len(), 0);
    set(&mut w, "name", Val::Text("Plan".into()));
    set(&mut w, "target", Val::Text("2".into()));
    w.form8_button("ok");
    assert!(w.form8.is_empty());
    assert_eq!(names(&w), ["Plan"]);
    let on = |w: &EditorWindow, i| w.view().expect("view").doc().layers_on_page(i).len();
    assert_eq!((on(&w, 0), on(&w, 1)), (0, 1));
    // The layers of the source come along when that is asked for.
    open(&mut w);
    set(&mut w, "to", Val::Pick(2));
    w.form8_button("ok");
    assert_eq!(names(&w), ["Plan", "Marks"]);
    w.run("edit.undo", &Fixed);
    w.run("edit.undo", &Fixed);
    assert_eq!(names(&w).len(), 0);
}
