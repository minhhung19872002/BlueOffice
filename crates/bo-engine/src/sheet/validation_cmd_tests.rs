//! Data Validation dialog: the rule shown is the rule set, for one cell or many, and nothing
//! of a file's rules is lost. What the reference does was seen in its files and dialog.

use crate::sheet::SheetEngine;
use bo_model::sheet::DataValidation;
use serde_json::{json, Value};

fn engine(locale: &str) -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.set_locale(locale);
    e.new_workbook("Book1.xlsx").unwrap();
    e
}

#[allow(clippy::needless_pass_by_value)]
fn run(e: &mut SheetEngine, v: Value) -> Value {
    let s = e.exec_json(&v.to_string()).unwrap();
    serde_json::from_str(&s).unwrap()
}

/// `A1:B2` → a range of the commands.
fn rng(a1: &str) -> Value {
    let r = bo_model::sheet::CellRange::parse(a1).unwrap();
    json!({ "r0": r.first.row, "c0": r.first.col, "r1": r.last.row, "c1": r.last.col })
}

fn ask(e: &mut SheetEngine, a1: &str) -> Value {
    let r = rng(a1);
    run(
        e,
        json!({ "cmd": "validationRules", "sheet": 0, "ranges": [r], "row": r["r0"], "col": r["c0"] }),
    )
}

#[allow(clippy::needless_pass_by_value)]
fn set(e: &mut SheetEngine, a1: &str, spec: Value, more: Value) -> Value {
    let r = rng(a1);
    let mut cmd = json!({ "cmd": "setValidationRule", "sheet": 0, "ranges": [r],
        "row": r["r0"], "col": r["c0"], "spec": spec });
    for (k, v) in more.as_object().unwrap() {
        cmd[k] = v.clone();
    }
    run(e, cmd)
}

fn rules(e: &SheetEngine) -> Vec<DataValidation> {
    e.workbook().unwrap().sheets[0].data_validations.clone()
}

fn sqref(r: &DataValidation) -> String {
    bo_model::sheet::sqref_to_string(&r.sqref)
}

fn reopen(e: &mut SheetEngine) -> SheetEngine {
    let bytes = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::with_bundled_fonts();
    back.open(&bytes, "Book1.xlsx").unwrap();
    back
}

#[test]
fn the_rule_shown_is_the_rule_set() {
    let mut e = engine("en-US");
    let full = json!({ "kind": "whole", "operator": "between", "formula1": "1", "formula2": "10",
        "allowBlank": false, "inCellDropdown": true, "showInput": true, "promptTitle": "Count",
        "prompt": "A whole number", "showError": false, "errorStyle": "warning",
        "errorTitle": "Oops", "error": "1 to 10" });
    assert_eq!(set(&mut e, "B2:B5", full.clone(), json!({}))["ok"], true);
    let mut back = reopen(&mut e);
    for e in [&mut e, &mut back] {
        assert_eq!(ask(e, "B2:B5"), json!({ "coverage": "all", "rule": full }));
        assert_eq!(ask(e, "B4:B8")["coverage"], "part");
        assert_eq!(ask(e, "D1:D2"), json!({ "coverage": "none", "rule": null }));
    }
    // One undo step gives the sheet back.
    assert!(e.undo().unwrap());
    assert!(rules(&e).is_empty());
}

