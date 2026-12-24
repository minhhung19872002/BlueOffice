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
    form(&mut w).set("pair20", Val::Pick(1));
    form(&mut w).set("req20", Val::Pick(4));
    form(&mut w).set("fields20", Val::Pick(0));
    form(&mut w).set("rough24", Val::Pick(1));
    form(&mut w).set("caret24", Val::Pick(1));
    // Enter presses Next.
    key(&mut w, Key::Enter, false, false);
    assert!(!usable(&mut w, "next18") && usable(&mut w, "ok"));
    form(&mut w).set("layout20", Val::Pick(1));
    form(&mut w).set("pages20", Val::Text("20".into()));
    ok(&mut w);
    let yellow = crate::reader_window::prefs6::PAIRS[1];
    assert_eq!(w.view().and_then(crate::ReaderView::contrast), Some(yellow));
    assert!(w.x.plain_fields, "the highlight of this window follows");
    let saved = w.take_requests().into_iter().find_map(|r| match r {
        ReaderRequest::SavePreferences(t) => Some(t),
        _ => None,
    });
    let saved = saved.expect("stored");
    for line in [
        "accDark=1",
        "accPair=1",
        "accRequired=4",
        "accLarge=20",
        "accLayout=single",
        "formsHighlight=0",
        "accRough=1",
        "accCaret=1",
    ] {
        assert!(saved.contains(line), "{line} in {saved}");
    }
    // The next start knows them.
    let mut again = EditorWindow::new("en-US");
    crate::pdf_window::PdfWindow::set_preferences(&mut again, &saved);
    assert!(again.x.plain_fields && again.r.access20().dark);
    // The recommended settings undo it.
    w.run("acc.setup", &Fixed);
    assert!(w.c18_button("skip20"));
    assert_eq!(w.view().and_then(crate::ReaderView::contrast), None);
    assert!(!w.x.plain_fields && w.r.text_smooth());
}

#[test]
fn reading_a_document_without_tags_can_ask_first() {
    for (tagged, asks) in [(false, true), (true, false)] {
        let mut w = open(HTML, tagged);
        crate::pdf_window::PdfWindow::set_preferences(&mut w, "accAskUntagged=1\n");
        w.take_requests();
        // Chosen in the Read menu, as people do: its first row reads the page.
        w.run("menu.read", &Fixed);
        for _ in 0..8 {
            key(&mut w, Key::Up, false, false);
        }
        key(&mut w, Key::Enter, false, false);
        assert_eq!(dialog(&w) == Some(Dlg18::ReadOption), asks);
        if asks {
            ok(&mut w);
        }
        let speaks = |r: &ReaderRequest| matches!(r, ReaderRequest::Speak { .. });
        assert!(w.take_requests().iter().any(speaks), "read once answered");
    }
}

#[test]
fn a_document_opens_at_the_page_last_seen() {
    let long = format!(
        "<html><body>{}</body></html>",
        "<p>Line of text</p>".repeat(200)
    );
    let pdf = crate::editor_conv9b::html_to_pdf(long.as_bytes(), false, false).expect("pdf");
    let path = std::path::PathBuf::from("C:/x/long.pdf");
    let start = |prefs: &str| {
        let mut w = open(HTML, false);
        crate::pdf_window::PdfWindow::set_preferences(&mut w, prefs);
        let doc = PdfDocument::open(pdf.clone(), standard_fonts()).expect("opens");
        w.open(doc, "long.pdf", Some(path.clone()));
        w
    };
    let page = |w: &EditorWindow| w.view().map(crate::ReaderView::current_page);
    let mut w = start("");
    assert_eq!(page(&w), Some(0));
    w.r.view_mut().expect("view").go_to(2, None);
    w.take_requests();
    assert!(w.close_requested());
    let saved = w.take_requests().into_iter().find_map(|r| match r {
        ReaderRequest::SavePreferences(t) => Some(t),
        _ => None,
    });
    let saved = saved.expect("stored");
    assert!(saved.contains("lastPage=2|C:/x/long.pdf"), "{saved}");
    assert_eq!(page(&start(&saved)), Some(2));
    assert_eq!(page(&start(&format!("{saved}accReopen=0\n"))), Some(0));
}

