//! BlueSheet Flash Fill through the command bridge.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use serde_json::{json, Value};

fn exec(e: &mut SheetEngine, v: &Value) -> bo_engine::Result<Value> {
    e.exec_json(&v.to_string())
        .map(|s| serde_json::from_str(&s).unwrap_or(Value::Null))
}

fn text(e: &SheetEngine, row: u32, col: u32) -> String {
    e.cell(0, row, col).unwrap().display
}

#[test]
fn flash_fill_learns_initials_below_a_header() {
    let mut e = SheetEngine::new();
    e.new_workbook("t.xlsx").unwrap();
    e.set_inputs(
        0,
        &[
            (0, 0, "Họ và tên".into()),
            (0, 1, "Viết tắt".into()),
            (1, 0, "Nguyễn Văn An".into()),
            (1, 1, "NVA".into()),
            (2, 0, "Trần Thị Bích".into()),
            (3, 0, "Lê Minh Tuấn".into()),
        ],
    )
    .unwrap();
    let r = exec(
        &mut e,
        &json!({"cmd": "flashFill", "sheet": 0, "row": 2, "col": 1}),
    )
    .unwrap();
    assert_eq!(r, json!({"found": true, "filled": 2}));
    assert_eq!(text(&e, 2, 1), "TTB");
    assert_eq!(text(&e, 3, 1), "LMT");
    // The header and the example are untouched.
    assert_eq!(text(&e, 0, 1), "Viết tắt");
    assert_eq!(text(&e, 1, 1), "NVA");
    // One undo step.
    e.undo().unwrap();
    assert_eq!(text(&e, 2, 1), "");
    assert_eq!(text(&e, 3, 1), "");
}

#[test]
fn flash_fill_combines_two_columns() {
    let mut e = SheetEngine::new();
    e.new_workbook("t.xlsx").unwrap();
    e.set_inputs(
        0,
        &[
            (0, 0, "John".into()),
            (0, 1, "Smith".into()),
            (0, 2, "john.smith@example.com".into()),
            (1, 0, "Mary".into()),
            (1, 1, "Jones".into()),
            (1, 2, "mary.jones@example.com".into()),
            (2, 0, "Peter".into()),
            (2, 1, "Brown".into()),
        ],
    )
    .unwrap();
    let r = exec(
        &mut e,
        &json!({"cmd": "flashFill", "sheet": 0, "row": 2, "col": 2}),
    )
    .unwrap();
    assert_eq!(r["filled"], 1);
    assert_eq!(text(&e, 2, 2), "peter.brown@example.com");
}

#[test]
fn flash_fill_without_a_pattern_changes_nothing() {
    let mut e = SheetEngine::new();
    e.new_workbook("t.xlsx").unwrap();
    e.set_inputs(
        0,
        &[
            (0, 0, "a".into()),
            (0, 1, "1".into()),
            (1, 0, "b".into()),
            (1, 1, "2".into()),
            (2, 0, "c".into()),
        ],
    )
    .unwrap();
    let r = exec(
        &mut e,
        &json!({"cmd": "flashFill", "sheet": 0, "row": 2, "col": 1}),
    )
    .unwrap();
    assert_eq!(r, json!({"found": false, "filled": 0}));
    assert_eq!(text(&e, 2, 1), "");
    // Nothing to undo from Flash Fill: undo takes back the typing instead.
    assert!(e.undo().unwrap());
    assert_eq!(text(&e, 0, 0), "");
}

