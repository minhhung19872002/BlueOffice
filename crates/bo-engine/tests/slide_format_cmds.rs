//! Prompts of empty placeholders, Replace Fonts and the numbers of the Format Shape pane,
//! through the JSON commands.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use serde_json::{json, Value};
use std::path::PathBuf;

const DECK: &str = "slide-text-bullets.pptx";

fn open() -> Engine {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/slide")
        .join(DECK);
    let mut e = Engine::with_bundled_fonts();
    e.open(&std::fs::read(&p).unwrap(), DECK).unwrap();
    e
}

fn run(e: &mut Engine, cmd: &Value) -> Value {
    let r: Value = serde_json::from_str(&e.slide_command_json(&cmd.to_string()).unwrap()).unwrap();
    assert!(r.get("error").is_none_or(Value::is_null), "{cmd}: {r}");
    r
}

#[test]
fn undoing_theme_effects_draws_the_slides_again() {
    let mut e = open();
    run(
        &mut e,
        &json!({"cmd":"insertShape","preset":"rect","rect":{"x":100,"y":80,"w":200,"h":100}}),
    );
    run(&mut e, &json!({"cmd":"quickStyle","style":37}));
    let page = |e: &Engine| serde_json::to_string(e.page(0).unwrap()).unwrap();
    let before = page(&e);
    let r = run(&mut e, &json!({"cmd":"themeEffects","id":"glow"}));
    assert!(
        r["dirty"].as_array().unwrap().contains(&json!(0)),
        "{}",
        r["dirty"]
    );
    let same = page(&e) == before;
    assert!(!same, "drawn with the glow");
    let r = run(&mut e, &json!({"cmd":"undo"}));
    let same = page(&e) == before;
    assert!(same, "drawn as before");
    assert!(
        r["dirty"].as_array().unwrap().contains(&json!(0)),
        "{}",
        r["dirty"]
    );
}
