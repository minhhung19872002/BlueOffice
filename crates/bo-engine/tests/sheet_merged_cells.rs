//! Editing around merged cells: only the top-left cell shows, so nothing may be written
//! where it is saved but never seen. Expected results were read off desktop Excel.

// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::sheet::{MERGED_PART, MERGED_SIZE};
use bo_engine::SheetEngine;
use serde_json::{json, Value};

/// A17:C18 merged with "top", F1:H3 filled with s1…s9.
fn book() -> SheetEngine {
    let mut e = SheetEngine::new();
    e.new_workbook("a.xlsx").unwrap();
    run(
        &mut e,
        json!({"cmd": "merge", "sheet": 0, "range": rng("A17:C18")}),
    );
    put(&mut e, "A17", "top");
    for n in 0..9u32 {
        let at = format!("{}{}", ["F", "G", "H"][(n % 3) as usize], n / 3 + 1);
        put(&mut e, &at, &format!("s{}", n + 1));
    }
    e
}

fn cell(a: &str) -> (u32, u32) {
    let c = bo_model::sheet::CellRange::parse(a).unwrap().first;
    (c.row, c.col)
}

fn rng(a: &str) -> Value {
    let r = bo_model::sheet::CellRange::parse(a).unwrap();
    json!({"r0": r.first.row, "c0": r.first.col, "r1": r.last.row, "c1": r.last.col})
}

fn try_run(e: &mut SheetEngine, c: &Value) -> Result<Value, String> {
    e.exec_json(&c.to_string())
        .map(|s| serde_json::from_str(&s).unwrap_or(Value::Null))
        .map_err(|e| e.to_string())
}

#[allow(clippy::needless_pass_by_value)] // called with `json!` literals
fn run(e: &mut SheetEngine, c: Value) -> Value {
    try_run(e, &c).unwrap_or_else(|m| panic!("{c}: {m}"))
}

fn put(e: &mut SheetEngine, a: &str, text: &str) {
    let (r, c) = cell(a);
    run(
        e,
        json!({"cmd": "setInputs", "sheet": 0, "cells": [[r, c, text]]}),
    );
}

/// What the cell holds, also when a merged range covers it.
fn holds(e: &SheetEngine, a: &str) -> String {
    let (r, c) = cell(a);
    let ws = &e.workbook().unwrap().sheets[0];
    ws.cell(r, c).map_or(String::new(), |c| match &c.formula {
        Some(f) => format!("={}", f.text),
        None => match &c.value {
            bo_model::sheet::CellValue::Text(t) => t.clone(),
            bo_model::sheet::CellValue::Number(n) => n.to_string(),
            _ => String::new(),
        },
    })
}

fn merges(e: &SheetEngine) -> Vec<String> {
    let mut m: Vec<String> = e.workbook().unwrap().sheets[0]
        .merges
        .iter()
        .map(ToString::to_string)
        .collect();
    m.sort();
    m
}

fn copy(e: &mut SheetEngine, from: &str, to: &str, cut: bool, mode: &str) -> Result<Value, String> {
    run(
        e,
        json!({"cmd": "copy", "sheet": 0, "range": rng(from), "cut": cut}),
    );
    let (r, c) = cell(to);
    try_run(
        e,
        &json!({"cmd": "paste", "sheet": 0, "row": r, "col": c, "range": rng(to), "mode": mode}),
    )
}

#[test]
fn typing_in_a_covered_cell_reaches_the_one_that_shows() {
    let mut e = book();
    put(&mut e, "B17", "TWICE");
    assert_eq!(holds(&e, "A17"), "TWICE");
    assert_eq!(holds(&e, "B17"), "");
    // The call hosts use for typed text and pasted tables follows the same rule.
    e.set_inputs(0, &[(17, 2, "again".into())]).unwrap();
    assert_eq!(
        (holds(&e, "A17"), holds(&e, "C18")),
        ("again".into(), String::new())
    );
    let table = [(15, 1, "a".into()), (16, 1, "b".into())];
    assert!(e
        .set_inputs(0, &table)
        .unwrap_err()
        .to_string()
        .contains(MERGED_PART));
}

