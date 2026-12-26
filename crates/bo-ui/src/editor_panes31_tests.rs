//! The File page, the Format pane and the dialogs with drawings of their own for assistive
//! technology.
use crate::editor_tests::{window, Fixed, Rec};
use crate::{AccessItem, AccessRole, EditorWindow, Input, Key, Mods, PdfWindow};

/// The elements of what lies over the document, each with a name and a key of its own.
fn items(w: &mut EditorWindow) -> Vec<AccessItem> {
    w.paint(&mut Rec::default());
    let all = PdfWindow::accessibility(w);
    let mut keys: Vec<&str> = all.iter().map(|i| i.key.as_str()).collect();
    keys.sort_unstable();
    let n = keys.len();
    keys.dedup();
    assert_eq!(keys.len(), n, "a key twice");
    let own = [
        "file", "pane", "trans", "colour", "calc", "look", "style", "over",
    ];
    for i in &all {
        assert!(!i.name.trim().is_empty(), "{i:?}");
        if own.iter().any(|p| i.key.starts_with(p)) {
            let bare = i.name.starts_with("pdf") && i.name.contains('.');
            assert!(!i.name.trim().is_empty() && !bare, "{i:?}");
            assert!(!i.name.starts_with([':', ',']), "{i:?}");
            assert!(i.rect[2] > 0.0 && i.rect[3] > 0.0, "{i:?}");
        }
    }
    all
}

fn get(w: &mut EditorWindow, name: &str) -> AccessItem {
    let all = items(w);
    let found = all.iter().find(|i| i.name == name).cloned();
    let names = || all.iter().map(|i| i.name.clone()).collect::<Vec<_>>();
    found.unwrap_or_else(|| panic!("{name}: {:?}", names()))
}

/// Do what the element called `name` does.
fn go(w: &mut EditorWindow, name: &str) {
    let i = get(w, name);
    assert!(PdfWindow::invoke(w, &i.key, &Fixed), "{i:?}");
}

fn press(w: &mut EditorWindow, (x, y): (f32, f32)) {
    let (count, shift) = (1, false);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
}

#[test]
fn every_page_of_the_file_tab_is_told() {
    let mut w = window(2);
    w.open_backstage();
    let entry = get(&mut w, "Properties");
    assert!(!entry.selected);
    // The column is the way through the pages; the arrows move the focus.
    assert_eq!(PdfWindow::access_focus(&w), Some("file:bs.open".into()));
    let pages = [
        "Create",
        "Open",
        "Save As",
        "PDF Optimizer",
        "Action Wizard",
        "Export",
        "Index",
        "Share",
        "Skins",
        "Properties",
    ];
    for page in pages {
        let i = items(&mut w);
        let i = i
            .iter()
            .find(|i| i.name == page && i.key.starts_with("file:"));
        let key = i.unwrap_or_else(|| panic!("{page}")).key.clone();
        assert!(PdfWindow::invoke(&mut w, &key, &Fixed));
        let all = items(&mut w);
        let on = all.iter().find(|i| i.key == key).expect("still there");
        assert!(on.selected, "{page}");
        // Every entry of its list in turn.
        let list = |i: &&AccessItem| {
            ["file:f27.sub", "file:bsp12.sub", "file:bs.opt.row"]
                .iter()
                .any(|p| i.key.starts_with(p))
        };
        let subs: Vec<String> = all.iter().filter(list).map(|i| i.key.clone()).collect();
        for sub in subs {
            assert!(PdfWindow::invoke(&mut w, &sub, &Fixed), "{sub}");
            let all = items(&mut w);
            let on: Vec<&AccessItem> = all.iter().filter(list).filter(|i| i.selected).collect();
            assert_eq!(on.len(), 1, "{sub}: {on:?}");
            assert_eq!(on[0].key, sub);
        }
    }
    // Nothing of the document is in reach, another tab is.
    assert!(!PdfWindow::invoke(&mut w, "doc", &Fixed));
    assert_eq!(PdfWindow::access_text(&mut w), None);
    go(&mut w, "Comment");
    assert!(!w.bs.open);
}

