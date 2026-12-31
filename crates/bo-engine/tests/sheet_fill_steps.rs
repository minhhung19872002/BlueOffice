//! Filling keeps only the cells of the filled range for undo: undo, redo and later edits give
//! what a workbook opened with the same cells gives.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use bo_model::sheet::{Cell, CellValue, Workbook};
use serde_json::{json, Value};

fn run(e: &mut SheetEngine, cmd: &Value) -> Value {
    serde_json::from_str(&e.exec_json(&cmd.to_string()).unwrap()).unwrap()
}

/// Formula, or value, of every cell with its result, first as it stands, then calculated anew.
fn cells(e: &SheetEngine) -> Vec<((u32, u32), Option<String>, CellValue)> {
    let list = |wb: &Workbook| {
        (wb.sheets[0].cells.iter())
            .map(|(k, c)| {
                let text = c.formula.as_ref().map(|f| f.text.clone());
                (*k, text, c.value.clone())
            })
            .collect::<Vec<_>>()
    };
    let now = list(e.workbook().unwrap());
    let mut again = SheetEngine::new();
    let bytes = bo_xlsx::write_xlsx(e.workbook().unwrap()).unwrap();
    again.open(&bytes, "a.xlsx").unwrap();
    again.recalculate().unwrap();
    assert_eq!(now, list(again.workbook().unwrap()), "calculated anew");
    now
}

fn fills(rows: u32) {
    let mut wb = Workbook::new();
    let ws = &mut wb.sheets[0];
    for r in 0..rows {
        let v = CellValue::Number(f64::from(r % 7 + 1));
        ws.cells.insert((r, 0), Cell::new(v));
    }
    // Every copy reads A1 and the whole column, some cells of its own, and the copy above.
    for (c, text) in [
        (2, "A2*$A$1+SUM(A:A)"),
        (3, "SUM(A$1:A2)-COUNT(A2:A200)"),
        (4, "C1+C2"),
        (5, "SUM($A$1:$A$3)"),
    ] {
        ws.cells
            .insert((1, c), Cell::new(CellValue::Empty).with_formula(text));
    }
    // A cell in the way, and a reader of the filled cells.
    ws.cells.insert((5, 3), Cell::new(CellValue::Number(3.0)));
    let sums = Cell::new(CellValue::Empty).with_formula("SUM(C:F)");
    ws.cells.insert((0, 7), sums);
    let mut e = SheetEngine::new();
    e.open(&bo_xlsx::write_xlsx(&wb).unwrap(), "a.xlsx")
        .unwrap();
    e.recalculate().unwrap();

    let area = |r0: u32, r1: u32| json!({ "r0": r0, "c0": 2, "r1": r1, "c1": 5 });
    let steps = [
        json!({ "cmd": "fillDir", "sheet": 0, "range": area(1, rows - 1), "dir": "down" }),
        // Over the first copies, from other formulas.
        json!({ "cmd": "autofill", "sheet": 0, "source": area(1, 2), "target": area(1, rows - 3) }),
        json!({ "cmd": "fillDir", "sheet": 0, "range": area(3, 9), "dir": "right" }),
        json!({ "cmd": "fillSeries", "sheet": 0, "range": area(4, 8), "columns": true,
                "kind": "linear", "step": 2.0 }),
    ];
    let mut states = vec![cells(&e)];
    for step in &steps {
        run(&mut e, step);
        states.push(cells(&e));
    }
    let text = |row: u32, col: u32| {
        let filled = &states[1];
        let at = filled.iter().find(|(k, ..)| *k == (row, col)).unwrap();
        at.1.clone().unwrap()
    };
    assert_eq!(text(rows - 1, 2), format!("A{rows}*$A$1+SUM(A:A)"));
    assert_eq!(text(rows - 1, 5), "SUM($A$1:$A$3)");
    for _ in 0..2 {
        for state in states.iter().rev().skip(1) {
            assert!(e.undo().unwrap());
            assert_eq!(&cells(&e), state);
        }
        for state in states.iter().skip(1) {
            assert!(e.redo().unwrap());
            assert_eq!(&cells(&e), state);
        }
    }
    // The formulas follow their cells after all that.
    e.set_input(0, 0, 0, "50").unwrap();
    cells(&e);
}

#[test]
fn fills_are_undone_exactly() {
    fills(40);
}

/// Enough formulas for several threads.
#[test]
fn large_fills_are_undone_exactly() {
    fills(700);
}
