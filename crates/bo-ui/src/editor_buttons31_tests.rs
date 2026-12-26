//! Form buttons and Reset Form of BlueEditor go the way of BlueReader's.
use crate::editor_tests::Fixed;
use crate::{EditorWindow, Input};
use bo_pdfread::PdfDocument;

/// Two pages; fields a and b with defaults, and buttons with the actions `acts`.
fn form(acts: &[&str]) -> EditorWindow {
    let mut fields = vec![
        "/FT /Tx /T (a) /V (x) /DV (one)".to_owned(),
        "/FT /Tx /T (b) /V (y) /DV (two)".to_owned(),
        "/FT /Tx /T (gone) /V (z) /F 2".to_owned(),
    ];
    for (i, a) in acts.iter().enumerate() {
        fields.push(format!("/FT /Btn /Ff 65536 /T (go{i}) /A << {a} >>"));
    }
    let refs: Vec<String> = (0..fields.len())
        .map(|i| format!("{} 0 R", i + 5))
        .collect();
    let refs = refs.join(" ");
    let mut objs = vec![
        format!("<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [{refs}] >> >>"),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [{refs}] >>"),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>".to_owned(),
    ];
    for (i, f) in fields.iter().enumerate() {
        let y = 732 - 30 * i;
        objs.push(format!(
            "<< /Subtype /Widget /Rect [100 {y} 300 {}] /P 3 0 R {f} >>",
            y + 20
        ));
    }
    let mut out = b"%PDF-1.7\n".to_vec();
    for (i, o) in objs.iter().enumerate() {
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    out.extend_from_slice(b"trailer\n<< /Size 20 /Root 1 0 R >>\n%%EOF\n");
    let doc = PdfDocument::open(out, bo_pdfread::standard_fonts()).expect("form");
    let mut w = EditorWindow::new("en-US");
    w.handle(Input::Scale(1.0), &Fixed);
    let (width, height) = (1400.0, 1000.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    w.open(doc, "form.pdf", None);
    w
}

/// Click field `name` where it stands.
fn click(w: &mut EditorWindow, name: &str) {
    let v = w.view().expect("view");
    let all = v.doc().form_fields();
    let f = all.iter().find(|f| f.name == name).expect("field");
    let r = v.doc_rect_to_window(f.page, f.rect).expect("shown");
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    let (count, shift) = (1, false);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
}

fn values(w: &EditorWindow) -> [String; 2] {
    let f = w.view().expect("view").doc().form_fields();
    [f[0].value.clone(), f[1].value.clone()]
}

#[test]
fn a_reset_button_resets_only_its_fields() {
    let mut w = form(&["/S /ResetForm /Fields [(a)]"]);
    click(&mut w, "go0");
    assert_eq!(values(&w), ["one", "y"]);
    w.run("edit.undo", &Fixed);
    assert_eq!(values(&w), ["x", "y"]);
    w.run("form.reset", &Fixed);
    assert_eq!(values(&w), ["one", "two"]);
}

#[test]
fn a_button_turns_the_page() {
    let mut w = form(&["/S /Named /N /NextPage"]);
    click(&mut w, "go0");
    assert_eq!(w.view().expect("view").current_page(), 1);
}

#[test]
fn a_script_button_says_that_it_does_not_run() {
    let mut w = form(&["/S /JavaScript /JS (app.alert(1))"]);
    click(&mut w, "go0");
    assert_eq!(values(&w), ["x", "y"]);
    assert!(w.r.modal_open());
}

#[test]
fn a_hidden_field_takes_no_click() {
    let mut w = form(&[]);
    click(&mut w, "gone");
    w.handle(Input::Text("q".into()), &Fixed);
    let f = w.view().expect("view").doc().form_fields();
    assert_eq!(f[2].value, "z");
}