#[test]
fn a_selection_of_several_rules_is_mixed_and_same_settings_are_one() {
    let mut e = engine("en-US");
    let list = json!({ "kind": "list", "formula1": "Red, Green" });
    set(&mut e, "A1:A3", list.clone(), json!({}));
    set(&mut e, "C1:C3", list, json!({}));
    assert_eq!(rules(&e).len(), 1, "the same settings are one rule");
    assert_eq!(ask(&mut e, "A1:A3")["rule"]["formula1"], "Red,Green");
    set(
        &mut e,
        "B1:B3",
        json!({ "kind": "decimal", "operator": "greaterThan", "formula1": "1.5" }),
        json!({}),
    );
    assert_eq!(ask(&mut e, "A1:B1")["coverage"], "mixed");
    // Change every cell with the same settings.
    let more = json!({ "kind": "list", "formula1": "Red,Green,Blue", "inCellDropdown": false });
    set(&mut e, "A2", more, json!({ "same": true }));
    let r = rules(&e);
    assert_eq!(r.len(), 2);
    assert_eq!(sqref(&r[1]), "A2 A1 A3 C1:C3");
    assert!(r[1].show_drop_down, "§18.3.1.32: true hides the list");
    // Clear All: any value, no message.
    set(
        &mut e,
        "A1:C3",
        json!({ "kind": "none", "formula1": "" }),
        json!({}),
    );
    assert!(rules(&e).is_empty());
    // An error text alone is kept.
    set(
        &mut e,
        "A1",
        json!({ "kind": "none", "formula1": "", "error": "x" }),
        json!({}),
    );
    assert_eq!(ask(&mut e, "A1")["rule"]["error"], "x");
}

#[test]
fn formulas_are_seen_from_the_active_cell() {
    let mut e = engine("en-US");
    set(
        &mut e,
        "E2:E5",
        json!({ "kind": "custom", "formula1": "=E2>D2" }),
        json!({}),
    );
    assert_eq!(ask(&mut e, "E4")["rule"]["formula1"], "=E4>D4");
    // Only the message of one cell changes: the formula still reads its own row.
    set(
        &mut e,
        "E4",
        json!({ "kind": "custom", "formula1": "=E4>D4", "error": "No" }),
        json!({}),
    );
    let r = rules(&e);
    assert_eq!(
        (sqref(&r[0]).as_str(), r[0].formula1.as_deref()),
        ("E2:E3 E5", Some("E2>D2"))
    );
    assert_eq!(
        (sqref(&r[1]).as_str(), r[1].formula1.as_deref()),
        ("E4", Some("E4>D4"))
    );
}

#[test]
fn dates_times_and_numbers_are_in_the_users_notation() {
    let mut e = engine("vi-VN");
    let spec = json!({ "kind": "date", "formula1": "15/01/2024", "formula2": "=TODAY()+1000" });
    assert_eq!(set(&mut e, "A1", spec, json!({}))["ok"], true);
    assert_eq!(rules(&e)[0].formula1.as_deref(), Some("45306"));
    let r = ask(&mut e, "A1")["rule"].clone();
    assert_eq!(r["formula1"], "15/01/2024");
    assert_eq!(r["formula2"], "=TODAY()+1000");
    let spec = json!({ "kind": "decimal", "formula1": "1,5", "formula2": "2,25" });
    set(&mut e, "B1", spec, json!({}));
    assert_eq!(rules(&e)[1].formula2.as_deref(), Some("2.25"));
    assert_eq!(ask(&mut e, "B1")["rule"]["formula2"], "2,25");
    let spec = json!({ "kind": "time", "operator": "greaterThan", "formula1": "8:30" });
    set(&mut e, "C1", spec, json!({}));
    let shown = ask(&mut e, "C1")["rule"]["formula1"].clone();
    // What is shown and not touched keeps the number behind it.
    let was = rules(&e)[2].formula1.clone();
    set(
        &mut e,
        "C1",
        json!({ "kind": "time", "operator": "lessThan", "formula1": shown }),
        json!({}),
    );
    assert_eq!(rules(&e)[2].formula1, was);
    // The semicolon separates items with decimal commas.
    set(
        &mut e,
        "D1",
        json!({ "kind": "list", "formula1": "1,5; 2" }),
        json!({}),
    );
    let mut back = reopen(&mut e);
    assert_eq!(ask(&mut back, "D1")["rule"]["formula1"], "1,5;2");
    let v = run(
        &mut back,
        json!({ "cmd": "validation", "sheet": 0, "row": 0, "col": 3 }),
    );
    assert_eq!(v["list"], json!(["1,5", "2"]));
}

