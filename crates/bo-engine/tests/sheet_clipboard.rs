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
    // `A:C` and `2:5` are whole columns and rows.
    let (a, b) = a1.split_once(':').unwrap_or((a1, a1));
    let whole = if a.bytes().all(|x| x.is_ascii_digit()) {
        format!("A{a}:XFD{b}")
    } else if a.bytes().all(|x| x.is_ascii_uppercase()) {
        format!("{a}1:{b}1048576")
    } else {
        a1.to_owned()
    };
    let r = CellRange::parse(&whole).unwrap();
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
    assert_eq!(input(&e, 0, "E11"), "=E10+T!D10+$H$9");
    assert_eq!(number(&e, 0, "H10"), Some(18.0));
    e.undo().unwrap();
    assert_eq!(input(&e, 0, "F10"), "");
}

// The rest of the table measured on the reference is in bo-formula, `swapped_rows_and_columns`.
#[test]
fn swapped_references_with_a_sheet_name_read_what_the_reference_reads() {
    let mut e = book(&[
        ("B1", "11"),
        ("B2", "=T!A1"),
        ("B3", "=T!$A$1+T!$B2"),
        ("B4", "=SUM(T!A1:$B$2)"),
    ]);
    let own = sheet_of(&e, 0).name.clone();
    put(&mut e, 0, &[("B5", &format!("=$H20+'{own}'!$B$1"))]);
    put(&mut e, 1, &[("A1", "7"), ("B2", "9"), ("D10", "100")]);
    copy(&mut e, 0, "A1:B5", false);
    for sheet in [0, 1] {
        paste(&mut e, sheet, "D10", &json!({ "transpose": true }));
        assert_eq!(input(&e, sheet, "E11"), "=T!D10");
        assert_eq!(input(&e, sheet, "F11"), "=T!$A$1+T!$B2");
        assert_eq!(input(&e, sheet, "G11"), "=SUM(T!D10:$E$11)");
        let qualified = input(&e, sheet, "H11").replace('\'', "");
        assert_eq!(qualified, format!("=$H20+{own}!$D$11"));
        if sheet == 0 {
            assert_eq!(number(&e, 0, "E11"), Some(100.0));
            assert_eq!(number(&e, 0, "H11"), Some(11.0));
        }
        e.undo().unwrap();
    }
}

#[test]
fn rules_are_not_swapped_with_rows_and_columns() {
    let mut e = book(&[("A2", "1"), ("B2", "2")]);
    run(
        &mut e,
        &json!({ "cmd": "addCf", "sheet": 0, "range": rng("B2:B4"),
            "rule": { "kind": "expression", "formula": "=$A2>H$20", "style": { "bold": true } } }),
    );
    copy(&mut e, 0, "A1:C5", false);
    paste(&mut e, 1, "K20", &json!({ "transpose": true }));
    let cf = &sheet_of(&e, 1).conditional_formats[0];
    assert_eq!(cf.sqref[0].to_string(), "L21:N21");
    assert_eq!(cf.rules[0].formulas, ["$A21>R$20"]);
}