#[test]
fn the_report_lists_what_to_check_and_goes_there() {
    use crate::reader_window::Panel;
    let mut w = open(HTML, false);
    w.run("acc.autotag", &Fixed);
    // The heading drawn as a figure has no description.
    let b = place(&mut w, "First words");
    draw(&mut w, [b[0] - 4.0, b[1] - 2.0, b[2] + 4.0, b[3] + 2.0]);
    assert!(w.c18_button("t20.Figure"));
    key(&mut w, Key::Enter, false, false);
    assert_eq!(w.r.panel(), Some(Panel::Report));
    // Its button is in the navigation column at once.
    assert!(!w.r.sync_nav20(&Fixed));
    let cmds = |w: &EditorWindow| -> Vec<String> {
        let p = w.r.report_panel.as_ref().expect("report");
        p.rows
            .iter()
            .map(|r| r.3.clone())
            .filter(|c| !c.is_empty())
            .collect()
    };
    assert!(
        cmds(&w).contains(&"acc.report.f0".to_owned()),
        "{:?}",
        cmds(&w)
    );
    let mut before = Rec::default();
    w.paint(&mut before);
    let told: Vec<String> =
        w.r.report_panel
            .iter()
            .flat_map(|p| p.rows.iter().map(|r| format!("{} {}", r.1, r.2)))
            .collect();
    let told = told.join(" ");
    assert!(told.contains("What to do"), "{told}");
    let told = told.replace('\n', " ");
    assert!(
        told.contains("Write what it tells the reader, or mark it as decorative"),
        "{told}"
    );
    // Only headings are drawn bold: no hint ends in a line that looks like one.
    let bare: Vec<&String> =
        w.r.report_panel
            .iter()
            .flat_map(|p| &p.rows)
            .filter(|r| r.0 .3 == 0 && r.2.is_empty())
            .map(|r| &r.1)
            .collect();
    assert_eq!(bare.len(), 4, "{bare:?}");
    w.run("acc.report.f0", &Fixed);
    let mut p = Rec::default();
    w.paint(&mut p);
    assert!(p.texts.iter().any(|t| t == "Autotag Report"));
    // Described: it leaves the list.
    w.run("acc.alt", &Fixed);
    form(&mut w).set("alt", Val::Text("The title".into()));
    ok(&mut w);
    w.sync_report20();
    assert!(!cmds(&w).contains(&"acc.report.f0".to_owned()));
    // Without the tags there is no report.
    w.run("edit.undo", &Fixed);
    w.run("edit.undo", &Fixed);
    w.sync_report20();
    assert!(w.r.report_panel.is_none());
    assert_eq!(w.r.panel(), None);
}

#[test]
fn boxes_join_like_elements_and_plates_keep_off_the_text() {
    use crate::editor_tags20::{plate, shown_boxes, Boxes20};
    let mut w = open(HTML, true);
    w.run("acc.order", &Fixed);
    let tags = w.t20.pages[0].clone();
    let kinds = |show: Boxes20| -> Vec<String> {
        shown_boxes(&tags, show)
            .iter()
            .map(|b| b.1.to_owned())
            .collect()
    };
    let all = Boxes20::default();
    assert_eq!(
        kinds(all),
        ["H1", "P", "LI", "LI", "Table", "TH", "TH", "TD", "TD"]
    );
    let apart = kinds(Boxes20 { like: false, ..all });
    assert_eq!(
        apart.iter().filter(|k| *k == "LBody").count(),
        2,
        "{apart:?}"
    );
    assert!(!kinds(Boxes20 {
        cells: false,
        ..all
    })
    .contains(&"TD".to_owned()));
    assert!(!kinds(Boxes20 {
        tables: false,
        ..all
    })
    .contains(&"Table".to_owned()));
    // Beside the box; over it where something stands on the left; else in its corner.
    let area = [0.0, 0.0, 500.0, 500.0];
    let b = [100.0, 100.0, 200.0, 20.0];
    assert!(plate(b, 30.0, 0, &[b], area)[0] < 70.0);
    let left = [40.0, 100.0, 55.0, 20.0];
    assert!(plate(b, 30.0, 0, &[b, left], area)[1] < 84.0);
    // The name of a table does not hide the name of its first cell.
    let cell = [102.0, 102.0, 40.0, 16.0];
    assert!(plate(b, 30.0, 0, &[b, cell], area)[1] < 84.0);
    assert!(plate(cell, 30.0, 1, &[b, cell], area)[0] < 102.0);
    let shut = [0.0, 0.0, 99.0, 400.0];
    let over = [99.0, 60.0, 400.0, 39.0];
    let right = [301.0, 99.0, 100.0, 60.0];
    assert_eq!(plate(b, 30.0, 0, &[b, shut, over, right], area)[0], 103.0);
}

#[test]
fn the_window_closes_over_an_unchanged_outline_only() {
    let mut w = open(HTML, true);
    w.run("acc.order", &Fixed);
    row(&mut w, 0);
    assert!(w.c18_button("t20.down"));
    assert!(!w.close_requested(), "changes are not lost");
    assert_eq!(dialog(&w), Some(Dlg18::Tags));
    assert!(w.c18_button("cancel"));
    w.run("acc.order", &Fixed);
    assert!(w.close_requested());
    assert_eq!(dialog(&w), None);
}
