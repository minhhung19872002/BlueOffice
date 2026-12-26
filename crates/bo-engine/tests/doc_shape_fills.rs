//! Shape Fill of BlueDoc: patterns (ECMA-376 Part 1, §20.1.8.47 pattFill) and the
//! transparency of fills that are not one colour.

use bo_engine::Engine;
use serde_json::{json, Value};

fn run(e: &mut Engine, v: &Value) -> Value {
    let out = e.command_json(&v.to_string()).expect("command");
    serde_json::from_str(&out).expect("json")
}

fn ok(e: &mut Engine, v: &Value) -> Value {
    let r = run(e, v);
    assert!(r.get("error").is_none_or(Value::is_null), "{v}: {r}");
    r
}

/// A document with one selected ellipse.
fn with_shape() -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("s.docx").expect("doc");
    ok(
        &mut e,
        &json!({"cmd": "insertShape", "preset": "ellipse", "width": 144, "height": 72}),
    );
    select(&mut e);
    e
}

fn select(e: &mut Engine) {
    ok(
        e,
        &json!({"cmd": "selectDrawing", "selection":
            {"anchor": {"p": 0, "o": 0}, "focus": {"p": 0, "o": 3}}}),
    );
}

/// The commands of the first page.
fn drawn(e: &mut Engine) -> Vec<Value> {
    let json = e.page_json(0).expect("page");
    let v: Value = serde_json::from_str(&json).expect("json");
    v["commands"].as_array().expect("commands").clone()
}

fn pattern_of(e: &mut Engine) -> Option<Value> {
    drawn(e).into_iter().find(|c| c["op"] == "fillPattern")
}

fn current(e: &mut Engine) -> Value {
    run(e, &json!({"cmd": "patternFills"}))["patternFills"]["fill"].clone()
}

fn document_xml(bytes: &[u8]) -> String {
    let pkg = bo_opc::Package::read(bytes, &bo_opc::Limits::default()).expect("package");
    String::from_utf8_lossy(&pkg.part("/word/document.xml").expect("part").data).into_owned()
}

#[test]
fn a_pattern_fills_the_shape_and_survives_docx() {
    let mut e = with_shape();
    assert!(current(&mut e).is_null());
    ok(
        &mut e,
        &json!({"cmd": "shapePattern", "preset": "smCheck", "fg": "C00000", "bg": "FFFF00"}),
    );
    let own = json!({"preset": "smCheck", "fg": "C00000", "bg": "FFFF00"});
    assert_eq!(current(&mut e), own);
    let p = pattern_of(&mut e).expect("pattern");
    assert_eq!(p["paper"], true, "printed too: {p}");
    assert_eq!(p["w"], 144.0, "{p}");

    ok(&mut e, &json!({"cmd": "shapeTransparency", "fill": 50}));
    let bytes = e.save_docx().expect("save");
    let xml = document_xml(&bytes);
    assert!(
        xml.contains("<a:pattFill prst=\"smCheck\"><a:fgClr>"),
        "{xml}"
    );
    assert!(xml.contains("<a:alpha val=\"50000\"/>"), "{xml}");
    let mut back = Engine::with_bundled_fonts();
    back.open(&bytes, "s.docx").expect("open");
    select(&mut back);
    assert_eq!(current(&mut back), own);
    assert_eq!(pattern_of(&mut back), pattern_of(&mut e));

    // A colour takes its place; undo brings it back.
    ok(
        &mut e,
        &json!({"cmd": "pictureShapeFill", "color": "00B050"}),
    );
    assert!(pattern_of(&mut e).is_none());
    ok(&mut e, &json!({"cmd": "undo"}));
    assert!(pattern_of(&mut e).is_some());
    // A gradient too.
    ok(
        &mut e,
        &json!({"cmd": "shapeGradient", "variation": "light", "index": 1}),
    );
    assert!(pattern_of(&mut e).is_none() && current(&mut e).is_null());
}

#[test]
fn the_gallery_lists_the_presets_and_refuses_others() {
    let mut e = with_shape();
    let all = run(&mut e, &json!({"cmd": "patternFills"}))["patternFills"]["patterns"].clone();
    let all = all.as_array().expect("patterns");
    assert_eq!(all.len(), 48);
    assert!(all
        .iter()
        .all(|p| p["tile"].as_array().is_some_and(|t| t.len() == 8)));
    for bad in [
        json!({"cmd": "shapePattern", "preset": "nothing", "fg": "000000", "bg": "FFFFFF"}),
        json!({"cmd": "shapePattern", "preset": "pct5", "fg": "red", "bg": "FFFFFF"}),
    ] {
        assert!(run(&mut e, &bad)["error"].is_string(), "{bad}");
    }
}

/// The screen shows the transparency the file has: it used to count twice until reopening.
#[test]
fn a_gradient_is_as_transparent_before_saving_as_after() {
    let mut e = with_shape();
    ok(
        &mut e,
        &json!({"cmd": "shapeGradient", "variation": "light", "index": 1}),
    );
    ok(&mut e, &json!({"cmd": "shapeTransparency", "fill": 50}));
    let fill = |e: &mut Engine| {
        drawn(e)
            .into_iter()
            .find_map(|c| c.get("fill").filter(|f| f["stops"].is_array()).cloned())
            .expect("gradient")
    };
    let before = fill(&mut e);
    let bytes = e.save_docx().expect("save");
    let mut back = Engine::with_bundled_fonts();
    back.open(&bytes, "s.docx").expect("open");
    assert_eq!(fill(&mut back), before);
}
