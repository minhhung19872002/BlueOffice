//! A file whose saved results stand opens without a formula engine; the first change must
//! give the same workbook as when the engine was built while opening.

use crate::sheet::{SheetEngine, ViewRequest};
use bo_model::sheet::{CellValue, Workbook};
use serde_json::{json, Value};

/// 30 rows of numbers and formulas that read each other, a total, a styled empty cell with a
/// reader, a name, and a second sheet. One saved result is not what the formula gives: it
/// stays until something it reads changes.
fn file(more: &[(u32, u32, &str)]) -> Vec<u8> {
    let mut e = SheetEngine::new();
    e.new_workbook("Book1.xlsx").unwrap();
    e.rename_sheet(0, "Data").unwrap();
    e.add_sheet(Some("Other")).unwrap();
    e.exec_json(&json!({"cmd": "defineName", "name": "Rate", "refersTo": "Data!$A$2"}).to_string())
        .unwrap();
    let mut cells = Vec::new();
    for r in 0..30u32 {
        cells.push((r, 0, (r * 7 % 11).to_string()));
        cells.push((r, 1, format!("=A{}*2+$A$3", r + 1)));
        cells.push((r, 2, format!("=IF(A{0}>5,B{0},Rate)", r + 1)));
    }
    cells.push((0, 4, "=SUM(B1:B30)".to_owned()));
    cells.push((1, 4, "=E1+SUM(C:C)".to_owned()));
    cells.push((2, 4, "=G1+1".to_owned()));
    cells.extend(more.iter().map(|&(r, c, t)| (r, c, t.to_owned())));
    e.set_inputs(0, &cells).unwrap();
    e.set_inputs(1, &[(0, 0, "=Data!E2*2".to_owned())]).unwrap();
    let bold = json!({"cmd": "format", "sheet": 0, "patch": {"bold": true},
        "range": {"r0": 0, "c0": 6, "r1": 0, "c1": 6}});
    e.exec_json(&bold.to_string()).unwrap();
    let wb = e.wb.as_deref_mut().unwrap();
    wb.sheets[0].cells.get_mut(&(9, 1)).unwrap().value = CellValue::Number(-1234.0);
    bo_xlsx::write_xlsx(wb).unwrap()
}

fn deferred(e: &SheetEngine) -> bool {
    e.wb.as_ref().unwrap().is_deferred()
}

fn look(e: &mut SheetEngine) {
    let req = ViewRequest {
        sheet: 0,
        scroll_x: 0.0,
        scroll_y: 0.0,
        width: 600.0,
        height: 400.0,
    };
    assert_ne!(e.render(&req).unwrap().commands.len(), 0);
    e.info().unwrap();
}

/// Runs a command; `type` stands for typing into cells.
fn run(e: &mut SheetEngine, v: &Value) -> crate::Result<String> {
    if v["cmd"] != "type" {
        return e.exec_json(&v.to_string());
    }
    let cells: Vec<(u32, u32, String)> = serde_json::from_value(v["cells"].clone()).unwrap();
    e.set_inputs(0, &cells).map(|()| String::new())
}

fn differences(a: &Workbook, b: &Workbook) -> Vec<String> {
    let mut out = Vec::new();
    for (x, y) in a.sheets.iter().zip(&b.sheets) {
        let keys: std::collections::BTreeSet<_> = x.cells.keys().chain(y.cells.keys()).collect();
        for k in keys {
            if x.cells.get(k) != y.cells.get(k) {
                out.push(format!(
                    "{} {k:?}: {:?} / {:?}",
                    x.name,
                    x.cells.get(k),
                    y.cells.get(k)
                ));
            }
        }
    }
    out
}

