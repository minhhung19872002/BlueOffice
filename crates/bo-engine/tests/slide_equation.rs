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

/// The equations of the selected box in the linear format.
fn linear(e: &mut Engine) -> Vec<String> {
    let q = run(e, &json!({"cmd": "equation"}));
    let items = q["equation"]["items"].as_array().unwrap();
    items
        .iter()
        .map(|i| i["linear"].as_str().unwrap_or_default().to_owned())
        .collect()
}

fn type_keys(e: &mut Engine, keys: &str) -> Value {
    let mut r = Value::Null;
    for k in keys.chars() {
        r = run(e, &json!({"cmd": "mathInsert", "text": k.to_string()}));
    }
    r
}

#[test]
fn an_equation_is_typed_on_the_slide() {
    let mut e = deck();
    let r = run(&mut e, &json!({"cmd": "mathNew"}));
    let m = &r["math"];
    assert_eq!(m["placeholders"].as_array().unwrap().len(), 1, "{m}");
    assert_eq!(r["selection"][0]["equation"], true);
    let (x, w0) = (
        m["zone"]["cx"].as_f64().unwrap() - m["zone"]["w"].as_f64().unwrap() / 2.0,
        r["selection"][0]["rect"]["w"].as_f64().unwrap(),
    );

    // A space builds the fraction; the caret goes on behind it.
    let r = type_keys(&mut e, "a/b +c");
    assert_eq!(linear(&mut e), ["a/b+c"]);
    let m = &r["math"];
    assert_eq!(m["path"], json!([]));
    assert_eq!(m["placeholders"], json!([]));
    // The box grows with what is typed, from its left edge; the caret is at the end of it.
    let rect = &r["selection"][0]["rect"];
    let (cx, w) = (rect["cx"].as_f64().unwrap(), rect["w"].as_f64().unwrap());
    assert!(w > w0 + 10.0, "{w0} {w}");
    assert!((cx - w / 2.0 - x).abs() < 1.0, "{x} {rect}");
    let zone = &m["zone"];
    assert!(
        (zone["w"].as_f64().unwrap() - w).abs() < 0.5,
        "{zone} {rect}"
    );
    let end = zone["cx"].as_f64().unwrap() + zone["w"].as_f64().unwrap() / 2.0;
    // An equation of 18 pt keeps 0.08 em free at both ends.
    let caret = m["caret"][0].as_f64().unwrap();
    assert!((end - 18.0 * 0.08 - caret).abs() < 0.1, "{m}");

    // What is typed has the look of equations.
    let xml = slide_xml(&e);
    let xml = &xml[xml.rfind("<a14:m>").unwrap()..xml.rfind("</a14:m>").unwrap()];
    assert!(
        xml.contains("<m:f>") && xml.contains("Cambria Math"),
        "{xml}"
    );
    assert!(!xml.contains("<m:r><m:t>"), "a run without a look: {xml}");
}

#[test]
fn keys_move_and_delete_inside_an_equation() {
    let mut e = deck();
    run(&mut e, &json!({"cmd": "insertEquation", "text": "a/b"}));
    let r = run(&mut e, &json!({"cmd": "mathEnter", "end": true}));
    assert_eq!(
        (&r["math"]["path"], &r["math"]["offset"]),
        (&json!([]), &json!(1))
    );
    // Left goes into the denominator, Shift+Tab to the numerator.
    let r = run(&mut e, &json!({"cmd": "mathMove", "motion": "left"}));
    assert_eq!(r["math"]["path"], json!([[0, 1]]));
    run(&mut e, &json!({"cmd": "mathMove", "motion": "prev"}));
    type_keys(&mut e, "x");
    assert_eq!(linear(&mut e).len(), 1);
    assert!(linear(&mut e)[0].contains('x'), "{:?}", linear(&mut e));
    // The first Backspace on a structure selects it, the second takes it away.
    run(&mut e, &json!({"cmd": "mathMove", "motion": "end"}));
    let r = run(&mut e, &json!({"cmd": "mathDelete", "back": true}));
    assert_eq!(r["math"]["selected"], true);
    assert_eq!(r["math"]["rects"].as_array().unwrap().len(), 1);
    let r = run(&mut e, &json!({"cmd": "mathDelete", "back": true}));
    assert_eq!(r["math"]["placeholders"].as_array().unwrap().len(), 1);
    // Undo brings it back under the caret; an empty equation left behind goes with its box.
    let r = run(&mut e, &json!({"cmd": "undo"}));
    assert!(r["math"].is_object());
    run(&mut e, &json!({"cmd": "redo"}));
    let boxes = |r: &Value| r["objects"].as_array().map_or(0, Vec::len);
    let before = boxes(&run(&mut e, &json!({"cmd": "state"})));
    let r = run(&mut e, &json!({"cmd": "mathMove", "motion": "exit"}));
    assert!(r["math"].is_null());
    assert_eq!(boxes(&r), before - 1);
}