#[test]
fn flash_fill_suggests_while_the_second_example_is_typed() {
    let mut e = SheetEngine::new();
    e.new_workbook("t.xlsx").unwrap();
    e.set_inputs(
        0,
        &[
            (0, 0, "Nguyễn Văn An".into()),
            (0, 1, "Nguyễn".into()),
            (1, 0, "Trần Thị Bích".into()),
            (2, 0, "Lê Minh Tuấn".into()),
            (3, 0, "Phạm Hùng".into()),
        ],
    )
    .unwrap();
    let preview = |e: &mut SheetEngine, text: &str| {
        exec(
            e,
            &json!({"cmd": "flashFillPreview", "sheet": 0, "row": 1, "col": 1, "text": text}),
        )
        .unwrap()["cells"]
            .clone()
    };
    // "Tr" begins the family name of row 2: the rest of the column is suggested.
    assert_eq!(preview(&mut e, "Tr"), json!([[2, "Lê"], [3, "Phạm"]]));
    assert_eq!(preview(&mut e, "trần"), json!([[2, "Lê"], [3, "Phạm"]]));
    // Text that does not follow the pattern, or a formula: no suggestion.
    assert_eq!(preview(&mut e, "Bích"), json!([]));
    assert_eq!(preview(&mut e, "=A2"), json!([]));
    // Nothing was written and nothing can be undone by the preview.
    assert_eq!(text(&e, 2, 1), "");
    assert!(e.undo().unwrap());
    assert_eq!(text(&e, 0, 0), "");
}

#[test]
fn flash_fill_writes_month_names() {
    let mut e = SheetEngine::new();
    e.new_workbook("t.xlsx").unwrap();
    e.set_inputs(
        0,
        &[
            (0, 0, "'15/03/2024".into()),
            (0, 1, "March".into()),
            (1, 0, "'02/11/2023".into()),
        ],
    )
    .unwrap();
    let r = exec(
        &mut e,
        &json!({"cmd": "flashFill", "sheet": 0, "row": 1, "col": 1}),
    )
    .unwrap();
    assert_eq!(r["filled"], 1);
    assert_eq!(text(&e, 1, 1), "November");
}

fn sheet(cells: &[(u32, u32, &str)]) -> SheetEngine {
    let mut e = SheetEngine::new();
    e.new_workbook("t.xlsx").unwrap();
    let cells: Vec<_> = cells.iter().map(|c| (c.0, c.1, c.2.to_owned())).collect();
    e.set_inputs(0, &cells).unwrap();
    e
}

fn row_text(e: &SheetEngine, row: u32, n: u32) -> Vec<String> {
    (0..n).map(|c| text(e, row, c)).collect()
}

/// Names across, with a label at the start of each row.
const ACROSS: &[(u32, u32, &str)] = &[
    (0, 0, "Họ và tên"),
    (0, 1, "Nguyễn Văn An"),
    (0, 2, "Trần Thị Bích"),
    (0, 3, "Lê Minh Tuấn"),
    (1, 0, "Viết tắt"),
    (1, 1, "NVA"),
];

#[test]
fn flash_fill_along_a_row() {
    let mut e = sheet(ACROSS);
    let cmd = json!({"cmd": "flashFill", "sheet": 0, "row": 1, "col": 2});
    assert_eq!(
        exec(&mut e, &cmd).unwrap(),
        json!({"found": true, "filled": 2})
    );
    let want = ["Viết tắt", "NVA", "TTB", "LMT"];
    assert_eq!(row_text(&e, 1, 4), want);
    e.undo().unwrap();
    assert_eq!(row_text(&e, 1, 4), ["Viết tắt", "NVA", "", ""]);
    e.redo().unwrap();
    let bytes = e.save("xlsx", 0).unwrap();
    let mut f = SheetEngine::new();
    f.open(&bytes, "t.xlsx").unwrap();
    assert_eq!(row_text(&f, 1, 4), want);
}

#[test]
fn flash_fill_along_a_row_stops_at_a_merged_range() {
    let mut e = sheet(ACROSS);
    e.set_input(0, 0, 4, "Võ Anh Thư").unwrap();
    exec(
        &mut e,
        &json!({"cmd": "merge", "sheet": 0, "range": {"r0": 1, "c0": 3, "r1": 2, "c1": 3}}),
    )
    .unwrap();
    let cmd = json!({"cmd": "flashFill", "sheet": 0, "row": 1, "col": 2});
    exec(&mut e, &cmd).unwrap();
    assert_eq!(row_text(&e, 1, 5)[2..], ["TTB", "", ""]);
}

