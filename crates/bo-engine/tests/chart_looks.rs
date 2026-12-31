//! Dashes, effects and bevels of the parts of a chart: set, drawn, undone, saved and read again.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::sheet::ViewRequest;
use bo_engine::SheetEngine;
use bo_model::sheet::{Cell, CellValue, Workbook};
use bo_opc::{Limits, Package};
use serde_json::{json, Value};

#[allow(clippy::needless_pass_by_value)]
fn run(e: &mut SheetEngine, v: Value) -> Value {
    serde_json::from_str(&e.exec_json(&v.to_string()).unwrap()).unwrap_or(Value::Null)
}

fn chart(kind: &str) -> SheetEngine {
    let mut wb = Workbook::new();
    for (c, k) in (0u32..2).zip([1.0, 2.0]) {
        for r in 0..4u32 {
            let v = k * f64::from(r + 1);
            wb.sheets[0].set_cell(r, c, Cell::new(CellValue::Number(v)));
        }
    }
    let mut e = SheetEngine::with_bundled_fonts();
    e.load(wb, "t.xlsx").unwrap();
    run(
        &mut e,
        json!({ "cmd": "insertChart", "sheet": 0, "kind": kind,
            "range": { "r0": 0, "c0": 0, "r1": 3, "c1": 1 } }),
    );
    // As it is in a file, where the width of the gridlines and the colours of the series, still
    // automatic in a new chart, are written.
    saved(&mut e).0
}

fn patch(elements: &Value) -> Value {
    json!({ "cmd": "chartDesign", "sheet": 0, "index": 0, "elements": elements })
}

#[allow(clippy::needless_pass_by_value)]
fn put(e: &mut SheetEngine, elements: Value) {
    run(e, patch(&elements));
}

fn info(e: &mut SheetEngine) -> Value {
    run(e, json!({ "cmd": "charts", "sheet": 0 }))[0]["elements"].clone()
}

fn drawn(e: &mut SheetEngine) -> String {
    e.render_json(&ViewRequest {
        sheet: 0,
        scroll_x: 0.0,
        scroll_y: 0.0,
        width: 1400.0,
        height: 900.0,
    })
    .unwrap()
}

fn saved(e: &mut SheetEngine) -> (SheetEngine, String) {
    let bytes = e.save("xlsx", 0).unwrap();
    let p = Package::read(&bytes, &Limits::default()).unwrap();
    let xml = p.part("/xl/charts/chart1.xml").unwrap().data.clone();
    let mut back = SheetEngine::with_bundled_fonts();
    back.open(&bytes, "t.xlsx").unwrap();
    (back, String::from_utf8(xml).unwrap())
}

fn glow() -> Value {
    json!({ "kind": "glow", "size": 8,
        "color": { "rgb": "000000", "scheme": "accent2", "transparency": 60 } })
}

#[test]
fn a_line_is_dashed_and_glows() {
    let mut e = chart("line");
    let plain = drawn(&mut e);
    put(
        &mut e,
        json!({ "series": [{ "index": 1, "dash": "sysDash", "effect": glow() }],
            "gridlines": { "dash": "lgDashDot" } }),
    );
    let shown = drawn(&mut e);
    assert!(
        shown.contains("blurPath") && shown.contains("dash\":["),
        "{shown}"
    );
    let (mut back, xml) = saved(&mut e);
    assert_eq!(
        xml.matches("<a:prstDash val=\"sysDash\"/><a:round/>")
            .count(),
        1
    );
    assert_eq!(xml.matches("<a:prstDash val=\"lgDashDot\"/>").count(), 1);
    assert_eq!(xml.matches("<a:glow rad=\"101600\">").count(), 1, "{xml}");
    assert_eq!(info(&mut back), info(&mut e));
    assert_eq!(drawn(&mut back), shown);
    let look = &info(&mut back)["series"][1]["look"];
    assert_eq!(look["dash"], "sysDash");
    assert_eq!(look["effects"][0]["color"]["scheme"], "accent2");
    // One step.
    e.undo().unwrap();
    assert_eq!(drawn(&mut e), plain);
    // From the file: changed, and taken away.
    put(
        &mut back,
        json!({ "series": [{ "index": 1, "dash": null, "clearEffect": "glow" }],
            "gridlines": { "dash": "solid" } }),
    );
    let (mut back, xml) = saved(&mut back);
    assert!(
        !xml.contains("prstDash") && !xml.contains("a:glow"),
        "{xml}"
    );
    assert_eq!(drawn(&mut back), plain);
}

