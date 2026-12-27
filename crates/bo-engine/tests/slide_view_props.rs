//! Grid and guides kept in the file (ECMA-376 Part 1, §19.2.2 View Properties).
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use serde_json::{json, Value};
use std::path::PathBuf;

fn open(name: &str) -> Engine {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/slide")
        .join(name);
    let mut e = Engine::with_bundled_fonts();
    e.open(&std::fs::read(p).unwrap(), "a.pptx").unwrap();
    e
}

fn send(e: &mut Engine, cmd: &Value) -> Value {
    serde_json::from_str(&e.slide_command_json(&cmd.to_string()).unwrap()).unwrap()
}

fn state(e: &mut Engine) -> Value {
    send(e, &json!({"cmd": "state"}))["viewProps"].clone()
}

fn reopened(e: &mut Engine) -> Engine {
    let mut b = Engine::with_bundled_fonts();
    b.open(&e.save_pptx().unwrap(), "b.pptx").unwrap();
    b
}

fn part(e: &Engine, name: &str) -> String {
    let p = e.presentation().unwrap();
    String::from_utf8(p.part_data(name).unwrap().to_vec()).unwrap()
}

#[test]
fn grid_and_guides_are_saved_in_one_step() {
    for file in ["slide-edit-arrange.pptx", "slide-shapes-presets.pptx"] {
        let mut e = open(file);
        let before = state(&mut e);
        let r = send(
            &mut e,
            &json!({"cmd": "setViewProps", "spacing": 18, "snap": false, "showGuides": true,
                "guides": {"x": [200], "y": [100, 50.5]}}),
        );
        assert!(r["error"].is_null(), "{r}");
        let want = json!({"spacing": 18.0, "snap": false, "showGuides": true,
            "guides": {"x": [200.0], "y": [100.0, 50.5]}});
        assert_eq!(r["viewProps"], want);
        let mut b = reopened(&mut e);
        assert_eq!(state(&mut b), want, "{file}");
        let xml = part(&b, "/ppt/viewProps.xml");
        for x in [
            r#"<p:gridSpacing cx="228600" cy="228600"/>"#,
            r#"snapToGrid="0""#,
            r#"showGuides="1""#,
            r#"<p:guide orient="horz" pos="800"/>"#,
            r#"<p:guide pos="1600"/>"#,
        ] {
            assert!(xml.contains(x), "{x} is not in {xml}");
        }
        // One step takes all of it back.
        send(&mut e, &json!({"cmd": "undo"}));
        assert_eq!(state(&mut e), before);
    }
}

#[test]
fn the_other_settings_of_the_view_stay() {
    let mut e = open("slide-edit-arrange.pptx");
    // A file with settings of its own, twice changed.
    send(&mut e, &json!({"cmd": "setViewProps", "snap": false}));
    send(&mut e, &json!({"cmd": "setViewProps", "spacing": 9}));
    let s = state(&mut e);
    assert_eq!((&s["snap"], &s["spacing"]), (&json!(false), &json!(9.0)));
    send(&mut e, &json!({"cmd": "setViewProps", "snap": true}));
    assert!(!part(&e, "/ppt/viewProps.xml").contains("snapToGrid"));
}

#[test]
fn values_out_of_range_are_brought_in_or_refused() {
    let mut e = open("slide-edit-arrange.pptx");
    let r = send(&mut e, &json!({"cmd": "setViewProps", "spacing": 500}));
    assert_eq!(r["viewProps"]["spacing"], 144.0);
    let r = send(&mut e, &json!({"cmd": "setViewProps", "spacing": 0}));
    assert_eq!(r["error"], "badValue");
    let many: Vec<usize> = (0..300).collect();
    let r = send(
        &mut e,
        &json!({"cmd": "setViewProps", "guides": {"x": many, "y": []}}),
    );
    assert_eq!(r["error"], "badValue");
}

#[test]
fn showing_guides_and_snapping_leave_the_deck_saved() {
    let mut e = open("slide-edit-arrange.pptx");
    for set in [
        json!({"cmd": "setViewProps", "showGuides": true}),
        json!({"cmd": "setViewProps", "snap": false}),
    ] {
        assert_eq!(send(&mut e, &set)["modified"], false, "{set}");
    }
    // The spacing and the guides themselves are changes of the file.
    let r = send(&mut e, &json!({"cmd": "setViewProps", "spacing": 9}));
    assert_eq!(r["modified"], true);
    let r = send(&mut e, &json!({"cmd": "setViewProps", "showGuides": false}));
    assert_eq!(r["modified"], true);
    // Undone down to the settings of the view alone: as saved as before.
    send(&mut e, &json!({"cmd": "undo"}));
    let r = send(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(r["modified"], false);
}
