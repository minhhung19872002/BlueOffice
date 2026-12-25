//! Text that looks like a number: typed after an apostrophe (ECMA-376 Part 1, §18.8.45 xf
//! `quotePrefix`) or into a cell of the Text format it stays text, also when the cell is edited
//! again with nothing changed. Each expectation was measured in the reference application.
#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use bo_model::sheet::CellValue;
use serde_json::{json, Value};

fn run(e: &mut SheetEngine, cmd: &Value) -> Value {
    serde_json::from_str(&e.exec_json(&cmd.to_string()).unwrap()).unwrap()
}

fn book() -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("t.xlsx").unwrap();
    e
}

fn input(e: &SheetEngine, row: u32, col: u32) -> String {
    e.cell(0, row, col).unwrap().input
}

fn value(e: &SheetEngine, row: u32, col: u32) -> CellValue {
    let ws = &e.workbook().unwrap().sheets[0];
    ws.cell(row, col)
        .map(|c| c.value.clone())
        .unwrap_or_default()
}

fn text(s: &str) -> CellValue {
    CellValue::Text(s.into())
}

/// F2 and Enter: what the formula bar shows is entered again.
fn edit_again(e: &mut SheetEngine, row: u32, col: u32) {
    let shown = input(e, row, col);
    e.set_input(0, row, col, &shown).unwrap();
}

fn range(r0: u32, c0: u32, r1: u32, c1: u32) -> Value {
    json!({ "r0": r0, "c0": c0, "r1": r1, "c1": c1 })
}

#[test]
fn an_apostrophe_keeps_text_through_editing_and_saving() {
    let mut e = book();
    for (row, typed) in ["'00123", "'=A1+1", "'TRUE", "'1/2/2024", "'", "''x"]
        .iter()
        .enumerate()
    {
        let row = u32::try_from(row).unwrap();
        e.set_input(0, row, 0, typed).unwrap();
        for _ in 0..2 {
            assert_eq!(value(&e, row, 0), text(&typed[1..]));
            assert_eq!(input(&e, row, 0), *typed);
            edit_again(&mut e, row, 0);
        }
        assert_eq!(e.cell(0, row, 0).unwrap().display, typed[1..]);
    }
    let bytes = e.save("xlsx", 0).unwrap();
    if let Ok(dir) = std::env::var("BO_WRITE_SAMPLES") {
        std::fs::write(std::path::Path::new(&dir).join("quote-prefix.xlsx"), &bytes).unwrap();
    }
    let mut back = SheetEngine::with_bundled_fonts();
    back.open(&bytes, "t.xlsx").unwrap();
    assert_eq!(input(&back, 0, 0), "'00123");
    edit_again(&mut back, 0, 0);
    assert_eq!(value(&back, 0, 0), text("00123"));
    // Undone and done again.
    e.set_input(0, 0, 0, "x").unwrap();
    e.undo().unwrap();
    assert_eq!(input(&e, 0, 0), "'00123");
}

#[test]
fn the_text_format_keeps_what_is_typed() {
    let mut e = book();
    run(
        &mut e,
        &json!({ "cmd": "format", "sheet": 0, "range": range(0, 0, 9, 0), "patch": { "numFmt": "@" } }),
    );
    for (row, typed) in ["00123", "=A1+1", "TRUE", "1/2/2024", "50%"]
        .iter()
        .enumerate()
    {
        let row = u32::try_from(row).unwrap();
        e.set_input(0, row, 0, typed).unwrap();
        edit_again(&mut e, row, 0);
        assert_eq!(value(&e, row, 0), text(typed));
        assert_eq!(input(&e, row, 0), *typed);
    }
    // An apostrophe is no part of the text here either.
    e.set_input(0, 5, 0, "'00123").unwrap();
    assert_eq!(
        (value(&e, 5, 0), input(&e, 5, 0)),
        (text("00123"), "'00123".into())
    );
    // Convert to Number: the General format, then the number.
    run(
        &mut e,
        &json!({ "cmd": "batch", "cmds": [
            { "cmd": "format", "sheet": 0, "range": range(0, 0, 0, 0), "patch": { "numFmt": "General" } },
            { "cmd": "setInputs", "sheet": 0, "cells": [[0, 0, "00123"]] },
        ] }),
    );
    assert_eq!(value(&e, 0, 0), CellValue::Number(123.0));
    e.set_input(0, 5, 0, "").unwrap();
    assert_eq!(value(&e, 5, 0), CellValue::Empty);
}