#[test]
fn a_block_of_text_is_refused_where_it_would_be_hidden() {
    let mut e = book();
    let block =
        |b: &str| json!({"cmd": "setInputs", "sheet": 0, "cells": [[15, 1, "a"], [16, 1, b]]});
    let refused = try_run(&mut e, &block("b")).unwrap_err();
    assert!(refused.contains(MERGED_PART), "{refused}");
    assert_eq!(holds(&e, "B16"), "");
    run(&mut e, block(""));
    assert_eq!(
        (holds(&e, "B16"), holds(&e, "A17")),
        ("a".into(), "top".into())
    );
}

#[test]
fn ctrl_enter_fills_each_merged_cell_once() {
    let mut e = book();
    run(
        &mut e,
        json!({"cmd": "fillInputs", "sheet": 0, "row": 14, "col": 0, "text": "x", "ranges": [rng("A15:D20")]}),
    );
    for a in ["A15", "B16", "A17", "D17", "D18", "C19"] {
        assert_eq!(holds(&e, a), "x", "{a}");
    }
    for a in ["B17", "C17", "A18", "B18", "C18"] {
        assert_eq!(holds(&e, a), "", "{a}");
    }
}

#[test]
fn pasting_onto_merged_cells() {
    // One cell goes into the merged one.
    let mut e = book();
    copy(&mut e, "F1", "A17:C18", false, "all").unwrap();
    assert_eq!(
        (holds(&e, "A17"), holds(&e, "B17")),
        ("s1".into(), String::new())
    );
    assert_eq!(merges(&e), ["A17:C18"]);
    // A block that cuts through is refused, one that covers it splits it.
    for to in ["A17", "B16"] {
        let refused = copy(&mut book(), "F1:G2", to, false, "all").unwrap_err();
        assert!(refused.contains(MERGED_PART), "{to}: {refused}");
    }
    let mut e = book();
    copy(&mut e, "F1:H3", "A16", false, "all").unwrap();
    assert_eq!(merges(&e), Vec::<String>::new());
    assert_eq!(
        (holds(&e, "A17"), holds(&e, "C18")),
        ("s4".into(), "s9".into())
    );
    let mut e = book();
    copy(&mut e, "F1", "A17:C20", false, "all").unwrap();
    assert_eq!(merges(&e), Vec::<String>::new());
    assert_eq!(holds(&e, "B18"), "s1");
    // Cut cells split what they land on.
    let mut e = book();
    copy(&mut e, "F1:G2", "B16", true, "all").unwrap();
    assert_eq!(merges(&e), Vec::<String>::new());
    assert_eq!(
        (holds(&e, "A17"), holds(&e, "B17")),
        ("top".into(), "s4".into())
    );
    // Values never go where they do not show.
    let refused = copy(&mut book(), "F1:H2", "A17", false, "values").unwrap_err();
    assert!(refused.contains(MERGED_PART), "{refused}");
}

#[test]
fn a_copied_merged_cell_stays_merged() {
    let mut e = book();
    put(&mut e, "B19", "old");
    copy(&mut e, "A17:C18", "A19", false, "all").unwrap();
    assert_eq!(merges(&e), ["A17:C18", "A19:C20"]);
    assert_eq!(
        (holds(&e, "A19"), holds(&e, "B19")),
        ("top".into(), String::new())
    );
    let mut e = book();
    copy(&mut e, "A17:C18", "E17", true, "all").unwrap();
    assert_eq!(merges(&e), ["E17:G18"]);
    assert_eq!(
        (holds(&e, "A17"), holds(&e, "E17")),
        (String::new(), "top".into())
    );
}

