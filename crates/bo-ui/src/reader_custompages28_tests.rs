use super::*;
use crate::reader_tests::Fixed;
use crate::{Key, Mods};

fn window() -> ReaderWindow {
    let doc =
        bo_pdfread::PdfDocument::open(crate::reader_tests::pdf(3), bo_pdfread::standard_fonts());
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    let (width, height) = (1500.0, 1102.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    w.open(doc.expect("pdf"), "test.pdf", None);
    w.run_command("quick27.more", &Fixed);
    w
}

fn choose(w: &mut ReaderWindow, id: &'static str, k: usize) {
    w.form25().expect("dialog").set(id, Val::Pick(k));
    w.quick_input27();
}

fn offered(w: &ReaderWindow, id: &str) -> usize {
    let at = w.dialog28.offered.iter().position(|c| c.id == id);
    at.unwrap_or_else(|| panic!("{id}")) + 1
}

fn page(w: &mut ReaderWindow, k: usize) {
    w.form25().expect("dialog").set("tab", Val::Pick(k));
    w.quick_button27("tab");
}

fn shown(w: &ReaderWindow) -> Vec<&'static str> {
    w.quick18().iter().map(|q| q.0).collect()
}

#[test]
fn quick_access_adds_orders_separates_and_resets() {
    let mut w = window();
    let usual = shown(&w);
    assert!(usual.contains(&"share.mailOne24"));
    // The commands of the View tab (after File, Home and Comment).
    choose(&mut w, "category", 3);
    let k = offered(&w, "view.night");
    choose(&mut w, "offered", k);
    choose(&mut w, "bar", 1);
    w.quick_button27("add");
    assert_eq!(w.dialog28.quick[1].0, "view.night");
    w.quick_button27("up");
    assert_eq!(w.dialog28.quick[0].0, "view.night");
    w.quick_button27("add");
    assert_eq!(w.dialog28.quick.len(), usual.len() + 1, "only once");
    choose(&mut w, "offered", 1);
    w.quick_button27("add");
    w.quick_button27("ok");
    assert!(!w.dialog_open25());
    assert_eq!(shown(&w)[..2], ["view.night", SEPARATOR.0]);
    // A second start has the same.
    let mut other = window();
    other.set_preferences(&w.preferences());
    assert_eq!(shown(&other), shown(&w));
    w.run_command("quick27.more", &Fixed);
    w.quick_button27("reset");
    w.quick_button27("ok");
    assert_eq!(shown(&w), usual);
}

#[test]
fn a_shortcut_is_pressed_and_assigned() {
    let mut w = window();
    page(&mut w, KEYBOARD);
    // Comment.
    choose(&mut w, "categories", 3);
    let k = offered(&w, "menu.stamp");
    choose(&mut w, "offered", k);
    let f = w.form25().expect("dialog");
    let edit = f.index_of("keys", 0);
    f.focus = edit;
    let mods = Mods {
        ctrl: true,
        shift: false,
        alt: false,
    };
    w.handle(Input::Key(Key::Letter('p'), mods), &Fixed);
    let f = w.form25().expect("dialog");
    assert_eq!(f.text("keys"), "Ctrl+P");
    let print = "Now used by: Print";
    let told = |f: &Form| {
        f.ctls
            .iter()
            .any(|c| matches!(c, Ctl::Label { text, .. } if text == print))
    };
    assert!(told(f));
    w.quick_button27("assign");
    assert_eq!(w.dialog28.work.keys_of("menu.stamp"), ["Ctrl+P"]);
    w.quick_button27("ok");
    assert_eq!(w.custom28.command_of("Ctrl+P"), Some("menu.stamp"));
    w.run_command("quick27.more", &Fixed);
    page(&mut w, KEYBOARD);
    w.quick_button27("resetKeys");
    w.quick_button27("ok");
    assert_eq!(w.custom28.keys.len(), 0);
    assert!(w.prefs6.prefs.custom.is_empty(), "nothing is left to keep");
}