#[test]
fn no_objects_come_with_paste_special() {
    let mut e = book(&[("A1", "1"), ("A2", "2"), ("A3", "3")]);
    run(
        &mut e,
        &json!({ "cmd": "insertChart", "sheet": 0, "range": rng("A1:A3"), "kind": "column" }),
    );
    copy(&mut e, 0, "A1:Z60", false);
    for (more, charts) in [
        (json!({ "noBorders": true }), 0),
        (json!({ "skipBlanks": true }), 0),
        (json!({ "mergeRules": true }), 0),
        (json!({ "cellsOnly": true }), 0),
        (json!({}), 1),
    ] {
        paste(&mut e, 1, "B3", &more);
        assert_eq!(sheet_of(&e, 1).charts.len(), charts, "{more}");
        assert_eq!(number(&e, 1, "B5"), Some(3.0));
    }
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
    assert_eq!(wb.sheets[0].tables.len(), 0);
    assert_eq!(wb.sheets[1].tables[0].range.to_string(), "A1:B3");
    // It was over the cells: there too.
    let series = &wb.sheets[1].charts[0].plots[0].series[0];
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

fn sheet_of(e: &SheetEngine, i: usize) -> &bo_model::sheet::Worksheet {
    &e.workbook().unwrap().sheets[i]
}

fn width(e: &SheetEngine, sheet: usize, col: u32) -> Option<f64> {
    let cols = &sheet_of(e, sheet).cols;
    cols.iter()
        .find(|c| c.min <= col && col <= c.max)
        .and_then(|c| c.width)
}

fn style_at(e: &SheetEngine, sheet: usize, a1: &str) -> u32 {
    let c = CellRef::parse(a1).unwrap();
    bo_sheet::style_area::style_at(sheet_of(e, sheet), c.row, c.col)
}

#[test]
fn whole_columns_bring_cells_widths_and_formats() {
    let mut e = book(&[("A1", "1"), ("A2", "=A1+1"), ("D9", "old"), ("E1", "stays")]);
    for c in [
        json!({ "cmd": "resize", "sheet": 0, "rows": false, "first": 0, "last": 0,
            "size": 20.0, "chars": true }),
        json!({ "cmd": "format", "sheet": 0, "range": rng("A:A"), "patch": { "bold": true } }),
        json!({ "cmd": "format", "sheet": 0, "range": rng("5:5"), "patch": { "italic": true } }),
    ] {
        run(&mut e, &c);
    }
    let text = copy(&mut e, 0, "A:A", false);
    assert_eq!(text["text"], "1\r\n2\r\n\r\n\r\n");
    let out = paste(&mut e, 0, "D1", &json!({}));
    assert_eq!(out["range"], rng("D:D"));
    assert_eq!(input(&e, 0, "D2"), "=D1+1");
    assert_eq!(number(&e, 0, "D2"), Some(2.0));
    assert_eq!(input(&e, 0, "D9"), "");
    assert_eq!(input(&e, 0, "E1"), "stays");
    assert_eq!(width(&e, 0, 3), width(&e, 0, 0));
    for a in ["1", "2", "5", "100", "1048576"] {
        assert_eq!(
            style_at(&e, 0, &format!("D{a}")),
            style_at(&e, 0, &format!("A{a}")),
            "{a}"
        );
    }
    // Not a million records.
    assert!(sheet_of(&e, 0).cells.len() < 100);
    // A column as it is by default makes the target one too.
    copy(&mut e, 0, "I:I", false);
    paste(&mut e, 0, "D1:D1048576", &json!({}));
    assert_eq!(width(&e, 0, 3), None);
    assert_eq!(style_at(&e, 0, "D100"), 0);
    assert_eq!(input(&e, 0, "D2"), "");
    e.undo().unwrap();
    e.undo().unwrap();
    assert_eq!(input(&e, 0, "D9"), "old");
    assert_eq!(width(&e, 0, 3), None);
    // It does not fit below the first row.
    copy(&mut e, 0, "A:A", false);
    let low = json!({ "cmd": "paste", "sheet": 0, "row": 1, "col": 3 });
    let refused = e.exec_json(&low.to_string()).unwrap_err().to_string();
    assert!(
        refused.contains("paste area outside the sheet"),
        "{refused}"
    );
    // Over three columns.
    paste(&mut e, 1, "B1:D1", &json!({}));
    assert_eq!(input(&e, 1, "D2"), "=D1+1");
    // Values alone leave widths and formats.
    paste(&mut e, 1, "G1", &json!({ "mode": "values" }));
    assert_eq!(input(&e, 1, "G2"), "2");
    assert_eq!((width(&e, 1, 6), style_at(&e, 1, "G2")), (None, 0));
}

#[test]
fn whole_rows_bring_heights_and_hidden() {
    let mut e = book(&[("A2", "x"), ("XFD2", "last"), ("L1", "one")]);
    run(
        &mut e,
        &json!({ "cmd": "resize", "sheet": 0, "rows": true, "first": 1, "last": 1, "size": 40.0 }),
    );
    run(
        &mut e,
        &json!({ "cmd": "hide", "sheet": 0, "rows": true, "first": 2, "last": 2, "hidden": true }),
    );
    copy(&mut e, 0, "1:3", false);
    paste(&mut e, 0, "A10", &json!({}));
    let ws = sheet_of(&e, 0);
    assert_eq!(ws.rows[&10].height, Some(40.0));
    assert!(ws.rows[&11].hidden);
    assert_eq!(input(&e, 0, "XFD11"), "last");
    assert_eq!(input(&e, 0, "L10"), "one");
    // Cut: the source is as new, references follow.
    put(&mut e, 0, &[("B20", "=A2")]);
    copy(&mut e, 0, "2:2", true);
    paste(&mut e, 0, "A30", &json!({}));
    assert_eq!(input(&e, 0, "B20"), "=A30");
    let ws = sheet_of(&e, 0);
    assert_eq!(ws.rows[&29].height, Some(40.0));
    assert!(ws.rows.get(&1).is_none_or(|r| r.height.is_none()));
    e.undo().unwrap();
    assert_eq!(sheet_of(&e, 0).rows[&1].height, Some(40.0));
}

#[test]
fn a_large_block_copies_what_is_in_it() {
    let mut e = book(&[
        ("A1", "1"),
        ("J500000", "=A1"),
        ("L5", "keep"),
        ("M7", "gone"),
    ]);
    copy(&mut e, 0, "A1:J500000", false);
    paste(&mut e, 0, "M1", &json!({}));
    assert_eq!(input(&e, 0, "V500000"), "=M1");
    assert_eq!(input(&e, 0, "M7"), "");
    assert_eq!(input(&e, 0, "L5"), "keep");
}

#[test]
fn links_rules_and_sparklines_come_with_the_cells() {
    let mut e = book(&[("A1", "x"), ("B1", "2")]);
    for c in [
        json!({ "cmd": "setHyperlink", "sheet": 0, "row": 0, "col": 0, "target": "https://example.org/" }),
        json!({ "cmd": "addCf", "sheet": 0, "range": rng("B1"),
            "rule": { "kind": "expression", "formula": "=B1>1", "style": { "bold": true } } }),
        json!({ "cmd": "setValidation", "sheet": 0, "range": rng("B1"),
            "spec": { "kind": "whole", "operator": "greaterThan", "formula1": "1" } }),
    ] {
        run(&mut e, &c);
    }
    let links = |e: &SheetEngine, i: usize| -> Vec<String> {
        let list = &sheet_of(e, i).hyperlinks;
        list.iter().map(|h| h.range.to_string()).collect()
    };
    copy(&mut e, 0, "A1:B1", false);
    paste(&mut e, 0, "D3:E5", &json!({}));
    assert_eq!(links(&e, 0), ["A1", "D3:D5"]);
    let ws = sheet_of(&e, 0);
    assert_eq!(ws.conditional_formats.len(), 1);
    assert_eq!(ws.conditional_formats[0].sqref.len(), 2);
    assert_eq!(ws.data_validations.len(), 2);
    paste(&mut e, 1, "A1", &json!({}));
    assert_eq!(links(&e, 1), ["A1"]);
    assert_eq!(sheet_of(&e, 1).data_validations.len(), 1);
    // A cell without a link takes it away; a cut one leaves its place.
    copy(&mut e, 0, "H9", false);
    paste(&mut e, 0, "D4", &json!({}));
    assert_eq!(links(&e, 0), ["A1", "D3", "D5"]);
    copy(&mut e, 0, "A1:B1", true);
    paste(&mut e, 1, "C7", &json!({}));
    assert_eq!(links(&e, 0), ["D3", "D5"]);
    assert_eq!(links(&e, 1), ["A1", "C7"]);
    assert!(sheet_of(&e, 1)
        .data_validations
        .iter()
        .any(|d| d.sqref[0].to_string() == "D7"));
}

#[test]
fn objects_over_the_cells_go_with_them() {
    let mut e = book(&[("A1", "n"), ("A2", "1"), ("A3", "2")]);
    run(
        &mut e,
        &json!({ "cmd": "insertChart", "sheet": 0, "range": rng("A1:A3"), "kind": "column" }),
    );
    let at = sheet_of(&e, 0).charts[0].from;
    let cell = format!("{at}");
    copy(&mut e, 0, &cell, false);
    paste(&mut e, 1, "B2", &json!({}));
    let there = &sheet_of(&e, 1).charts;
    assert_eq!(there.len(), 1);
    assert_eq!(there[0].from.to_string(), "B2");
    let of =
        |e: &SheetEngine, i: usize| sheet_of(e, i).charts[0].plots[0].series[0].val_ref.clone();
    assert_eq!(of(&e, 1), of(&e, 0));
    // Values bring no objects; one step back takes cells and chart.
    paste(&mut e, 1, "B2", &json!({ "mode": "values" }));
    assert_eq!(sheet_of(&e, 1).charts.len(), 1);
    e.undo().unwrap();
    e.undo().unwrap();
    assert_eq!(sheet_of(&e, 1).charts.len(), 0);
    // Cut on the sheet moves it, to another one takes it there.
    copy(&mut e, 0, &cell, true);
    let down = CellRef::new(at.row + 10, at.col).to_string();
    paste(&mut e, 0, &down, &json!({}));
    assert_eq!(sheet_of(&e, 0).charts.len(), 1);
    assert_eq!(sheet_of(&e, 0).charts[0].from.to_string(), down);
    copy(&mut e, 0, &down, true);
    paste(&mut e, 1, "C4", &json!({}));
    assert_eq!(sheet_of(&e, 0).charts.len(), 0);
    assert_eq!(sheet_of(&e, 1).charts[0].from.to_string(), "C4");
}

#[test]
fn a_filtered_list_is_pasted_as_values() {
    let mut e = book(&[
        ("A1", "h"),
        ("A2", "=ROW()"),
        ("A3", "=ROW()"),
        ("A4", "=ROW()"),
    ]);
    run(
        &mut e,
        &json!({ "cmd": "toggleFilter", "sheet": 0, "range": rng("A1:A4") }),
    );
    run(
        &mut e,
        &json!({ "cmd": "setFilter", "sheet": 0, "col": 0,
            "filter": { "values": ["2", "4"] } }),
    );
    let text = copy(&mut e, 0, "A1:A4", false);
    assert_eq!(text["text"], "h\r\n2\r\n4");
    paste(&mut e, 1, "D1", &json!({}));
    assert_eq!(
        (input(&e, 1, "D2"), input(&e, 1, "D3")),
        ("2".into(), "4".into())
    );
    assert_eq!(input(&e, 1, "D4"), "");
}

#[test]
fn a_whole_table_is_a_table_where_it_is_pasted() {
    let mut e = book(&[("A1", "a"), ("B1", "b"), ("A2", "1"), ("A3", "2")]);
    run(
        &mut e,
        &json!({ "cmd": "createTable", "sheet": 0, "range": rng("A1:B3") }),
    );
    run(
        &mut e,
        &json!({ "cmd": "tableUpdate", "sheet": 0, "table": 0, "name": "Tq" }),
    );
    put(&mut e, 0, &[("B2", "=[@a]*2"), ("D1", "=SUM(Tq[a])")]);
    copy(&mut e, 0, "A1:D3", false);
    paste(&mut e, 0, "G11", &json!({}));
    let tables = |e: &SheetEngine| {
        let list = &sheet_of(e, 0).tables;
        list.iter()
            .map(|t| format!("{} {}", t.name, t.range))
            .collect::<Vec<_>>()
    };
    assert_eq!(tables(&e), ["Tq A1:B3", "Tq_2 G11:H13"]);
    assert_eq!(input(&e, 0, "J11"), "=SUM(Tq_2[a])");
    assert_eq!(number(&e, 0, "J11"), Some(3.0));
    assert_eq!(number(&e, 0, "H13"), number(&e, 0, "B3"));
    // Its own cells feed it, not those of the first one.
    put(&mut e, 0, &[("G12", "10")]);
    assert_eq!(number(&e, 0, "J11"), Some(12.0));
    assert_eq!(number(&e, 0, "D1"), Some(3.0));
    // Part of a table is cells.
    copy(&mut e, 0, "A2:B3", false);
    paste(&mut e, 0, "M1", &json!({}));
    assert_eq!(tables(&e).len(), 2);
    e.undo().unwrap();
    e.undo().unwrap();
    e.undo().unwrap();
    assert_eq!(tables(&e), ["Tq A1:B3"]);
}

#[test]
fn array_formulas_stay_arrays() {
    let mut e = book(&[("A1", "1"), ("A2", "2"), ("A3", "3")]);
    e.set_array_formula(0, CellRange::parse("C1:C3").unwrap(), "=A1:A3*10")
        .unwrap();
    copy(&mut e, 0, "A1:C3", false);
    paste(&mut e, 0, "F11", &json!({}));
    assert_eq!(number(&e, 0, "H13"), Some(30.0));
    put(&mut e, 0, &[("F13", "7")]);
    assert_eq!(number(&e, 0, "H13"), Some(70.0));
    // Not over a part of one.
    let before = sheet_of(&e, 0).clone();
    copy(&mut e, 0, "A1", false);
    let c = json!({ "cmd": "paste", "sheet": 0, "row": 1, "col": 2, "mode": "all" });
    let err = e.exec_json(&c.to_string()).unwrap_err().to_string();
    assert!(err.contains("part of an array"), "{err}");
    assert_eq!(sheet_of(&e, 0).cells, before.cells);
    // Swapped rows and columns: the values.
    copy(&mut e, 0, "C1:C3", false);
    paste(&mut e, 0, "K1", &json!({ "transpose": true }));
    assert_eq!(number(&e, 0, "M1"), Some(30.0));
    // A spilling formula spills again.
    put(&mut e, 0, &[("P1", "=SEQUENCE(3)")]);
    assert_eq!(number(&e, 0, "P3"), Some(3.0));
    copy(&mut e, 0, "P1:P3", false);
    paste(&mut e, 0, "R5", &json!({}));
    assert_eq!(number(&e, 0, "R5"), Some(1.0));
    assert_eq!(number(&e, 0, "R7"), Some(3.0));
}

#[test]
fn several_areas_are_one_block_of_values() {
    let mut e = book(&[
        ("A1", "1"),
        ("A2", "2"),
        ("C1", "=A1+2"),
        ("C2", "=A2+2"),
        ("A5", "5"),
        ("C5", "6"),
    ]);
    let areas = |e: &mut SheetEngine, list: &[&str], cut: bool| {
        let rest: Vec<Value> = list[1..].iter().map(|a| rng(a)).collect();
        let c = json!({ "cmd": "copy", "sheet": 0, "range": rng(list[0]), "areas": rest,
            "cut": cut });
        e.exec_json(&c.to_string())
    };
    let out = areas(&mut e, &["C1:C2", "A1:A2"], false).unwrap();
    assert!(out.contains("1\\t3\\r\\n2\\t4"), "{out}");
    paste(&mut e, 0, "H1", &json!({}));
    assert_eq!(input(&e, 0, "I2"), "4");
    // The crossings of rows and columns.
    areas(&mut e, &["A1", "C1", "A5", "C5"], false).unwrap();
    paste(&mut e, 0, "H5", &json!({}));
    assert_eq!(input(&e, 0, "H6"), "5");
    assert_eq!(input(&e, 0, "I6"), "6");
    // No block, or a cut: refused, and nothing is left to paste.
    for (list, cut) in [(&["A1", "C2"][..], false), (&["A1", "A5"][..], true)] {
        let err = areas(&mut e, list, cut).unwrap_err().to_string();
        assert!(err.contains("several areas"), "{err}");
        assert!(e.clipboard().is_none());
    }
}

#[test]
fn rules_of_a_filtered_list_go_to_their_rows() {
    let mut e = book(&[
        ("A1", "x"),
        ("A2", "1"),
        ("A3", "2"),
        ("A4", "1"),
        ("A5", "9"),
    ]);
    run(
        &mut e,
        &json!({ "cmd": "setHyperlink", "sheet": 0, "row": 3, "col": 0,
            "target": "https://example.com/" }),
    );
    run(
        &mut e,
        &json!({ "cmd": "toggleFilter", "sheet": 0, "range": rng("A1:A5") }),
    );
    run(
        &mut e,
        &json!({ "cmd": "setFilter", "sheet": 0, "col": 0,
            "filter": { "values": ["1", "9"] } }),
    );
    let hidden = sheet_of(&e, 0).rows.get(&2).is_some_and(|r| r.hidden);
    assert!(hidden, "row 3 is filtered out");
    copy(&mut e, 0, "A1:A5", false);
    paste(&mut e, 0, "C11", &json!({}));
    assert_eq!(number(&e, 0, "C14"), Some(9.0));
    let links = &sheet_of(&e, 0).hyperlinks;
    assert!(links.iter().any(|h| h.range.to_string() == "C13"));
}
