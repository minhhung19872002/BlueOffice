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

/// The engine as it was before files opened without one: built from the saved results.
fn eager(bytes: &[u8]) -> SheetEngine {
    let mut e = SheetEngine::new();
    e.open(bytes, "a.xlsx").unwrap();
    e.live.rebuild_from_file(e.wb.as_deref_mut().unwrap());
    e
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
            json!({"cmd": "defineName", "name": "Rate", "old": {"name": "Rate"}, "refersTo": "Data!$A$4"}),
        ),
        (
            "audit",
            json!({"cmd": "traceArrows", "sheet": 0, "row": 0, "col": 0,
            "dependents": true, "levels": 2}),
        ),
        (
            "evaluate",
            json!({"cmd": "evaluateFormula", "sheet": 0, "row": 1, "col": 4}),
        ),
        ("errors", json!({"cmd": "errorCheck", "sheet": 0})),
        ("calculate", json!({"cmd": "calculate"})),
        ("calculate all", json!({"cmd": "calculate", "full": true})),
        (
            "goal seek",
            json!({"cmd": "goalSeek", "sheet": 0, "target": "E1", "goal": 900.0,
            "changing": "A3", "apply": true}),
        ),
    ];
    let then = json!({"cmd": "type", "cells": [[1, 0, "3"], [2, 0, "4"]]});
    let idle = ["no idle time", "one slice", "every slice", "a thread"];
    for ((what, cmd), idle) in first.iter().flat_map(|f| idle.map(|i| (f, i))) {
        let what = &format!("{what}, {idle}");
        let mut a = SheetEngine::new();
        a.open(&bytes, "a.xlsx").unwrap();
        assert!(deferred(&a));
        look(&mut a);
        match idle {
            "one slice" => assert!(a.prepare_calculation_slice(7)),
            "every slice" => {
                while a.prepare_calculation_slice(7) {}
                assert!(!deferred(&a));
                look(&mut a);
            }
            "a thread" => a.prepare_calculation(),
            _ => {}
        }
        let mut b = eager(&bytes);
        for step in [cmd, &then] {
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

#[test]
fn what_only_reads_gives_the_same_without_an_engine() {
    let bytes = file(&[]);
    let mut a = SheetEngine::new();
    a.open(&bytes, "a.xlsx").unwrap();
    let mut b = eager(&bytes);
    for cmd in [
        json!({"cmd": "find", "query": "1234"}),
        json!({"cmd": "find", "query": "Rate", "inFormulas": true}),
        json!({"cmd": "columnEntries", "sheet": 0, "row": 30, "col": 0}),
        json!({"cmd": "dataEdge", "sheet": 0, "row": 0, "col": 1, "dir": "down"}),
        json!({"cmd": "calcOptions"}),
        json!({"cmd": "watchValues", "cells": [{"sheet": 0, "row": 0, "col": 4}]}),
        json!({"cmd": "checkFormula", "formula": "=A1+1"}),
        json!({"cmd": "copy", "sheet": 0, "range": {"r0": 0, "c0": 0, "r1": 9, "c1": 4}}),
    ] {
        let (x, y) = (run(&mut a, &cmd), run(&mut b, &cmd));
        assert!(x.is_ok(), "{cmd}: {x:?}");
        assert_eq!(x.ok(), y.ok(), "{cmd}");
        assert!(deferred(&a), "{cmd} reads what is in the workbook");
    }
    for format in ["xlsx", "csv", "ods"] {
        assert!(
            same(&a.save(format, 0).unwrap(), &b.save(format, 0).unwrap()),
            "{format}"
        );
    }
    assert_ne!(a.export_pdf().unwrap().len(), 0);
    let d = differences(a.workbook().unwrap(), b.workbook().unwrap());
    assert!(d.is_empty(), "{d:#?}");
}

/// A change made by somebody else is a first change too.
#[test]
fn a_remote_change_is_calculated() {
    let bytes = file(&[]);
    let mut lazy = SheetEngine::new();
    lazy.open(&bytes, "a.xlsx").unwrap();
    assert!(deferred(&lazy));
    let mut results = Vec::new();
    for mut host in [lazy, eager(&bytes)] {
        let seed = host.collab_start(true, 1).unwrap();
        let mut guest = SheetEngine::new();
        guest.new_workbook("Book1.xlsx").unwrap();
        guest.collab_start(false, 2).unwrap();
        guest.collab_apply(&seed).unwrap();
        guest.collab_local().unwrap();
        guest.set_inputs(0, &[(2, 0, "50".to_owned())]).unwrap();
        let change = guest.collab_local().unwrap();
        host.collab_apply(&change).unwrap();
        results.push(host.workbook().unwrap().clone());
    }
    let d = differences(&results[0], &results[1]);
    assert!(d.is_empty(), "{d:#?}");
    let b1 = &results[0].sheets[0].cell(0, 1).unwrap().value;
    assert_eq!(*b1, CellValue::Number(50.0), "=A1*2+$A$3");
}

/// The saved workbook with some results replaced and a `calcPr`.
fn with_results(more: &[(u32, u32, &str)], saved: &[(u32, u32, CellValue)], calc: &str) -> Vec<u8> {
    let mut wb = bo_xlsx::read_xlsx(&file(more)).unwrap();
    for (r, c, v) in saved {
        wb.sheets[0].cells.get_mut(&(*r, *c)).unwrap().value = v.clone();
    }
    if !calc.is_empty() {
        wb.unknown.retain(|x| !x.xml.contains("calcPr"));
        wb.unknown.push(bo_model::sheet::RawXml {
            after: "definedNames".into(),
            xml: calc.into(),
        });
    }
    bo_xlsx::write_xlsx(&wb).unwrap()
}

fn number(e: &SheetEngine, r: u32, c: u32) -> CellValue {
    e.workbook().unwrap().sheets[0]
        .cell(r, c)
        .unwrap()
        .value
        .clone()
}

const STALE: CellValue = CellValue::Number(-1234.0);

/// Volatile functions and formulas without a result are calculated when a file opens, with
/// what depends on them and nothing else.
#[test]
fn only_what_is_volatile_or_missing_is_calculated_when_opening() {
    let more = [
        (0, 8, "=OFFSET(A1,1,0)*10"),
        (1, 8, "=I1+1"),
        (2, 8, "=A2+1"),
        (3, 8, "=I3+1"),
    ];
    let wrong = CellValue::Number(-5.0);
    let mut saved: Vec<_> = (0..4).map(|r| (r, 8, wrong.clone())).collect();
    saved[2].2 = CellValue::Empty;
    let mut e = SheetEngine::new();
    e.open(&with_results(&more, &saved, ""), "a.xlsx").unwrap();
    assert!(!deferred(&e));
    // A2 is 7.
    let got: Vec<_> = (0..4).map(|r| number(&e, r, 8)).collect();
    assert_eq!(got, [70.0, 71.0, 8.0, 9.0].map(CellValue::Number));
    assert_eq!(
        number(&e, 9, 1),
        STALE,
        "a saved result nothing asks to replace"
    );
}

#[test]
fn a_doubtful_or_flagged_file_is_calculated_completely() {
    let current = r#"<calcPr calcId="191029"/>"#;
    let older = r#"<calcPr calcId="145621"/>"#;
    let flagged = r#"<calcPr calcId="191029" fullCalcOnLoad="1"/>"#;
    // (calcPr, the window asks for calculation when opening, calculated)
    for (calc, ask, all) in [
        ("", false, false),
        ("", true, true),
        (older, true, true),
        (current, true, false),
        (current, false, false),
        (flagged, false, true),
        (flagged, true, true),
    ] {
        let mut e = SheetEngine::new();
        e.set_recalc_on_open(ask);
        e.open(&with_results(&[], &[], calc), "a.xlsx").unwrap();
        assert_eq!(number(&e, 9, 1) != STALE, all, "{calc} {ask}");
        assert_eq!(deferred(&e), !all, "{calc} {ask}");
    }
}

/// Circular references and iterative calculation say what they said with an engine.
#[test]
fn circular_references_are_told_as_before() {
    let ring = [(0, 8, "=J1+1"), (0, 9, "=I1*0.5")];
    for calc in [
        "",
        r#"<calcPr calcId="191029" iterate="1" iterateCount="50" iterateDelta="0.0001"/>"#,
    ] {
        let saved = [
            (0, 8, CellValue::Number(2.0)),
            (0, 9, CellValue::Number(1.0)),
        ];
        let bytes = with_results(&ring, &saved, calc);
        let mut a = SheetEngine::new();
        a.open(&bytes, "a.xlsx").unwrap();
        assert!(deferred(&a), "{calc}");
        let mut b = eager(&bytes);
        let state = json!({"cmd": "calcOptions"});
        assert_eq!(run(&mut a, &state).unwrap(), run(&mut b, &state).unwrap());
        for step in [
            json!({"cmd": "type", "cells": [[0, 8, "=J1+2"]]}),
            json!({"cmd": "calculate", "full": true}),
        ] {
            assert_eq!(run(&mut a, &step).ok(), run(&mut b, &step).ok(), "{calc}");
            let (x, y) = (run(&mut a, &state).unwrap(), run(&mut b, &state).unwrap());
            assert_eq!(x, y, "{calc} {step}");
            assert!(!x.contains("\"circular\":[]"), "{x}");
            let d = differences(a.workbook().unwrap(), b.workbook().unwrap());
            assert!(d.is_empty(), "{calc} {step}: {d:#?}");
        }
    }
}

/// `Application` and `AppVersion` of a saved workbook.
fn written_by(bytes: &[u8]) -> (String, String) {
    let app = part(bytes, "/docProps/app.xml");
    let get = |n| crate::element_text(&app, n).unwrap_or_default();
    (get("Application"), get("AppVersion"))
}

fn part(bytes: &[u8], name: &str) -> String {
    let pkg = bo_opc::Package::read(bytes, &bo_opc::Limits::default()).unwrap();
    pkg.part(name)
        .map(|p| String::from_utf8_lossy(&p.data).into_owned())
        .unwrap_or_default()
}

/// `bytes` with other extended properties.
fn with_app(bytes: &[u8], from: &str, to: &str) -> Vec<u8> {
    let mut pkg = bo_opc::Package::read(bytes, &bo_opc::Limits::default()).unwrap();
    let app = part(bytes, "/docProps/app.xml");
    assert!(app.contains(from), "{app}");
    pkg.put_part("/docProps/app.xml", app.replace(from, to).into_bytes());
    pkg.write().unwrap()
}

fn open_in_an_app(bytes: &[u8]) -> SheetEngine {
    let mut e = SheetEngine::new();
    e.set_recalc_on_open(true);
    e.open(bytes, "a.xlsx").unwrap();
    e
}

/// Saved results are trusted in our own files of the current formula engine only.
#[test]
fn our_own_files_open_with_their_results() {
    let mut e = open_in_an_app(&file(&[]));
    assert!(!deferred(&e), "a file nobody vouches for is calculated");
    let saved = e.save("xlsx", 0).unwrap();
    let version = format!("01.{:04}", bo_formula::RESULTS_VERSION);
    assert_eq!(
        written_by(&saved),
        ("BlueSheet".to_owned(), version.clone())
    );
    // Nothing tells the reference spreadsheet not to calculate it.
    assert!(!part(&saved, "/xl/workbook.xml").contains("calcId"));

    let mut again = open_in_an_app(&saved);
    assert!(deferred(&again));
    let d = differences(again.workbook().unwrap(), e.workbook().unwrap());
    assert!(d.is_empty(), "{d:#?}");
    // Saved as it is: the same mark, and no engine for it.
    assert_eq!(written_by(&again.save("xlsx", 0).unwrap()).1, version);
    assert!(deferred(&again));

    for (from, to) in [
        (version.as_str(), "01.0000"),
        (version.as_str(), "99.0001"),
        ("BlueSheet", "Another Program"),
    ] {
        let e = open_in_an_app(&with_app(&saved, from, to));
        assert!(!deferred(&e), "{to}");
    }
}

/// Results that were not calculated here are never saved as if they were.
#[test]
fn doubtful_results_are_not_vouched_for() {
    // A conversion keeps the results of a file nobody vouches for, also after an edit.
    let mut e = SheetEngine::new();
    e.open(&file(&[]), "a.xlsx").unwrap();
    for edited in [false, true] {
        if edited {
            e.set_inputs(0, &[(0, 0, "3".to_owned())]).unwrap();
        }
        let saved = e.save("xlsx", 0).unwrap();
        assert!(!deferred(&open_in_an_app(&saved)), "edited: {edited}");
    }
    // Calculated completely, they are ours.
    e.recalculate().unwrap();
    let ours = e.save("xlsx", 0).unwrap();
    assert!(deferred(&open_in_an_app(&ours)));

    // Manual calculation without calculation before saving: an edit nothing followed.
    let manual = r#"<calcPr calcId="191029" calcMode="manual" calcOnSave="0"/>"#;
    let mut e = open_in_an_app(&with_results(&[], &[], manual));
    assert!(deferred(&e));
    e.set_inputs(0, &[(0, 0, "3".to_owned())]).unwrap();
    assert!(e.live.needs_calculation());
    let saved = e.save("xlsx", 0).unwrap();
    assert_eq!(written_by(&saved).1, "00.0003");
    assert!(!deferred(&open_in_an_app(&saved)));
    run(&mut e, &json!({"cmd": "calculate"})).unwrap();
    let saved = e.save("xlsx", 0).unwrap();
    assert!(deferred(&open_in_an_app(&saved)));
}

/// Compares files without printing them.
fn same(a: &[u8], b: &[u8]) -> bool {
    a == b
}

/// Everything a hurried person does while the engine is being built on its thread.
#[test]
fn nothing_goes_wrong_while_the_engine_is_built() {
    // Enough formulas for several parts of the build.
    let more: Vec<(u32, u32, String)> = (100..40_100).map(|r| (r, 5, format!("=A1+{r}"))).collect();
    let more: Vec<(u32, u32, &str)> = more.iter().map(|(r, c, t)| (*r, *c, t.as_str())).collect();
    let mut seed = SheetEngine::new();
    seed.set_recalc_on_open(true);
    seed.open(&file(&more), "a.xlsx").unwrap();
    let bytes = seed.save("xlsx", 0).unwrap();
    let start = || {
        let mut e = open_in_an_app(&bytes);
        assert!(e.calculation_waits());
        e.prepare_calculation();
        e
    };
    let mut b = eager(&bytes);
    b.live.trust_saved_results();
    let untouched = b.save("xlsx", 0).unwrap();
    let type_five = json!({"cmd": "type", "cells": [[0, 0, "5"]]});

    // Save at once, then type, save, undo, save.
    let mut a = start();
    assert!(same(&a.save("xlsx", 0).unwrap(), &untouched));
    run(&mut a, &type_five).unwrap();
    run(&mut b, &type_five).unwrap();
    assert_eq!(number(&a, 40_099, 5), CellValue::Number(40_104.0));
    assert!(same(
        &a.save("xlsx", 0).unwrap(),
        &b.save("xlsx", 0).unwrap()
    ));
    assert!(a.undo().unwrap() && b.undo().unwrap());
    assert!(same(
        &a.save("xlsx", 0).unwrap(),
        &b.save("xlsx", 0).unwrap()
    ));
    let d = differences(a.workbook().unwrap(), seed.workbook().unwrap());
    assert!(d.is_empty(), "undone: {d:#?}");
    assert!(a.redo().unwrap() && b.redo().unwrap());
    let d = differences(a.workbook().unwrap(), b.workbook().unwrap());
    assert!(d.is_empty(), "{d:#?}");

    // Undo with nothing to undo, then type.
    let mut a = start();
    assert!(!a.undo().unwrap());
    run(&mut a, &type_five).unwrap();
    assert_eq!(number(&a, 40_099, 5), CellValue::Number(40_104.0));

    // Close at once; open another file at once, in the same window.
    drop(start());
    let mut a = start();
    a.open(&file(&[]), "b.xlsx").unwrap();
    run(&mut a, &type_five).unwrap();
    let mut c = SheetEngine::new();
    c.set_recalc_on_open(true);
    c.open(&file(&[]), "b.xlsx").unwrap();
    run(&mut c, &type_five).unwrap();
    let d = differences(a.workbook().unwrap(), c.workbook().unwrap());
    assert!(d.is_empty(), "{d:#?}");
}
