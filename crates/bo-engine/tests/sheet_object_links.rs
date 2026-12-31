//! Links, macros and default looks of the shapes and charts over the cells, and the columns of a
//! pivot table that fit what it shows.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use bo_model::sheet::{Cell, CellValue, Workbook};
use bo_opc::{Limits, Package};
use serde_json::{json, Value};

#[allow(clippy::needless_pass_by_value)]
fn run(e: &mut SheetEngine, v: Value) -> Value {
    serde_json::from_str(&e.exec_json(&v.to_string()).unwrap()).unwrap_or(Value::Null)
}

fn loaded(wb: Workbook) -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.load(wb, "t.xlsx").unwrap();
    e
}

fn reopened(e: &mut SheetEngine) -> (SheetEngine, Vec<u8>) {
    let bytes = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::with_bundled_fonts();
    back.open(&bytes, "t.xlsx").unwrap();
    (back, bytes)
}

fn part(bytes: &[u8], name: &str) -> String {
    let p = Package::read(bytes, &Limits::default()).unwrap();
    String::from_utf8(p.part(name).unwrap().data.clone()).unwrap()
}

fn put(e: &mut SheetEngine, shape: &str) -> usize {
    let r = run(
        e,
        json!({ "cmd": "putDrawing", "sheet": 0, "rect": [20, 20, 90, 40], "shape": shape,
            "name": "Shape" }),
    );
    usize::try_from(r["index"].as_u64().unwrap()).unwrap()
}

fn object(e: &mut SheetEngine, index: usize) -> Value {
    let list = run(e, json!({ "cmd": "drawings", "sheet": 0 }));
    let found = list.as_array().unwrap().iter();
    found
        .filter(|d| d["kind"] != "chart")
        .find(|d| d["index"] == index)
        .unwrap()
        .clone()
}

#[allow(clippy::needless_pass_by_value)]
fn link(e: &mut SheetEngine, index: usize, to: Value) {
    let mut cmd = json!({ "cmd": "setShapeLink", "sheet": 0, "indexes": [index] });
    for (k, v) in to.as_object().unwrap() {
        cmd[k] = v.clone();
    }
    run(e, cmd);
}

const RELS: &str = "/xl/drawings/_rels/drawing1.xml.rels";