#[test]
fn the_mark_follows_the_text() {
    let mut e = book();
    e.set_input(0, 0, 0, "'00123").unwrap();
    // Copied with the cell.
    run(
        &mut e,
        &json!({ "cmd": "copy", "sheet": 0, "range": range(0, 0, 0, 0) }),
    );
    run(
        &mut e,
        &json!({ "cmd": "paste", "sheet": 0, "row": 0, "col": 1 }),
    );
    assert_eq!(input(&e, 0, 1), "'00123");
    // A part replaced: still a text.
    run(
        &mut e,
        &json!({ "cmd": "replace", "query": "00", "with": "9", "sheet": 0, "at": { "sheet": 0, "row": 0, "col": 1 } }),
    );
    assert_eq!(
        (value(&e, 0, 1), input(&e, 0, 1)),
        (text("9123"), "'9123".into())
    );
    // A number typed over it is a number and shows no apostrophe; a text after it does.
    e.set_input(0, 0, 0, "5").unwrap();
    assert_eq!(
        (value(&e, 0, 0), input(&e, 0, 0)),
        (CellValue::Number(5.0), "5".into())
    );
    e.set_input(0, 0, 0, "abc").unwrap();
    assert_eq!(input(&e, 0, 0), "'abc");
}

/// A file of the reference application, with `quotePrefix` in its cell formats.
#[test]
fn a_file_with_the_mark_is_shown_and_kept() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/quote-prefix.xlsx"
    );
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(&std::fs::read(path).unwrap(), "q.xlsx").unwrap();
    // A1 '00123 · A2 00123 as Text · A3 '00123 as Text · A4 '=A1+1 · A8 5 typed over '00123.
    for (row, shown) in [
        (0, "'00123"),
        (1, "00123"),
        (2, "'00123"),
        (3, "'=A1+1"),
        (7, "5"),
    ] {
        assert_eq!(input(&e, row, 0), shown);
        let before = value(&e, row, 0);
        edit_again(&mut e, row, 0);
        assert_eq!(value(&e, row, 0), before, "row {row}");
    }
}

/// Binary workbooks of the reference application ([MS-XLS] §2.4.353 and [MS-XLSB] BrtXF,
/// `f123Prefix`): A1 '00123 · A2 00123 as Text · A3 '7 as 0.00 · A4 5.
#[test]
fn binary_workbooks_have_the_mark_too() {
    for name in ["quote-prefix.xls", "quote-prefix.xlsb"] {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        let mut e = SheetEngine::with_bundled_fonts();
        e.open(&std::fs::read(path).unwrap(), name).unwrap();
        for (row, shown) in [(0, "'00123"), (1, "00123"), (2, "'7"), (3, "5")] {
            assert_eq!(input(&e, row, 0), shown, "{name}");
            let before = value(&e, row, 0);
            edit_again(&mut e, row, 0);
            assert_eq!(value(&e, row, 0), before, "{name} row {row}");
        }
    }
}

/// Text pasted from elsewhere: its apostrophe is a part of it, and the cell is not marked as one
/// typed with it.
#[test]
fn a_pasted_apostrophe_is_shown_once() {
    let mut e = book();
    let cells = json!([[0, 0, "''00123"], [1, 0, "7"]]);
    let mut set = json!({ "cmd": "setInputs", "sheet": 0, "cells": cells, "pasted": true });
    run(&mut e, &set);
    assert_eq!(value(&e, 0, 0), text("'00123"));
    assert_eq!(input(&e, 0, 0), "'00123");
    assert_eq!(value(&e, 1, 0), CellValue::Number(7.0));
    set["pasted"] = json!(false);
    run(&mut e, &set);
    assert_eq!(input(&e, 0, 0), "''00123");
}
