//! What the contextual tabs of BlueSheet send: report filter pages, partial field options,
//! options of a report, the alternative text of a chart.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use bo_model::sheet::{Cell, CellValue, Workbook};
use serde_json::{json, Value};

fn run(e: &mut SheetEngine, v: &Value) -> bo_engine::Result<Value> {
    e.exec_json(&v.to_string())
        .map(|s| serde_json::from_str(&s).unwrap_or(Value::Null))
}

fn data() -> SheetEngine {
    let mut wb = Workbook::new();
    let ws = &mut wb.sheets[0];
    let t = |s: &str| CellValue::Text(s.into());
    let rows = [
        [t("Area"), t("Kind"), t("Qty")],
        [t("East"), t("Big"), CellValue::Number(1.0)],
        [t("East"), t("Small"), CellValue::Number(2.0)],
        [t("A/B"), t("Big"), CellValue::Number(4.0)],
    ];
    for (r, row) in (0u32..).zip(rows) {
        for (c, v) in (0u32..).zip(row) {
            ws.set_cell(r, c, Cell::new(v));
        }
    }
    let mut e = SheetEngine::with_bundled_fonts();
    e.load(wb, "t.xlsx").unwrap();
    e
}

fn report(rows: &[u32], filters: &[u32]) -> SheetEngine {
    let mut e = data();
    let filters: Vec<Value> = filters.iter().map(|f| json!({ "field": f })).collect();
    run(
        &mut e,
        &json!({ "cmd": "pivotCreate", "sheet": 0,
            "range": { "r0": 0, "c0": 0, "r1": 0, "c1": 0 },
            "rows": rows, "filters": filters, "values": [{ "field": 2, "function": "sum" }] }),
    )
    .unwrap();
    e
}

fn info(e: &mut SheetEngine, sheet: usize) -> Value {
    run(e, &json!({ "cmd": "pivots", "sheet": sheet })).unwrap()[0].clone()
}

fn names(e: &mut SheetEngine) -> Vec<String> {
    let info = e.info().unwrap();
    info.sheets.iter().map(|s| s.name.clone()).collect()
}

#[test]
fn every_item_of_a_report_filter_gets_a_sheet() {
    let mut e = report(&[1], &[0]);
    let before = names(&mut e);
    let cmd = json!({ "cmd": "pivotShowPages", "sheet": 1, "index": 0, "field": 0 });
    assert_eq!(run(&mut e, &cmd).unwrap()["sheets"], 2);
    let after = names(&mut e);
    // Before the report, in the order of the items.
    assert_eq!(after.len(), 4, "{after:?}");
    assert_eq!(after[0], before[0]);
    assert_eq!(after[3], before[1]);
    let mut pages = after[1..3].to_vec();
    pages.sort();
    assert_eq!(pages, ["A_B", "East"]);
    let east = after.iter().position(|n| n == "East").unwrap();
    let p = info(&mut e, east);
    assert_eq!(p["filters"][0]["items"].as_array().unwrap().len(), 1, "{p}");
    assert_ne!(p["name"], info(&mut e, 3)["name"]);
    let bytes = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::with_bundled_fonts();
    back.open(&bytes, "t.xlsx").unwrap();
    assert_eq!(names(&mut back), after);
    assert_eq!(info(&mut back, east)["filters"], p["filters"]);
    // One step.
    e.undo().unwrap();
    assert_eq!(names(&mut e), before);
    // A field that is no report filter has no pages.
    let row = json!({ "cmd": "pivotShowPages", "sheet": 1, "index": 0, "field": 1 });
    assert!(run(&mut e, &row).is_err());
}

#[test]
fn a_field_keeps_the_options_an_update_does_not_name() {
    let mut e = report(&[0, 1], &[]);
    let mut update = |options: Value| {
        run(
            &mut e,
            &json!({ "cmd": "pivotUpdate", "sheet": 1, "index": 0, "rows": [0, 1], "cols": [],
                "values": [{ "field": 2, "function": "sum" }], "filters": [],
                "fieldOptions": [options] }),
        )
        .unwrap();
        info(&mut e, 1)["fieldOptions"][0].clone()
    };
    let set = update(json!({ "field": 0, "sort": "descending", "hidden": [1], "blankRow": true }));
    assert_eq!(set["sort"], "descending");
    let now = update(json!({ "field": 0, "subtotal": false }));
    assert_eq!(now["subtotal"], false);
    for key in ["sort", "hidden", "blankRow"] {
        assert_eq!(now[key], set[key], "{key}");
    }
    let shown = update(json!({ "field": 0, "hidden": [] }));
    assert_eq!(shown["hidden"], json!([]));
    assert_eq!(shown["sort"], "descending");
}

#[test]
fn the_name_and_the_options_of_a_report_are_saved() {
    let mut e = report(&[0, 1], &[]);
    let mut options = info(&mut e, 1)["options"].clone();
    options["showDrill"] = json!(false);
    options["showHeaders"] = json!(false);
    options["missingCaption"] = json!("-");
    options["altText"] = json!("Sales");
    let cmd = json!({ "cmd": "pivotUpdate", "sheet": 1, "index": 0, "rows": [0, 1], "cols": [],
        "values": [{ "field": 2, "function": "sum" }], "filters": [],
        "name": "Areas", "options": options });
    run(&mut e, &cmd).unwrap();
    let bytes = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::with_bundled_fonts();
    back.open(&bytes, "t.xlsx").unwrap();
    let p = info(&mut back, 1);
    assert_eq!(p["name"], "Areas");
    assert_eq!(p["options"], options);
}

#[test]
fn a_chart_has_an_alternative_text() {
    let mut e = data();
    run(
        &mut e,
        &json!({ "cmd": "insertChart", "sheet": 0, "kind": "column",
            "range": { "r0": 0, "c0": 1, "r1": 3, "c1": 2 } }),
    )
    .unwrap();
    let descr = |e: &mut SheetEngine| {
        run(e, &json!({ "cmd": "charts", "sheet": 0 })).unwrap()[0]["descr"].clone()
    };
    let set = |e: &mut SheetEngine, d: &str| {
        run(
            e,
            &json!({ "cmd": "chartAltText", "sheet": 0, "index": 0, "descr": d }),
        )
        .unwrap();
        let bytes = e.save("xlsx", 0).unwrap();
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&bytes, "t.xlsx").unwrap();
        back
    };
    // A new chart, then one that is in a file.
    let mut back = set(&mut e, "Two \"kinds\" & more");
    assert_eq!(descr(&mut back), "Two \"kinds\" & more");
    let mut again = set(&mut back, "Other");
    assert_eq!(descr(&mut again), "Other");
    back.undo().unwrap();
    assert_eq!(descr(&mut back), "Two \"kinds\" & more");
    let mut none = set(&mut again, "");
    assert_eq!(descr(&mut none), Value::Null);
}

#[test]
fn reports_recommended_within_a_report_use_its_source() {
    let mut e = report(&[0], &[]);
    let at = info(&mut e, 1)["location"].clone();
    let r = run(
        &mut e,
        &json!({ "cmd": "recommendPivots", "sheet": 1, "range": at }),
    )
    .unwrap();
    assert_eq!(r["sheet"], 0, "{r}");
    assert_eq!(r["range"], json!({ "r0": 0, "c0": 0, "r1": 3, "c1": 2 }));
    assert_eq!(r["fields"], json!(["Area", "Kind", "Qty"]));
}