#[test]
fn dragging_the_fill_handle_over_merged_cells() {
    let fill = |e: &mut SheetEngine, s: &str, t: &str| {
        try_run(
            e,
            &json!({"cmd": "autofill", "sheet": 0, "source": rng(s), "target": rng(t), "mode": "series"}),
        )
    };
    for (s, t) in [
        ("B15:B16", "B15:B20"),
        ("A16:C16", "A16:C20"),
        ("A17:C18", "A17:C21"),
    ] {
        let refused = fill(&mut book(), s, t).unwrap_err();
        assert!(refused.contains(MERGED_SIZE), "{s} {t}: {refused}");
    }
    let mut e = book();
    put(&mut e, "A17", "5");
    fill(&mut e, "A17:C18", "A17:C22").unwrap();
    assert_eq!(merges(&e), ["A17:C18", "A19:C20", "A21:C22"]);
    assert_eq!(
        (holds(&e, "A19"), holds(&e, "A21")),
        ("6".into(), "7".into())
    );
    let mut e = book();
    put(&mut e, "A17", "=F5");
    fill(&mut e, "A17:C18", "A13:C18").unwrap();
    assert_eq!(
        (holds(&e, "A15"), holds(&e, "A13")),
        ("=F3".into(), "=F1".into())
    );
    // A block with a merge in it is repeated as a whole.
    let mut e = book();
    for a in ["A15", "B15", "C15"] {
        put(&mut e, a, "r");
    }
    fill(&mut e, "A15:C18", "A15:C26").unwrap();
    assert_eq!(merges(&e), ["A17:C18", "A21:C22", "A25:C26"]);
    assert_eq!(
        (
            holds(&e, "B19"),
            holds(&e, "A21"),
            holds(&e, "B23"),
            holds(&e, "B21")
        ),
        ("r".into(), "top".into(), "r".into(), String::new())
    );
}

#[test]
fn fill_down_and_right() {
    let dir = |e: &mut SheetEngine, r: &str, d: &str| {
        run(
            e,
            json!({"cmd": "fillDir", "sheet": 0, "range": rng(r), "dir": d}),
        )
    };
    let mut e = book();
    put(&mut e, "B20", "b");
    dir(&mut e, "A17:C20", "down");
    assert_eq!(merges(&e), ["A17:C18", "A19:C20"]);
    assert_eq!(
        (holds(&e, "A19"), holds(&e, "B20")),
        ("top".into(), String::new())
    );
    dir(&mut e, "A17:F18", "right");
    assert_eq!(holds(&e, "D17"), "top");
    // Merges further down: nothing is filled, nothing is lost.
    let mut e = book();
    put(&mut e, "B15", "b");
    dir(&mut e, "A15:C20", "down");
    assert_eq!(
        (holds(&e, "A17"), holds(&e, "B17"), holds(&e, "B19")),
        ("top".into(), String::new(), String::new())
    );
}

#[test]
fn flash_fill_stops_at_a_merged_cell() {
    let mut e = book();
    for (r, t) in [
        (14, "ab cd"),
        (15, "ef gh"),
        (16, "ij kl"),
        (17, "mn op"),
        (18, "qr st"),
        (19, "uv wx"),
    ] {
        put(&mut e, &format!("D{r}"), t);
    }
    put(&mut e, "C14", "ab");
    run(
        &mut e,
        json!({"cmd": "flashFill", "sheet": 0, "row": 14, "col": 2}),
    );
    assert_eq!(
        (holds(&e, "C15"), holds(&e, "C16")),
        ("ef".into(), "ij".into())
    );
    assert_eq!(
        (holds(&e, "A17"), holds(&e, "C17"), holds(&e, "C18")),
        ("top".into(), String::new(), String::new())
    );
}

