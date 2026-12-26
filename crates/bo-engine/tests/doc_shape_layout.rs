//! Shape Format / Picture Format of BlueDoc: the Layout dialog's commands, the live preview
//! of the galleries and turned objects.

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

/// A document with text and one shape of 144 × 72 pt, selected.
fn with_shape(preset: &str) -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("s.docx").expect("doc");
    ok(
        &mut e,
        &json!({"cmd": "insertText", "text": "Before the shape "}),
    );
    let r = ok(
        &mut e,
        &json!({"cmd": "insertShape", "preset": preset, "width": 144, "height": 72}),
    );
    select(&mut e, r["drawing"]["at"].as_u64().expect("placed"));
    e
}

/// Selects the object at offset `at` of the first paragraph (one character, three bytes).
fn select(e: &mut Engine, at: u64) {
    let r = ok(
        e,
        &json!({"cmd": "selectDrawing", "selection":
            {"anchor": {"p": 0, "o": at}, "focus": {"p": 0, "o": at + 3}}}),
    );
    assert_eq!(r["drawing"]["at"], at, "{r}");
}

fn layout(e: &mut Engine) -> Value {
    run(e, &json!({"cmd": "drawingLayout"}))["drawingLayout"].clone()
}

/// The saved document in a new engine, its first object selected.
fn reopened(e: &mut Engine) -> Engine {
    let bytes = e.save_docx().expect("save");
    let mut back = Engine::with_bundled_fonts();
    back.open(&bytes, "s.docx").expect("open");
    select(&mut back, "Before the shape ".len() as u64);
    back
}

fn near(v: &Value, want: f64) -> bool {
    v.as_f64().is_some_and(|v| (v - want).abs() < 0.05)
}

#[test]
fn the_layout_dialog_is_one_step_and_survives_docx() {
    let mut e = with_shape("ellipse");
    assert_eq!(layout(&mut e)["wrap"], "inFront");
    let r = ok(
        &mut e,
        &json!({"cmd": "setDrawingLayout", "wrap": "square", "wrapText": "largest",
            "dist": [3, 4, 5, 6],
            "horizontal": {"relative": "page", "offset": 100},
            "vertical": {"relative": "margin", "align": "center"},
            "locked": true, "overlap": false, "inCell": false,
            "width": 200, "height": 90, "rotation": 30}),
    );
    assert!(near(&r["drawing"]["rotation"], 30.0), "{}", r["drawing"]);
    assert!(near(&r["drawing"]["x"], 100.0), "{}", r["drawing"]);
    let check = |l: &Value| {
        assert_eq!(
            (&l["wrap"], &l["wrapText"]),
            (&json!("square"), &json!("largest"))
        );
        for (v, want) in l["dist"]
            .as_array()
            .expect("dist")
            .iter()
            .zip([3., 4., 5., 6.])
        {
            assert!(near(v, want), "{l}");
        }
        assert_eq!(l["horizontal"]["relative"], "page");
        assert!(near(&l["horizontal"]["offset"], 100.0), "{l}");
        assert_eq!(l["vertical"]["relative"], "margin");
        assert_eq!(l["vertical"]["align"], "center");
        assert_eq!(
            (&l["locked"], &l["overlap"], &l["inCell"]),
            (&json!(true), &json!(false), &json!(false))
        );
        assert!(near(&l["width"], 200.0) && near(&l["height"], 90.0), "{l}");
        assert!(near(&l["rotation"], 30.0), "{l}");
    };
    check(&layout(&mut e));
    check(&layout(&mut reopened(&mut e)));
    assert!(e.export_pdf().expect("pdf").starts_with(b"%PDF"));
    // One undo step takes everything back.
    ok(&mut e, &json!({"cmd": "undo"}));
    let l = layout(&mut e);
    assert_eq!(l["wrap"], "inFront");
    assert!(near(&l["width"], 144.0) && near(&l["rotation"], 0.0), "{l}");
}

