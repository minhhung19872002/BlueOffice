//! Go To Special, Find with its options, Clear, Fill and the parts of Paste Special.

use crate::sheet::SheetEngine;
use serde_json::{json, Value};

fn engine() -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.set_locale("en-US");
    e.new_workbook("Book1.xlsx").unwrap();
    e
}

#[allow(clippy::needless_pass_by_value)]
fn run(e: &mut SheetEngine, v: Value) -> Value {
    let s = e.exec_json(&v.to_string()).unwrap();
    serde_json::from_str(&s).unwrap()
}

fn rng(a1: &str) -> Value {
    let r = bo_model::sheet::CellRange::parse(a1).unwrap();
    json!({ "r0": r.first.row, "c0": r.first.col, "r1": r.last.row, "c1": r.last.col })
}

fn a1(v: &Value) -> String {
    let n = |k: &str| u32::try_from(v[k].as_u64().unwrap()).unwrap();
    let cell = |r: u32, c: u32| format!("{}{}", bo_model::sheet::col_to_letters(c), r + 1);
    let (a, b) = (cell(n("r0"), n("c0")), cell(n("r1"), n("c1")));
    if a == b {
        a
    } else {
        format!("{a}:{b}")
    }
}

fn put(e: &mut SheetEngine, sheet: usize, cells: &[(u32, u32, &str)]) {
    let cells: Vec<_> = cells
        .iter()
        .map(|(r, c, t)| (*r, *c, (*t).to_owned()))
        .collect();
    e.set_inputs(sheet, &cells).unwrap();
}

#[allow(clippy::needless_pass_by_value)]
fn special(e: &mut SheetEngine, ranges: &str, kind: &str, more: Value) -> Vec<String> {
    let r = rng(ranges);
    let mut cmd = json!({ "cmd": "specialCells", "sheet": 0, "ranges": [r],
        "row": r["r0"], "col": r["c0"], "kind": kind });
    for (k, v) in more.as_object().unwrap() {
        cmd[k] = v.clone();
    }
    run(e, cmd)["ranges"]
        .as_array()
        .unwrap()
        .iter()
        .map(a1)
        .collect()
}

/// Input of a cell, as the formula bar shows it.
fn input(e: &SheetEngine, sheet: usize, r: u32, c: u32) -> String {
    let ws = &e.workbook().unwrap().sheets[sheet];
    ws.cell(r, c).map(|c| e.input_of(c)).unwrap_or_default()
}

fn sample() -> SheetEngine {
    let mut e = engine();
    put(
        &mut e,
        0,
        &[
            (0, 0, "Name"),
            (0, 1, "Price"),
            (1, 0, "Tea"),
            (1, 1, "10"),
            (2, 0, "Coffee"),
            (2, 1, "20"),
            (4, 1, "=SUM(B2:B3)"),
            (4, 2, "=1/0"),
        ],
    );
    e
}

#[test]
fn cells_of_a_kind() {
    let mut e = sample();
    let none = json!({});
    assert_eq!(special(&mut e, "A1", "constants", none.clone()), ["A1:B3"]);
    let numbers = json!({ "values": { "text": false, "logicals": false, "errors": false } });
    assert_eq!(special(&mut e, "A1", "constants", numbers), ["B2:B3"]);
    assert_eq!(special(&mut e, "A1", "formulas", none.clone()), ["B5:C5"]);
    let errors = json!({ "values": { "text": false, "logicals": false, "numbers": false } });
    assert_eq!(special(&mut e, "A1", "formulas", errors), ["C5"]);
    // More than one cell: only inside the selection.
    assert_eq!(
        special(&mut e, "B1:B2", "constants", none.clone()),
        ["B1:B2"]
    );
    assert_eq!(
        special(&mut e, "A1", "blanks", none.clone()),
        ["C1:C3", "A4:C4", "A5"]
    );
    assert_eq!(special(&mut e, "A1", "lastCell", none.clone()), ["C5"]);
    assert_eq!(special(&mut e, "A1:B2", "rowDifferences", none), ["B1:B2"]);
}

