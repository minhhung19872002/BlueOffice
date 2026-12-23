//! Tests of round 20: Autotag, Reading Order as an editor, the area commands, Reading Option
//! and Setup Assistant.
use crate::editor_check18::Dlg18;
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{Ctl, Form, On, Val};
use crate::editor_tests::{key, Fixed, Rec};
use crate::{EditorWindow, Input, Key, ReaderRequest};
use bo_pdfread::{standard_fonts, PdfDocument};

const HTML: &str = "<html><head><title>T</title></head><body><h1>First words</h1>\
    <p>Second words of the page that are longer than the heading above them are.</p>\
    <ul><li>Gutters</li><li>Tiles</li></ul>\
    <table><tr><th>Item</th><th>State</th></tr><tr><td>Roof</td><td>Sound</td></tr></table>\
    </body></html>";

fn open(html: &str, tags: bool) -> EditorWindow {
    let pdf = crate::editor_conv9b::html_to_pdf(html.as_bytes(), false, tags).expect("pdf");
    let mut w = EditorWindow::new("en-US");
    w.handle(
        Input::Resize {
            width: 1600.0,
            height: 1000.0,
        },
        &Fixed,
    );
    let doc = PdfDocument::open(pdf, standard_fonts()).expect("opens");
    w.open(doc, "page.pdf", None);
    w
}

fn dialog(w: &EditorWindow) -> Option<Dlg18> {
    match w.form8.last() {
        Some((_, FormWhat::C18(d))) => Some(*d),
        _ => None,
    }
}

fn form(w: &mut EditorWindow) -> &mut Form {
    &mut w.form8.last_mut().expect("dialog").0
}

/// Type and text of the listed elements.
fn rows(w: &mut EditorWindow) -> Vec<String> {
    let t = form(w).ctls.iter().find_map(|c| match c {
        Ctl::Table { rows, .. } => Some(rows.clone()),
        _ => None,
    });
    t.expect("table")
        .iter()
        .map(|r| format!("{} {}", r[1].trim(), r[3]).trim().to_owned())
        .collect()
}

fn usable(w: &mut EditorWindow, id: &str) -> bool {
    form(w).ctls.iter().any(|c| match c {
        Ctl::Button { id: i, on, .. } => *i == id && *on == On::Always,
        _ => false,
    })
}

fn row(w: &mut EditorWindow, k: usize) {
    form(w).set("row", Val::Pick(k));
    assert!(w.c18_button("row"));
}

/// OK of the open dialog.
fn ok(w: &mut EditorWindow) {
    let (f, what) = w.form8.pop().expect("dialog");
    let FormWhat::C18(k) = what else {
        panic!("another dialog")
    };
    w.c18_ok(&f, k);
}

fn kinds(w: &mut EditorWindow) -> Vec<String> {
    w.with_doc(|d| Ok(d.structure().iter().map(|n| n.kind.clone()).collect()))
        .expect("structure")
}

