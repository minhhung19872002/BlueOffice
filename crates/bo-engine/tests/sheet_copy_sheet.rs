//! Copying, renaming and deleting whole sheets: what refers to them follows.
#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use bo_model::sheet::{CellValue, Workbook};
use serde_json::{json, Value};

fn run(e: &mut SheetEngine, cmd: &Value) -> Value {
    serde_json::from_str(&e.exec_json(&cmd.to_string()).unwrap()).unwrap()
}

fn number(wb: &Workbook, sheet: usize, r: u32, c: u32) -> f64 {
    match wb.sheets[sheet].cells[&(r, c)].value {
        CellValue::Number(n) => n,
        ref v => panic!("{v:?}"),
    }
}

fn formula(wb: &Workbook, sheet: usize, r: u32, c: u32) -> String {
    wb.sheets[sheet].cells[&(r, c)]
        .formula
        .as_ref()
        .unwrap()
        .text
        .clone()
}

fn engine() -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("c.xlsx").unwrap();
    e.rename_sheet(0, "Data").unwrap();
    let rows = [
        ["Item", "Qty"],
        ["Tea", "10"],
        ["Rice", "20"],
        ["Salt", "30"],
    ];
    for (r, row) in rows.iter().enumerate() {
        for (c, v) in row.iter().enumerate() {
            e.set_input(0, r as u32, c as u32, v).unwrap();
        }
    }
    e.add_sheet(Some("Other")).unwrap();
    run(
        &mut e,
        &json!({ "cmd": "defineName", "name": "Qty", "refersTo": "Data!$B$2:$B$4" }),
    );
    e.set_input(0, 0, 3, "=SUM(Data!B2:B4)").unwrap();
    e.set_input(0, 1, 3, "=SUM(Qty)").unwrap();
    e.set_input(0, 2, 3, "=SUM(B2:B4)+Other!A1").unwrap();
    e.set_input(1, 0, 0, "=Data!B2").unwrap();
    e
}

#[test]
fn a_copy_refers_to_itself() {
    let mut e = engine();
    let before = e.workbook().unwrap().clone();
    let out = run(&mut e, &json!({ "cmd": "copySheet", "sheet": 0, "to": 1 }));
    assert_eq!(out["sheet"], 1);
    let after = e.workbook().unwrap().clone();
    assert_eq!(after.sheets[1].name, "Data (2)");
    assert_eq!(formula(&after, 1, 0, 3), "SUM('Data (2)'!B2:B4)");
    assert_eq!(formula(&after, 2, 0, 0), "Data!B2");
    e.set_input(1, 1, 1, "110").unwrap();
    let wb = e.workbook().unwrap();
    // Its own cells, the name on it, and the other sheet still on the first.
    assert_eq!(number(wb, 1, 0, 3), 160.0);
    assert_eq!(number(wb, 1, 1, 3), 160.0);
    assert_eq!(number(wb, 1, 2, 3), 170.0);
    assert_eq!(number(wb, 0, 1, 3), 60.0);
    assert!(e.undo().unwrap() && e.undo().unwrap());
    assert_eq!(e.workbook().unwrap(), &before);
    assert!(e.redo().unwrap());
    assert_eq!(e.workbook().unwrap(), &after);
}

#[test]
fn tables_charts_and_threads_are_copied_and_saved() {
    let mut e = engine();
    let all = json!({ "r0": 0, "c0": 0, "r1": 3, "c1": 1 });
    run(
        &mut e,
        &json!({ "cmd": "createTable", "sheet": 0, "range": all }),
    );
    let table = e.workbook().unwrap().sheets[0].tables[0].name.clone();
    e.set_input(0, 3, 3, &format!("=SUM({table}[Qty])"))
        .unwrap();
    run(
        &mut e,
        &json!({ "cmd": "insertChart", "sheet": 0, "kind": "column", "range": all }),
    );
    run(
        &mut e,
        &json!({ "cmd": "addComment", "sheet": 0, "row": 1, "col": 1,
            "author": "A", "text": "check" }),
    );
    // Saved and opened, so that the objects are parts of the file.
    let bytes = e.save("xlsx", 0).unwrap();
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(&bytes, "c.xlsx").unwrap();
    run(&mut e, &json!({ "cmd": "copySheet", "sheet": 0 }));
    let bytes = e.save("xlsx", 0).unwrap();
    if let Ok(dir) = std::env::var("BO_WRITE_SAMPLES") {
        std::fs::write(std::path::Path::new(&dir).join("copy-sheet.xlsx"), &bytes).unwrap();
    }
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(&bytes, "c.xlsx").unwrap();
    let wb = e.workbook().unwrap();
    let (a, b) = (&wb.sheets[0], &wb.sheets[2]);
    assert_eq!(b.tables.len(), 1);
    assert_ne!(a.tables[0].name, b.tables[0].name);
    assert_ne!(a.tables[0].id, b.tables[0].id);
    assert!(formula(wb, 2, 3, 3).contains(&b.tables[0].name));
    assert_eq!((a.charts.len(), b.charts.len()), (1, 1));
    assert_ne!(a.charts[0].part, b.charts[0].part);
    assert_eq!(
        (a.charts[0].from, a.charts[0].to),
        (b.charts[0].from, b.charts[0].to)
    );
    let val = |i: usize| {
        wb.sheets[i].charts[0].plots[0].series[0]
            .val_ref
            .clone()
            .unwrap()
    };
    assert!(val(0).starts_with("Data!"), "{}", val(0));
    assert!(val(2).starts_with("'Data (2)'!"), "{}", val(2));
    assert_eq!(
        (a.threaded_comments.len(), b.threaded_comments.len()),
        (1, 1)
    );
    assert_ne!(a.threaded_comments[0].id, b.threaded_comments[0].id);
    assert_eq!(
        b.comments[0].author,
        format!("tc={}", b.threaded_comments[0].id)
    );
}

#[test]
fn renamed_and_deleted_sheets() {
    let mut e = engine();
    e.rename_sheet(0, "My data").unwrap();
    let wb = e.workbook().unwrap();
    assert_eq!(formula(wb, 1, 0, 0), "'My data'!B2");
    assert_eq!(wb.defined_names[0].formula, "'My data'!$B$2:$B$4");
    e.set_input(0, 1, 1, "11").unwrap();
    assert_eq!(number(e.workbook().unwrap(), 1, 0, 0), 11.0);
    assert_eq!(number(e.workbook().unwrap(), 0, 1, 3), 61.0);
    e.delete_sheet(0).unwrap();
    assert_eq!(formula(e.workbook().unwrap(), 0, 0, 0), "#REF!");
    assert!(e.undo().unwrap());
    assert_eq!(number(e.workbook().unwrap(), 1, 0, 0), 11.0);
}

#[test]
fn a_protected_workbook_keeps_its_sheets() {
    let mut e = engine();
    run(&mut e, &json!({ "cmd": "protectWorkbook", "password": "" }));
    assert!(e
        .exec_json(&json!({ "cmd": "copySheet", "sheet": 0 }).to_string())
        .is_err());
}
