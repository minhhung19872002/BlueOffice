//! Copy, cut and paste of cells as measured on the reference through its object model: what
//! moved cells and swapped rows and columns do to formulas, names, rules, charts and tables.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use bo_model::sheet::{CellRange, CellRef, CellValue};
use serde_json::{json, Value};

fn run(e: &mut SheetEngine, c: &Value) -> Value {
    let out = e
        .exec_json(&c.to_string())
        .unwrap_or_else(|m| panic!("{c}: {m}"));
    serde_json::from_str(&out).unwrap_or(Value::Null)
}

fn rng(a1: &str) -> Value {
    let r = CellRange::parse(a1).unwrap();
    json!({ "r0": r.first.row, "c0": r.first.col, "r1": r.last.row, "c1": r.last.col })
}

/// A workbook with two sheets, `Sheet1` and `T`.
fn book(cells: &[(&str, &str)]) -> SheetEngine {
    let mut e = SheetEngine::new();
    e.new_workbook("a.xlsx").unwrap();
    e.add_sheet(Some("T")).unwrap();
    put(&mut e, 0, cells);
    e
}

fn put(e: &mut SheetEngine, sheet: usize, cells: &[(&str, &str)]) {
    let list: Vec<(u32, u32, String)> = cells
        .iter()
        .map(|(a, v)| {
            let c = CellRef::parse(a).unwrap();
            (c.row, c.col, (*v).to_owned())
        })
        .collect();
    e.set_inputs(sheet, &list).unwrap();
}

fn copy(e: &mut SheetEngine, sheet: usize, range: &str, cut: bool) -> Value {
    run(
        e,
        &json!({ "cmd": "copy", "sheet": sheet, "range": rng(range), "cut": cut }),
    )
}

fn paste(e: &mut SheetEngine, sheet: usize, at: &str, more: &Value) -> Value {
    let r = CellRange::parse(at).unwrap();
    let mut c = json!({ "cmd": "paste", "sheet": sheet, "row": r.first.row, "col": r.first.col,
        "range": rng(at) });
    for (k, v) in more.as_object().unwrap() {
        c[k] = v.clone();
    }
    run(e, &c)
}

fn input(e: &SheetEngine, sheet: usize, a1: &str) -> String {
    let c = CellRef::parse(a1).unwrap();
    e.cell(sheet, c.row, c.col)
        .map(|c| c.input)
        .unwrap_or_default()
}

fn number(e: &SheetEngine, sheet: usize, a1: &str) -> Option<f64> {
    match e.workbook().unwrap().sheets[sheet].cell_a1(a1)?.value {
        CellValue::Number(n) => Some(n),
        _ => None,
    }
}

#[test]
fn cut_cells_read_on_another_sheet_what_they_read() {
    let mut e = book(&[
        ("A1", "3"),
        ("A2", "=A1*2"),
        ("A3", "=$A$1+A2+H1"),
        ("A4", "=SUM(A1:A2)"),
        ("H1", "100"),
        ("F1", "=A1"),
        ("F2", "=SUM(A1:A9)"),
    ]);
    put(&mut e, 1, &[("J1", "=Sheet1!A2"), ("J2", "=C3+1")]);
    copy(&mut e, 0, "A1:A4", true);
    paste(&mut e, 1, "C3", &json!({}));
    assert_eq!(input(&e, 1, "C4"), "=C3*2");
    assert_eq!(input(&e, 1, "C5"), "=$C$3+C4+Sheet1!H1");
    assert_eq!(input(&e, 1, "C6"), "=SUM(C3:C4)");
    assert_eq!(number(&e, 1, "C4"), Some(6.0));
    assert_eq!(number(&e, 1, "C5"), Some(109.0));
    assert_eq!(number(&e, 1, "C6"), Some(9.0));
    // Formulas elsewhere follow; what was written over is gone.
    assert_eq!(input(&e, 0, "F1"), "=T!C3");
    assert_eq!(input(&e, 0, "F2"), "=SUM(A5:A9)");
    assert_eq!(input(&e, 1, "J1"), "=T!C4");
    assert_eq!(number(&e, 1, "J1"), Some(6.0));
    assert_eq!(input(&e, 1, "J2"), "=#REF!+1");
    // One step back.
    e.undo().unwrap();
    assert_eq!(input(&e, 0, "A2"), "=A1*2");
    assert_eq!(input(&e, 0, "F1"), "=A1");
    assert_eq!(input(&e, 1, "J2"), "=C3+1");
    assert_eq!(input(&e, 1, "C4"), "");
    assert_eq!(number(&e, 0, "F2"), Some(3.0 + 6.0 + 109.0 + 9.0));
}

#[test]
fn moved_ends_make_ranges_longer_and_shorter() {
    let mut e = book(&[("A1", "1"), ("A9", "9"), ("C1", "=SUM(A1:A9)")]);
    copy(&mut e, 0, "A9", true);
    paste(&mut e, 0, "A12", &json!({}));
    assert_eq!(input(&e, 0, "C1"), "=SUM(A1:A12)");
    assert_eq!(number(&e, 0, "C1"), Some(10.0));
    copy(&mut e, 0, "A12", true);
    paste(&mut e, 0, "A5", &json!({}));
    assert_eq!(input(&e, 0, "C1"), "=SUM(A1:A11)");
    // Dropped on the only cell a formula reads.
    put(&mut e, 0, &[("D1", "=A1")]);
    copy(&mut e, 0, "A5", true);
    paste(&mut e, 0, "A1", &json!({}));
    assert_eq!(input(&e, 0, "D1"), "=#REF!");
}