/// A press, drag and release over rectangle `r` of page 0 (page points).
fn draw(w: &mut EditorWindow, r: [f32; 4]) {
    let q = w
        .view()
        .and_then(|v| v.doc_rect_to_window(0, r))
        .expect("shown");
    let (x, y) = (q[0] + 1.0, q[1] + 1.0);
    w.handle(
        Input::Press {
            x,
            y,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    let (x, y) = (q[0] + q[2] - 1.0, q[1] + q[3] - 1.0);
    if r[2] - r[0] > 4.0 {
        w.handle(Input::Drag { x, y }, &Fixed);
    }
    w.handle(Input::Release { x, y }, &Fixed);
}

fn click(w: &mut EditorWindow, x: f32, y: f32) {
    draw(w, [x, y, x + 2.0, y + 2.0]);
}

/// Boxes of the tags whose text starts with `text`.
fn place(w: &mut EditorWindow, text: &str) -> [f32; 4] {
    let tags = w
        .with_doc(|d| match d.page_tags(0)? {
            Some(t) => Ok(t),
            None => Ok(d.propose_tags(false)?.remove(0)),
        })
        .expect("read");
    let t = tags.items.iter().find(|t| t.text.starts_with(text));
    t.expect("on the page").bbox
}

#[test]
fn a_web_page_table_and_list_have_their_elements() {
    let mut w = open(HTML, true);
    let k = kinds(&mut w);
    let n = |s: &str| k.iter().filter(|x| *x == s).count();
    assert_eq!(
        [n("Table"), n("TR"), n("TH"), n("TD")],
        [1, 2, 2, 2],
        "{k:?}"
    );
    assert_eq!([n("L"), n("LI"), n("Lbl"), n("LBody")], [1, 2, 2, 2]);
}

#[test]
fn autotag_shows_a_proposal_and_writes_it_on_apply() {
    let mut w = open(HTML, false);
    assert!(kinds(&mut w).is_empty(), "no tags yet");
    w.run("acc.autotag", &Fixed);
    assert_eq!(dialog(&w), Some(Dlg18::Tags));
    assert!(kinds(&mut w).is_empty(), "nothing is written yet");
    let r = rows(&mut w);
    assert_eq!(r[0], "H1 First words");
    assert!(r[1].starts_with("P Second words"), "{r:?}");
    assert_eq!(r[2], "L");
    assert_eq!(r[4..6], ["Lbl \u{2022}", "LBody Gutters"]);
    // The heading is a second-level one, says the user.
    row(&mut w, 0);
    assert!(usable(&mut w, "t20.H2") && !usable(&mut w, "t20.H1"));
    assert!(w.c18_button("t20.H2"));
    assert_eq!(rows(&mut w)[0], "H2 First words");
    ok(&mut w);
    let k = kinds(&mut w);
    assert_eq!(k[..3], ["Document", "H2", "P"]);
    assert!(k.iter().any(|x| x == "Table") && k.iter().any(|x| x == "Lbl"));
    w.run("edit.undo", &Fixed);
    assert!(kinds(&mut w).is_empty(), "one step");
}

#[test]
fn reading_order_changes_type_and_place() {
    let mut w = open(HTML, true);
    w.run("acc.order", &Fixed);
    assert_eq!(dialog(&w), Some(Dlg18::Tags));
    assert!(!usable(&mut w, "ok"), "nothing was changed");
    assert_eq!(rows(&mut w)[0], "H1 First words");
    // Chosen on the page.
    let b = place(&mut w, "First words");
    let mut p = Rec::default();
    w.paint(&mut p);
    click(&mut w, b[0] + 5.0, b[1] + 5.0);
    assert_eq!(w.t20.row, Some(0));
    assert!(!usable(&mut w, "t20.up") && usable(&mut w, "t20.down"));
    assert!(w.c18_button("t20.down"));
    assert_eq!(rows(&mut w)[1], "H1 First words");
    assert_eq!(w.t20.row, Some(1));
    // The list of types does the same as the buttons.
    let at = w.t20.pages[0]
        .choices(1)
        .iter()
        .position(|k| k == "H3")
        .expect("offered");
    form(&mut w).set("kind", Val::Pick(at));
    w.c18_after_input();
    assert_eq!(rows(&mut w)[1], "H3 First words");
    ok(&mut w);
    w.run("acc.order", &Fixed);
    let r = rows(&mut w);
    assert!(r[0].starts_with("P Second"), "{r:?}");
    assert_eq!(r[1], "H3 First words");
    // A figure is drawn around text and described.
    let b = place(&mut w, "First words");
    draw(&mut w, [b[0] - 4.0, b[1] - 2.0, b[2] + 4.0, b[3] + 2.0]);
    assert!(w.t20.area.is_some());
    assert!(w.c18_button("t20.Figure"));
    form(&mut w).set("alt20", Val::Text("The words".into()));
    ok(&mut w);
    let alt = w.with_doc(|d| Ok(d.structure().iter().find_map(|n| n.alt.clone())));
    assert_eq!(alt.expect("read").as_deref(), Some("The words"));
    // Clearing the page asks for nothing else.
    w.run("acc.order", &Fixed);
    assert!(w.c18_button("t20.clear"));
    assert!(!kinds(&mut w).iter().any(|k| k == "Figure" || k == "P"));
}

#[test]
fn the_dialog_leaves_the_page_in_reach_and_escape_closes_it() {
    let mut w = open(HTML, true);
    w.run("acc.order", &Fixed);
    let mut p = Rec::default();
    w.paint(&mut p);
    let f = w.form8[0].0.frame;
    assert!(f[0] > 900.0, "it stands at the right: {f:?}");
    assert!(p.texts.iter().any(|t| t == "H1"), "boxes carry names");
    key(&mut w, Key::Down, false, false);
    assert_eq!(w.t20.row, Some(0));
    key(&mut w, Key::Escape, false, false);
    assert_eq!(dialog(&w), None);
}

#[test]
fn areas_set_the_reading_order() {
    let mut w = open(HTML, true);
    let on = |w: &EditorWindow, id: &str| w.r.enabled(id);
    assert!(on(&w, "acc.area") && !on(&w, "acc.areaChange") && !on(&w, "acc.areaApply"));
    w.run("acc.area", &Fixed);
    assert_eq!(dialog(&w), Some(Dlg18::Message), "explained once");
    w.form8.clear();
    for text in ["First words", "Second words"] {
        let b = place(&mut w, text);
        draw(&mut w, [b[0] - 3.0, b[1] - 1.0, b[2] + 3.0, b[3] + 1.0]);
    }
    assert_eq!(w.areas20(), 2);
    assert!(on(&w, "acc.areaChange") && on(&w, "acc.areaApply"));
    w.run("acc.areaChange", &Fixed);
    let b = place(&mut w, "Second words");
    click(&mut w, b[0] + 5.0, b[1] + 5.0);
    let b = place(&mut w, "First words");
    click(&mut w, b[0] + 5.0, b[1] + 5.0);
    w.run("acc.areaApply", &Fixed);
    assert_eq!(w.areas20(), 0);
    let k = kinds(&mut w);
    let at = |s: &str| k.iter().position(|x| x == s).expect("there");
    assert!(at("P") < at("H1"), "{k:?}");
    // Without tags the proposal opens with that order.
    let mut w = open(HTML, false);
    w.run("acc.area", &Fixed);
    w.form8.clear();
    for text in ["Second words", "First words"] {
        let b = place(&mut w, text);
        draw(&mut w, [b[0] - 3.0, b[1] - 1.0, b[2] + 3.0, b[3] + 1.0]);
    }
    w.run("acc.areaApply", &Fixed);
    assert_eq!(dialog(&w), Some(Dlg18::Tags));
    assert_eq!(rows(&mut w)[1], "H1 First words");
}

#[test]
fn reading_option_reads_in_the_order_asked_for() {
    let mut w = open(HTML, true);
    // The order of the tags: the paragraph first.
    w.run("acc.order", &Fixed);
    row(&mut w, 0);
    w.c18_button("t20.down");
    ok(&mut w);
    let speak = |w: &mut EditorWindow| {
        w.take_requests()
            .into_iter()
            .find_map(|r| match r {
                ReaderRequest::Speak { text, .. } => Some(text),
                _ => None,
            })
            .expect("spoken")
    };
    w.run("acc.option", &Fixed);
    assert_eq!(dialog(&w), Some(Dlg18::ReadOption));
    ok(&mut w);
    assert!(speak(&mut w).starts_with("Second words"));
    w.run("acc.option", &Fixed);
    form(&mut w).set("over20", Val::Pick(1));
    form(&mut w).set("order20", Val::Pick(1));
    ok(&mut w);
    assert!(speak(&mut w).starts_with("First words"));
}

#[test]
fn setup_assistant_keeps_what_was_chosen() {
    let mut w = open(HTML, true);
    w.take_requests();
    w.run("acc.setup", &Fixed);
    assert_eq!(dialog(&w), Some(Dlg18::Setup));
    // Magnifiers: colours, then pages; no reading order.
    form(&mut w).set("kind20", Val::Pick(1));
    assert!(w.c18_button("next18"));
    form(&mut w).set("dark20", Val::Pick(1));
    form(&mut w).set("fields20", Val::Pick(0));
    assert!(w.c18_button("next18"));
    assert!(!usable(&mut w, "next18") && usable(&mut w, "ok"));
    form(&mut w).set("layout20", Val::Pick(1));
    form(&mut w).set("pages20", Val::Text("20".into()));
    ok(&mut w);
    assert!(w.view().is_some_and(crate::ReaderView::night));
    let saved = w.take_requests().into_iter().find_map(|r| match r {
        ReaderRequest::SavePreferences(t) => Some(t),
        _ => None,
    });
    let saved = saved.expect("stored");
    for line in [
        "accDark=1",
        "accLarge=20",
        "accLayout=single",
        "formsHighlight=0",
    ] {
        assert!(saved.contains(line), "{line} in {saved}");
    }
    // The recommended settings undo it.
    w.run("acc.setup", &Fixed);
    assert!(w.c18_button("skip20"));
    assert!(!w.view().is_some_and(crate::ReaderView::night));
}
