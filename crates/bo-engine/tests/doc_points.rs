//! Edit Points and Edit Wrap Points of BlueDoc (`drawingPoints`, `editDrawingPoint`).

use bo_engine::Engine;
use serde_json::{json, Value};

fn run(e: &mut Engine, v: &Value) -> Value {
    serde_json::from_str(&e.command_json(&v.to_string()).expect("command")).expect("json")
}

fn ok(e: &mut Engine, v: &Value) -> Value {
    let r = run(e, v);
    assert!(r.get("error").is_none_or(Value::is_null), "{v}: {r}");
    r
}

const TEXT: &str = "Some words before the shape. ";

/// One shape of 144 × 72 pt after a few lines of text, selected.
fn with_shape(preset: &str) -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("s.docx").expect("doc");
    ok(&mut e, &json!({"cmd": "insertText", "text": TEXT}));
    let r = ok(
        &mut e,
        &json!({"cmd": "insertShape", "preset": preset, "width": 144, "height": 72}),
    );
    assert_eq!(r["drawing"]["at"], TEXT.len());
    select(&mut e);
    e
}

fn select(e: &mut Engine) {
    let at = TEXT.len();
    ok(
        e,
        &json!({"cmd": "selectDrawing", "selection":
            {"anchor": {"p": 0, "o": at}, "focus": {"p": 0, "o": at + 3}}}),
    );
}

fn points(e: &mut Engine, of: &str) -> Vec<[f64; 2]> {
    let r = ok(e, &json!({"cmd": "drawingPoints", "of": of}));
    of_paths(&r["drawingPoints"])
}

fn of_paths(p: &Value) -> Vec<[f64; 2]> {
    p["paths"][0]["points"]
        .as_array()
        .expect("points")
        .iter()
        .map(|p| [p["x"].as_f64().expect("x"), p["y"].as_f64().expect("y")])
        .collect()
}

fn same(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| (a[0] - b[0]).abs() < 0.1 && (a[1] - b[1]).abs() < 0.1)
}

fn edit(e: &mut Engine, of: &str, edit: &Value) -> Value {
    ok(
        e,
        &json!({"cmd": "editDrawingPoint", "of": of, "edit": edit}),
    )
}

fn reopened(e: &mut Engine) -> Engine {
    let bytes = e.save_docx().expect("save");
    let mut back = Engine::with_bundled_fonts();
    back.open(&bytes, "s.docx").expect("open");
    select(&mut back);
    back
}

#[test]
fn a_moved_point_reshapes_the_shape_and_survives_docx() {
    let mut e = with_shape("rect");
    let old = points(&mut e, "outline");
    assert_eq!(old.len(), 4);
    // The top left corner goes out of the box: the other points stay where they are seen.
    let to = [old[0][0] - 20.0, old[0][1] + 5.0];
    let step = json!({"kind": "move", "path": 0, "point": 0, "x": to[0], "y": to[1]});
    let mut want = old.clone();
    want[0] = to;
    // The query shows it without making it.
    let r = ok(
        &mut e,
        &json!({"cmd": "drawingPoints", "of": "outline", "edit": step}),
    );
    assert!(same(&of_paths(&r["drawingPoints"]), &want), "{r}");
    assert!(same(&points(&mut e, "outline"), &old));

    let r = edit(&mut e, "outline", &step);
    assert!(
        (r["drawing"]["w"].as_f64().expect("w") - 164.0).abs() < 0.1,
        "{}",
        r["drawing"]
    );
    assert!(same(&points(&mut e, "outline"), &want));
    let mut back = reopened(&mut e);
    assert!(same(&points(&mut back, "outline"), &want));
    // One undo step.
    ok(&mut e, &json!({"cmd": "undo"}));
    select(&mut e);
    assert!(same(&points(&mut e, "outline"), &old));
}

#[test]
fn points_of_a_turned_and_flipped_shape_go_where_they_are_put() {
    let mut e = with_shape("rtTriangle");
    ok(&mut e, &json!({"cmd": "pictureFlip", "axis": "horizontal"}));
    ok(&mut e, &json!({"cmd": "setDrawingLayout", "rotation": 30}));
    let old = points(&mut e, "outline");
    let to = [old[1][0] + 25.0, old[1][1] - 18.0];
    edit(
        &mut e,
        "outline",
        &json!({"kind": "move", "path": 0, "point": 1, "x": to[0], "y": to[1]}),
    );
    let mut want = old;
    want[1] = to;
    let now = points(&mut e, "outline");
    assert!(same(&now, &want), "{now:?} {want:?}");
}