#[test]
fn a_structure_goes_to_the_caret_or_into_a_new_equation() {
    let mut e = deck();
    let r = run(
        &mut e,
        &json!({"cmd": "mathStructures", "gallery": "fraction"}),
    );
    let first = &r["structures"][0]["items"][0];
    assert!(first["picture"].is_object());
    let id = first["id"].clone();
    let r = run(&mut e, &json!({"cmd": "mathStructure", "id": id}));
    let m = &r["math"];
    assert_eq!(m["placeholders"].as_array().unwrap().len(), 2, "{m}");
    assert_eq!(m["path"], json!([[0, 0]]));
    type_keys(&mut e, "1");
    run(&mut e, &json!({"cmd": "mathMove", "motion": "next"}));
    type_keys(&mut e, "2");
    assert_eq!(linear(&mut e), ["1/2"]);
    // Linear and built up again.
    let r = run(&mut e, &json!({"cmd": "mathFormat", "linear": true}));
    assert_eq!(r["math"]["linear"], true);
    let r = run(&mut e, &json!({"cmd": "mathFormat", "linear": false}));
    assert_eq!(r["math"]["linear"], false);
    assert_eq!(linear(&mut e), ["1/2"]);
}

#[test]
fn a_click_puts_the_caret_into_the_part_of_the_equation_under_it() {
    let mut e = deck();
    run(&mut e, &json!({"cmd": "insertEquation", "text": "a/b"}));
    let r = run(&mut e, &json!({"cmd": "mathEnter"}));
    let z = r["math"]["zone"].clone();
    let (cx, cy, h) = (
        z["cx"].as_f64().unwrap(),
        z["cy"].as_f64().unwrap(),
        z["h"].as_f64().unwrap(),
    );
    for (y, slot) in [(cy - h * 0.35, 0), (cy + h * 0.35, 1)] {
        let r = run(&mut e, &json!({"cmd": "mathEnter", "at": [cx, y]}));
        assert_eq!(r["math"]["path"], json!([[0, slot]]), "{z} {y}");
    }
}

#[test]
fn an_equation_in_a_line_of_text_hands_the_caret_back() {
    let mut e = deck();
    let r = run(&mut e, &json!({"cmd": "insertTextBox", "text": "ab"}));
    let id = r["selection"][0]["id"].clone();
    run(
        &mut e,
        &json!({"cmd": "textSelect", "id": id, "start": 1, "end": 1}),
    );
    let r = run(&mut e, &json!({"cmd": "mathNew"}));
    assert_eq!(r["math"]["id"], id);
    assert!(r["textEdit"].is_null());
    type_keys(&mut e, "x");
    // Out at the right: on in the text, between its letters.
    let r = run(&mut e, &json!({"cmd": "mathMove", "motion": "right"}));
    assert!(r["math"].is_null());
    assert_eq!(r["textEdit"]["start"], 1);
    let xml = slide_xml(&e);
    let (a, m, b) = (
        xml.find("<a:t>a</a:t>").unwrap(),
        xml.rfind("<a14:m>").unwrap(),
        xml.rfind("<a:t>b</a:t>").unwrap(),
    );
    assert!(a < m && m < b);
}

/// In the header row of a table an equation has the text colour of the table style, as the letters
/// beside it (§20.1.4.2.30 tcTxStyle).
#[test]
fn an_equation_takes_the_text_colour_of_the_table_style() {
    let mut e = deck();
    let r = run(&mut e, &json!({"cmd": "insertTable", "rows": 2, "cols": 2}));
    let id = r["selection"][0]["id"].as_u64().unwrap();
    let at = |n: u32| json!({"cmd": "textSelect", "id": id, "start": n, "end": n, "cell": [0, 0]});
    run(&mut e, &at(0));
    run(&mut e, &json!({"cmd": "setCellText", "text": "so"}));
    run(&mut e, &at(2));
    run(&mut e, &json!({"cmd": "mathNew"}));
    type_keys(&mut e, "x");
    let colors: Vec<_> = (e.refresh_slide(0).unwrap().commands.clone().into_iter())
        .filter_map(|c| match c {
            bo_render::Command::Glyphs { text, color, .. } => Some((text, color)),
            _ => None,
        })
        .collect();
    let text = colors.iter().find(|(t, _)| t == "so").unwrap().1;
    let letter = |t: &str| t.contains('x') || t.contains('𝑥');
    // The deck has equations of its own; the table is in front of them.
    let math = colors.iter().rfind(|(t, _)| letter(t)).unwrap().1;
    assert_ne!(text, bo_render::Rgba(0, 0, 0, 255), "a coloured header");
    assert_eq!(math, text, "{colors:?}");
}