#[test]
fn values_of_the_properties_page_are_read_and_changed() {
    let mut w = window(2);
    w.open_backstage();
    go(&mut w, "Properties");
    let sub = |w: &mut EditorWindow, k: usize| {
        items(w);
        let key = format!("file:bsp12.sub{k}");
        assert!(PdfWindow::invoke(w, &key, &Fixed));
    };
    sub(&mut w, 1);
    let page = get(&mut w, "Open to page: 1");
    assert_eq!(page.role, AccessRole::Edit);
    let name = "Center window on screen, check box, not checked";
    assert!(!get(&mut w, name).selected);
    go(&mut w, name);
    let name = "Center window on screen, check box, checked";
    assert!(get(&mut w, name).selected);
    sub(&mut w, 4);
    let all = items(&mut w);
    let duplex = all.iter().find(|i| i.key == "file:bsp12.combo.adv.duplex");
    let duplex = duplex.expect("combo").name.clone();
    assert!(duplex.ends_with(", combo box: Simplex"), "{duplex}");
    go(&mut w, &duplex);
    let row = get(&mut w, "Duplex Flip Long Edge");
    assert_eq!(row.role, AccessRole::MenuItem);
    go(&mut w, "Duplex Flip Long Edge");
    get(&mut w, &duplex.replace("Simplex", "Duplex Flip Long Edge"));
}

#[test]
fn skins_are_told_by_their_colour() {
    let mut w = window(1);
    w.open_backstage();
    go(&mut w, "Skins");
    go(&mut w, "Color: #4A8C52");
    assert!(get(&mut w, "Color: #4A8C52").selected);
    // The wheel opens the colour dialog, over the File page.
    go(&mut w, "Color: More Colors");
    let red = get(&mut w, "Color: #FF0000");
    assert!(red.key.starts_with("colour:"));
    go(&mut w, "Cancel");
    get(&mut w, "Color: More Colors");
}

#[test]
fn the_format_pane_is_told_with_its_values() {
    let mut w = window(1);
    w.run("ed.editText", &Fixed);
    let strip = get(&mut w, "Format, collapsed");
    assert!(PdfWindow::invoke(&mut w, &strip.key, &Fixed));
    // Without a caret the buttons do nothing.
    assert!(!get(&mut w, "Bold").enabled);
    let v = w.view_mut().expect("view");
    let objs = v.doc_mut().page_objects(0).expect("objects");
    let b = bo_pdfread::text_blocks(&objs).remove(0);
    let r = v.doc_rect_to_window(0, b.bbox).expect("on screen");
    press(&mut w, (r[0] + 3.0, r[1] + r[3] / 2.0));
    let all = items(&mut w);
    let pane: Vec<&AccessItem> = all.iter().filter(|i| i.key.starts_with("pane:")).collect();
    assert_eq!(pane.len(), w.pane.hits.len());
    assert!(pane.iter().all(|i| i.enabled), "{pane:?}");
    for part in ["Font: ", "Font Size: ", "Font Color: #", "Line spacing: "] {
        assert!(pane.iter().any(|i| i.name.starts_with(part)), "{part}");
    }
    for name in ["Superscript", "Increase Indent", "Bullets", "Align Right"] {
        assert!(pane.iter().any(|i| i.name == name), "{name}");
    }
    // The document stays in reach.
    assert!(all.iter().any(|i| i.key == "doc" && i.enabled));
    let last = |w: &EditorWindow| w.edit.current_style().expect("style").0.bold;
    w.handle(Input::Key(Key::Letter('a'), ctrl()), &Fixed);
    go(&mut w, "Bold");
    assert!(last(&w));
    assert!(get(&mut w, "Bold").selected);
    assert!(PdfWindow::invoke(&mut w, "pane:fmt.close", &Fixed));
    get(&mut w, "Format, collapsed");
}

fn ctrl() -> Mods {
    Mods {
        ctrl: true,
        ..Mods::default()
    }
}

#[test]
fn the_pane_of_objects_shapes_and_notes() {
    let mut w = window(1);
    w.run("ed.editObject", &Fixed);
    if let Some(i) = items(&mut w).iter().find(|i| i.key == "pane") {
        assert!(PdfWindow::invoke(&mut w, &i.key, &Fixed));
    }
    let v = w.view().expect("view");
    let r = v.page_rect(0).expect("page");
    press(&mut w, (r[0] + 5.0, r[1] + 5.0));
    w.handle(Input::Key(Key::Letter('a'), ctrl()), &Fixed);
    get(&mut w, "Rotate right 90°");
    get(&mut w, "Center on page");
    // A shape tool.
    let mut w = window(1);
    w.choose_shape11(bo_pdfread::ShapeKind::Rectangle);
    open(&mut w);
    get(&mut w, "Line color: #E02020");
    get(&mut w, "Fill color: no colour");
    get(&mut w, "Opacity: 50%");
    // Notes: every icon has a name.
    let mut w = window(1);
    w.run("tool.note", &Fixed);
    open(&mut w);
    get(&mut w, "Icon: Comment");
    go(&mut w, "More or fewer icons");
    go(&mut w, "Icon: Up-left arrow");
    assert_eq!(w.r.r16.style.icon, 14);
}