#[test]
fn columns_have_shadows_soft_edges_and_bevels() {
    let mut e = chart("column");
    let plain = drawn(&mut e);
    let shadow = json!({ "kind": "shadow", "color": { "rgb": "000000", "transparency": 60 },
        "size": 100, "blur": 4, "angle": 45, "distance": 3 });
    for (patch, tag) in [
        (json!({ "effect": shadow.clone() }), "<a:outerShdw "),
        (
            json!({ "effect": { "kind": "shadow", "inner": true, "size": 100, "blur": 5,
                "color": { "rgb": "000000", "transparency": 50 }, "angle": 225, "distance": 4 } }),
            "<a:innerShdw ",
        ),
        (
            json!({ "effect": { "kind": "softEdge", "size": 5 } }),
            "<a:softEdge ",
        ),
        (json!({ "bevel": "circle" }), "<a:bevelT/>"),
        (json!({ "dash": "dash", "lineWidth": 3 }), "<a:prstDash "),
    ] {
        let mut one = patch.clone();
        one["index"] = json!(0);
        put(&mut e, json!({ "series": [one] }));
        let shown = drawn(&mut e);
        assert_ne!(shown, plain, "{patch}");
        let (mut back, xml) = saved(&mut e);
        assert_eq!(xml.matches(tag).count(), 1, "{tag} {xml}");
        assert_eq!(drawn(&mut back), shown, "{tag}");
        e.undo().unwrap();
        assert_eq!(drawn(&mut e), plain);
    }
    // The chart area and the plot area have them as well.
    put(
        &mut e,
        json!({ "plotArea": { "fill": "#FFEEDD", "effect": shadow } }),
    );
    put(
        &mut e,
        json!({ "chartArea": { "effect": glow(), "bevel": "angle", "dash": "dot", "line": "accent1" } }),
    );
    let (mut back, xml) = saved(&mut e);
    for tag in [
        "<a:glow ",
        "<a:outerShdw ",
        "<a:bevelT prst=\"angle\"/>",
        "<a:prstDash val=\"dot\"/>",
    ] {
        assert_eq!(xml.matches(tag).count(), 1, "{tag} {xml}");
    }
    assert_eq!(drawn(&mut back), drawn(&mut e));
}

#[test]
fn a_shadow_of_the_style_goes_from_one_series_only() {
    let mut e = chart("column");
    put(&mut e, json!({ "shadow": true }));
    put(
        &mut e,
        json!({ "series": [{ "index": 0, "clearEffect": "shadow" }] }),
    );
    let (mut back, xml) = saved(&mut e);
    assert_eq!(xml.matches("<a:outerShdw ").count(), 1, "{xml}");
    assert_eq!(xml.matches("<a:effectLst/>").count(), 1, "{xml}");
    assert_eq!(info(&mut back)["series"][0]["look"]["effects"], json!([]));
    assert_eq!(
        info(&mut back)["series"][1]["look"]["effects"][0]["kind"],
        "shadow"
    );
}

#[test]
fn what_a_chart_cannot_have_is_refused() {
    let mut e = chart("column");
    for one in [
        json!({ "index": 0, "dash": "wavy" }),
        json!({ "index": 0, "bevel": "deep" }),
        json!({ "index": 0, "effect": { "kind": "reflection", "transparency": 50, "size": 35,
            "blur": 0.5, "distance": 0 } }),
    ] {
        let cmd = patch(&json!({ "series": [one] }));
        assert!(e.exec_json(&cmd.to_string()).is_err());
    }
}
