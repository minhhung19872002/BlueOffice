//! Expanding and collapsing pivot items through the command bridge (ECMA-376 Part 1,
//! §18.10.1.45 `item/@sd`), and what the editor learns about the + / − buttons.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use bo_model::sheet::{Cell, CellValue, Workbook};
use serde_json::{json, Value};

fn run(e: &mut SheetEngine, v: &Value) -> bo_engine::Result<Value> {
    e.exec_json(&v.to_string())
        .map(|s| serde_json::from_str(&s).unwrap_or(Value::Null))
}

fn report() -> SheetEngine {
    let mut wb = Workbook::new();
    let ws = &mut wb.sheets[0];
    let t = |s: &str| CellValue::Text(s.into());
    let rows = [
        [t("Area"), t("Kind"), t("Qty")],
        [t("East"), t("Big"), CellValue::Number(1.0)],
        [t("East"), t("Small"), CellValue::Number(2.0)],
        [t("West"), t("Big"), CellValue::Number(4.0)],
    ];
    for (r, row) in (0u32..).zip(rows) {
        for (c, v) in (0u32..).zip(row) {
            ws.set_cell(r, c, Cell::new(v));
        }
    }
    let mut e = SheetEngine::with_bundled_fonts();
    e.load(wb, "t.xlsx").unwrap();
    run(
        &mut e,
        &json!({ "cmd": "pivotCreate", "sheet": 0,
            "range": { "r0": 0, "c0": 0, "r1": 0, "c1": 0 },
            "rows": [0, 1], "values": [{ "field": 2, "function": "sum" }] }),
    )
    .unwrap();
    e
}

fn info(e: &mut SheetEngine) -> Value {
    run(e, &json!({ "cmd": "pivots", "sheet": 1 })).unwrap()[0].clone()
}

#[test]
fn an_item_is_collapsed_and_the_step_can_be_undone() {
    let mut e = report();
    let before = info(&mut e);
    let buttons = before["drill"].as_array().unwrap().clone();
    assert_eq!(buttons.len(), 2, "{before}");
    let (row, col) = (&buttons[0][0], &buttons[0][1]);
    assert!((buttons[0][2].as_f64().unwrap() - 4.2).abs() < 1e-9);
    run(
        &mut e,
        &json!({ "cmd": "pivotDrill", "sheet": 1, "row": row, "col": col }),
    )
    .unwrap();
    let after = info(&mut e);
    assert_eq!(after["fieldOptions"][0]["collapsed"], json!([0]));
    assert_ne!(after["location"], before["location"]);
    // The settings of a report change without a word about its items: they stay collapsed.
    run(
        &mut e,
        &json!({ "cmd": "pivotUpdate", "sheet": 1, "index": 0, "rows": [0, 1], "cols": [],
            "values": [{ "field": 2, "function": "count" }], "filters": [],
            "fieldOptions": [{ "field": 0, "blankRow": true }] }),
    )
    .unwrap();
    assert_eq!(info(&mut e)["fieldOptions"][0]["collapsed"], json!([0]));
    e.undo().unwrap();
    e.undo().unwrap();
    let back = info(&mut e);
    assert_eq!(back["location"], before["location"]);
    assert_eq!(back["fieldOptions"][0]["collapsed"], json!([]));
}

#[test]
fn a_whole_field_is_collapsed_from_any_cell_of_the_report() {
    let mut e = report();
    let at = info(&mut e)["location"].clone();
    let cmd = |field: u32| {
        json!({ "cmd": "pivotDrill", "sheet": 1, "row": at["r1"], "col": at["c1"],
            "field": field, "state": "collapse" })
    };
    run(&mut e, &cmd(0)).unwrap();
    // The headings, two items and the total.
    let now = info(&mut e)["location"].clone();
    let rows = |v: &Value| v["r1"].as_u64().unwrap() - v["r0"].as_u64().unwrap() + 1;
    assert_eq!(rows(&now), 4);
    // Nothing is below the innermost field, and no report is there.
    assert!(run(&mut e, &cmd(1)).is_err());
    let away = json!({ "cmd": "pivotDrill", "sheet": 1, "row": 50, "col": 9 });
    assert!(run(&mut e, &away).is_err());
}

/// The page layout view has the buttons of the screen; a printed page only when asked for.
#[test]
fn page_layout_view_has_the_buttons() {
    let mut e = report();
    let mut drawn = |options: Value, layout: bool| {
        run(
            &mut e,
            &json!({ "cmd": "pivotUpdate", "sheet": 1, "index": 0, "rows": [0, 1], "cols": [],
                "values": [{ "field": 2, "function": "sum" }], "filters": [],
                "options": options }),
        )
        .unwrap();
        let ask = json!({ "cmd": "printPreview", "sheet": 1, "page": 0, "layout": layout });
        let page = run(&mut e, &ask).unwrap();
        page["page"]["commands"].as_array().unwrap().len()
    };
    let (on, off) = (json!({ "showDrill": true }), json!({ "showDrill": false }));
    assert!(drawn(on.clone(), true) > drawn(off.clone(), true));
    assert_eq!(drawn(on, false), drawn(off, false));
}