#[test]
fn a_link_of_a_shape_is_kept_changed_and_taken_away() {
    let mut e = loaded(Workbook::new());
    let i = put(&mut e, "rect");
    link(
        &mut e,
        i,
        json!({ "target": "https://example.com/a b?x=1&y=2", "tooltip": "a \"tip\"" }),
    );
    let web = json!({ "target": "https://example.com/a%20b?x=1&y=2", "location": null,
        "tooltip": "a \"tip\"" });
    assert_eq!(object(&mut e, i)["link"], web);
    e.undo().unwrap();
    assert_eq!(object(&mut e, i)["link"], Value::Null);
    e.redo().unwrap();

    // A new shape in a file.
    let (mut back, bytes) = reopened(&mut e);
    let rels = part(&bytes, RELS);
    assert!(
        rels.contains(r#"Target="https://example.com/a%20b?x=1&amp;y=2" TargetMode="External""#),
        "{rels}"
    );
    assert_eq!(object(&mut back, i)["link"], web);

    // One that is in the file: a place in the workbook.
    link(&mut back, i, json!({ "location": "Sheet1!B5" }));
    let place = json!({ "target": null, "location": "Sheet1!B5", "tooltip": null });
    assert_eq!(object(&mut back, i)["link"], place);
    let (mut again, bytes) = reopened(&mut back);
    let rels = part(&bytes, RELS);
    assert!(rels.contains(r##"Target="#Sheet1!B5"/>"##), "{rels}");
    assert_eq!(object(&mut again, i)["link"], place);
    let drawing = part(&bytes, "/xl/drawings/drawing1.xml");
    assert_eq!(drawing.matches("hlinkClick").count(), 1, "{drawing}");

    // A copy goes to the same place, also in another workbook.
    let clip = run(
        &mut again,
        json!({ "cmd": "copyShapes", "sheet": 0, "indexes": [i] }),
    );
    let mut other = loaded(Workbook::new());
    run(
        &mut other,
        json!({ "cmd": "pasteShapes", "sheet": 0, "data": clip["data"] }),
    );
    let (mut other, _) = reopened(&mut other);
    assert_eq!(object(&mut other, 0)["link"], place);

    // The look changes, the link stays.
    run(
        &mut again,
        json!({ "cmd": "formatShapes", "sheet": 0, "indexes": [i],
            "command": { "cmd": "setShapeFill", "fill": { "kind": "none" } } }),
    );
    assert_eq!(object(&mut again, i)["link"], place);

    link(&mut again, i, json!({}));
    let (mut none, bytes) = reopened(&mut again);
    assert_eq!(object(&mut none, i)["link"], Value::Null);
    assert!(!part(&bytes, "/xl/drawings/drawing1.xml").contains("hlinkClick"));
}

fn with_chart() -> SheetEngine {
    let mut wb = Workbook::new();
    for r in 0..4u32 {
        wb.sheets[0].set_cell(r, 0, Cell::new(CellValue::Number(f64::from(r + 1))));
    }
    let mut e = loaded(wb);
    run(
        &mut e,
        json!({ "cmd": "insertChart", "sheet": 0, "kind": "column",
            "range": { "r0": 0, "c0": 0, "r1": 3, "c1": 0 } }),
    );
    e
}

fn chart_macro(e: &mut SheetEngine) -> Value {
    let list = run(e, json!({ "cmd": "drawings", "sheet": 0 }));
    let mut found = list.as_array().unwrap().iter();
    found.find(|d| d["kind"] == "chart").unwrap()["macro"].clone()
}

#[test]
fn a_macro_is_assigned_to_shapes_and_charts() {
    let mut e = with_chart();
    let i = put(&mut e, "ellipse");
    assert_eq!(object(&mut e, i)["macro"], Value::Null);
    let set = |name: &str| json!({ "cmd": "assignMacro", "sheet": 0, "indexes": [i], "charts": [0], "name": name });
    run(&mut e, set("Go"));
    let (mut back, bytes) = reopened(&mut e);
    let drawing = part(&bytes, "/xl/drawings/drawing1.xml");
    assert_eq!(drawing.matches("macro=\"Go\"").count(), 2, "{drawing}");
    assert_eq!(object(&mut back, i)["macro"], "Go");
    assert_eq!(chart_macro(&mut back), "Go");
    // In the file already.
    run(&mut back, set("Other"));
    let (mut again, _) = reopened(&mut back);
    assert_eq!(object(&mut again, i)["macro"], "Other");
    assert_eq!(chart_macro(&mut again), "Other");
    back.undo().unwrap();
    assert_eq!(object(&mut back, i)["macro"], "Go");
    assert_eq!(chart_macro(&mut back), "Go");
    run(&mut again, set(""));
    assert_eq!(object(&mut again, i)["macro"], Value::Null);
    assert_eq!(chart_macro(&mut again), Value::Null);
}

#[test]
fn a_macro_of_the_file_is_named_as_its_own() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/macro/macro-vba.xlsm");
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(&std::fs::read(path).unwrap(), "m.xlsm").unwrap();
    let names = run(&mut e, json!({ "cmd": "macroNames" }));
    let name = names[0].as_str().unwrap().to_owned();
    let i = put(&mut e, "rect");
    run(
        &mut e,
        json!({ "cmd": "assignMacro", "sheet": 0, "indexes": [i], "name": name }),
    );
    assert_eq!(object(&mut e, i)["macro"], name.as_str());
    let bytes = e.save("xlsx", 0).unwrap();
    let p = Package::read(&bytes, &Limits::default()).unwrap();
    let own = format!("macro=\"[0]!{name}\"");
    let written = (p.parts().iter())
        .filter(|p| p.name.starts_with("/xl/drawings/drawing"))
        .any(|p| String::from_utf8_lossy(&p.data).contains(&own));
    assert!(written, "{own}");
}

#[test]
fn new_objects_look_like_the_default_one() {
    let mut e = loaded(Workbook::new());
    let i = put(&mut e, "rect");
    let fill = |color: &str| json!({ "kind": "solid", "color": { "rgb": color } });
    run(
        &mut e,
        json!({ "cmd": "formatShapes", "sheet": 0, "indexes": [i],
            "command": { "cmd": "setShapeFill", "fill": fill("FF0000") } }),
    );
    run(
        &mut e,
        json!({ "cmd": "setShapeDefault", "sheet": 0, "index": i }),
    );
    put(&mut e, "ellipse");
    // A text box has a default of its own.
    put(&mut e, "textBox");
    let (mut back, bytes) = reopened(&mut e);
    let drawing = part(&bytes, "/xl/drawings/drawing1.xml");
    assert_eq!(drawing.matches("\"FF0000\"").count(), 2, "{drawing}");
    let theme = part(&bytes, "/xl/theme/theme1.xml");
    let at = theme.find("<a:spDef>").unwrap();
    assert!(theme[at..].contains("\"FF0000\""), "{theme}");
    // It is the workbook's: a shape made after opening has it too.
    put(&mut back, "rect");
    let (_, bytes) = reopened(&mut back);
    let drawing = part(&bytes, "/xl/drawings/drawing1.xml");
    assert_eq!(drawing.matches("\"FF0000\"").count(), 3, "{drawing}");
    // One step back.
    for _ in 0..3 {
        e.undo().unwrap();
    }
    put(&mut e, "ellipse");
    let (_, bytes) = reopened(&mut e);
    let drawing = part(&bytes, "/xl/drawings/drawing1.xml");
    assert_eq!(drawing.matches("\"FF0000\"").count(), 1, "{drawing}");
}

fn width(e: &mut SheetEngine, sheet: usize, col: u32) -> f64 {
    let v = run(
        e,
        json!({ "cmd": "sizeOf", "sheet": sheet, "rows": false, "index": col }),
    );
    v["size"].as_f64().unwrap()
}

#[test]
fn the_columns_of_a_report_fit_it() {
    let mut wb = Workbook::new();
    let t = |s: &str| CellValue::Text(s.into());
    let long = "an item with quite a long name";
    let rows = [
        [t("Area"), t("Item"), t("Sold")],
        [t("N"), t(long), CellValue::Number(1.0)],
        [t("S"), t("y"), CellValue::Number(2.0)],
    ];
    for (r, row) in (0u32..).zip(rows) {
        for (c, v) in (0u32..).zip(row) {
            wb.sheets[0].set_cell(r, c, Cell::new(v));
        }
    }
    let mut e = loaded(wb);
    let made = run(
        &mut e,
        json!({ "cmd": "pivotCreate", "sheet": 0,
            "range": { "r0": 0, "c0": 0, "r1": 2, "c1": 2 },
            "rows": [0], "cols": [1], "values": [{ "field": 2, "function": "sum" }] }),
    );
    let s = usize::try_from(made["sheet"].as_u64().unwrap()).unwrap();
    let plain = width(&mut e, 0, 0);
    let wide = width(&mut e, s, 1);
    let narrow = width(&mut e, s, 2);
    assert!(wide > 1.8 * plain, "{wide} {plain}");
    assert!(narrow < 0.7 * plain, "{narrow} {plain}");
    // Beside the report nothing changes, and a text of the sheet does not count.
    assert!((width(&mut e, s, 9) - plain).abs() < 0.01);
    e.set_input(s, 40, 2, "a text of the sheet far below the report")
        .unwrap();
    let index = made["index"].as_u64().unwrap_or(0);
    let set = |e: &mut SheetEngine, w: f64| {
        run(
            e,
            json!({ "cmd": "resize", "sheet": s, "rows": false, "first": 1, "last": 2, "size": w,
                "chars": true }),
        );
    };
    set(&mut e, 40.0);
    run(
        &mut e,
        json!({ "cmd": "pivotRefresh", "sheet": s, "index": index }),
    );
    assert!((width(&mut e, s, 1) - wide).abs() < 0.01);
    assert!((width(&mut e, s, 2) - narrow).abs() < 0.01);
    // The report and its columns are one step.
    e.undo().unwrap();
    assert!((width(&mut e, s, 2) - 40.0).abs() < 1.0);
    e.redo().unwrap();
    assert!((width(&mut e, s, 2) - narrow).abs() < 0.01);
}

#[test]
fn text_typed_into_a_shape_has_the_wordart_style_set_before() {
    let mut e = loaded(Workbook::new());
    let i = put(&mut e, "rect");
    run(
        &mut e,
        json!({ "cmd": "formatShapes", "sheet": 0, "indexes": [i],
            "command": { "cmd": "wordArtStyle", "style": 1 } }),
    );
    run(
        &mut e,
        json!({ "cmd": "setShapeText", "sheet": 0, "index": i, "text": "Hi" }),
    );
    let (_, bytes) = reopened(&mut e);
    let drawing = part(&bytes, "/xl/drawings/drawing1.xml");
    let run = &drawing[drawing.find("<a:r>").unwrap()..drawing.find("<a:t>Hi").unwrap()];
    // That style has a fill and a shadow.
    assert!(
        run.contains("<a:schemeClr val=\"accent1\"/>") && run.contains("<a:outerShdw "),
        "{run}"
    );
}