#[test]
fn bad_values_change_nothing() {
    let mut e = with_shape("rect");
    ok(
        &mut e,
        &json!({"cmd": "setDrawingLayout", "wrap": "square"}),
    );
    let before = layout(&mut e);
    for bad in [
        json!({"wrap": "around"}),
        json!({"wrapText": "up"}),
        json!({"width": 0}),
        json!({"horizontal": {"relative": "screen", "offset": 1}}),
        json!({"vertical": {"relative": "page", "align": "left"}}),
        json!({"horizontal": 3}),
    ] {
        let mut v = bad.clone();
        v["cmd"] = json!("setDrawingLayout");
        let r = run(&mut e, &v);
        assert!(r["error"].is_string(), "{bad}: {r}");
        assert_eq!(layout(&mut e), before, "{bad}");
    }
}

#[test]
fn move_with_text_keeps_the_place_on_the_page() {
    let mut e = with_shape("rect");
    let place = json!({"cmd": "setDrawingLayout", "wrap": "square",
        "vertical": {"relative": "page", "offset": 260}});
    let a = ok(&mut e, &place)["drawing"]["y"].as_f64().expect("y");
    assert_eq!(layout(&mut e)["moveWithText"], false);
    for with in [true, false] {
        let r = ok(
            &mut e,
            &json!({"cmd": "setDrawingLayout", "moveWithText": with}),
        );
        assert!(near(&r["drawing"]["y"], a), "{with}: {}", r["drawing"]);
        assert_eq!(layout(&mut e)["moveWithText"], with);
    }
}

/// Points of the first wrap polygon of a document tree.
fn polygon_points(v: &Value) -> Option<usize> {
    match v {
        Value::Object(m) => m
            .get("polygon_points")
            .and_then(Value::as_array)
            .map(Vec::len)
            .or_else(|| m.values().find_map(polygon_points)),
        Value::Array(a) => a.iter().find_map(polygon_points),
        _ => None,
    }
}

#[test]
fn tight_text_follows_the_outline_of_a_shape() {
    let polygon = |e: &Engine| {
        let d = e.document().expect("doc");
        let v = serde_json::to_value(&d.sections[0].blocks).expect("json");
        polygon_points(&v).unwrap_or(0)
    };
    let mut e = with_shape("triangle");
    ok(&mut e, &json!({"cmd": "pictureWrap", "wrap": "tight"}));
    assert_eq!(polygon(&e), 4);
    ok(
        &mut e,
        &json!({"cmd": "pictureShapePreset", "preset": "diamond"}),
    );
    assert_eq!(polygon(&e), 5);
    assert_eq!(polygon(&reopened(&mut e)), 5);
    ok(
        &mut e,
        &json!({"cmd": "pictureShapePreset", "preset": "rect"}),
    );
    assert_eq!(polygon(&e), 0);
}

#[test]
fn a_turned_shape_is_hit_where_it_is_seen() {
    let mut e = with_shape("rect");
    let r = ok(
        &mut e,
        &json!({"cmd": "setDrawingLayout", "wrap": "inFront", "rotation": 90,
            "horizontal": {"relative": "page", "offset": 200},
            "vertical": {"relative": "page", "offset": 300}}),
    );
    let d = &r["drawing"];
    assert!(near(&d["x"], 200.0) && near(&d["y"], 300.0), "{d}");
    let mut click = |x: f64, y: f64| {
        ok(
            &mut e,
            &json!({"cmd": "click", "page": 0, "x": x, "y": y, "count": 1}),
        )["drawing"]
            .is_object()
    };
    // Turned by 90° about (272, 336): 72 wide and 144 high.
    assert!(click(272.0, 280.0));
    assert!(click(272.0, 400.0));
    assert!(!click(205.0, 336.0));
}

