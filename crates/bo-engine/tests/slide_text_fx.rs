//! Text Effects of shapes and cells, and ready-made looks of shapes (ECMA-376 Part 1,
//! §21.1.2.3.9 rPr, §21.1.2.1.1 bodyPr, §20.1.8.26 effectLst).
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
    let r: Value = serde_json::from_str(&e.slide_command_json(&cmd.to_string()).unwrap()).unwrap();
    assert!(r["error"].is_null(), "{cmd}: {}", r["error"]);
    r
}

fn reopened(e: &mut Engine) -> Engine {
    let mut b = Engine::with_bundled_fonts();
    b.open(&e.save_pptx().unwrap(), "b.pptx").unwrap();
    b
}

/// A slide with a WordArt "Agjy" on top, its style cleared.
fn boxed() -> (Engine, u64) {
    let mut e = open("slide-edit-arrange.pptx");
    let r = send(
        &mut e,
        &json!({"cmd": "insertWordArt", "style": 0, "text": "Agjy",
            "rect": {"x": 100, "y": 100, "w": 300, "h": 60}}),
    );
    send(&mut e, &json!({"cmd": "wordArtStyle"}));
    let id = r["selection"][0]["id"].as_u64().unwrap();
    (e, id)
}

fn page(e: &Engine) -> String {
    e.page_json(0).unwrap()
}

fn format(e: &mut Engine) -> Value {
    send(e, &json!({"cmd": "shapeFormat"}))["shapeFormat"].clone()
}

#[test]
fn effects_of_text_are_drawn_saved_and_undone() {
    let (mut e, id) = boxed();
    let plain = page(&e);
    let shadow = json!({"kind": "shadow", "color": {"rgb": "000000", "transparency": 60},
        "size": 100.0, "blur": 4.0, "angle": 45.0, "distance": 3.0});
    let glow =
        json!({"kind": "glow", "color": {"rgb": "ED7D31", "transparency": 60}, "size": 11.0});
    let mirror = json!({"kind": "reflection", "transparency": 45.0, "size": 45.0, "blur": 0.5,
        "distance": 2.0});
    for (what, seen) in [
        (&shadow, "blurPath"),
        (&glow, "blurPath"),
        (&mirror, "pushOpacity"),
    ] {
        send(&mut e, &json!({"cmd": "setTextEffect", "effect": what}));
        let with = page(&e);
        assert!(
            with.matches(seen).count() > plain.matches(seen).count(),
            "{seen}"
        );
        let got = format(&mut e)["textEffects"].clone();
        assert_eq!(got[0]["kind"], what["kind"]);
        let mut b = reopened(&mut e);
        send(&mut b, &json!({"cmd": "select", "ids": [id]}));
        assert_eq!(format(&mut b)["textEffects"], got);
        send(&mut e, &json!({"cmd": "undo"}));
        assert_eq!(page(&e), plain);
        send(&mut e, &json!({"cmd": "select", "ids": [id]}));
    }
    // One of each kind, and one of them taken away.
    for x in [&shadow, &glow, &mirror] {
        send(&mut e, &json!({"cmd": "setTextEffect", "effect": x}));
    }
    send(&mut e, &json!({"cmd": "clearTextEffect", "effect": "glow"}));
    let left = format(&mut e)["textEffects"].clone();
    let kinds: Vec<&str> = (left.as_array().unwrap().iter())
        .map(|x| x["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["shadow", "reflection"]);
}

#[test]
fn text_is_turned_and_bevelled_as_a_whole() {
    let (mut e, _) = boxed();
    let flat = page(&e);
    send(
        &mut e,
        &json!({"cmd": "setTextCamera", "preset": "isometricTopUp"}),
    );
    let turned = page(&e);
    assert_ne!(turned, flat);
    assert_eq!(format(&mut e)["textRotation3d"], "isometricTopUp");
    send(
        &mut e,
        &json!({"cmd": "setTextThreeD",
            "to": {"top": {"preset": "circle", "width": 6.0, "height": 6.0}}}),
    );
    // The bevel keeps the camera, and goes without it.
    let f = format(&mut e);
    assert_eq!(f["textRotation3d"], "isometricTopUp");
    assert_eq!(f["textThreeD"]["top"]["preset"], "circle");
    assert!(page(&e).contains("blurPath"));
    send(&mut e, &json!({"cmd": "resetTextThreeD"}));
    assert_eq!(format(&mut e)["textThreeD"]["top"]["preset"], "none");
    send(&mut e, &json!({"cmd": "setTextCamera"}));
    assert_eq!(page(&e), flat);
}

#[test]
fn cells_have_effects_but_no_solid() {
    let mut e = open("slide-edit-tables.pptx");
    let r = send(&mut e, &json!({"cmd": "state"}));
    let id = r["tableGrids"][0]["id"].clone();
    send(&mut e, &json!({"cmd": "select", "ids": [id]}));
    let glow = json!({"kind": "glow", "color": {"rgb": "ED7D31", "transparency": 0}, "size": 8.0});
    send(&mut e, &json!({"cmd": "setTextEffect", "effect": glow}));
    let f = format(&mut e);
    assert_eq!(f["table"], true);
    assert_eq!(f["textEffects"][0]["kind"], "glow");
    assert!(page(&e).contains("blurPath"));
    let text = json!({"cmd": "setTextCamera", "preset": "isometricTopUp"}).to_string();
    let r: Value = serde_json::from_str(&e.slide_command_json(&text).unwrap()).unwrap();
    assert_eq!(r["error"], "badPlace");
}

#[test]
fn a_look_takes_the_place_of_what_a_shape_has() {
    let (mut e, _) = boxed();
    send(
        &mut e,
        &json!({"cmd": "setShapeEffect", "effect": {"kind": "softEdge", "size": 5.0}}),
    );
    send(
        &mut e,
        &json!({"cmd": "setShapeLook",
            "effects": [{"kind": "glow", "color": {"rgb": "4472C4", "transparency": 60}, "size": 5.0}],
            "threeD": {"top": {"preset": "circle", "width": 5.0, "height": 2.0}, "material": "plastic"},
            "camera": "perspectiveFront"}),
    );
    let f = format(&mut e);
    assert_eq!(f["effects"].as_array().unwrap().len(), 1);
    assert_eq!(f["effects"][0]["kind"], "glow");
    assert_eq!(f["threeD"]["material"], "plastic");
    assert_eq!(f["rotation3d"], "perspectiveFront");
    send(&mut e, &json!({"cmd": "setShapeLook"}));
    let f = format(&mut e);
    assert_eq!(f["effects"], json!([]));
    assert_eq!(f["threeD"]["top"]["preset"], "none");
}
