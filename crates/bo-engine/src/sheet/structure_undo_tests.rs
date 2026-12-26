//! Inserting and deleting rows / columns: undo and redo give the identical model, and
//! the step holds only what the change removed or rewrote.

use crate::sheet::{SheetEngine, UndoEntry};
use bo_model::sheet::Workbook;
use serde_json::json;

fn model(e: &SheetEngine) -> Workbook {
    e.workbook().unwrap().clone()
}

fn run(e: &mut SheetEngine, v: &serde_json::Value) {
    e.exec_json(&v.to_string())
        .unwrap_or_else(|err| panic!("{v}: {err}"));
}

/// Equal models; tells the first differences.
fn same(a: &Workbook, b: &Workbook, what: &str) {
    for (x, y) in a.sheets.iter().zip(&b.sheets) {
        let keys: std::collections::BTreeSet<_> = x.cells.keys().chain(y.cells.keys()).collect();
        for k in keys {
            assert_eq!(x.cells.get(k), y.cells.get(k), "{what}: {} {k:?}", x.name);
        }
    }
    assert!(a == b, "{what}: outside the cells");
}

/// `Data`: 40 rows of numbers, text and formulas (relative, absolute, `INDIRECT`), a spilled
/// array and an entered one, merge, validation, table; `Other` reads it.
fn engine() -> SheetEngine {
    let mut e = SheetEngine::new();
    e.new_workbook("Book1.xlsx").unwrap();
    e.rename_sheet(0, "Data").unwrap();
    e.add_sheet(Some("Other")).unwrap();
    let mut cells = Vec::new();
    for r in 0..40u32 {
        cells.push((r, 0, (r * 7 % 11).to_string()));
        cells.push((r, 1, format!("t{}", r % 5)));
        cells.push((r, 2, format!("=A{}*2+$A$3", r + 1)));
    }
    cells.push((0, 4, "=SUM(A5:A12)".to_owned()));
    cells.push((30, 4, "=INDIRECT(\"A9\")+C9".to_owned()));
    cells.push((4, 5, "=SEQUENCE(5,2)".to_owned()));
    e.set_inputs(0, &cells).unwrap();
    let other = [
        (0, 0, "=Data!A9".to_owned()),
        (1, 0, "=SUM(Data!A1:A100)".to_owned()),
        (2, 0, "=A1+1".to_owned()),
    ];
    e.set_inputs(1, &other).unwrap();
    run(
        &mut e,
        &json!({"cmd": "defineName", "name": "Vung", "refersTo": "Data!$A$2:$B$20"}),
    );
    run(
        &mut e,
        &json!({"cmd": "merge", "sheet": 0, "range": {"r0": 7, "c0": 8, "r1": 9, "c1": 10}}),
    );
    e
}

// source: SHEET-PERF-002; ECMA-376 Part 1, §18.3.1.40 f
#[test]
fn undo_and_redo_give_the_identical_workbook() {
    for rows in [true, false] {
        for delete in [true, false] {
            for (at, count) in [(0, 1), (2, 1), (5, 3), (8, 2), (38, 5)] {
                let what = format!("rows {rows}, delete {delete}, at {at}, count {count}");
                let mut e = engine();
                let before = model(&e);
                e.structural(0, rows, at, count, delete).unwrap();
                let after = model(&e);
                for _ in 0..2 {
                    assert!(e.undo().unwrap());
                    same(&model(&e), &before, &format!("{what}: undo"));
                    assert!(e.redo().unwrap());
                    same(&model(&e), &after, &format!("{what}: redo"));
                }
            }
        }
    }
}

#[test]
fn several_changes_go_back_one_by_one() {
    let mut e = engine();
    let mut states = vec![model(&e)];
    e.structural(0, true, 3, 2, false).unwrap();
    states.push(model(&e));
    e.set_input(0, 3, 0, "99").unwrap();
    states.push(model(&e));
    e.structural(0, false, 0, 1, true).unwrap();
    states.push(model(&e));
    e.structural(1, true, 0, 1, true).unwrap();
    states.push(model(&e));
    e.structural(0, true, 2, 4, true).unwrap();
    states.push(model(&e));
    for i in (0..states.len() - 1).rev() {
        assert!(e.undo().unwrap());
        same(&model(&e), &states[i], &format!("undo to {i}"));
    }
    for (i, s) in states.iter().enumerate().skip(1) {
        assert!(e.redo().unwrap());
        same(&model(&e), s, &format!("redo to {i}"));
    }
}

#[test]
fn the_step_holds_only_what_changed() {
    let mut e = engine();
    let held = |e: &SheetEngine| match e.undo.last() {
        Some(UndoEntry::Structure(s)) => s.held(),
        _ => panic!("not a structure step"),
    };
    // Nothing removed; only the formulas that read below row 36 are rewritten
    // (C37:C40 and the sum on the other sheet).
    e.structural(0, true, 36, 1, false).unwrap();
    assert_eq!(held(&e), (0, 5));
    // Row 37 is empty now.
    e.structural(0, true, 36, 1, true).unwrap();
    assert_eq!(held(&e), (0, 5));
    // Three cells of one row, and the sum again.
    e.structural(0, true, 39, 1, true).unwrap();
    assert_eq!(held(&e), (3, 1));
}

