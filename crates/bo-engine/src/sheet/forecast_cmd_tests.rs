//! Forecast Sheet: layout of the new sheet and values checked against a linear series, whose
//! forecast is the line itself.

use crate::sheet::SheetEngine;
use bo_model::sheet::CellValue;
use serde_json::{json, Value};

#[allow(clippy::needless_pass_by_value)]
fn run(e: &mut SheetEngine, v: Value) -> Value {
    serde_json::from_str(&e.exec_json(&v.to_string()).unwrap()).unwrap()
}

/// Header, then `times` with 10, 12, 14, …
fn engine(times: &[&str]) -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("Book1.xlsx").unwrap();
    e.exec_json(r#"{"cmd":"setLocale","locale":"en-US"}"#).ok();
    e.set_input(0, 0, 0, "When").unwrap();
    e.set_input(0, 0, 1, "Sales").unwrap();
    for (i, t) in times.iter().enumerate() {
        let r = i as u32 + 1;
        e.set_input(0, r, 0, t).unwrap();
        e.set_input(0, r, 1, &(10 + 2 * i).to_string()).unwrap();
    }
    e
}

fn num(e: &SheetEngine, sheet: usize, r: u32, c: u32) -> Option<f64> {
    match e.workbook().unwrap().sheets[sheet].cell(r, c)?.value {
        CellValue::Number(n) => Some(n),
        _ => None,
    }
}

const ALL: &str = r#"{"r0":0,"c0":0,"r1":8,"c1":1}"#;

fn all() -> Value {
    serde_json::from_str(ALL).unwrap()
}

#[test]
fn a_linear_series_goes_on_and_the_sheet_is_one_undo_step() {
    let mut e = engine(&["1", "2", "3", "4", "5", "6", "7", "8"]);
    let info = run(
        &mut e,
        json!({ "cmd": "forecastInfo", "sheet": 0, "range": all() }),
    );
    assert_eq!((&info["first"], &info["last"]), (&json!(1.0), &json!(8.0)));
    // A quarter of 8 points is 2: three points at least.
    assert_eq!(info["end"], json!(11.0));
    assert_eq!(info["values"], json!("Sales"));
    let v = run(
        &mut e,
        json!({ "cmd": "forecastSheet", "sheet": 0, "range": all(), "end": 10.0,
                "confidence": 95.0, "statistics": true, "texts": { "sheet": "Forecast" } }),
    );
    assert_eq!(v, json!({ "sheet": 0, "name": "Forecast", "rows": 10 }));
    let wb = e.workbook().unwrap();
    assert_eq!(wb.sheets.len(), 2);
    assert_eq!(wb.sheets[1].name, "Sheet1");
    assert_eq!(wb.sheets[0].tables.len(), 2);
    assert_eq!(wb.sheets[0].charts.len(), 1);
    assert_eq!(wb.sheets[0].charts[0].plots[0].series.len(), 4);
    let axis = wb.sheets[0].charts[0].plots[0].series[0].cat_ref.clone();
    assert!(axis.is_some_and(|a| a.ends_with("$A$2:$A$11")));
    // Row 9 (index 8) is the last known point: every line starts there.
    for c in 1..5 {
        assert_eq!(num(&e, 0, 8, c), Some(24.0));
    }
    assert_eq!(num(&e, 0, 9, 1), None);
    // 10 + 2·8 = 26 and 28; no error, so the bounds are close.
    for (r, want) in [(9, 26.0), (10, 28.0)] {
        for c in 2..5 {
            let got = num(&e, 0, r, c).unwrap();
            assert!((got - want).abs() < 0.2, "{r},{c}: {got}");
        }
        assert!(num(&e, 0, r, 3) <= num(&e, 0, r, 2));
        assert!(num(&e, 0, r, 4) >= num(&e, 0, r, 2));
    }
    // The statistics are numbers; the file opens again with the chart and both tables.
    assert!((1..8).all(|r| num(&e, 0, r, 7).is_some()));
    let bytes = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::with_bundled_fonts();
    back.open(&bytes, "x.xlsx").unwrap();
    let ws = &back.workbook().unwrap().sheets[0];
    assert_eq!((ws.tables.len(), ws.charts.len()), (2, 1));
    assert!(e.undo().unwrap());
    assert_eq!(e.workbook().unwrap().sheets.len(), 1);
}

#[test]
fn months_step_by_the_calendar_and_an_earlier_start_overlaps_the_history() {
    let dates = [
        "2025-01-31",
        "2025-02-28",
        "2025-03-31",
        "2025-04-30",
        "2025-05-31",
        "2025-06-30",
        "2025-07-31",
        "2025-08-31",
    ];
    let mut e = engine(&dates);
    let v = run(
        &mut e,
        json!({ "cmd": "forecastSheet", "sheet": 0, "range": all(), "start": 45838.0 }),
    );
    // Known up to 2025-06-30 (45838); default end three months after August.
    assert_eq!(v["rows"], json!(11));
    // 2025-09-30, 10-31, 11-30.
    assert_eq!(
        [9, 10, 11].map(|r| num(&e, 0, r, 0).unwrap()),
        [45930.0, 45961.0, 45991.0]
    );
    // July keeps its value beside the forecast (22).
    assert_eq!(num(&e, 0, 7, 1), Some(22.0));
    assert!((num(&e, 0, 7, 2).unwrap() - 22.0).abs() < 0.2);
    assert!((num(&e, 0, 11, 2).unwrap() - 30.0).abs() < 0.4);
    // No bounds without a confidence level.
    assert_eq!(num(&e, 0, 11, 3), None);
}

#[test]
fn data_without_a_timeline_is_refused() {
    let mut e = engine(&["1", "2", "2.5", "4.2", "x", "6", "7", "8"]);
    let err = e
        .exec_json(&json!({ "cmd": "forecastInfo", "sheet": 0, "range": all() }).to_string())
        .unwrap_err();
    assert!(err.to_string().contains("forecastData"));
}