#[test]
fn the_preview_shows_the_change_without_making_it() {
    let mut e = with_shape("rect");
    ok(
        &mut e,
        &json!({"cmd": "pictureShapeFill", "color": "00FF00"}),
    );
    let before = serde_json::to_string(e.document().expect("doc")).expect("json");
    let r = run(
        &mut e,
        &json!({"cmd": "drawingPreview", "steps": [
            {"cmd": "pictureShapeFill", "color": "12AB34"},
            {"cmd": "shapeEffect", "kind": "glow", "preset": "8:4472C4"}]}),
    );
    let p = &r["drawingPreview"];
    let svg = p["svg"].as_str().expect("svg");
    assert!(svg.to_lowercase().contains("12ab34"), "{svg}");
    assert!(
        !svg.to_lowercase().contains("00ff00"),
        "the old fill is still drawn"
    );
    assert!(p["w"].as_f64().is_some_and(|w| w > 144.0));
    let after = serde_json::to_string(e.document().expect("doc")).expect("json");
    assert_eq!(before, after);
    // The fonts are back: the document can still be laid out.
    ok(
        &mut e,
        &json!({"cmd": "pictureShapeFill", "color": "0000FF"}),
    );
    // Undo takes back the fill, not the preview.
    ok(&mut e, &json!({"cmd": "undo"}));
    let now = serde_json::to_string(e.document().expect("doc")).expect("json");
    assert_eq!(before, now);
    // A step that fails, or no object: no preview.
    let bad = json!({"cmd": "drawingPreview", "steps": [{"cmd": "shapeTextWarp", "preset": "x"}]});
    assert!(run(&mut e, &bad)["drawingPreview"].is_null());
}

#[test]
fn a_picture_has_a_frame_a_layout_and_a_preview() {
    // A BMP of 2 × 1 pixels.
    let mut bmp = b"BM".to_vec();
    bmp.extend(62u32.to_le_bytes());
    bmp.extend([0; 4]);
    bmp.extend(54u32.to_le_bytes());
    bmp.extend(40u32.to_le_bytes());
    bmp.extend(2i32.to_le_bytes());
    bmp.extend(1i32.to_le_bytes());
    bmp.extend(1u16.to_le_bytes());
    bmp.extend(24u16.to_le_bytes());
    bmp.extend([0; 24]);
    bmp.extend([10, 20, 200, 200, 20, 10, 0, 0]);
    let mut e = Engine::with_bundled_fonts();
    e.new_document("s.docx").expect("doc");
    ok(
        &mut e,
        &json!({"cmd": "insertText", "text": "Before the shape "}),
    );
    e.insert_image(bmp, "p.bmp").expect("picture");
    select(&mut e, "Before the shape ".len() as u64);
    let r = ok(
        &mut e,
        &json!({"cmd": "setDrawingLayout", "width": 120, "height": 60}),
    );
    assert!(near(&r["drawing"]["w"], 120.0), "{}", r["drawing"]);
    let l = layout(&mut e);
    assert!(
        near(&l["original"][0], 1.5) && near(&l["original"][1], 0.75),
        "{l}"
    );
    // A picture style keeps the frame.
    let r = ok(
        &mut e,
        &json!({"cmd": "pictureEffect", "kind": "softEdge", "preset": "5"}),
    );
    assert!(near(&r["drawing"]["w"], 120.0), "{}", r["drawing"]);
    let p = run(
        &mut e,
        &json!({"cmd": "drawingPreview", "steps": [{"cmd": "pictureQuickStyle", "index": 1}]}),
    );
    assert!(p["drawingPreview"]["svg"].is_string(), "{p}");
}

/// Text typed in the shape at the selection.
fn type_text(e: &mut Engine, text: &str) {
    ok(e, &json!({"cmd": "insertText", "text": text}));
}

fn shape_text(e: &Engine) -> Value {
    serde_json::to_value(&e.document().expect("doc").sections[0].blocks).expect("json")
}

