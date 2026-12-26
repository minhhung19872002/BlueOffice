//! Round 33: Fill & Sign and several windows in BlueEditor.
use crate::editor_tests::{window, Fixed, Rec, Store};
use crate::editor_window::EditorWindow;
use crate::{Input, Key, Mods, ReaderRequest};

fn press(w: &mut EditorWindow, x: f32, y: f32) {
    let shift = false;
    w.handle(
        Input::Press {
            x,
            y,
            count: 1,
            shift,
        },
        &Fixed,
    );
    w.handle(Input::Release { x, y }, &Fixed);
}

/// Press the ribbon command `id`.
fn choose(w: &mut EditorWindow, id: &str) {
    w.paint(&mut Rec::default());
    let r = w.r.control_rect(id).unwrap_or_else(|| panic!("{id}"));
    press(w, r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
}

fn key(w: &mut EditorWindow, k: Key) {
    w.handle(Input::Key(k, Mods::default()), &Fixed);
}

fn count(w: &EditorWindow) -> usize {
    w.view().expect("view").doc().annot_count(0)
}

#[test]
fn fill_and_sign_is_a_tab_of_its_own() {
    let mut w = window(2);
    let tabs = crate::editor_window::TABS.len();
    assert_eq!(w.r.fill_tab33(), None);
    w.run("ed.editText", &Fixed);
    choose_home(&mut w);
    choose(&mut w, "form.fill");
    assert_eq!(w.r.fill_tab33(), Some(tabs));
    assert_eq!(w.r.ribbon_tab(), tabs);
    assert!(w.tool.is_none(), "the edit tool is put down");
    // A mark where the page is pressed.
    let d = w.r.doc_area();
    let (x, y) = (d[0] + d[2] / 2.0, d[1] + d[3] / 2.0);
    choose(&mut w, "fill.check");
    press(&mut w, x, y);
    assert_eq!(count(&w), 1);
    // Text typed on the page.
    choose(&mut w, "fill.text");
    press(&mut w, x - 60.0, y - 80.0);
    w.handle(Input::Text("Huế".into()), &Fixed);
    key(&mut w, Key::Escape);
    assert_eq!(count(&w), 2);
    key(&mut w, Key::Escape);
    assert!(!w.r.fill_busy33());
    // The first tile of the gallery makes a signature; Escape leaves the dialog.
    w.paint(&mut Rec::default());
    let r = w.r.control_rect("fill.gallery").expect("gallery");
    press(&mut w, r[0] + 40.0, r[1] + r[3] / 2.0);
    let mut p = Rec::default();
    w.paint(&mut p);
    assert!(p.texts.iter().any(|t| t == "Create Signature"));
    key(&mut w, Key::Escape);
    // An editing tool puts the mark down.
    choose(&mut w, "fill.cross");
    assert!(w.r.fill_busy33());
    w.run("ed.editText", &Fixed);
    assert!(!w.r.fill_busy33() && w.tool.is_some());
    w.r.set_ribbon_tab(tabs, &Fixed);
    choose(&mut w, "fill.close");
    assert_eq!((w.r.fill_tab33(), w.r.ribbon_tab()), (None, 0));
}

fn choose_home(w: &mut EditorWindow) {
    w.r.set_ribbon_tab(0, &Fixed);
}

#[test]
fn several_windows_are_an_option() {
    let mut w = window(1);
    let _ = w.take_requests();
    w.ask_preferences();
    let mut v = w.dialog2.as_ref().expect("dialog").0.values();
    assert_eq!(v.last().map(String::as_str), Some("0"));
    w.set_preferences(&v);
    assert!(w.take_requests().is_empty(), "nothing changed");
    *v.last_mut().expect("option") = "1".into();
    w.set_preferences(&v);
    let saved = w.take_requests();
    assert!(saved
        .iter()
        .any(|r| matches!(r, ReaderRequest::SavePreferences(t) if t.contains("multiInstance=1"))));
}

#[test]
fn the_object_menu_groups_its_commands_in_cascades() {
    let mut w = window(1);
    w.doc_edit(|d| {
        let red = Some([200, 0, 0]);
        let b = [40.0, 100.0, 140.0, 160.0];
        d.add_shape(0, bo_pdfread::ShapeKind::Rectangle, b, None, red, 0.0)
    })
    .expect("shape");
    w.after_doc_edit();
    w.run("ed.editObject", &Fixed);
    let at = {
        let v = w.view().expect("view");
        let r = v.doc_rect_to_window(0, [60.0, 120.0, 70.0, 130.0]);
        r.expect("shown")
    };
    press(&mut w, at[0], at[1]);
    let shape = |w: &mut EditorWindow| {
        let d = w.view_mut().expect("view").doc_mut();
        let o = d.page_objects(0).expect("objects");
        let mut o = o.iter().filter(|o| o.kind == bo_pdfread::ObjectKind::Path);
        o.next().expect("shape").bbox
    };
    let was = shape(&mut w);
    w.object_menu(at[0], at[1]);
    let place = |w: &EditorWindow, name: &str| {
        let items = w.r.accessibility31();
        let i = items.iter().find(|i| i.name.starts_with(name));
        let i = i.unwrap_or_else(|| panic!("{name}"));
        let r = i.rect;
        (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0, i.enabled)
    };
    assert!(!place(&w, "Align").2, "one object");
    assert!(place(&w, "Center").2 && place(&w, "Clip Path...").2);
    let (x, y, _) = place(&w, "Rotate");
    w.handle(Input::Move { x, y }, &Fixed);
    let (x, y, on) = place(&w, "Rotate right");
    assert!(on);
    press(&mut w, x, y);
    let now = shape(&mut w);
    let turned = |a: [f32; 4], b: [f32; 4]| ((a[2] - a[0]) - (b[3] - b[1])).abs() < 1.0;
    assert!(turned(was, now) && turned(now, was), "{was:?} {now:?}");
}

#[test]
fn the_hand_puts_an_editing_tool_down() {
    let mut w = window(1);
    for cmd in ["ed.editText", "ed.editObject", "cm.rect"] {
        w.run(cmd, &Fixed);
        choose_home(&mut w);
        assert!(w.tool.is_some() || w.comment.tool.is_some(), "{cmd}");
        choose(&mut w, "tool.hand");
        assert!(w.tool.is_none() && w.comment.tool.is_none(), "{cmd}");
    }
}

#[test]
fn a_drop_down_list_is_white_while_it_has_the_keyboard() {
    // The form without the design tool that window has on.
    let form = crate::editor_fields12::tests::form_window(1);
    let bytes = form.view().expect("view").doc().snapshot().expect("bytes");
    let doc = bo_pdfread::PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("pdf");
    let mut w = window(1);
    w.open(doc, "form.pdf", None);
    let v = w.view().expect("view");
    assert_eq!(v.plain33(), None);
    let city = v.doc().form_fields().into_iter().find(|f| f.name == "city");
    let r = v
        .doc_rect_to_window(0, city.expect("field").rect)
        .expect("shown");
    press(&mut w, r[0] + r[2] - 4.0, r[1] + r[3] / 2.0);
    let mut store = Store::default();
    w.prepare(&mut store);
    let plain = w.view().expect("view").plain33();
    assert_eq!(plain, Some((0, (5, 0))));
    key(&mut w, Key::Escape);
    let d = w.r.doc_area();
    press(&mut w, d[0] + d[2] / 2.0, d[1] + d[3] - 40.0);
    w.prepare(&mut store);
    assert_eq!(w.view().expect("view").plain33(), None);
}

/// A tool that draws on the page leaves the clicks outside it alone.
#[test]
fn the_ribbon_works_while_a_page_tool_is_on() {
    let protect = crate::editor_window::TABS
        .iter()
        .position(|t| t.contains("rotect"))
        .expect("tab");
    let mut w = window(1);
    for cmd in ["prot.redact", "cm.polygon", "cm.cloud", "cm.rect"] {
        w.run(cmd, &Fixed);
        assert!(w.tool.is_some() || w.comment.tool.is_some(), "{cmd}");
        w.r.set_ribbon_tab(protect, &Fixed);
        choose(&mut w, "prot.redactMenu");
        assert_eq!(w.r.open_menu_id(), Some("prot.redactMenu"), "{cmd}");
        key(&mut w, Key::Escape);
        assert_eq!(w.r.open_menu_id(), None, "{cmd}");
    }
}
