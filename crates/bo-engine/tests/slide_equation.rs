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

/// A new equation with nothing selected stands 36 pt left of and above the middle of the slide,
/// without insets, 18 pt large, also over a title and over another equation (measured in the
/// reference application, 2026-12-27).
#[test]
fn a_new_equation_stands_where_the_reference_puts_it() {
    let mut e = deck();
    for _ in 0..2 {
        run(&mut e, &json!({"cmd": "select", "ids": []}));
        let r = run(&mut e, &json!({"cmd": "insertEquation", "text": "a+b"}));
        let b = &r["selection"][0]["rect"];
        let at = |k: &str| b[k].as_f64().unwrap();
        let size = &r["design"];
        let half = |k: &str| size[k].as_f64().unwrap() / 12_700.0 / 2.0;
        assert!(
            (at("cx") - at("w") / 2.0 - half("cx") + 36.0).abs() < 0.5,
            "{b}"
        );
        assert!(
            (at("cy") - at("h") / 2.0 - half("cy") + 36.0).abs() < 0.5,
            "{b}"
        );
        // As high as a line of 18 pt.
        assert!((18.0..25.0).contains(&at("h")), "{b}");
    }
    assert!(slide_xml(&e).contains(r#"wrap="none" lIns="0" tIns="0" rIns="0" bIns="0""#));
}

/// With a shape selected the equation goes into its text: at the start, at the caret or in
/// place of the selected characters; inline, in the size of the text around it.
#[test]
fn an_equation_goes_into_the_text_of_the_selected_shape() {
    let mut e = deck();
    let r = run(
        &mut e,
        &json!({"cmd": "insertTextBox", "text": "abcdef", "rect": {"x": 40, "y": 40, "w": 300, "h": 40}}),
    );
    let id = r["selection"][0]["id"].clone();
    let count = r["selection"].as_array().unwrap().len();
    let of = |e: &Engine| {
        let xml = slide_xml(e);
        let at = xml.find(&format!(r#"<p:cNvPr id="{id}""#)).unwrap();
        let end = at + xml[at..].find("</mc:Choice>").unwrap_or(xml.len() - at);
        xml[at..end].to_owned()
    };
    // Order of an equation and the texts around it.
    let order = |x: &str, parts: &[&str]| {
        let at: Vec<usize> = parts.iter().map(|p| x.find(p).expect(p)).collect();
        assert!(at.windows(2).all(|w| w[0] < w[1]), "{parts:?} in {x}");
    };

    let r = run(&mut e, &json!({"cmd": "insertEquation", "text": "x/y"}));
    assert_eq!(r["selection"].as_array().unwrap().len(), count);
    assert_eq!(r["selection"][0]["id"], id);
    assert_eq!(r["selection"][0]["equation"], true);
    let x = of(&e);
    order(&x, &["<a14:m>", "<a:t>abcdef</a:t>"]);
    assert!(!x.contains("oMathPara"), "{x}");
    run(&mut e, &json!({"cmd": "undo"}));

    run(
        &mut e,
        &json!({"cmd": "textSelect", "id": id, "start": 3, "end": 3}),
    );
    run(&mut e, &json!({"cmd": "insertEquation", "text": "x/y"}));
    order(&of(&e), &["<a:t>abc</a:t>", "<a14:m>", "<a:t>def</a:t>"]);
    run(&mut e, &json!({"cmd": "undo"}));

    run(
        &mut e,
        &json!({"cmd": "textSelect", "id": id, "start": 2, "end": 4}),
    );
    run(&mut e, &json!({"cmd": "insertEquation", "text": "x/y"}));
    let x = of(&e);
    order(&x, &["<a:t>ab</a:t>", "<a14:m>", "<a:t>ef</a:t>"]);
    // Applications without equations read the line as text.
    assert!(slide_xml(&e).contains("<a:t>x/y</a:t>"));

    // Read back, the file has the same text and the equation can be changed.
    let mut back = Engine::with_bundled_fonts();
    back.open(&e.save_pptx().unwrap(), "b.pptx").unwrap();
    let q = run(&mut back, &json!({"cmd": "equation", "id": id}));
    assert_eq!(q["equation"]["items"][0]["linear"], "x/y");
}
