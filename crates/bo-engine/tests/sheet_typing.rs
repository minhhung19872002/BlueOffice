//! Typing in a large sheet: what the editor asks for with every cell typed must not hold the
//! workbook, or the next change waits behind it.

#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use bo_model::sheet::{Cell, CellValue, Workbook};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const COLS: u32 = 10;

/// Numbers, a column of names, every tenth cell of the last column a formula.
fn book(rows: u32) -> SheetEngine {
    let mut wb = Workbook::new();
    let ws = &mut wb.sheets[0];
    for r in 0..rows {
        for c in 0..COLS {
            let cell = match c {
                0 => Cell::new(CellValue::Text(format!("Khách {r} An"))),
                9 if r % 10 == 0 => Cell::default().with_formula(&format!("B{0}*2", r + 1)),
                _ => Cell::new(CellValue::Number(f64::from((r * 31 + c * 7) % 1000))),
            };
            ws.cells.insert((r, c), cell);
        }
    }
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(&bo_xlsx::write_xlsx(&wb).unwrap(), "a.xlsx")
        .unwrap();
    e
}

/// Types in 20 cells one below the other, with the calls of the editor around each; the
/// longest call and its command.
fn longest_call(e: &mut SheetEngine, row: u32, col: u32, texts: &[&str]) -> (Duration, String) {
    let mut worst = (Duration::ZERO, String::new());
    let mut timed = |e: &mut SheetEngine, what: &str, f: &dyn Fn(&mut SheetEngine)| {
        let from = Instant::now();
        f(e);
        let took = from.elapsed();
        if took > worst.0 {
            worst = (took, what.to_owned());
        }
    };
    let rules = json!({});
    for i in 0..20 {
        let (r, text) = (row + i, texts[i as usize % texts.len()]);
        let view = json!({ "sheet": 0, "scrollX": 0.0, "scrollY": f64::from(row) * 15.0,
            "width": 950.0, "height": 420.0 });
        let typing = json!({ "cmd": "flashFillPreview", "sheet": 0, "row": r, "col": col,
            "text": text });
        let after = [
            json!({ "cmd": "errorCheck", "sheet": 0, "rules": rules, "view": view }),
            json!({ "cmd": "inspect", "accessibilityOnly": true }),
            json!({ "cmd": "formatState", "sheet": 0, "row": r + 1, "col": col }),
            json!({ "cmd": "validation", "sheet": 0, "row": r + 1, "col": col }),
            json!({ "cmd": "notes", "sheet": 0, "view": view }),
            json!({ "cmd": "comments", "sheet": 0 }),
            json!({ "cmd": "tables", "sheet": 0 }),
            json!({ "cmd": "calcOptions" }),
        ];
        let run = |cmd: &Value| {
            let json = cmd.to_string();
            move |e: &mut SheetEngine| {
                e.exec_json(&json).expect("command");
            }
        };
        let name = |cmd: &Value| cmd["cmd"].as_str().unwrap_or_default().to_owned();
        timed(e, "flashFillPreview", &run(&typing));
        timed(e, "setInputs", &|e| {
            e.set_inputs(0, &[(r, col, text.to_owned())]).expect("set");
        });
        for cmd in &after {
            timed(e, &name(cmd), &run(cmd));
        }
    }
    worst
}

/// Where someone types: over full cells, in the empty column beside the data (after an
/// example), and below the last row.
fn places(rows: u32) -> [(u32, u32, &'static [&'static str]); 4] {
    [
        (13, 9, &["7", "8.5"]),
        (13, 4, &["Khách", "x"]),
        (1, COLS, &["An", "Khách 3"]),
        (rows, 0, &["Khách mới An", "5"]),
    ]
}

/// The same answers in a small sheet, in every build.
#[test]
fn typing_asks_for_nothing_slow() {
    let mut e = book(2_000);
    e.set_input(0, 0, COLS, "An").unwrap();
    for (row, col, texts) in places(2_000) {
        let (took, what) = longest_call(&mut e, row, col, texts);
        assert!(
            took < Duration::from_secs(2),
            "{what} at {row}, {col}: {took:?}"
        );
    }
}

/// `cargo test --release -p bo-engine --test sheet_typing -- --ignored --nocapture`
#[test]
#[ignore = "1 million cells: needs a release build"]
fn typing_twenty_cells_among_a_million() {
    let rows = 1_000_000 / COLS;
    let mut e = book(rows);
    e.set_input(0, 0, COLS, "An").unwrap();
    for (row, col, texts) in places(rows) {
        let (took, what) = longest_call(&mut e, row, col, texts);
        println!("row {row}, column {col}: longest {what} {took:?}");
        assert!(
            took < Duration::from_millis(100),
            "{what} at {row}, {col}: {took:?}"
        );
    }
}

/// The parts of the error check together are the check of the whole sheet.
#[test]
fn the_error_check_comes_in_parts() {
    let mut e = book(30_000);
    e.set_input(0, 5, 3, "'42").unwrap();
    e.set_input(0, 29_990, 9, "=1/0").unwrap();
    let ask = |e: &mut SheetEngine, v: Value| -> Value {
        serde_json::from_str(&e.exec_json(&v.to_string()).unwrap()).unwrap()
    };
    let all = ask(&mut e, json!({ "cmd": "errorCheck", "sheet": 0 }));
    let (mut found, mut from, mut parts) = (Vec::new(), json!([0, 0]), 0);
    while !from.is_null() {
        let v = ask(
            &mut e,
            json!({ "cmd": "errorCheck", "sheet": 0, "from": from }),
        );
        found.extend(v["found"].as_array().unwrap().iter().cloned());
        from = v["next"].clone();
        parts += 1;
    }
    assert_eq!(Value::from(found), all);
    assert!(all.as_array().unwrap().len() >= 2);
    assert!((3..20).contains(&parts), "{parts} parts");
    // On the screen: the first of them only.
    let view = json!({ "scrollX": 0.0, "scrollY": 0.0, "width": 900.0, "height": 400.0 });
    let near = ask(
        &mut e,
        json!({ "cmd": "errorCheck", "sheet": 0, "view": view }),
    );
    assert_eq!(near, json!([all[0]]));
}

/// The state in the status bar is that of the whole report.
#[test]
fn the_accessibility_issues_alone_are_those_of_the_report() {
    let mut e = book(50);
    let light = json!({ "cmd": "format", "sheet": 0,
        "range": { "r0": 3, "c0": 2, "r1": 9, "c1": 4 }, "patch": { "fontColor": "EEEEEE" } });
    e.exec_json(&light.to_string()).unwrap();
    let ask = |e: &mut SheetEngine, v: Value| -> Value {
        serde_json::from_str(&e.exec_json(&v.to_string()).unwrap()).unwrap()
    };
    let whole = ask(&mut e, json!({ "cmd": "inspect" }));
    let part = ask(
        &mut e,
        json!({ "cmd": "inspect", "accessibilityOnly": true }),
    );
    assert_eq!(part["accessibility"], whole["accessibility"]);
    assert_eq!(part["issueCount"], whole["issueCount"]);
    let contrast = |v: &Value| v["rule"] == "contrast";
    let issues = whole["accessibility"].as_array().unwrap();
    assert_eq!(
        issues.iter().filter(|v| contrast(v)).count(),
        1,
        "{issues:?}"
    );
    assert_eq!(part["compatibility"], json!([]));
}
