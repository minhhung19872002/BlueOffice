//! The Arrange menu: aligning by the slide, regrouping, rerouting connectors.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use serde_json::{json, Value};
use std::path::PathBuf;

fn open() -> Engine {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/slide/slide-shapes-presets.pptx");
    let mut e = Engine::with_bundled_fonts();
    e.open(&std::fs::read(p).unwrap(), "a.pptx").unwrap();
    e
}

fn send(e: &mut Engine, cmd: &Value) -> Value {
    let r: Value = serde_json::from_str(&e.slide_command_json(&cmd.to_string()).unwrap()).unwrap();
    assert!(r["error"].is_null(), "{cmd}: {}", r["error"]);
    r
}

/// A new shape of 80 × 40 points with its top left corner there.
fn add(e: &mut Engine, x: f64, y: f64) -> u64 {
    let rect = json!({"x": x, "y": y, "w": 80.0, "h": 40.0});
    let r = send(
        e,
        &json!({"cmd": "insertShape", "preset": "rect", "rect": rect}),
    );
    r["selection"][0]["id"].as_u64().unwrap()
}

fn lefts(r: &Value) -> Vec<f64> {
    let all = r["selection"].as_array().unwrap();
    all.iter()
        .map(|s| {
            (s["rect"]["cx"].as_f64().unwrap() - s["rect"]["w"].as_f64().unwrap() / 2.0).round()
        })
        .collect()
}

#[test]
fn several_shapes_align_with_each_other_or_with_the_slide() {
    let mut e = open();
    let ids = [add(&mut e, 100.0, 100.0), add(&mut e, 300.0, 200.0)];
    send(&mut e, &json!({"cmd": "select", "ids": ids}));
    let r = send(&mut e, &json!({"cmd": "align", "to": "left"}));
    assert_eq!(lefts(&r), [100.0, 100.0]);
    let r = send(&mut e, &json!({"cmd": "alignOnSlide", "to": "left"}));
    assert_eq!(lefts(&r), [0.0, 0.0]);
    let r = send(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(lefts(&r), [100.0, 100.0]);
}

#[test]
fn a_group_taken_apart_is_put_together_again() {
    let mut e = open();
    let ids = [add(&mut e, 100.0, 100.0), add(&mut e, 300.0, 200.0)];
    send(&mut e, &json!({"cmd": "select", "ids": ids}));
    let r = send(&mut e, &json!({"cmd": "group"}));
    assert!(r["canRegroup"].is_null());
    send(&mut e, &json!({"cmd": "ungroup"}));
    // One of the shapes is enough.
    let r = send(&mut e, &json!({"cmd": "select", "ids": [ids[1]]}));
    assert_eq!(r["canRegroup"], true);
    let r = send(&mut e, &json!({"cmd": "regroup"}));
    assert_eq!(r["selection"].as_array().unwrap().len(), 1);
    assert_eq!(r["selection"][0]["kind"], "group");
    assert_eq!(lefts(&r), [100.0]);
}

#[test]
fn a_connector_takes_the_shortest_way() {
    let mut e = open();
    // One above the other: the way from the bottom of the first to the top of the second.
    let ids = [add(&mut e, 100.0, 100.0), add(&mut e, 400.0, 100.0)];
    send(&mut e, &json!({"cmd": "select", "ids": ids}));
    let r = send(
        &mut e,
        &json!({"cmd": "insertConnector", "preset": "straightConnector1"}),
    );
    let line = r["selection"][0]["id"].clone();
    assert_eq!(r["selection"][0]["openLine"], true);
    send(&mut e, &json!({"cmd": "select", "ids": [ids[1]]}));
    let to = json!({"x": 100.0, "y": 300.0, "w": 80.0, "h": 40.0, "rot": 0.0});
    let r = send(&mut e, &json!({"cmd": "setShapeBox", "box": to}));
    assert!(r["selection"][0]["openLine"].is_null());
    send(&mut e, &json!({"cmd": "select", "ids": [line]}));
    let r = send(&mut e, &json!({"cmd": "rerouteConnectors"}));
    let ends: Vec<f64> = r["connector"]["ends"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|p| p.as_array().unwrap())
        .map(|v| v.as_f64().unwrap().round())
        .collect();
    assert_eq!(ends, [140.0, 140.0, 140.0, 300.0]);
    assert_eq!(r["connector"]["attached"], json!([true, true]));
}