#[test]
fn linked_cells_direct_or_all() {
    let mut e = engine();
    put(
        &mut e,
        0,
        &[(0, 0, "1"), (0, 1, "=A1*2"), (0, 2, "=B1+1"), (3, 0, "7")],
    );
    let direct = json!({ "same": true });
    assert_eq!(special(&mut e, "C1", "precedents", direct.clone()), ["B1"]);
    let all = special(&mut e, "C1", "precedents", json!({}));
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!(special(&mut e, "A1", "dependents", direct), ["B1"]);
    assert_eq!(special(&mut e, "A1", "dependents", json!({})), ["B1:C1"]);
    assert_eq!(
        special(&mut e, "A4", "dependents", json!({})),
        Vec::<String>::new()
    );
}

/// Links to other sheets: this sheet comes first, or the sheet of the first link.
#[test]
fn linked_cells_of_other_sheets() {
    let mut e = engine();
    e.add_sheet(Some("Two")).unwrap();
    put(&mut e, 1, &[(1, 1, "=Sheet1!C5"), (8, 5, "=Sheet1!C9")]);
    put(
        &mut e,
        0,
        &[
            (0, 0, "=Two!B2"),
            (1, 0, "=Two!B2+C5"),
            (2, 0, "=Two!B2:C4+Two!F9"),
            (4, 2, "=C9"),
        ],
    );
    let mut go = |cell: &str, kind: &str, more: Value| {
        let r = rng(cell);
        let mut cmd = json!({ "cmd": "specialCells", "sheet": 0, "ranges": [r], "row": r["r0"],
            "col": r["c0"], "kind": kind, "same": true });
        for (k, v) in more.as_object().unwrap() {
            cmd[k] = v.clone();
        }
        let got = run(&mut e, cmd);
        let list: Vec<String> = got["ranges"].as_array().unwrap().iter().map(a1).collect();
        (got["sheet"].as_u64().unwrap_or(0), list.join(","))
    };
    let first = json!({ "first": true });
    assert_eq!(go("A1", "precedents", json!({})), (1, "B2".into()));
    assert_eq!(go("A2", "precedents", json!({})), (0, "C5".into()));
    assert_eq!(go("A2", "precedents", first.clone()), (1, "B2".into()));
    assert_eq!(go("A3", "precedents", json!({})), (1, "B2:C4,F9".into()));
    // An empty cell that formulas read.
    assert_eq!(go("C9", "dependents", json!({})), (0, "C5".into()));
    let all = json!({ "same": false });
    assert_eq!(go("C9", "dependents", all).1, "A1:A3,C5");
    assert_eq!(go("A2", "dependents", first), (0, String::new()));
}

#[test]
fn copied_formulas_do_not_differ() {
    let mut e = engine();
    put(
        &mut e,
        0,
        &[
            (0, 0, "1"),
            (0, 1, "=A1*2"),
            (1, 0, "2"),
            (1, 1, "=A2*2"),
            (2, 0, "3"),
            (2, 1, "=A3*3"),
        ],
    );
    assert_eq!(
        special(&mut e, "B1:B3", "columnDifferences", json!({})),
        ["B3"]
    );
}

#[test]
fn visible_cells_leave_out_hidden_rows() {
    let mut e = sample();
    run(
        &mut e,
        json!({ "cmd": "hide", "sheet": 0, "rows": true, "first": 1, "last": 1, "hidden": true }),
    );
    assert_eq!(
        special(&mut e, "A1:B3", "visible", json!({})),
        ["A1:B1", "A3:B3"]
    );
}