#[test]
fn sorting_and_series_over_uneven_merges_are_refused() {
    let mut e = book();
    let sort = json!({"cmd": "sort", "sheet": 0, "range": rng("A15:C20"), "keys": [{"col": 0}], "hasHeader": false});
    let refused = try_run(&mut e, &sort).unwrap_err();
    assert!(refused.contains(MERGED_SIZE), "{refused}");
    let series = json!({"cmd": "fillSeries", "sheet": 0, "range": rng("A15:C20"), "columns": true, "kind": "linear", "step": 1.0});
    let refused = try_run(&mut e, &series).unwrap_err();
    assert!(refused.contains(MERGED_SIZE), "{refused}");
}

#[test]
fn merging_keeps_the_upper_left_value() {
    let mut e = book();
    let check = |e: &mut SheetEngine, r: &str, across: bool| {
        run(
            e,
            json!({"cmd": "mergeCheck", "sheet": 0, "range": rng(r), "across": across}),
        )["loses"]
            .clone()
    };
    put(&mut e, "B22", "b");
    assert_eq!(check(&mut e, "A22:C23", false), json!(false));
    put(&mut e, "C23", "c");
    put(&mut e, "F9", "=B22");
    assert_eq!(check(&mut e, "A22:C23", false), json!(true));
    assert_eq!(check(&mut e, "A22:C23", true), json!(false));
    run(
        &mut e,
        json!({"cmd": "merge", "sheet": 0, "range": rng("A22:C23")}),
    );
    assert_eq!(
        (holds(&e, "A22"), holds(&e, "B22"), holds(&e, "C23")),
        ("b".into(), String::new(), String::new())
    );
    assert_eq!(holds(&e, "F9"), "=A22", "references follow the value");
    assert!(e.undo().unwrap());
    assert_eq!(
        (holds(&e, "B22"), holds(&e, "C23"), holds(&e, "F9")),
        ("b".into(), "c".into(), "=B22".into())
    );
    run(
        &mut e,
        json!({"cmd": "merge", "sheet": 0, "range": rng("A22:C23"), "across": true}),
    );
    assert_eq!(
        (holds(&e, "A22"), holds(&e, "A23")),
        ("b".into(), "c".into())
    );
}

#[test]
fn values_a_file_holds_under_a_merge_are_kept_and_show_when_split() {
    let mut wb = bo_model::sheet::Workbook::new();
    let ws = &mut wb.sheets[0];
    ws.merges
        .push(bo_model::sheet::CellRange::parse("A2:B3").unwrap());
    for (k, v) in [((1, 0), "top"), ((2, 0), "hidden")] {
        ws.cells.entry(k).or_default().value = bo_model::sheet::CellValue::Text(v.into());
    }
    ws.cells.entry((1, 1)).or_default().value = bo_model::sheet::CellValue::Number(7.0);
    let mut e = SheetEngine::new();
    e.load(wb, "a.xlsx").unwrap();
    // Not found while nobody can see it, and a jump along the data passes it by.
    let hits = run(&mut e, json!({"cmd": "find", "query": "hidden"}));
    assert_eq!(hits["matches"], json!([]));
    let edge = run(
        &mut e,
        json!({"cmd": "dataEdge", "sheet": 0, "row": 9, "col": 1, "dir": "up"}),
    );
    assert_eq!(edge, json!({"row": 0, "col": 1}));
    // An edit elsewhere and a save keep them.
    put(&mut e, "D9", "x");
    let saved = e.save("xlsx", 0).unwrap();
    let mut e = SheetEngine::new();
    e.open(&saved, "a.xlsx").unwrap();
    assert_eq!(
        (holds(&e, "B2"), holds(&e, "A3")),
        ("7".into(), "hidden".into())
    );
    run(
        &mut e,
        json!({"cmd": "unmerge", "sheet": 0, "range": rng("A2:B3")}),
    );
    let hits = run(&mut e, json!({"cmd": "find", "query": "hidden"}));
    assert_eq!(hits["matches"].as_array().map(Vec::len), Some(1));
}
