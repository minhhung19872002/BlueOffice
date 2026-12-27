use crate::editor_tests::{window, Fixed};
use crate::editor_tools::BoxTool;
use crate::reader_window::comments31::Nowhere;
use crate::reader_window::Panel;
use crate::{EditorWindow, Input, Key, Mods};

fn click(w: &mut EditorWindow, (x, y): (f32, f32), count: u8) {
    let shift = false;
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
}

fn press(w: &mut EditorWindow, k: Key) {
    w.handle(Input::Key(k, Mods::default()), &Fixed);
}

/// Window point of a place on the first page.
fn at(w: &EditorWindow, x: f32, y: f32) -> (f32, f32) {
    let r = w.view().and_then(|v| v.doc_rect_to_window(0, [x, y, x, y]));
    let r = r.expect("page in sight");
    (r[0], r[1])
}

fn found(w: &EditorWindow) -> Vec<(String, usize)> {
    let list = w.view().expect("view").doc().ref_groups();
    list.into_iter().map(|g| (g.label, g.marks.len())).collect()
}

fn place(w: &mut EditorWindow, n: usize) {
    for k in 0..n {
        let to = at(w, 60.0 + 70.0 * k as f32, 200.0);
        click(w, to, 1);
    }
}

fn row(w: &mut EditorWindow, k: usize) -> (f32, f32) {
    w.paint(&mut Nowhere);
    let r = w.r.refs35.rows[k].0;
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

#[test]
fn clicks_place_marks_and_a_double_click_ends_the_label() {
    let mut w = window(2);
    w.run("ed.crossRef", &Fixed);
    place(&mut w, 2);
    assert_eq!((w.refs35.draft.len(), w.refs35.label.as_str()), (2, "R-01"));
    // The mark's lower left corner is where the click was.
    let (page, m) = w.refs35.draft[0];
    assert!(page == 0 && (m[0] - 60.0).abs() < 1.0 && (m[1] - 186.0).abs() < 1.0);
    // Typing replaces the label offered; a click on its box places nothing.
    w.handle(Input::Text("Fig ".into()), &Fixed);
    w.handle(Input::Text("12".into()), &Fixed);
    press(&mut w, Key::Backspace);
    let b = w.label_box35().expect("box");
    click(&mut w, (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0), 1);
    assert_eq!(w.refs35.draft.len(), 2);
    let to = at(&w, 60.0, 300.0);
    click(&mut w, to, 1);
    click(&mut w, to, 2);
    assert_eq!(found(&w), [("Fig 1".to_owned(), 3)]);
    assert_eq!(w.refs35.draft.len(), 0);
    // One step back.
    w.undo(true);
    assert_eq!(found(&w).len(), 0);
}

#[test]
fn a_label_can_be_given_up_and_stays_when_the_tool_changes() {
    let mut w = window(1);
    w.run("ed.crossRef", &Fixed);
    place(&mut w, 2);
    press(&mut w, Key::Escape);
    assert_eq!((w.refs35.draft.len(), found(&w).len()), (0, 0));
    assert_eq!(w.tools.tool, Some(BoxTool::CrossRef));
    // A single mark leads nowhere.
    place(&mut w, 1);
    press(&mut w, Key::Enter);
    assert_eq!(found(&w).len(), 0);
    place(&mut w, 2);
    w.run("tool.highlight", &Fixed);
    assert_eq!(found(&w), [("R-01".to_owned(), 2)]);
    // Escape without marks puts the tool down.
    w.run("ed.crossRef", &Fixed);
    press(&mut w, Key::Escape);
    assert_eq!(w.tools.tool, None);
}

#[test]
fn the_panel_lists_marks_and_changes_them() {
    let mut w = window(2);
    w.run("ed.crossRef", &Fixed);
    place(&mut w, 3);
    press(&mut w, Key::Enter);
    press(&mut w, Key::Escape);
    assert!(w.r.control_rect("nav.refs35").is_some());
    w.run("nav.refs35", &Fixed);
    assert_eq!(w.r.panel(), Some(Panel::Refs));
    let to = row(&mut w, 2);
    assert_eq!(w.r.refs35.rows.len(), 4);
    click(&mut w, to, 1);
    assert_eq!(w.r.refs35.selected, Some(("R-01".to_owned(), Some(1))));
    // Told to assistive technology.
    w.paint(&mut Nowhere);
    let items = w.r.accessibility31();
    let one = |n: &str| items.iter().find(|i| i.name == n).expect("item");
    assert!(one("R-01.2, page 1").selected && one("Properties").enabled);
    w.run("ref35.props", &Fixed);
    assert!(w.dialog_open());
    press(&mut w, Key::Escape);
    assert!(!w.dialog_open());
    // The mark goes, the others stay joined; then the label changes, then all go.
    w.run("ref35.delete", &Fixed);
    assert_eq!(found(&w), [("R-01".to_owned(), 2)]);
    let to = row(&mut w, 0);
    click(&mut w, to, 1);
    w.run("ref35.rename", &Fixed);
    assert!(w.dialog2.take().is_some());
    w.rename35("Fig");
    assert_eq!(found(&w), [("Fig".to_owned(), 2)]);
    assert_eq!(w.r.refs35.selected, Some(("Fig".to_owned(), None)));
    w.run("ref35.delete", &Fixed);
    assert_eq!(found(&w).len(), 0);
    w.paint(&mut Nowhere);
    assert!(w.r.refs35.rows.is_empty() && w.r.refs35.selected.is_none());
    // Nothing to sort or to make larger.
    let items = w.r.accessibility31();
    let on = |id: &str| {
        items
            .iter()
            .any(|i| i.key == format!("panel:{id}") && i.enabled)
    };
    assert!(on("ref35.new") && !on("ref35.sort") && !on("ref35.larger"));
}

#[test]
fn a_mark_shows_the_next_one() {
    let mut w = window(2);
    let look = bo_pdfread::FieldProps::default();
    let marks = [(0, [60.0, 100.0]), (1, [60.0, 100.0])];
    w.doc_edit(|d| d.add_ref_group("", &marks, &look))
        .expect("marks");
    w.after_doc_edit();
    let to = at(&w, 70.0, 107.0);
    click(&mut w, to, 1);
    assert_eq!(w.view().expect("view").current_page(), 1);
}