fn found(e: &mut SheetEngine, spec: &Value) -> Vec<String> {
    let v = run(e, json!({ "cmd": "findCells", "spec": spec }));
    let cell = |m: &Value| {
        let r = m["row"].as_u64().unwrap() + 1;
        let c = u32::try_from(m["col"].as_u64().unwrap()).unwrap();
        format!("{}{r}", bo_model::sheet::col_to_letters(c))
    };
    v["matches"].as_array().unwrap().iter().map(cell).collect()
}

#[test]
fn find_with_wildcards_order_and_format() {
    let mut e = sample();
    assert_eq!(found(&mut e, &json!({ "query": "?ea" })), ["A2"]);
    assert_eq!(
        found(&mut e, &json!({ "query": "c*e", "wholeCell": true })),
        ["A3"]
    );
    assert_eq!(found(&mut e, &json!({ "query": "2" })), ["B3", "B5"]);
    // The result 30 is shown, the formula is typed.
    let values = json!({ "query": "30", "lookIn": "values" });
    assert_eq!(found(&mut e, &values), ["B5"]);
    assert_eq!(
        found(&mut e, &json!({ "query": "30" })),
        Vec::<String>::new()
    );
    let down = json!({ "query": "e", "byColumns": true });
    assert_eq!(found(&mut e, &down), ["A1", "A2", "A3", "B1"]);
    // Only in the selected cells.
    let part = json!({ "query": "e", "sheet": 0, "ranges": [rng("A2"), rng("B1:C1")] });
    assert_eq!(found(&mut e, &part), ["B1", "A2"]);
    run(
        &mut e,
        json!({ "cmd": "format", "sheet": 0, "range": rng("A2"), "patch": { "bold": true } }),
    );
    assert_eq!(
        found(&mut e, &json!({ "format": { "bold": true } })),
        ["A2"]
    );
}

/// A colour of the theme and the same digits find each other.
#[test]
fn formats_with_colours_of_the_theme() {
    let mut e = sample();
    let mut fill = |at: &str, color: &str| {
        let patch = json!({ "fillColor": color });
        run(
            &mut e,
            json!({ "cmd": "format", "sheet": 0, "range": rng(at), "patch": patch }),
        );
    };
    fill("A1", "000000@5,0");
    fill("A2", "000000@5,0.4");
    let state = |e: &mut SheetEngine, row: u32| {
        let v = run(
            e,
            json!({ "cmd": "formatState", "sheet": 0, "row": row, "col": 0 }),
        );
        v["fillColorText"].as_str().unwrap().to_owned()
    };
    let accent = state(&mut e, 0);
    assert!(accent.ends_with("@5,0"), "{accent}");
    let digits = accent[..6].to_owned();
    let patch = json!({ "fillColor": digits });
    run(
        &mut e,
        json!({ "cmd": "format", "sheet": 0, "range": rng("B2"), "patch": patch }),
    );
    for color in [&accent, &digits] {
        let spec = json!({ "format": { "fillColor": color } });
        assert_eq!(found(&mut e, &spec), ["A1", "B2"], "{color}");
    }
    let tinted = state(&mut e, 1);
    let spec = json!({ "format": { "fillColor": tinted } });
    assert_eq!(found(&mut e, &spec), ["A2"]);
}

#[test]
fn replace_text_and_format_in_one_step() {
    let mut e = sample();
    let steps = e.history_len();
    let v = run(
        &mut e,
        json!({ "cmd": "replaceCells", "spec": { "query": "f*e" }, "with": "la",
            "format": { "bold": true } }),
    );
    assert_eq!(v["count"], 1);
    assert_eq!(input(&e, 0, 2, 0), "Cola");
    assert_eq!(
        found(&mut e, &json!({ "format": { "bold": true } })),
        ["A3"]
    );
    assert_eq!(e.history_len(), steps + 1);
    e.undo().unwrap();
    assert_eq!(input(&e, 0, 2, 0), "Coffee");
}

