//! Columns widen by themselves for typed numbers (ECMA-376 Part 1, §18.3.1.13 `bestFit`):
//! only when their width was never set by hand, and only ever wider.
#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use serde_json::{json, Value};

fn engine() -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("w.xlsx").unwrap();
    e
}

fn run(e: &mut SheetEngine, cmd: &Value) {
    e.exec_json(&cmd.to_string()).unwrap();
}

/// Width in characters stored for column `c`, and its `bestFit`.
fn width(e: &SheetEngine, c: u32) -> Option<(f64, bool)> {
    let i = e.workbook().unwrap().sheets[0].col_info(c)?;
    Some((i.width?, i.best_fit))
}

#[test]
fn a_long_number_widens_a_default_column() {
    let mut e = engine();
    e.set_input(0, 0, 0, "12345678").unwrap();
    assert_eq!(width(&e, 0), None, "it fits");
    e.set_input(0, 0, 0, "12345678901").unwrap();
    let (w, best) = width(&e, 0).unwrap();
    assert!(best && w > 10.5 && w < 14.0, "{w}");
    // Longer ones are drawn in scientific notation; shorter ones never narrow the column.
    e.set_input(0, 1, 0, "123456789012345").unwrap();
    let (sci, _) = width(&e, 0).unwrap();
    assert!((w..14.0).contains(&sci), "{sci}");
    e.set_input(0, 0, 0, "1").unwrap();
    assert_eq!(width(&e, 0).unwrap().0, sci);
    // One undo step for the entry and its width.
    let mut e = engine();
    e.set_input(0, 0, 0, "7").unwrap();
    let before = e.workbook().unwrap().clone();
    e.set_input(0, 0, 0, "12345678901").unwrap();
    let after = e.workbook().unwrap().clone();
    assert!(e.undo().unwrap());
    assert_eq!(e.workbook().unwrap(), &before);
    assert!(e.redo().unwrap());
    assert_eq!(e.workbook().unwrap(), &after);
    // Saved and opened again, the column still follows its numbers.
    let bytes = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::with_bundled_fonts();
    back.open(&bytes, "w.xlsx").unwrap();
    let (w, best) = width(&back, 0).unwrap();
    assert!(best);
    run(
        &mut back,
        &json!({ "cmd": "format", "sheet": 0, "range": { "r0": 0, "c0": 0, "r1": 0, "c1": 0 },
            "patch": { "numFmt": "#,##0.00" } }),
    );
    back.set_input(0, 0, 0, "12345678902").unwrap();
    assert!(width(&back, 0).unwrap().0 > w);
}

#[test]
fn formats_that_would_show_hashes_widen_too() {
    let mut e = engine();
    // A long date format in a default column.
    run(
        &mut e,
        &json!({ "cmd": "format", "sheet": 0, "range": { "r0": 0, "c0": 1, "r1": 5, "c1": 1 },
            "patch": { "numFmt": "dddd, d mmmm yyyy" } }),
    );
    e.set_input(0, 0, 1, "45000").unwrap();
    assert!(width(&e, 1).unwrap().1);
    // The same entry in several cells (Ctrl+Enter).
    let mut e = engine();
    let cells: Vec<(u32, u32, String)> = (0..3).map(|c| (0, c, "9876543210".to_owned())).collect();
    e.set_inputs(0, &cells).unwrap();
    assert!((0..3).all(|c| width(&e, c).is_some()));
}

#[test]
fn text_decimals_formulas_and_set_widths_stay() {
    let mut e = engine();
    e.set_input(0, 0, 0, "a text longer than its column")
        .unwrap();
    e.set_input(0, 1, 0, "3,14159265358979").unwrap();
    e.set_input(0, 2, 0, "=12345678901*1").unwrap();
    e.set_input(0, 3, 0, "'12345678901").unwrap();
    assert_eq!(width(&e, 0), None);
    // Set by hand, and in a merged range.
    run(
        &mut e,
        &json!({ "cmd": "resize", "sheet": 0, "rows": false, "first": 1, "last": 1, "size": 40.0 }),
    );
    let set = width(&e, 1).unwrap();
    e.set_input(0, 0, 1, "12345678901").unwrap();
    assert_eq!(width(&e, 1), Some(set));
    run(
        &mut e,
        &json!({ "cmd": "merge", "sheet": 0, "range": { "r0": 0, "c0": 2, "r1": 0, "c1": 3 } }),
    );
    e.set_input(0, 0, 2, "12345678901234").unwrap();
    assert_eq!(width(&e, 2), None);
}