/// A command on a shape whose text is being typed comes after the typing in the undo order, and
/// the caret stays in the text.
#[test]
fn commands_on_a_shape_with_open_text_undo_in_order() {
    let mut e = with_shape("cloud");
    type_text(&mut e, "Blue");
    let r = ok(
        &mut e,
        &json!({"cmd": "shapeTextWarp", "preset": "textWave1"}),
    );
    assert_eq!(r["story"]["kind"], "textBox");
    assert_eq!(r["selection"]["focus"]["o"], 4);
    type_text(&mut e, "Office");
    let saved = |e: &Engine| shape_text(e).to_string();
    assert!(saved(&e).contains("BlueOffice") && saved(&e).contains("textWave1"));
    ok(&mut e, &json!({"cmd": "undo"}));
    assert!(!saved(&e).contains("Office") && saved(&e).contains("textWave1"));
    ok(&mut e, &json!({"cmd": "undo"}));
    assert!(saved(&e).contains("Blue") && !saved(&e).contains("textWave1"));
    ok(&mut e, &json!({"cmd": "undo"}));
    assert!(!saved(&e).contains("Blue"));
}

/// The text fill given while the text is open is kept by what is typed next.
#[test]
fn text_typed_after_a_text_fill_keeps_it() {
    let mut e = with_shape("rect");
    type_text(&mut e, "a");
    ok(&mut e, &json!({"cmd": "shapeTextFill", "color": "C00000"}));
    type_text(&mut e, "b");
    ok(&mut e, &json!({"cmd": "closeTextBox"}));
    let bytes = e.save_docx().expect("save");
    let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).expect("zip");
    let xml =
        String::from_utf8_lossy(&pkg.part("/word/document.xml").expect("part").data).into_owned();
    assert!(xml.contains("C00000") && xml.contains("ab"), "{xml}");
}

#[test]
fn drawing_steps_are_one_undo_step() {
    let mut e = with_shape("rect");
    type_text(&mut e, "a");
    let before = shape_text(&e);
    let r = ok(
        &mut e,
        &json!({"cmd": "drawingSteps", "steps": [
            {"cmd": "pictureShapeFill", "color": "C00000"},
            {"cmd": "shapeEffect", "kind": "shadow", "preset": "outerBottom"},
            {"cmd": "shapeTextFill", "color": "FFFFFF"},
        ]}),
    );
    assert_eq!(r["story"]["kind"], "textBox");
    assert_ne!(shape_text(&e), before);
    ok(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(shape_text(&e), before);
    // Only commands on drawing objects.
    for steps in [json!([]), json!([{"cmd": "selectAll"}])] {
        let v = json!({"cmd": "drawingSteps", "steps": steps});
        assert!(e.command_json(&v.to_string()).is_err());
    }
}

/// Moving a picture by the dialog while changes are tracked is a tracked move.
#[test]
fn a_picture_moved_by_the_dialog_is_a_tracked_move() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/corpus/doc/images-04-wrap-square-sides.docx"
    );
    let mut e = Engine::with_bundled_fonts();
    e.open(&std::fs::read(file).expect("corpus"), "a.docx")
        .expect("open");
    ok(&mut e, &json!({"cmd": "setTrackChanges", "on": true}));
    let old = layout(&mut e);
    let mut to = old["horizontal"].clone();
    to["offset"] = json!(85.05);
    // The answer has the changes: the reviewing pane shows them at once.
    let r = ok(
        &mut e,
        &json!({"cmd": "setDrawingLayout", "horizontal": to, "now": 1_750_000_000_000_i64}),
    );
    assert!(
        r["review"].to_string().contains("2025-06-15"),
        "{}",
        r["review"]
    );
    let kinds: Vec<_> = r["review"]["revisions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v["kind"].as_str())
        .collect();
    assert_eq!(kinds, ["moveFrom", "moveTo"], "{}", r["review"]);
}