#[test]
fn links_are_cleared_from_the_selection_only() {
    let mut e = sample();
    let link = bo_model::sheet::Hyperlink {
        range: bo_model::sheet::CellRange::parse("A1:A3").unwrap(),
        target: Some("https://example.com/".into()),
        ..Default::default()
    };
    e.edit(0, crate::sheet::cmd::Recalc::No, |wb, _| {
        wb.sheets[0].hyperlinks.push(link);
        Ok(())
    })
    .unwrap();
    run(
        &mut e,
        json!({ "cmd": "clearLinks", "sheet": 0, "ranges": [rng("A2")] }),
    );
    let ws = &e.workbook().unwrap().sheets[0];
    let left: Vec<String> = ws.hyperlinks.iter().map(|h| h.range.to_string()).collect();
    assert_eq!(left, ["A1", "A3"]);
    e.undo().unwrap();
    assert_eq!(e.workbook().unwrap().sheets[0].hyperlinks.len(), 1);
}

#[test]
fn fill_up_and_left() {
    let mut e = engine();
    put(&mut e, 0, &[(3, 0, "7"), (3, 1, "=A4+1")]);
    run(
        &mut e,
        json!({ "cmd": "fillBack", "sheet": 0, "range": rng("A2:B4"), "up": true }),
    );
    assert_eq!(input(&e, 0, 1, 0), "7");
    assert_eq!(input(&e, 0, 1, 1), "=A2+1");
    // One column alone takes the cells on its right.
    run(
        &mut e,
        json!({ "cmd": "fillBack", "sheet": 0, "range": rng("C4"), "up": false }),
    );
    assert_eq!(input(&e, 0, 3, 2), "");
    put(&mut e, 0, &[(9, 3, "x")]);
    run(
        &mut e,
        json!({ "cmd": "fillBack", "sheet": 0, "range": rng("C10"), "up": false }),
    );
    assert_eq!(input(&e, 0, 9, 2), "x");
}

#[test]
fn fill_across_sheets_is_one_step() {
    let mut e = sample();
    e.add_sheet(Some("Other")).unwrap();
    let steps = e.history_len();
    run(
        &mut e,
        json!({ "cmd": "fillSheets", "sheet": 0, "range": rng("A1:B5"), "sheets": [1],
            "contents": true, "formats": false }),
    );
    assert_eq!(input(&e, 1, 1, 0), "Tea");
    assert_eq!(input(&e, 1, 4, 1), "=SUM(B2:B3)");
    assert_eq!(e.history_len(), steps + 1);
    e.undo().unwrap();
    assert_eq!(input(&e, 1, 1, 0), "");
}

fn paste(e: &mut SheetEngine, a: &str, aspect: &str) {
    let r = rng(a);
    run(
        e,
        json!({ "cmd": "pasteAspect", "sheet": 0, "row": r["r0"], "col": r["c0"],
            "aspect": aspect, "range": r }),
    );
}

#[test]
fn paste_one_side_of_the_cells() {
    let mut e = sample();
    run(
        &mut e,
        json!({ "cmd": "format", "sheet": 0, "range": rng("B2"),
            "patch": { "numFmt": "0.00", "bold": true } }),
    );
    run(
        &mut e,
        json!({ "cmd": "setValidationRule", "sheet": 0, "ranges": [rng("B2:B3")], "row": 1,
            "col": 1, "spec": { "kind": "custom", "formula1": "A2<>1" } }),
    );
    run(
        &mut e,
        json!({ "cmd": "copy", "sheet": 0, "range": rng("B2:B3") }),
    );
    paste(&mut e, "F2:F5", "numberFormats");
    let wb = e.workbook().unwrap();
    let xf = |r: u32| {
        let c = wb.sheets[0].cell(r, 5).unwrap();
        wb.styles.xf(c.style).unwrap().clone()
    };
    assert_eq!((xf(1).num_fmt_id, xf(3).num_fmt_id), (2, 2));
    assert_eq!(xf(1).font_id, 0);

    paste(&mut e, "F10", "validation");
    let ws = &e.workbook().unwrap().sheets[0];
    let rules: Vec<(String, Option<&str>)> = ws
        .data_validations
        .iter()
        .map(|d| (d.sqref[0].to_string(), d.formula1.as_deref()))
        .collect();
    assert_eq!(
        rules,
        [
            ("B2:B3".to_owned(), Some("A2<>1")),
            ("F10:F11".to_owned(), Some("E10<>1"))
        ]
    );

    paste(&mut e, "H1", "link");
    assert_eq!(input(&e, 0, 0, 7), "=B2");
    assert_eq!(input(&e, 0, 1, 7), "=B3");
    run(
        &mut e,
        json!({ "cmd": "copy", "sheet": 0, "range": rng("B2") }),
    );
    paste(&mut e, "I1", "link");
    assert_eq!(input(&e, 0, 0, 8), "=$B$2");
}

