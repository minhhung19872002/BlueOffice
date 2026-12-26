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

/// `xml` whose one outline path does not say its size (§20.1.9.15 path@w/@h).
fn without_path_size(xml: &str) -> String {
    let (head, tail) = xml
        .split_once("<a:path w=\"")
        .expect("a path with its size");
    let mut rest = tail.splitn(4, '"');
    let (_w, h, _h) = (rest.next(), rest.next(), rest.next());
    assert_eq!(h, Some(" h="));
    let out = format!("{head}<a:path{}", rest.next().expect("the path"));
    assert!(!out.contains("<a:path w="));
    out
}

/// The numbers of a drawn page.
fn numbers(json: &str) -> Vec<f64> {
    json.split(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | 'e')))
        .filter_map(|n| n.parse().ok())
        .collect()
}

/// The coordinates of a path without a size of its own are EMU: with those of a path as large
/// as its shape, it is the same outline.
#[test]
fn a_path_without_a_size_is_in_the_units_of_the_shape() {
    let mut e = with_shape("rect");
    let old = points(&mut e, "outline");
    let step =
        json!({"kind": "move", "path": 0, "point": 0, "x": old[0][0] - 20.0, "y": old[0][1] + 5.0});
    edit(&mut e, "outline", &step);
    ok(
        &mut e,
        &json!({"cmd": "setDrawingLayout", "wrap": "square"}),
    );
    let mut sized = reopened(&mut e);
    let want = points(&mut sized, "outline");

    let bytes = e.save_docx().expect("save");
    let mut pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).expect("package");
    let part = "/word/document.xml";
    let xml = String::from_utf8(pkg.part(part).expect("body").data.clone()).expect("utf-8");
    pkg.put_part(part, without_path_size(&xml).into_bytes());
    let mut bare = Engine::with_bundled_fonts();
    bare.open(&pkg.write().expect("write"), "s.docx")
        .expect("open");
    // Drawn the same,
    let (a, b) = (
        numbers(&sized.page_json(0).expect("page")),
        numbers(&bare.page_json(0).expect("page")),
    );
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(&b) {
        assert!((a - b).abs() < 0.05, "{a} {b}");
    }
    // with its points in the same places,
    select(&mut bare);
    let got = points(&mut bare, "outline");
    assert!(same(&got, &want), "{got:?} {want:?}");
    // and a moved point goes where it is put.
    let to = [want[2][0] + 30.0, want[2][1] + 12.0];
    edit(
        &mut bare,
        "outline",
        &json!({"kind": "move", "path": 0, "point": 2, "x": to[0], "y": to[1]}),
    );
    let mut want = want;
    want[2] = to;
    let got = points(&mut bare, "outline");
    assert!(same(&got, &want), "{got:?} {want:?}");
}