#[test]
fn showing_and_saving_need_no_engine() {
    let bytes = file(&[]);
    let mut e = SheetEngine::new();
    e.open(&bytes, "a.xlsx").unwrap();
    assert!(deferred(&e));
    look(&mut e);
    e.save("xlsx", 0).unwrap();
    assert!(deferred(&e), "looking and saving change nothing");
    let v = |r, c| {
        e.workbook().unwrap().sheets[0]
            .cell(r, c)
            .unwrap()
            .value
            .clone()
    };
    assert_eq!(v(9, 1), CellValue::Number(-1234.0));
}

#[test]
fn a_file_with_something_to_calculate_is_calculated_when_opened() {
    for text in ["=TODAY()", "=OFFSET(A1,1,0)", "=SEQUENCE(3)"] {
        let mut e = SheetEngine::new();
        e.open(&file(&[(0, 8, text)]), "a.xlsx").unwrap();
        assert!(!deferred(&e), "{text}");
    }
}

#[test]
fn the_first_change_gives_what_it_gives_with_an_engine() {
    let bytes = file(&[]);
    let range =
        |r0: u32, c0: u32, r1: u32, c1: u32| json!({"r0": r0, "c0": c0, "r1": r1, "c1": c1});
    let first: Vec<(&str, Value)> = vec![
        ("a number", json!({"cmd": "type", "cells": [[2, 0, "50"]]})),
        (
            "a formula",
            json!({"cmd": "type", "cells": [[5, 1, "=A1+A2"]]}),
        ),
        (
            "the empty cell",
            json!({"cmd": "type", "cells": [[0, 6, "7"]]}),
        ),
        ("clear", json!({"cmd": "type", "cells": [[1, 0, ""]]})),
        (
            "format",
            json!({"cmd": "format", "sheet": 0, "range": range(0, 0, 3, 3),
            "patch": {"bold": true}}),
        ),
        (
            "sort",
            json!({"cmd": "sort", "sheet": 0, "range": range(0, 0, 29, 2),
            "keys": [{"col": 0}]}),
        ),
        (
            "insert",
            json!({"cmd": "shiftCells", "sheet": 0, "range": range(1, 0, 1, 2),
            "down": true, "insert": true}),
        ),
        (
            "delete",
            json!({"cmd": "shiftCells", "sheet": 0, "range": range(4, 0, 6, 2),
            "down": true, "insert": false}),
        ),
        (
            "hide",
            json!({"cmd": "hide", "sheet": 0, "rows": true, "first": 2, "last": 4,
            "hidden": true}),
        ),
        (
            "name",
            json!({"cmd": "defineName", "name": "Rate", "refersTo": "Data!$A$4"}),
        ),
        (
            "audit",
            json!({"cmd": "traceArrows", "sheet": 0, "row": 0, "col": 0,
            "dependents": true, "levels": 2}),
        ),
    ];
    let then = json!({"cmd": "type", "cells": [[1, 0, "3"], [2, 0, "4"]]});
    for (what, cmd) in first {
        let mut a = SheetEngine::new();
        a.open(&bytes, "a.xlsx").unwrap();
        assert!(deferred(&a));
        look(&mut a);
        let mut b = SheetEngine::new();
        b.open(&bytes, "a.xlsx").unwrap();
        b.live.rebuild_from_file(b.wb.as_deref_mut().unwrap());
        for step in [&cmd, &then] {
            let x = run(&mut a, step);
            let y = run(&mut b, step);
            assert_eq!(x.as_ref().ok(), y.as_ref().ok(), "{what}: {x:?} / {y:?}");
            assert!(x.is_ok(), "{what}: {x:?}");
            let d = differences(a.workbook().unwrap(), b.workbook().unwrap());
            assert!(d.is_empty(), "{what}: {d:#?}");
        }
        assert!(!deferred(&a));
        for _ in 0..2 {
            assert_eq!(a.undo().unwrap(), b.undo().unwrap(), "{what}");
            let d = differences(a.workbook().unwrap(), b.workbook().unwrap());
            assert!(d.is_empty(), "{what}, undone: {d:#?}");
        }
    }
}
