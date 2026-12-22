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
fn a_new_slide_tells_how_its_prompts_are_written() {
    let mut e = open();
    let r = run(&mut e, &json!({"cmd":"addSlide","after":0}));
    let looks = r["placeholderLooks"].as_array().unwrap();
    assert_eq!(looks.len(), r["placeholders"].as_array().unwrap().len());
    assert_eq!(looks.len(), r["placeholderKinds"].as_array().unwrap().len());
    let kinds: Vec<_> = r["placeholderKinds"].as_array().unwrap().iter().collect();
    let title = &looks[kinds.iter().position(|k| *k == "title").unwrap()];
    let body = looks.iter().find(|l| *l != title).unwrap();
    // The layout's text style: a title is larger than the body, the body has bullets.
    assert!(title["size"].as_f64().unwrap() > body["size"].as_f64().unwrap());
    assert_eq!(
        (&title["bullet"], &body["bullet"]),
        (&json!(false), &json!(true))
    );
    assert!(!title["font"].as_str().unwrap().starts_with('+'));
    // The prompt is not in the slide.
    let n = r["slide"].as_u64().unwrap() as usize;
    let page = serde_json::to_string(&e.page(n).unwrap()).unwrap();
    assert!(!page.contains("glyphs"), "an empty slide draws no text");
    // A filled slide has no prompts.
    let r = run(&mut e, &json!({"cmd":"goTo","slide":0}));
    assert!(r.get("placeholderLooks").is_none());
}

#[test]
fn a_font_is_replaced_in_text_and_theme_as_one_step() {
    let mut e = open();
    run(&mut e, &json!({"cmd":"goTo","slide":1}));
    run(&mut e, &json!({"cmd":"selectAll"}));
    run(
        &mut e,
        &json!({"cmd":"formatText","format":{"kind":"font","typeface":"Tinos"}}),
    );
    let fonts = |e: &mut Engine| -> Vec<String> {
        serde_json::from_value(run(e, &json!({"cmd":"fontsUsed"}))["fontsUsed"].clone()).unwrap()
    };
    let before = fonts(&mut e);
    assert!(before.contains(&"Tinos".to_owned()), "{before:?}");
    let depth = run(&mut e, &json!({"cmd":"historyLen"}))["history"].clone();
    run(
        &mut e,
        &json!({"cmd":"replaceFont","from":"Tinos","to":"Arimo"}),
    );
    let after = fonts(&mut e);
    assert!(after.contains(&"Arimo".to_owned()) && !after.contains(&"Tinos".to_owned()));
    assert_eq!(
        run(&mut e, &json!({"cmd":"historyLen"}))["history"].as_u64(),
        depth.as_u64().map(|d| d + 1)
    );
    // A theme font: every text that follows the theme changes with it.
    let theme = e.presentation().unwrap().themes[0]
        .fonts
        .minor
        .latin
        .typeface
        .clone();
    run(
        &mut e,
        &json!({"cmd":"replaceFont","from":theme,"to":"Cousine"}),
    );
    let bytes = e.save_pptx().unwrap();
    let mut back = Engine::with_bundled_fonts();
    back.open(&bytes, DECK).unwrap();
    let t = &back.presentation().unwrap().themes[0].fonts.minor.latin;
    assert_eq!(t.typeface, "Cousine");
    run(&mut e, &json!({"cmd":"undo"}));
    run(&mut e, &json!({"cmd":"undo"}));
    assert_eq!(fonts(&mut e), before);
}

#[test]
fn the_format_pane_reads_and_sets_a_shape() {
    let mut e = open();
    // Nothing selected: nothing to show.
    let r = run(&mut e, &json!({"cmd":"shapeFormat"}));
    assert!(r.get("shapeFormat").is_none());
    run(
        &mut e,
        &json!({"cmd":"insertShape","preset":"rect","rect":{"x":100,"y":80,"w":200,"h":100}}),
    );
    run(&mut e, &json!({"cmd":"setFill","color":"FF8800"}));
    run(&mut e, &json!({"cmd":"setLine","color":"112233","width":3}));
    let f = run(&mut e, &json!({"cmd":"shapeFormat"}))["shapeFormat"].clone();
    assert_eq!(
        (&f["fill"], &f["fillColor"]),
        (&json!("solid"), &json!("FF8800"))
    );
    assert_eq!(
        (&f["line"], &f["lineColor"]),
        (&json!("solid"), &json!("112233"))
    );
    assert!((f["lineWidth"].as_f64().unwrap() - 3.0).abs() < 1e-6);
    let near = |v: &Value, want: f64| (v.as_f64().unwrap() - want).abs() < 0.01;
    assert!(near(&f["box"]["x"], 100.0) && near(&f["box"]["w"], 200.0));
    let to = json!({"x":50,"y":60,"w":120,"h":40,"rot":-30});
    run(&mut e, &json!({"cmd":"setShapeBox","box":to}));
    let b = run(&mut e, &json!({"cmd":"shapeFormat"}))["shapeFormat"]["box"].clone();
    assert!(near(&b["x"], 50.0) && near(&b["y"], 60.0), "{b}");
    assert!(
        near(&b["w"], 120.0) && near(&b["h"], 40.0) && near(&b["rot"], 330.0),
        "{b}"
    );
    // A style of the gallery: the theme's fill in the style's colour.
    run(&mut e, &json!({"cmd":"quickStyle","style":8}));
    let f = run(&mut e, &json!({"cmd":"shapeFormat"}))["shapeFormat"].clone();
    assert_eq!(f["fill"], "solid");
    assert!(f["fillColor"].as_str().is_some_and(|c| c != "FF8800"));
}

#[test]
fn a_page_master_tells_its_prompts_after_sections_moved() {
    let mut e = open();
    run(&mut e, &json!({"cmd":"goTo","slide":1}));
    run(
        &mut e,
        &json!({"cmd":"addSection","name":"B","slide":1,"firstName":"A"}),
    );
    run(&mut e, &json!({"cmd":"renameSection","index":1,"name":"C"}));
    run(&mut e, &json!({"cmd":"moveSection","index":0,"to":1}));
    for kind in ["handout", "notes"] {
        let r = run(
            &mut e,
            &json!({"cmd":"pageMasterView","kind":kind,"on":true}),
        );
        assert_eq!(
            r["placeholderLooks"].as_array().unwrap().len(),
            r["placeholders"].as_array().unwrap().len()
        );
        run(
            &mut e,
            &json!({"cmd":"pageMasterView","kind":kind,"on":false}),
        );
    }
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
