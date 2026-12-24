//! Tests of Preflight's dialog of round 20, with presses on what is painted.
use crate::editor_check18::Dlg18;
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{Ctl, Form, Val};
use crate::editor_tests::{Fixed, Rec};
use crate::{EditorWindow, Input, ReaderRequest};
use bo_pdfread::{standard_fonts, PdfDocument};

const HTML: &str = "<html><head><title>T</title></head><body><h1>First words</h1>\
    <p>Second words of the page.</p></body></html>";

fn open() -> EditorWindow {
    let pdf = crate::editor_conv9b::html_to_pdf(HTML.as_bytes(), false, true).expect("pdf");
    let mut w = EditorWindow::new("en-US");
    w.handle(
        Input::Resize {
            width: 1500.0,
            height: 1000.0,
        },
        &Fixed,
    );
    let doc = PdfDocument::open(pdf, standard_fonts()).expect("opens");
    w.open(doc, "page.pdf", None);
    w.run("conv.preflight", &Fixed);
    w
}

fn form(w: &mut EditorWindow) -> &mut Form {
    match w.form8.last_mut() {
        Some((f, FormWhat::C18(Dlg18::Preflight))) => f,
        _ => panic!("Preflight is not open"),
    }
}

fn tree(w: &mut EditorWindow) -> Vec<String> {
    let t = form(w).ctls.iter().find_map(|c| match c {
        Ctl::Tree { rows, .. } => Some(rows.iter().map(|r| r.text.clone()).collect()),
        _ => None,
    });
    t.expect("tree")
}

fn press(w: &mut EditorWindow, r: [f32; 4]) {
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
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

/// Press the tree line `text`, or its triangle.
fn line(w: &mut EditorWindow, text: &str, fold: bool) {
    w.paint(&mut Rec::default());
    let k = tree(w)
        .iter()
        .position(|t| t.starts_with(text))
        .unwrap_or_else(|| panic!("no line {text}"));
    let r = form(w)
        .tree_box(2 * k + usize::from(fold), false)
        .expect("shown");
    press(w, r);
}

fn button(w: &mut EditorWindow, id: &str) -> bool {
    w.paint(&mut Rec::default());
    let f = form(w);
    let Some(r) = f.index_of(id, 0).and_then(|i| f.rect_of(i)) else {
        return false;
    };
    press(w, r);
    true
}

#[test]
fn profiles_unfold_and_the_search_finds_them() {
    let mut w = open();
    assert_eq!(
        tree(&mut w),
        [
            "PDF analysis",
            "PDF version compatibility",
            "PDF/A",
            "PDF/UA",
            "PDF/X"
        ]
    );
    line(&mut w, "PDF/A", true);
    assert_eq!(tree(&mut w)[3], "Signs of PDF/A-1b");
    line(&mut w, "PDF/A", true);
    assert_eq!(tree(&mut w).len(), 5);
    form(&mut w).set("find20", Val::Text("spot".into()));
    w.preflight20_after_input();
    assert_eq!(
        tree(&mut w),
        ["PDF analysis", "List colour spaces and spot colours"]
    );
    // Analyze waits for a profile; repairs are only shown where there are any.
    assert!(!button(&mut w, "analyze20"));
    line(&mut w, "List colour", false);
    assert!(!button(&mut w, "fix20"));
    assert!(button(&mut w, "analyze20"));
    assert!(tree(&mut w).iter().any(|t| t.starts_with("Information (")));
}

#[test]
fn results_are_a_tree_and_a_report() {
    let mut w = open();
    line(&mut w, "PDF/A", true);
    line(&mut w, "Signs of PDF/A-2b", false);
    form(&mut w).set("some20", Val::Pick(1));
    form(&mut w).set("to20", Val::Text("99".into()));
    assert!(button(&mut w, "analyze20"));
    let t = tree(&mut w);
    assert_eq!(t[0], format!("Pages 1 to 1 of {}.pdf", w.doc_stem()));
    assert_eq!(t[1], "Signs of PDF/A-2b");
    assert!(
        t.iter()
            .any(|t| t.starts_with("The file names its PDF/A part")),
        "{t:?}"
    );
    // What passed is folded until asked for.
    let embedded = |t: &[String]| t.iter().any(|t| t.starts_with("All fonts are embedded"));
    assert!(!embedded(&t));
    line(&mut w, "Passed (", true);
    assert!(embedded(&tree(&mut w)));
    assert!(button(&mut w, "report20"));
    let saved = w.take_requests().into_iter().find_map(|r| match r {
        ReaderRequest::SaveBytes { name, bytes } => Some((name, bytes)),
        _ => None,
    });
    let (name, bytes) = saved.expect("report");
    assert_eq!(name, format!("{}-preflight.html", w.doc_stem()));
    let text = String::from_utf8(bytes).expect("text");
    assert!(text.contains("not a certificate") && text.contains("Signs of PDF/A-2b"));
}

#[test]
fn a_standard_leads_to_its_profiles_and_repairs_can_be_undone() {
    let mut w = open();
    w.paint(&mut Rec::default());
    assert!(
        form(&mut w).tree_box(1, true).is_none(),
        "nothing analyzed yet"
    );
    let r = form(&mut w).tree_box(2, true).expect("Standards");
    press(&mut w, r);
    form(&mut w).set("std20", Val::Pick(1));
    assert!(button(&mut w, "std20go"));
    // PDF/A asks for the part first (round 24); "Check only" goes on to the profiles.
    form(&mut w).set("part24", Val::Pick(1));
    assert!(button(&mut w, "save24"));
    let saved = w.take_requests().into_iter().find_map(|r| match r {
        ReaderRequest::SaveBytes { name, bytes } => Some((name, bytes)),
        _ => None,
    });
    let (name, bytes) = saved.expect("saved");
    assert!(name.ends_with("_PDFA-3b.pdf"), "{name}");
    assert!(bytes.windows(12).any(|w| w == b"pdfaid:part>"));
    let t = tree(&mut w).join("\n");
    assert!(
        t.contains("Changed in the copy") && t.contains("Metadata"),
        "{t}"
    );
    w.paint(&mut Rec::default());
    let r = form(&mut w).tree_box(2, true).expect("Standards again");
    press(&mut w, r);
    assert!(button(&mut w, "std20go"));
    assert!(button(&mut w, "std20go"));
    assert!(tree(&mut w).contains(&"Signs of PDF/A-1b".to_owned()));
    let before = w.with_doc(|d| Ok(d.save_full(bo_pdfread::SaveOptions::default())));
    assert!(before.is_ok());
    let left = |w: &mut EditorWindow| {
        w.with_doc(|d| Ok(d.repairs20(bo_pdfread::Profile::PdfA1)))
            .expect("open")
    };
    let had = left(&mut w);
    assert!(button(&mut w, "fix20"));
    assert!(left(&mut w).is_empty(), "nothing is left");
    let t = tree(&mut w);
    assert_eq!(
        had.is_empty(),
        !t.iter().any(|t| t.starts_with("Repaired: "))
    );
    // Mending never makes the file claim a standard.
    assert!(!w
        .with_doc(|d| Ok(d
            .preflight_on(bo_pdfread::Profile::PdfA1, 0..1)
            .iter()
            .any(|f| f.key == "claim" && f.verdict == bo_pdfread::Verdict::Pass)))
        .expect("open"));
    w.form8.clear();
    if !had.is_empty() {
        w.run("edit.undo", &Fixed);
        assert_eq!(left(&mut w), had);
    }
}