#[test]
fn paste_widths_only() {
    let mut e = sample();
    run(
        &mut e,
        json!({ "cmd": "resize", "sheet": 0, "rows": false, "first": 0, "last": 0, "size": 120.0 }),
    );
    run(
        &mut e,
        json!({ "cmd": "copy", "sheet": 0, "range": rng("A1:A3") }),
    );
    paste(&mut e, "E1", "widths");
    let a = e.geometry(0).unwrap().col_width(0);
    let b = e.geometry(0).unwrap().col_width(4);
    assert!((a - b).abs() < 0.01, "{a} {b}");
    assert_eq!(input(&e, 0, 0, 4), "");
}

#[test]
fn every_icon_has_a_picture() {
    let mut e = engine();
    let v = run(&mut e, json!({ "cmd": "iconPictures" }));
    for (set, icons) in v.as_object().unwrap() {
        let icons = icons.as_array().unwrap();
        assert_eq!(icons.len(), bo_sheet::icons::icon_count(set));
        assert!(
            icons.iter().all(|i| i.as_str().unwrap().starts_with('<')),
            "{set}"
        );
    }
}

#[test]
fn justify_breaks_the_text_at_the_width() {
    let mut e = engine();
    let words = "one two three four five six seven eight nine ten eleven twelve";
    put(&mut e, 0, &[(0, 0, words)]);
    let ask = json!({ "cmd": "justify", "sheet": 0, "range": rng("A1:B2") });
    let v = run(&mut e, ask);
    assert_eq!(v["problem"], "longer");
    let rows = u32::try_from(v["rows"].as_u64().unwrap()).unwrap();
    assert_eq!(input(&e, 0, 0, 0), words);
    run(
        &mut e,
        json!({ "cmd": "justify", "sheet": 0, "range": rng("A1:B2"), "extend": true }),
    );
    let lines: Vec<String> = (0..rows).map(|r| input(&e, 0, r, 0)).collect();
    assert!(lines.iter().all(|l| !l.is_empty()), "{lines:?}");
    assert_eq!(lines.join(" "), words);
    put(&mut e, 0, &[(1, 3, "5")]);
    let v = run(
        &mut e,
        json!({ "cmd": "justify", "sheet": 0, "range": rng("D1:D2") }),
    );
    assert_eq!(v["problem"], "notText");
}

#[test]
fn default_width_leaves_columns_with_their_own() {
    let mut e = engine();
    run(
        &mut e,
        json!({ "cmd": "resize", "sheet": 0, "rows": false, "first": 1, "last": 1,
            "size": 20.0, "chars": true }),
    );
    let v = run(
        &mut e,
        json!({ "cmd": "defaultWidth", "sheet": 0, "width": 12.0 }),
    );
    assert_eq!(v["size"], 12.0);
    let mut size = |i: u32| {
        run(
            &mut e,
            json!({ "cmd": "sizeOf", "sheet": 0, "rows": false, "index": i }),
        )["size"]
            .as_f64()
            .unwrap()
    };
    assert!((size(0) - 12.0).abs() < 0.1);
    assert!((size(1) - 20.0).abs() < 0.1);
}