/// An equation is typed in a table cell, stands in the file with a readable fallback and comes back.
#[test]
fn an_equation_is_typed_in_a_table_cell() {
    let mut e = deck();
    let r = run(&mut e, &json!({"cmd": "insertTable", "rows": 2, "cols": 2}));
    let id = r["selection"][0]["id"].as_u64().unwrap();
    let height = r["selection"][0]["rect"]["h"].as_f64().unwrap();
    let cell =
        |c: usize| json!({"cmd": "textSelect", "id": id, "start": 0, "end": 0, "cell": [1, c]});
    run(&mut e, &cell(1));
    run(&mut e, &json!({"cmd": "setCellText", "text": "so "}));
    run(
        &mut e,
        &json!({"cmd": "textSelect", "id": id, "start": 3, "end": 3, "cell": [1, 1]}),
    );
    let plain = drawn(&mut e);
    let r = run(&mut e, &json!({"cmd": "mathNew"}));
    assert_eq!(r["math"]["cell"], json!([1, 1]));
    assert_eq!(
        r["selection"].as_array().unwrap().len(),
        1,
        "no box of its own"
    );
    assert_eq!(r["selection"][0]["equation"], true);
    // Its zone lies in the cell: the lower right quarter of the table.
    let (zone, frame) = (&r["math"]["zone"], &r["selection"][0]["rect"]);
    for k in ["cx", "cy"] {
        assert!(zone[k].as_f64() > frame[k].as_f64(), "{zone} {frame}");
    }
    let r = type_keys(&mut e, "(a+b)/(c/d) ");
    assert_eq!(r["math"]["cell"], json!([1, 1]));
    assert!(r["selection"][0]["rect"]["h"].as_f64().unwrap() > height);
    assert_ne!(drawn(&mut e), plain);
    let q = run(&mut e, &json!({"cmd": "equation"}));
    assert_eq!(q["equation"]["items"][0]["linear"], "(a+b)/(c/d)");

    // Out of the equation: the caret is in the text of the cell.
    let r = run(&mut e, &json!({"cmd": "mathMove", "motion": "end"}));
    assert!(r["math"].is_object());
    let r = run(&mut e, &json!({"cmd": "mathMove", "motion": "right"}));
    assert!(r["math"].is_null(), "{}", r["math"]);
    assert_eq!(r["textEdit"]["cell"], json!([1, 1]));

    // A click on it puts the caret back, one into another cell does not.
    let at = |k: &str| zone[k].as_f64().unwrap();
    let click = |x: f64, y: f64| json!({"cmd": "mathEnter", "id": id, "at": [x, y]});
    run(&mut e, &json!({"cmd": "textExit"}));
    let r = run(&mut e, &click(at("cx") + 4.0, at("cy")));
    assert_eq!(r["math"]["cell"], json!([1, 1]));
    run(&mut e, &json!({"cmd": "mathMove", "motion": "exit"}));
    let r = run(
        &mut e,
        &click(frame["cx"].as_f64().unwrap() - 20.0, at("cy")),
    );
    assert!(r["math"].is_null());

    let xml = slide_xml(&e);
    let at = xml
        .find("<mc:Choice xmlns:a14")
        .map(|_| xml.find("<p:graphicFrame>").unwrap());
    let choice = &xml[at.unwrap()..];
    let (choice, fallback) = choice.split_once("<mc:Fallback>").unwrap();
    assert!(choice.contains("<a14:m><m:oMath"), "{choice}");
    assert!(fallback.contains("<a:t>(a+b)/(c/d)</a:t>"), "{fallback}");
    let mut again = Engine::with_bundled_fonts();
    again.open(&e.save_pptx().unwrap(), "t.pptx").unwrap();
    assert_eq!(drawn(&mut again), drawn(&mut e));
    assert_eq!(slide_xml(&again), xml);
    let r = run(
        &mut again,
        &json!({"cmd": "mathEnter", "id": id, "at": [zone["cx"], zone["cy"]]}),
    );
    assert_eq!(r["math"]["cell"], json!([1, 1]));

    // An empty equation goes, the table stays and its cell keeps the caret.
    run(&mut e, &cell(0));
    run(&mut e, &json!({"cmd": "mathNew"}));
    let r = run(&mut e, &json!({"cmd": "mathMove", "motion": "right"}));
    assert_eq!(r["textEdit"]["cell"], json!([1, 0]));
    assert_eq!(
        slide_xml(&e).matches("<a14:m>").count(),
        xml.matches("<a14:m>").count()
    );
}

/// "All" means every equation of the deck, in one step.
#[test]
fn all_equations_of_the_deck_change_their_form() {
    let mut e = deck();
    let r = run(&mut e, &json!({"cmd": "addSlide"}));
    assert_eq!(r["slide"], 1);
    run(&mut e, &json!({"cmd": "select", "ids": []}));
    run(&mut e, &json!({"cmd": "insertEquation", "text": "p/q"}));
    run(
        &mut e,
        &json!({"cmd": "mathFormat", "linear": true, "all": true}),
    );
    let count = |e: &Engine, n: usize, what: &str| {
        let pkg =
            bo_opc::Package::read(&e.save_pptx().unwrap(), &bo_opc::Limits::default()).unwrap();
        let part = pkg.part(&format!("/ppt/slides/slide{n}.xml")).unwrap();
        String::from_utf8(part.data.clone())
            .unwrap()
            .matches(what)
            .count()
    };
    assert_eq!(count(&e, 1, "<m:sSup>") + count(&e, 2, "<m:f>"), 0);
    run(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(count(&e, 1, "<m:sSup>"), 2);
    assert_eq!(count(&e, 2, "<m:f>"), 1);
}
