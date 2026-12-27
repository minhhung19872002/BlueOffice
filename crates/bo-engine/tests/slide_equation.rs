//! Equations of slides: insert, read back, change, undo, save (`CORE-MATH-009`).
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use serde_json::{json, Value};

const DECK: &str = "../../tests/corpus/slide/slide-equation.pptx";

fn deck() -> Engine {
    let mut e = Engine::with_bundled_fonts();
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(DECK);
    e.open(&std::fs::read(p).unwrap(), "e.pptx").unwrap();
    e
}

fn run(e: &mut Engine, v: &Value) -> Value {
    let r: Value = serde_json::from_str(&e.slide_command_json(&v.to_string()).unwrap()).unwrap();
    assert!(r["error"].is_null(), "{v}: {}", r["error"]);
    r
}

fn slide_xml(e: &Engine) -> String {
    let pkg = bo_opc::Package::read(&e.save_pptx().unwrap(), &bo_opc::Limits::default()).unwrap();
    String::from_utf8(pkg.part("/ppt/slides/slide1.xml").unwrap().data.clone()).unwrap()
}

/// What the slide draws.
fn drawn(e: &mut Engine) -> String {
    serde_json::to_string(&e.refresh_slide(0).unwrap().commands).unwrap()
}

#[test]
fn an_equation_is_inserted_changed_and_kept() {
    let mut e = deck();
    let r = run(&mut e, &json!({"cmd": "insertEquation", "text": "a/b"}));
    let id = r["selection"][0]["id"].as_u64().unwrap();
    assert_eq!(r["selection"][0]["equation"], true);
    let q = run(&mut e, &json!({"cmd": "equation"}));
    assert_eq!(q["equation"]["id"], id);
    assert_eq!(q["equation"]["items"][0]["linear"], "a/b");
    assert_eq!(q["equation"]["items"][0]["display"], true);
    assert!(q["equation"]["templates"].as_array().unwrap().len() > 10);

    // Larger, then other content: the size stays.
    let xml = slide_xml(&e);
    assert!(
        xml.contains(r#"sz="1800""#) && xml.contains("Cambria Math"),
        "{xml}"
    );
    let before = drawn(&mut e);
    run(
        &mut e,
        &json!({"cmd": "setEquation", "text": r"\sqrt{x}", "latex": true}),
    );
    assert_ne!(drawn(&mut e), before);
    let q = run(&mut e, &json!({"cmd": "equation"}));
    assert_eq!(q["equation"]["items"][0]["linear"], "√x");
    let xml = slide_xml(&e);
    let at = xml.find(&format!(r#"name="TextBox {id}""#)).unwrap();
    let choice = &xml[at..];
    assert!(
        choice.contains("<m:rad>") && !choice.contains("<m:f>"),
        "{choice}"
    );
    // Applications without equations read the new content too, not a picture of the old one.
    let fallback = &choice[choice.find("<mc:Fallback>").unwrap()..];
    assert!(fallback.contains("<a:t>√x</a:t>"), "{fallback}");

    // One undo step each.
    run(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(drawn(&mut e), before);
    run(&mut e, &json!({"cmd": "undo"}));
    assert!(!slide_xml(&e).contains(&format!(r#"name="TextBox {id}""#)));
}

#[test]
fn equations_of_the_file_keep_what_is_not_changed() {
    let mut e = deck();
    // Box 4 stands in an alternate content, box 5 has the zone alone.
    for id in [4, 5] {
        let r = run(
            &mut e,
            &json!({"cmd": "setEquation", "id": id, "text": "z_1"}),
        );
        assert_eq!(r["selection"].as_array().unwrap().len(), 0);
        let q = run(&mut e, &json!({"cmd": "equation", "id": id}));
        assert_eq!(q["equation"]["items"][0]["linear"], "z_1");
    }
    let xml = slide_xml(&e);
    assert_eq!(xml.matches("<m:sSub>").count(), 2, "{xml}");
    assert_eq!(xml.matches("<mc:Fallback>").count(), 1);
    assert!(!xml.contains("x²+1"), "{xml}");

    // Refused, nothing changes: no such equation, no text, a box without one.
    for bad in [
        json!({"cmd": "setEquation", "id": 4, "index": 1, "text": "a"}),
        json!({"cmd": "setEquation", "id": 4, "text": "  "}),
        json!({"cmd": "setEquation", "id": 20, "text": "a"}),
    ] {
        let r: Value =
            serde_json::from_str(&e.slide_command_json(&bad.to_string()).unwrap()).unwrap();
        assert!(!r["error"].is_null(), "{bad}");
    }
    assert_eq!(slide_xml(&e), xml);
}

/// The size of an equation is the one of its math runs (§21.1.2.3.9 rPr), whatever the text
/// before it has.
#[test]
fn the_runs_give_the_size() {
    let mut e = deck();
    run(&mut e, &json!({"cmd": "insertEquation", "text": "m"}));
    let small = drawn(&mut e);
    let bytes = e.save_pptx().unwrap();
    let mut pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    let name = "/ppt/slides/slide1.xml";
    let xml = String::from_utf8(pkg.part(name).unwrap().data.clone()).unwrap();
    pkg.put_part(
        name,
        xml.replace(r#"sz="1800""#, r#"sz="4000""#).into_bytes(),
    );
    let mut large = Engine::with_bundled_fonts();
    large.open(&pkg.write().unwrap(), "l.pptx").unwrap();
    assert_ne!(drawn(&mut large), small);
}