#[test]
fn points_are_added_removed_and_bent() {
    let mut e = with_shape("rect");
    let p = points(&mut e, "outline");
    let mid = [f64::midpoint(p[0][0], p[1][0]), p[0][1]];
    edit(
        &mut e,
        "outline",
        &json!({"kind": "add", "x": mid[0], "y": mid[1] + 1.0, "tolerance": 3}),
    );
    let now = points(&mut e, "outline");
    assert_eq!(now.len(), 5);
    assert!(same(&now[1..2], &[mid]), "{now:?}");
    edit(
        &mut e,
        "outline",
        &json!({"kind": "segment", "path": 0, "segment": 0, "curved": true}),
    );
    let r = ok(&mut e, &json!({"cmd": "drawingPoints", "of": "outline"}));
    assert_eq!(
        r["drawingPoints"]["paths"][0]["segments"][0]["curved"],
        true
    );
    edit(
        &mut e,
        "outline",
        &json!({"kind": "pointType", "path": 0, "point": 1, "pointType": "smooth"}),
    );
    let r = ok(&mut e, &json!({"cmd": "drawingPoints", "of": "outline"}));
    // Its two control points are as long as each other: it reads as symmetric.
    assert_eq!(
        r["drawingPoints"]["paths"][0]["points"][1]["kind"],
        "symmetric"
    );
    edit(
        &mut e,
        "outline",
        &json!({"kind": "delete", "path": 0, "point": 1}),
    );
    assert_eq!(points(&mut e, "outline").len(), 4);
    // Change Shape makes it a preset again.
    ok(
        &mut e,
        &json!({"cmd": "pictureShapePreset", "preset": "triangle"}),
    );
    assert_eq!(points(&mut e, "outline").len(), 3);
}

#[test]
fn wrap_points_make_the_text_flow_around_them() {
    let mut e = with_shape("rect");
    ok(
        &mut e,
        &json!({"cmd": "setDrawingLayout", "wrap": "square"}),
    );
    let old = points(&mut e, "wrap");
    assert_eq!(old.len(), 4);
    let to = [old[1][0] + 40.0, old[1][1]];
    edit(
        &mut e,
        "wrap",
        &json!({"kind": "move", "path": 0, "point": 1, "x": to[0], "y": to[1]}),
    );
    let mut want = old.clone();
    want[1] = to;
    assert!(same(&points(&mut e, "wrap"), &want));
    let l = ok(&mut e, &json!({"cmd": "drawingLayout"}));
    assert_eq!(l["drawingLayout"]["wrap"], "tight");
    // The object itself keeps its size; the points survive the file.
    assert!((l["drawingLayout"]["width"].as_f64().expect("w") - 144.0).abs() < 0.1);
    let mut back = reopened(&mut e);
    assert!(same(&points(&mut back, "wrap"), &want));
    // A curve cannot be a side of the polygon; three points stay.
    let r = run(
        &mut e,
        &json!({"cmd": "editDrawingPoint", "of": "wrap",
            "edit": {"kind": "segment", "path": 0, "segment": 0, "curved": true}}),
    );
    assert_eq!(r["error"], "noPoint");
    edit(
        &mut e,
        "wrap",
        &json!({"kind": "delete", "path": 0, "point": 3}),
    );
    let r = run(
        &mut e,
        &json!({"cmd": "editDrawingPoint", "of": "wrap",
            "edit": {"kind": "delete", "path": 0, "point": 0}}),
    );
    assert_eq!(r["error"], "noPoint");
}

#[test]
fn an_object_in_the_text_line_has_no_wrap_points() {
    let mut e = with_shape("rect");
    ok(
        &mut e,
        &json!({"cmd": "setDrawingLayout", "wrap": "inline"}),
    );
    let r = run(&mut e, &json!({"cmd": "drawingPoints", "of": "wrap"}));
    assert_eq!(r["error"], "wrapFloating");
    assert!(r["drawingPoints"].is_null());
    assert_eq!(points(&mut e, "outline").len(), 4);
}
