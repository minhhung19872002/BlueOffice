//! Assistive technology: fields, panel rows, document tabs, dialogs, focus.
use crate::reader_tests::{pdf, Fixed};
use crate::reader_window::comments31::Nowhere;
use crate::reader_window::{Panel, ReaderWindow};
use crate::{AccessItem, AccessRole, Input, Key, Mods, PdfWindow};
use bo_pdfread::{AnnotKind, NewAnnot, OutlineItem, PdfDocument};

fn window(doc: PdfDocument) -> ReaderWindow {
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.0), &Fixed);
    let (width, height) = (1400.0, 900.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    w.open(doc, "test.pdf", None);
    w.paint(&mut Nowhere);
    w
}

fn pages(n: usize) -> PdfDocument {
    PdfDocument::open(pdf(n), bo_pdfread::standard_fonts()).expect("pdf")
}

fn form() -> PdfDocument {
    let fields = [
        "/FT /Tx /T (n) /TU (Full name) /V (An) /Ff 2",
        "/FT /Tx /T (pin) /V (1234) /Ff 8192",
        "/FT /Btn /T (yes) /V /On /AS /On /AP << /N << /On 9 0 R /Off 9 0 R >> >>",
        "/FT /Tx /T (hidden) /F 2",
    ];
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R 6 0 R 7 0 R] >> >>"
            .to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [4 0 R 5 0 R 6 0 R 7 0 R] >>"
            .to_owned(),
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
    out.extend_from_slice(
        b"9 0 obj\n<< /Subtype /Form /BBox [0 0 9 9] /Length 0 >>\nstream\n\nendstream\nendobj\n",
    );
    out.extend_from_slice(b"trailer\n<< /Size 10 /Root 1 0 R >>\n%%EOF\n");
    PdfDocument::open(out, bo_pdfread::standard_fonts()).expect("form")
}

fn items(w: &ReaderWindow) -> Vec<AccessItem> {
    PdfWindow::accessibility(w)
}

fn get(w: &ReaderWindow, name: &str) -> AccessItem {
    let all = items(w);
    let found = all.iter().find(|i| i.name == name).cloned();
    found.unwrap_or_else(|| {
        panic!(
            "{name}: {:?}",
            all.iter().map(|i| &i.name).collect::<Vec<_>>()
        )
    })
}

fn focused(w: &ReaderWindow) -> AccessItem {
    let key = PdfWindow::access_focus(w).expect("focus");
    let i = items(w).into_iter().find(|i| i.key == key);
    i.unwrap_or_else(|| panic!("no element {key}"))
}

fn invoke(w: &mut ReaderWindow, key: &str) -> bool {
    let done = PdfWindow::invoke(w, key, &Fixed);
    w.paint(&mut Nowhere);
    done
}

fn key(w: &mut ReaderWindow, k: Key) {
    w.handle(Input::Key(k, Mods::default()), &Fixed);
    w.paint(&mut Nowhere);
}

#[test]
fn form_fields_are_named_and_follow_the_focus() {
    let mut w = window(form());
    let name = get(&w, "Full name: An, required");
    assert_eq!(name.role, AccessRole::Edit);
    get(&w, "yes, check box, checked");
    // A password's text is not told; a hidden field is not there.
    get(&w, "pin, password");
    assert!(items(&w)
        .iter()
        .all(|i| !i.name.contains("1234") && !i.name.contains("hidden")));
    assert!(invoke(&mut w, &name.key));
    assert_eq!(focused(&w).key, name.key);
    w.handle(Input::Text("a".into()), &Fixed);
    assert!(focused(&w).name.contains('a'), "{}", focused(&w).name);
    key(&mut w, Key::Tab);
    assert_eq!(focused(&w).name, "pin, password");
    let yes = get(&w, "yes, check box, checked").key;
    assert!(invoke(&mut w, &yes));
    get(&w, "yes, check box, not checked");
}