#[test]
fn swapped_rows_and_columns_keep_reading_their_neighbours() {
    let mut e = book(&[
        ("A1", "h"),
        ("A2", "3"),
        ("A3", "=A2*2"),
        ("A4", "=$A$2+A3"),
        ("A5", "=SUM($A$2:A4)"),
        ("B2", "=A2+T!A1+$H$9"),
    ]);
    copy(&mut e, 0, "A1:B5", false);
    paste(&mut e, 0, "D10", &json!({ "transpose": true }));
    assert_eq!(input(&e, 0, "F10"), "=E10*2");
    assert_eq!(input(&e, 0, "G10"), "=$E$10+F10");
    assert_eq!(input(&e, 0, "H10"), "=SUM($E$10:G10)");
    assert_eq!(input(&e, 0, "E11"), "=E10+T!A1+$H$9");
    assert_eq!(number(&e, 0, "H10"), Some(18.0));
    e.undo().unwrap();
    assert_eq!(input(&e, 0, "F10"), "");
}

#[test]
fn rules_charts_and_tables_follow_cut_cells() {
    let mut e = book(&[
        ("A1", "Name"),
        ("B1", "Value"),
        ("A2", "a"),
        ("B2", "1"),
        ("A3", "b"),
        ("B3", "2"),
    ]);
    run(
        &mut e,
        &json!({ "cmd": "createTable", "sheet": 0, "range": rng("A1:B3") }),
    );
    run(
        &mut e,
        &json!({ "cmd": "insertChart", "sheet": 0, "range": rng("A1:B3"), "kind": "column" }),
    );
    // One rule on the cells, one elsewhere that reads them.
    for (at, f) in [("B2:B3", "=B2>$H$1"), ("J1", "=B2>1")] {
        run(
            &mut e,
            &json!({ "cmd": "addCf", "sheet": 0, "range": rng(at),
                "rule": { "kind": "expression", "formula": f, "style": { "bold": true } } }),
        );
    }
    let list = |f: &str| {
        json!({ "kind": "list", "formula1": f, "allowBlank": true, "showInput": true,
            "showError": true })
    };
    for (at, f) in [("K1", "=$A$2:$A$3"), ("A2:A3", "=$H$1:$H$3")] {
        run(
            &mut e,
            &json!({ "cmd": "setValidation", "sheet": 0, "range": rng(at), "spec": list(f) }),
        );
    }
    copy(&mut e, 0, "A1:B3", true);
    paste(&mut e, 0, "D11", &json!({}));
    let ws = &e.workbook().unwrap().sheets[0];
    assert_eq!(ws.tables.len(), 1);
    assert_eq!(ws.tables[0].range.to_string(), "D11:E13");
    let series = &ws.charts[0].plots[0].series[0];
    assert_eq!(series.val_ref.as_deref(), Some("Sheet1!$E$12:$E$13"));
    assert_eq!(series.cat_ref.as_deref(), Some("Sheet1!$D$12:$D$13"));
    let rules: Vec<(String, String)> = ws
        .conditional_formats
        .iter()
        .map(|c| (c.sqref[0].to_string(), c.rules[0].formulas[0].clone()))
        .collect();
    assert!(
        rules.contains(&("E12:E13".into(), "E12>$H$1".into())),
        "{rules:?}"
    );
    assert!(rules.contains(&("J1".into(), "E12>1".into())), "{rules:?}");
    assert_eq!(rules.len(), 2);
    let lists: Vec<(String, String)> = ws
        .data_validations
        .iter()
        .map(|d| {
            (
                d.sqref[0].to_string(),
                d.formula1.clone().unwrap_or_default(),
            )
        })
        .collect();
    assert!(
        lists.contains(&("K1".into(), "$D$12:$D$13".into())),
        "{lists:?}"
    );
    assert!(
        lists.contains(&("D12:D13".into(), "$H$1:$H$3".into())),
        "{lists:?}"
    );
    // To another sheet: the table goes there, the chart reads it there.
    copy(&mut e, 0, "D11:E13", true);
    paste(&mut e, 1, "A1", &json!({}));
    let wb = e.workbook().unwrap();
    assert!(wb.sheets[0].tables.is_empty());
    assert_eq!(wb.sheets[1].tables[0].range.to_string(), "A1:B3");
    let series = &wb.sheets[0].charts[0].plots[0].series[0];
    assert_eq!(series.val_ref.as_deref(), Some("T!$B$2:$B$3"));
    assert_eq!(wb.sheets[1].conditional_formats.len(), 1);
    assert_eq!(wb.sheets[1].data_validations.len(), 1);
    e.undo().unwrap();
    e.undo().unwrap();
    let ws = &e.workbook().unwrap().sheets[0];
    assert_eq!(ws.tables[0].range.to_string(), "A1:B3");
    assert_eq!(ws.data_validations.len(), 2);
}

#[test]
fn names_follow_cut_cells() {
    let mut e = book(&[("A1", "5"), ("C1", "=one*2")]);
    run(
        &mut e,
        &json!({ "cmd": "defineName", "name": "one", "refersTo": "=Sheet1!$A$1" }),
    );
    copy(&mut e, 0, "A1", true);
    paste(&mut e, 1, "B2", &json!({}));
    let names = &e.workbook().unwrap().defined_names;
    assert_eq!(names[0].formula, "T!$B$2");
    assert_eq!(number(&e, 0, "C1"), Some(10.0));
}

#[test]
fn a_copy_that_fails_leaves_nothing_to_paste() {
    let mut e = book(&[("A1", "old"), ("C1", "here")]);
    copy(&mut e, 0, "A1", false);
    let bad = json!({ "cmd": "copy", "sheet": 9, "range": rng("A1") });
    assert!(e.exec_json(&bad.to_string()).is_err());
    assert!(paste(&mut e, 0, "C1", &json!({})).is_null());
    assert_eq!(input(&e, 0, "C1"), "here");
}