/// Rows above, inside and at an array formula: its results move with it and fill in again,
/// with nothing left behind (§18.3.1.40 `f/@ref`).
#[test]
fn array_results_follow_inserted_and_deleted_rows() {
    let column = |at: u32, delete: bool| {
        let mut e = SheetEngine::new();
        e.new_workbook("a.xlsx").unwrap();
        e.set_input(0, 3, 5, "above").unwrap();
        e.set_input(0, 4, 5, "=SEQUENCE(4)").unwrap();
        e.set_input(0, 10, 5, "below").unwrap();
        e.structural(0, true, at, 1, delete).unwrap();
        (3..12)
            .map(|r| e.cell(0, r, 5).unwrap().display)
            .collect::<Vec<_>>()
            .join(",")
    };
    assert_eq!(column(0, false), ",above,1,2,3,4,,,below");
    assert_eq!(column(0, true), "1,2,3,4,,,below,,");
    assert_eq!(column(5, false), "above,1,2,3,4,,,,below");
    assert_eq!(column(5, true), "above,1,2,3,4,,below,,");
    assert_eq!(column(4, true), "above,,,,,,below,,");
}

fn cells(range: [u32; 4], down: bool, insert: bool) -> serde_json::Value {
    let [r0, c0, r1, c1] = range;
    json!({"cmd": "shiftCells", "sheet": 0, "down": down, "insert": insert,
           "range": {"r0": r0, "c0": c0, "r1": r1, "c1": c1}})
}

// source: SHEET-PERF-002
#[test]
fn inserted_and_deleted_cells_go_back_and_forth() {
    for down in [true, false] {
        for insert in [true, false] {
            for range in [[2, 0, 2, 0], [0, 1, 3, 2], [8, 0, 9, 2], [6, 2, 6, 6]] {
                let what = format!("{range:?}, down {down}, insert {insert}");
                let mut e = engine();
                run(
                    &mut e,
                    &json!({"cmd": "setNote", "sheet": 0, "row": 12, "col": 1, "text": "n"}),
                );
                let before = model(&e);
                run(&mut e, &cells(range, down, insert));
                assert!(
                    matches!(e.undo.last(), Some(UndoEntry::Structure(_))),
                    "{what}"
                );
                let after = model(&e);
                assert!(before != after, "{what}");
                for _ in 0..2 {
                    assert!(e.undo().unwrap());
                    same(&model(&e), &before, &format!("{what}: undo"));
                    assert!(e.redo().unwrap());
                    same(&model(&e), &after, &format!("{what}: redo"));
                }
            }
        }
    }
}

#[test]
fn a_cell_step_holds_only_what_changed() {
    let mut e = engine();
    // A37 deleted: C37 lost what it read, C38:C40 follow, the sum on the other sheet shrinks.
    run(&mut e, &cells([36, 0, 36, 0], true, false));
    match e.undo.last() {
        Some(UndoEntry::Structure(s)) => assert_eq!(s.held(), (1, 5)),
        _ => panic!("not a structure step"),
    }
}

/// An array formula entered over B1:B3: deleting the row of the formula, or any other row of
/// it alone, is refused and changes nothing; all of it can go.
#[test]
fn rows_of_an_entered_array_go_together() {
    let mut e = SheetEngine::new();
    e.new_workbook("a.xlsx").unwrap();
    for r in 0..3 {
        e.set_input(0, r, 0, &(r + 1).to_string()).unwrap();
    }
    let wb = e.wb.as_deref_mut().unwrap();
    for r in 0..3u32 {
        let mut cell =
            bo_model::sheet::Cell::new(bo_model::sheet::CellValue::Number(f64::from(r + 1) * 2.0));
        if r == 0 {
            cell.formula = Some(
                bo_model::sheet::Formula {
                    kind: bo_model::sheet::FormulaKind::Array {
                        range: "B1:B3".into(),
                    },
                    ..bo_model::sheet::Formula::normal("A1:A3*2")
                }
                .into(),
            );
        }
        wb.sheets[0].cells.insert((r, 1), cell);
    }
    let before = model(&e);
    let steps = e.undo.len();
    for (at, count, delete) in [(0, 1, true), (1, 1, true), (1, 1, false)] {
        let err = e.structural(0, true, at, count, delete).unwrap_err();
        assert!(err.to_string().contains(crate::sheet::ARRAY_PART), "{err}");
    }
    let err = e.exec_json(&cells([0, 1, 0, 1], true, false).to_string());
    assert!(err
        .unwrap_err()
        .to_string()
        .contains(crate::sheet::ARRAY_PART));
    same(&model(&e), &before, "refused");
    assert_eq!(e.undo.len(), steps);
    e.structural(0, true, 0, 3, true).unwrap();
    assert_eq!(e.cell(0, 0, 1).unwrap().display, "");
    assert!(e.undo().unwrap());
    same(&model(&e), &before, "undo");
}