#[test]
fn panel_rows_are_elements() {
    let mut w = window(pages(4));
    w.show_panel(Panel::Pages);
    w.paint(&mut Nowhere);
    assert!(get(&w, "Page 1").selected);
    let third = get(&w, "Page 3").key;
    assert!(invoke(&mut w, &third));
    assert_eq!(w.view().expect("view").current_page(), 2);
    assert!(get(&w, "Page 3").selected);

    let mark = |t: &str, children| OutlineItem {
        title: t.into(),
        children,
        ..Default::default()
    };
    w.tabs[0].outline = vec![
        mark("One", vec![mark("Inside", Vec::new())]),
        mark("Two", Vec::new()),
    ];
    w.show_panel(Panel::Bookmarks);
    w.paint(&mut Nowhere);
    get(&w, "One, collapsed");
    w.run_command("bm.expandAll", &Fixed);
    w.paint(&mut Nowhere);
    get(&w, "One, expanded");
    let inside = get(&w, "Inside").key;
    assert_eq!(inside, "mark:0.0");
    assert!(invoke(&mut w, &inside));
    assert!(get(&w, "Inside").selected);
}

#[test]
fn comments_are_elements_and_the_arrows_move_the_focus() {
    let mut doc = pages(2);
    let old = doc.annotations();
    doc.delete_annotations(&old).expect("none");
    for (page, text) in [(0, "first"), (1, "second")] {
        doc.add_annotation(&NewAnnot {
            kind: AnnotKind::Note,
            page,
            rects: vec![[100.0, 100.0, 120.0, 120.0]],
            color: [255, 214, 0],
            author: "An".into(),
            contents: text.into(),
        })
        .expect("note");
    }
    let mut w = window(doc);
    w.run_command("nav.comments", &Fixed);
    w.paint(&mut Nowhere);
    let first = get(&w, "Note by An, page 1: first").key;
    assert!(invoke(&mut w, &first));
    assert_eq!(focused(&w).key, first);
    key(&mut w, Key::Down);
    assert_eq!(focused(&w).name, "Note by An, page 2: second");
}

#[test]
fn a_dialog_tells_its_message_and_fields_and_blocks_the_rest() {
    let mut w = window(pages(1));
    let tab = get(&w, "test.pdf");
    assert_eq!((tab.role, tab.selected), (AccessRole::Tab, true));
    let ask = crate::reader_window::Pending::Note {
        page: 0,
        x: 100.0,
        y: 100.0,
    };
    w.ask_text(ask, "pdfReader.noteTitle");
    w.paint(&mut Nowhere);
    w.handle(Input::Text("hi".into()), &Fixed);
    let f = focused(&w);
    assert_eq!(f.role, AccessRole::Edit);
    assert!(f.name.ends_with("hi"), "{}", f.name);
    // What lies on top comes first, controls before the box around them.
    let all = items(&w);
    let at = |k: &str| all.iter().position(|i| i.key.starts_with(k)).expect("item");
    assert!(at("dialogfield") < at("dialogbtn") && at("dialogbtn") < at("cmd:"));
    assert!(all
        .iter()
        .filter(|i| i.key.starts_with("cmd:"))
        .all(|i| !i.enabled));
    let zoom = w.view().expect("view").zoom();
    assert!(!invoke(&mut w, "cmd:zoom.in"));
    assert!((w.view().expect("view").zoom() - zoom).abs() < 1e-6);
    let cancel = get(&w, "Cancel").key;
    assert!(invoke(&mut w, &cancel));
    assert!(w.dialog.is_none());
    assert!(items(&w)
        .iter()
        .any(|i| i.key.starts_with("cmd:") && i.enabled));
}

#[test]
fn keyboard_access_to_the_ribbon_moves_the_focus() {
    let mut w = window(pages(1));
    assert_eq!(focused(&w).role, AccessRole::Document);
    key(&mut w, Key::F(10));
    let tab = focused(&w);
    assert_eq!(tab.role, AccessRole::Tab);
    key(&mut w, Key::Right);
    assert_ne!(focused(&w).key, tab.key);
    key(&mut w, Key::Down);
    let first = focused(&w);
    assert_eq!(first.role, AccessRole::Button);
    key(&mut w, Key::Right);
    assert_ne!(focused(&w).key, first.key);
    key(&mut w, Key::F(10));
    assert_eq!(focused(&w).role, AccessRole::Document);
}
