use super::*;
use crate::reader_tests::Fixed;

fn window() -> ReaderWindow {
    let doc =
        bo_pdfread::PdfDocument::open(crate::reader_tests::pdf(3), bo_pdfread::standard_fonts());
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    let (width, height) = (1500.0, 1102.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    w.open(doc.expect("pdf"), "test.pdf", None);
    w
}

fn press(w: &mut ReaderWindow, k: Key, ctrl: bool, shift: bool) {
    let mods = Mods {
        ctrl,
        shift,
        alt: false,
    };
    w.handle(Input::Key(k, mods), &Fixed);
}

fn labels(w: &ReaderWindow) -> Vec<String> {
    w.tab_labels28()
}

#[test]
fn a_key_moves_to_another_command_and_the_old_one_loses_it() {
    let mut c = Custom28::default();
    assert_eq!(c.command_of("Ctrl+P"), Some("file.print"));
    c.assign("view.night", "Ctrl+P");
    assert_eq!(c.command_of("Ctrl+P"), Some("view.night"));
    assert_eq!(c.keys_of("file.print").len(), 0);
    c.assign("file.print", "Ctrl+P");
    assert!(c.keys.is_empty(), "both are as they were");
    c.unassign("edit.redo");
    assert_eq!(c.command_of("Ctrl+Shift+Z"), None);
}

#[test]
fn chosen_keys_run_their_commands_and_removed_ones_do_nothing() {
    let mut w = window();
    let mut c = Custom28::default();
    c.assign("tool.highlight", "Ctrl+Shift+H");
    c.assign("menu.zoom", "F7");
    c.unassign("file.print");
    w.keep_custom28(c);
    w.take_requests();
    press(&mut w, Key::Letter('h'), true, true);
    assert_eq!(w.tool_id(), "tool.highlight");
    press(&mut w, Key::Letter('p'), true, false);
    assert!(w.take_requests().is_empty(), "nothing is printed");
    // A command with a menu opens it although its tab is not shown.
    w.set_ribbon_tab(2, &Fixed);
    press(&mut w, Key::F(7), false, false);
    assert!(w.menu.is_some());
    // The others are as always.
    let mut w = window();
    press(&mut w, Key::Letter('p'), true, false);
    assert_ne!(w.take_requests().len(), 0);
}

#[test]
fn tabs_hide_move_and_take_new_names_and_groups() {
    let mut w = window();
    let mut c = Custom28 {
        tabs: w.all_tabs28(&Custom28::default()),
        keys: Vec::new(),
    };
    c.tabs[1].shown = false;
    c.tabs.swap(0, 2);
    c.tabs[2].name = "Start".into();
    let mine = Group28 {
        name: "Mine".into(),
        items: vec!["tool.note", "file.print", "zoom.in"],
        ..Group28::default()
    };
    c.tabs.push(Tab28 {
        id: OWN,
        name: "Extra".into(),
        shown: true,
        groups: Some(vec![mine]),
    });
    w.keep_custom28(c.clone());
    w.relayout(&Fixed);
    assert_eq!(
        labels(&w),
        ["File", "View", "Start", "Form", "Protect", "Share", "Help", "Extra"]
    );
    // The first tab after File is View now, under its own number.
    w.set_ribbon_tab(w.tab_at28(1).expect("tab"), &Fixed);
    assert_eq!(w.ribbon_tab(), 2);
    assert!(w.control_rect("view.readMode").is_some());
    let r = *w.tab_rects.last().expect("tab");
    let (x, y) = (r[0] + 4.0, r[1] + 4.0);
    w.handle(
        Input::Press {
            x,
            y,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    assert_eq!((w.ribbon_tab(), w.tab_place28()), (OWN, 7));
    for id in ["tool.note", "file.print", "zoom.in"] {
        assert!(w.control_rect(id).is_some(), "{id}");
    }
    // Kept with the preferences.
    let mut other = window();
    other.set_preferences(&w.preferences());
    assert_eq!(other.custom28, c);
    assert_eq!(labels(&other), labels(&w));
}

#[test]
fn a_file_with_nonsense_changes_only_what_is_known() {
    let w = window();
    let text = r#"{"tabs":[{"id":99,"name":"x"},{"id":1,"shown":false},{"id":1},
        {"id":40,"name":"A\nB","groups":[{"name":"g","items":["no.such","tool.hand",7]},
        {"from":2}]}],"keys":[["no.such",["F7"]],["tool.hand",["F7"]]]}"#;
    let c = w.read_custom28(&serde_json::from_str(text).expect("json"));
    let c = c.expect("settings");
    assert_eq!(c.tabs.len(), 2);
    assert_eq!(c.tabs[1].name, "AB");
    let groups = c.tabs[1].groups.as_ref().expect("groups");
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].items, ["tool.hand"]);
    assert_eq!(c.keys, [("tool.hand", vec!["F7".to_owned()])]);
    assert!(w.read_custom28(&serde_json::json!([1])).is_none());
}

#[test]
fn every_command_has_a_name_and_an_icon() {
    let w = window();
    let all = w.all_commands28();
    assert!(all.len() > 60, "{}", all.len());
    for c in &all {
        assert!(!c.name.contains("pdf") || c.name.contains(' '), "{c:?}");
        assert!(!c.icon.is_empty(), "{c:?}");
    }
    for id in KEYS.iter().map(|k| k.0) {
        assert!(all.iter().any(|c| c.id == id), "{id}");
    }
}