fn open(w: &mut EditorWindow) {
    if items(w).iter().any(|i| i.key == "pane") {
        assert!(PdfWindow::invoke(w, "pane", &Fixed));
    }
}

#[test]
fn the_palette_and_the_slider_of_the_pane() {
    let mut w = window(1);
    w.run("tool.underline", &Fixed);
    open(&mut w);
    get(&mut w, "Highlight Style: #FFFF00");
    go(&mut w, "Color: #4B99FF");
    // Over the pane: what lies under it cannot be used.
    assert!(!get(&mut w, "Highlight Style: #FFFF00").enabled);
    go(&mut w, "Color: #006FBD");
    get(&mut w, "Color: #006FBD");
    go(&mut w, "Opacity: 100%");
    go(&mut w, "Opacity: 100%, decrease");
    go(&mut w, "Opacity: 95%, decrease");
    go(&mut w, "Opacity: 90%, increase");
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    get(&mut w, "Opacity: 95%");
    // More Colors: tabs, numbers and what is new.
    go(&mut w, "Color: #006FBD");
    go(&mut w, "More Colors");
    get(&mut w, "Colors. New: #006FBD. Current: #006FBD");
    go(&mut w, "Custom");
    assert!(get(&mut w, "Custom").selected);
    let red = get(&mut w, "Red: 0");
    assert_eq!(red.role, AccessRole::Edit);
    go(&mut w, "Red: 0");
    assert_eq!(PdfWindow::access_focus(&w), Some(red.key));
    w.handle(Input::Text("200".into()), &Fixed);
    get(&mut w, "Red: 200");
    go(&mut w, "OK");
    get(&mut w, "Color: #C86FBD");
}

#[test]
fn page_transitions_are_chosen_by_their_elements() {
    let mut w = window(3);
    w.open_transitions();
    get(&mut w, "Page Transitions");
    assert!(!get(&mut w, "Speed, combo box").enabled);
    go(&mut w, "Transition, combo box: No Transition");
    let wipe = get(&mut w, "Wipe");
    assert_eq!(wipe.role, AccessRole::MenuItem);
    go(&mut w, "Wipe");
    go(&mut w, "Speed, combo box: Medium");
    go(&mut w, "Slow");
    assert!(!get(&mut w, "Pages From: 1, increase").enabled);
    go(&mut w, "Pages From 1 to 1, radio button, not checked");
    go(&mut w, "Pages From: 1, increase");
    go(&mut w, "To: 1, increase");
    get(&mut w, "Pages From 2 to 2, radio button, checked");
    go(&mut w, "OK");
    assert!(w.trans.is_none());
    let doc = w.view().expect("view").doc();
    let kinds: Vec<bool> = (0..3).map(|i| doc.page_transition(i).is_some()).collect();
    assert_eq!(kinds, [false, true, false]);
}

#[test]
fn the_calculator_is_worked_by_its_elements() {
    let mut w = window(1);
    w.open_calc14();
    assert_eq!(PdfWindow::access_focus(&w), Some("calc:display".into()));
    get(&mut w, "Display: 0.00");
    assert!(!get(&mut w, "Del Line").enabled);
    for k in ["1", "2", "Plus", "3", "Plus", "Equals"] {
        go(&mut w, k);
    }
    get(&mut w, "Display: 15.00");
    get(&mut w, "Amount 1: 12.00 +");
    let total = items(&mut w);
    let total = total.iter().find(|i| i.key == "calc:comment2");
    assert_eq!(total.expect("total").name, "Comment 3: Total");
    // A row of the tape takes the keyboard.
    go(&mut w, "Comment 1");
    assert_eq!(PdfWindow::access_focus(&w), Some("calc:comment0".into()));
    w.handle(Input::Text("rent".into()), &Fixed);
    assert!(get(&mut w, "Comment 1: rent").selected);
    // The menus lie over it.
    go(&mut w, "Decimal: 2");
    go(&mut w, "0");
    get(&mut w, "Decimal: 0");
    // The document is still in reach beside it.
    assert!(items(&mut w).iter().any(|i| i.key == "doc" && i.enabled));
    go(&mut w, "Close");
    assert!(w.calc14.is_none());
}