#[test]
fn a_tab_and_a_group_of_ones_own() {
    let mut w = window();
    page(&mut w, RIBBON);
    w.quick_button27("newTab");
    let l = w.line28().expect("line");
    assert_eq!((l.tab, l.group, l.item), (1, Some(0), None));
    w.quick_button27("rename");
    let f = w.form25().expect("rename");
    f.set("name", Val::Text("Review".into()));
    w.rename28();
    let k = offered(&w, "tool.highlight");
    choose(&mut w, "offered", k);
    w.quick_button27("addItem");
    let k = offered(&w, "zoom.in");
    choose(&mut w, "offered", k);
    w.quick_button27("addItem");
    w.quick_button27("itemUp");
    let mine = w.dialog28.work.tabs[1].clone();
    let groups = mine.groups.as_ref().expect("groups");
    assert_eq!(groups[0].name, "Review");
    assert_eq!(groups[0].items, ["zoom.in", "tool.highlight"]);
    // Home is hidden by its check box, but not when it would be the last one.
    choose(&mut w, "tree", 2);
    w.form25().expect("dialog").part = 2;
    w.quick_input27();
    assert!(!w.dialog28.work.tabs[0].shown);
    w.quick_button27("ok");
    assert_eq!(w.tab_labels28()[1], "My Tab");
    assert_eq!(w.ribbon_tab(), OWN, "Home was shown and is hidden now");
    w.handle(Input::Tick, &Fixed);
    w.set_ribbon_tab(OWN, &Fixed);
    assert!(w.control_rect("tool.highlight").is_some());
    // Reset brings the app's ribbon back.
    w.run_command("quick27.more", &Fixed);
    page(&mut w, RIBBON);
    w.quick_button27("resetRibbon");
    w.quick_button27("ok");
    assert_eq!(w.custom28.tabs.len(), 0);
    assert_eq!(w.tab_labels28()[1], "Home");
}

#[test]
fn groups_of_the_app_move_go_and_travel_by_file() {
    let mut w = window();
    page(&mut w, RIBBON);
    // Open Home's line and take its second group away.
    w.form25().expect("dialog").part = 1;
    w.quick_input27();
    choose(&mut w, "tree", 4);
    let before = w.built_groups28(0).len();
    w.quick_button27("removeItem");
    choose(&mut w, "tree", 3);
    w.quick_button27("itemDown");
    let order = |w: &ReaderWindow| -> Vec<Option<usize>> {
        let groups = w.dialog28.work.tabs[0].groups.as_ref().expect("groups");
        groups.iter().map(|g| g.from).collect()
    };
    assert_eq!(order(&w).len(), before - 1);
    assert_eq!(order(&w)[..2], [Some(2), Some(0)]);
    w.take_requests();
    w.quick_button27("export");
    let file = w.take_requests().into_iter().find_map(|r| match r {
        ReaderRequest::SaveBytes { bytes, .. } => Some(bytes),
        _ => None,
    });
    let file = file.expect("file");
    let mut other = window();
    page(&mut other, RIBBON);
    let path = std::path::Path::new("r.json");
    assert!(other.file_picked25("custom28", path, &file));
    assert_eq!(order(&other), order(&w));
    // Another file says so and changes nothing.
    assert!(other.file_picked25("custom28", path, b"hello"));
    other.pop25();
    assert_eq!(order(&other), order(&w));
}

/// Round 29: headings over the two kinds of tabs, the list of kinds, and the File commands.
#[test]
fn the_tree_has_headings_and_the_file_group_is_whole() {
    let mut w = window();
    page(&mut w, RIBBON);
    let names = |w: &mut ReaderWindow| -> Vec<String> {
        let f = w.form25().expect("dialog");
        let list = f.ctls.iter().find_map(|c| match c {
            crate::editor_form8::Ctl::ListBox {
                id: "tree", items, ..
            } => Some(items.clone()),
            _ => None,
        });
        list.expect("tree")
    };
    assert_eq!(names(&mut w)[..2], ["Main Tabs", "Home"]);
    // A heading is no tab: nothing can be done with it.
    choose(&mut w, "tree", 1);
    assert_eq!(w.line28(), None);
    w.quick_button27("rename");
    assert_eq!(w.form25().expect("dialog").pick("canName"), 0);
    w.form25().expect("dialog").set("tabsOf", Val::Pick(2));
    w.quick_input27();
    assert_eq!(names(&mut w).len(), 0, "no contextual tab is open");
    for id in ["bs.batch", "bs.share", "bs.revert", "bs.skins"] {
        assert!(w.file_commands28().iter().any(|c| c.id == id), "{id}");
        assert!(w.item28(id).is_some(), "{id}");
    }
    assert!(w.file_commands28().iter().all(|c| c.id != "bs.index"));
    w.quick_button27("cancel");
    w.run_command("bs.skins", &Fixed);
    assert_eq!(w.tabs5.backstage.as_ref().map(|b| b.page), Some("bs.skins"));
}