#[test]
fn a_rule_that_cannot_work_is_refused_with_its_field() {
    let mut e = engine("en-US");
    let mut problem = |spec: Value| {
        let r = set(&mut e, "A1", spec, json!({}));
        (
            r["problem"].as_str().unwrap_or("").to_owned(),
            r["field"].as_str().unwrap_or("").to_owned(),
        )
    };
    let got = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    let two = |a: &str, b: &str| json!({ "kind": "whole", "formula1": a, "formula2": b });
    assert_eq!(problem(two("", "3")), got("missing", "formula1"));
    assert_eq!(problem(two("1", "")), got("missing", "formula2"));
    assert_eq!(problem(two("1", "x")), got("notNumber", "formula2"));
    assert_eq!(problem(two("1.5", "3")), got("notWhole", "formula1"));
    assert_eq!(problem(two("5", "3")), got("order", "formula2"));
    assert_eq!(problem(two("=1+", "3")), got("badFormula", "formula1"));
    let list = |f: &str| json!({ "kind": "list", "formula1": f });
    assert_eq!(problem(list(" , ")), got("missing", "formula1"));
    assert_eq!(problem(list("=B1:C3")), got("listShape", "formula1"));
    assert_eq!(
        problem(list(&"a,".repeat(200))),
        got("listTooLong", "formula1")
    );
    let date = json!({ "kind": "date", "operator": "equal", "formula1": "soon" });
    assert_eq!(problem(date), got("notDate", "formula1"));
    let error = json!({ "kind": "custom", "formula1": "=1/0" });
    assert_eq!(problem(error.clone()), got("error", "formula1"));
    assert!(rules(&e).is_empty());
    assert_eq!(
        set(&mut e, "A1", error, json!({ "confirmed": true }))["ok"],
        true
    );
    assert_eq!(rules(&e).len(), 1);
}

#[test]
fn a_list_on_another_sheet_and_ime_mode_survive() {
    let mut e = engine("en-US");
    e.add_sheet(Some("Data")).unwrap();
    e.set_input(1, 0, 0, "x").unwrap();
    e.set_input(1, 1, 0, "y").unwrap();
    set(
        &mut e,
        "A1:A2",
        json!({ "kind": "list", "formula1": "=Data!$A$1:$A$2" }),
        json!({}),
    );
    assert!(rules(&e)[0].ext);
    let mut back = reopen(&mut e);
    assert_eq!(rules(&back), rules(&e));
    let v = run(
        &mut back,
        json!({ "cmd": "validation", "sheet": 0, "row": 1, "col": 0 }),
    );
    assert_eq!(v["list"], json!(["x", "y"]));
    let mut wb = back.workbook().unwrap().clone();
    let attrs = [("imeMode", "off"), ("xr:uid", "{1}")];
    wb.sheets[0].data_validations[0].attrs =
        attrs.map(|(k, v)| (k.to_owned(), v.to_owned())).to_vec();
    let bytes = bo_xlsx::write_xlsx(&wb).unwrap();
    back.open(&bytes, "Book1.xlsx").unwrap();
    let spec = json!({ "kind": "list", "formula1": "=Data!$A$1:$A$2", "prompt": "Pick" });
    set(&mut back, "A1", spec, json!({}));
    let r = rules(&back);
    assert_eq!(r[0].attrs.len(), 2, "what is left keeps its id");
    assert_eq!(r[1].attrs, [("imeMode".to_owned(), "off".to_owned())]);
}

#[test]
fn entries_are_checked_before_they_are_made() {
    let mut e = engine("en-US");
    let spec = |show: bool| {
        json!({ "kind": "whole", "operator": "lessThan", "formula1": "5",
        "errorStyle": "warning", "errorTitle": "T", "error": "M", "showError": show })
    };
    let check = |e: &mut SheetEngine, input: &str| {
        run(
            e,
            json!({ "cmd": "checkInput", "sheet": 0, "row": 0, "col": 0, "input": input }),
        )
    };
    set(&mut e, "A1", spec(true), json!({}));
    assert_eq!(
        check(&mut e, "7")["refused"],
        json!({ "title": "T", "message": "M", "style": "warning" })
    );
    assert!(check(&mut e, "4")["refused"].is_null());
    // The error alert switched off: anything goes in.
    set(&mut e, "A1", spec(false), json!({}));
    assert!(check(&mut e, "7")["refused"].is_null());
}