#[test]
fn flash_fill_suggests_along_a_row_while_typing() {
    let mut e = sheet(ACROSS);
    let ask = |e: &mut SheetEngine, t: &str| {
        exec(
            e,
            &json!({"cmd": "flashFillPreview", "sheet": 0, "row": 1, "col": 2, "text": t}),
        )
        .unwrap()
    };
    assert_eq!(
        ask(&mut e, "TT"),
        json!({"cells": [[3, "LMT"]], "across": true})
    );
    assert_eq!(ask(&mut e, "X")["cells"], json!([]));
    // Accepting: the typed cell, then the row.
    e.set_input(0, 1, 2, "TTB").unwrap();
    let cmd = json!({"cmd": "flashFill", "sheet": 0, "row": 1, "col": 2, "across": true});
    assert_eq!(exec(&mut e, &cmd).unwrap()["filled"], 1);
    assert_eq!(text(&e, 1, 3), "LMT");
}

#[test]
fn a_table_filled_downwards_never_reads_the_rows_above() {
    // No pattern for the codes; across, "An" would copy the name above.
    let mut e = sheet(&[
        (0, 0, "Tên"),
        (0, 1, "Mã"),
        (1, 0, "An"),
        (1, 1, "7Q"),
        (2, 0, "An"),
        (3, 0, "Bình"),
    ]);
    let cmd = json!({"cmd": "flashFill", "sheet": 0, "row": 2, "col": 1});
    assert_eq!(exec(&mut e, &cmd).unwrap()["found"], false);
    assert_eq!(text(&e, 2, 1), "");
}

/// A suggestion comes where a column is being filled: not for numbers, not over a cell, not in
/// the only gap of a full column.
#[test]
fn suggestions_come_for_text_typed_in_an_empty_stretch() {
    let mut e = sheet(&[
        (0, 0, "Nguyễn Văn An 07"),
        (0, 1, "Nguyễn"),
        (0, 2, "07"),
        (1, 0, "Trần Thị Bích 15"),
        (2, 0, "Lê Minh Tuấn 21"),
        (3, 0, "Phạm Hùng 30"),
    ]);
    let ask = |e: &mut SheetEngine, col: u32, t: &str| {
        let cmd = json!({"cmd": "flashFillPreview", "sheet": 0, "row": 1, "col": col, "text": t});
        exec(e, &cmd).unwrap()["cells"].clone()
    };
    assert_eq!(ask(&mut e, 1, "Tr"), json!([[2, "Lê"], [3, "Phạm"]]));
    assert_eq!(ask(&mut e, 2, "15"), json!([]));
    // The next cell is filled.
    e.set_input(0, 2, 1, "Lê").unwrap();
    assert_eq!(ask(&mut e, 1, "Tr"), json!([]));
    e.set_input(0, 2, 1, "").unwrap();
    // The cell itself is filled.
    e.set_input(0, 1, 1, "x").unwrap();
    assert_eq!(ask(&mut e, 1, "Tr"), json!([]));
    e.set_input(0, 1, 1, "").unwrap();
    assert_eq!(ask(&mut e, 1, "Tr"), json!([[2, "Lê"], [3, "Phạm"]]));
}

/// Long texts with many parts would be compared for seconds: the suggestion is given up.
#[test]
fn a_suggestion_is_given_up_when_it_takes_long() {
    let long = |i: u32| -> String {
        let parts = (0..60).map(|k| format!("a{}.b-{}", (i + k) % 10, k % 7));
        parts.collect::<Vec<_>>().join(",")
    };
    let mut cells = Vec::new();
    for r in 0..20 {
        for c in 1..20 {
            cells.push((r, c, long(r + c)));
        }
    }
    cells.push((0, 0, long(3)));
    let mut e = SheetEngine::new();
    e.new_workbook("t.xlsx").unwrap();
    e.set_inputs(0, &cells).unwrap();
    let cmd = json!({"cmd": "flashFillPreview", "sheet": 0, "row": 1, "col": 0, "text": "a4"});
    let from = std::time::Instant::now();
    assert_eq!(exec(&mut e, &cmd).unwrap()["cells"], json!([]));
    // 50 ms in a release build. The limit is wide: a busy machine takes 3 s in a debug build.
    assert!(from.elapsed().as_secs() < 20, "{:?}", from.elapsed());
}
