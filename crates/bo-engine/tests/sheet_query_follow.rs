//! Refreshing a query (SHEET-PQ-001): notes, comments, links, conditional formats, data
//! validations and filter criteria of its table stay with their rows and columns; a header
//! typed over is followed by the data model and by the queries reading the table.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used, clippy::needless_pass_by_value)]

use base64::Engine as _;
use bo_engine::SheetEngine;
use bo_model::sheet::{CellRange, CellRef};
use serde_json::{json, Value};

fn run(e: &mut SheetEngine, v: Value) -> Value {
    let out = e.exec_json(&v.to_string());
    serde_json::from_str(&out.unwrap_or_else(|err| panic!("{v}: {err}"))).unwrap_or(Value::Null)
}

fn provide(e: &mut SheetEngine, csv: &str) {
    let data = base64::engine::general_purpose::STANDARD.encode(csv);
    run(
        e,
        json!({"cmd": "querySource", "key": "s.csv", "access": "file",
               "files": [{"name": "s.csv", "data": data}]}),
    );
}

fn rows(e: &SheetEngine, s: usize, range: &str) -> Vec<Vec<String>> {
    let r = CellRange::parse(range).unwrap();
    (r.first.row..=r.last.row)
        .map(|row| {
            (r.first.col..=r.last.col)
                .map(|c| e.cell(s, row, c).unwrap().display)
                .collect()
        })
        .collect()
}

fn set(e: &mut SheetEngine, s: usize, a1: &str, text: &str) {
    let c = CellRef::parse(a1).unwrap();
    e.set_input(s, c.row, c.col, text).unwrap();
}

const FIRST: &str = "Id,Item,Qty\n1,Pen,10\n2,Book,20\n3,Lamp,30\n";
/// Row 3 gone, a row on top, one quantity changed, the rest in another order.
const SECOND: &str = "Id,Item,Qty\n4,Cup,40\n2,Book,25\n1,Pen,10\n";

/// The query loaded on sheet 1 as table `Stock` (A1:C4), and the column D `Note` typed.
fn load(e: &mut SheetEngine) {
    e.new_workbook("k.xlsx").unwrap();
    provide(e, FIRST);
    run(
        e,
        json!({"cmd": "querySave", "load": "newSheet",
               "query": {"name": "Stock", "source": {"kind": "csv", "file": "s.csv"},
                         "steps": [{"op": "promoteHeaders"},
                                   {"op": "changeType", "columns": [
                                       {"column": "Id", "type": "integer"},
                                       {"column": "Qty", "type": "integer"}]}]}}),
    );
    for (a, t) in [("D1", "Note"), ("D2", "a"), ("D3", "b"), ("D4", "c")] {
        set(e, 1, a, t);
    }
}

fn refresh(e: &mut SheetEngine) -> Value {
    let r = run(e, json!({"cmd": "queryRefresh"}));
    assert_eq!(r["errors"], json!([]), "{r}");
    r["refreshed"][0].clone()
}

fn reopen(e: &mut SheetEngine) -> SheetEngine {
    let bytes = e.save("xlsx", 0).unwrap();
    // `BO_KEEP_FILES=<dir>` keeps the files for `bo-cli validate`.
    if let Some(dir) = std::env::var_os("BO_KEEP_FILES") {
        let n = std::fs::read_dir(&dir).unwrap().count();
        let name = format!("f-{n}-{:?}.xlsx", std::thread::current().id());
        std::fs::write(std::path::Path::new(&dir).join(name), &bytes).unwrap();
    }
    let mut f = SheetEngine::new();
    f.open(&bytes, "k.xlsx").unwrap();
    f
}

/// Everything that sits on cells of sheet 1, by address.
fn attached(e: &SheetEngine) -> Vec<String> {
    let ws = &e.workbook().unwrap().sheets[1];
    let mut out = Vec::new();
    let areas = |v: &[CellRange]| {
        v.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    };
    for c in &ws.threaded_comments {
        out.push(format!("thread {} {}", c.cell, c.text));
    }
    for c in &ws.comments {
        if !ws.threaded_comments.iter().any(|t| t.cell == c.cell) {
            out.push(format!("note {} {}", c.cell, c.plain()));
        }
    }
    for h in &ws.hyperlinks {
        out.push(format!("link {} {}", h.range, h.target.clone().unwrap()));
    }
    for c in &ws.conditional_formats {
        out.push(format!("cf {} {}", areas(&c.sqref), c.rules[0].formulas[0]));
    }
    for d in &ws.data_validations {
        out.push(format!("dv {}", areas(&d.sqref)));
    }
    out.sort();
    out
}

fn note(e: &mut SheetEngine, row: u32, col: u32, text: &str) {
    run(
        e,
        json!({"cmd": "setNote", "sheet": 1, "row": row, "col": col, "text": text, "author": "A"}),
    );
}

fn cf(e: &mut SheetEngine, range: [u32; 4], formula: &str) {
    run(
        e,
        json!({"cmd": "addCf", "sheet": 1, "range": range,
               "rule": {"kind": "expression", "formula": formula,
                        "style": {"fill": "FFFF00"}}}),
    );
}

#[test]
fn what_sits_on_cells_follows_the_rows() {
    let mut e = SheetEngine::new();
    load(&mut e);
    // On the user's column: Pen (row 2), Lamp (row 4, goes away) and the header.
    note(&mut e, 1, 3, "pen note");
    note(&mut e, 3, 3, "lamp note");
    note(&mut e, 0, 3, "head note");
    // On a source column, and outside the table.
    note(&mut e, 2, 1, "book note");
    note(&mut e, 2, 6, "aside");
    run(
        &mut e,
        json!({"cmd": "addComment", "sheet": 1, "row": 2, "col": 3, "text": "book thread", "author": "A"}),
    );
    run(
        &mut e,
        json!({"cmd": "setHyperlink", "sheet": 1, "row": 1, "col": 3, "target": "https://example.org/pen", "display": "a"}),
    );
    // The whole column, one row of it, and a range through the end of the table.
    cf(&mut e, [1, 3, 3, 3], "$C2>15");
    cf(&mut e, [1, 3, 1, 3], "$A2=1");
    cf(&mut e, [1, 2, 49, 3], "$A2>0");
    let before = attached(&e);

    provide(&mut e, SECOND);
    // The value `c`, and the note next to it.
    assert_eq!(refresh(&mut e)["lost"], 2);
    let want = [
        "cf C2:D50 $A2>0",
        "cf D2:D4 $C2>15",
        "cf D4 $A4=1",
        "link D4 https://example.org/pen",
        "note B3 book note",
        "note D1 head note",
        "note D4 pen note",
        "note G3 aside",
        "thread D3 book thread",
    ];
    assert_eq!(attached(&e), want);
    assert!(e.undo().unwrap());
    assert_eq!(attached(&e), before);
    assert!(e.redo().unwrap());
    let f = reopen(&mut e);
    assert_eq!(attached(&f), want);
}

#[test]
fn ranges_grow_and_move_with_columns() {
    let mut e = SheetEngine::new();
    load(&mut e);
    cf(&mut e, [1, 3, 3, 3], "$C2>15");
    note(&mut e, 2, 3, "book");
    // Two more rows and one more column before the user's.
    provide(
        &mut e,
        "Id,Item,Qty,Color\n0,Ink,5,x\n1,Pen,10,x\n2,Book,20,x\n3,Lamp,30,x\n4,Cup,40,x\n",
    );
    assert_eq!(refresh(&mut e)["lost"], 0);
    assert_eq!(
        rows(&e, 1, "E1:E6").concat(),
        ["Note", "", "a", "b", "c", ""]
    );
    assert_eq!(attached(&e), ["cf E2:E6 $C2>15", "note E4 book"]);
}

fn hidden(e: &SheetEngine) -> Vec<u32> {
    let ws = &e.workbook().unwrap().sheets[1];
    ws.rows
        .iter()
        .filter(|(_, i)| i.hidden)
        .map(|(r, _)| r + 1)
        .collect()
}

#[test]
fn filter_criteria_stay_and_apply_to_the_new_rows() {
    let mut e = SheetEngine::new();
    load(&mut e);
    set(&mut e, 1, "E1", "Double");
    set(&mut e, 1, "E2", "=[@Qty]*2");
    // Rows with a double above 30: Book and Lamp.
    run(
        &mut e,
        json!({"cmd": "setFilter", "sheet": 1, "col": 4, "row": 0,
               "filter": {"kind": "custom", "and": true,
                          "conditions": [{"operator": "greaterThan", "value": "30"}]}}),
    );
    assert_eq!(hidden(&e), [2]);
    set(&mut e, 0, "A1", "=SUBTOTAL(109,Stock[Qty])");
    assert_eq!(rows(&e, 0, "A1:A1"), [["50"]]);
    provide(
        &mut e,
        "Id,Item,Color,Qty\n1,Pen,x,10\n2,Book,x,12\n5,Hat,x,60\n4,Cup,x,40\n3,Lamp,x,1\n",
    );
    refresh(&mut e);
    // Double is one column further; the criterion looks at the new results.
    assert_eq!(hidden(&e), [2, 3, 6]);
    assert_eq!(rows(&e, 0, "A1:A1"), [["100"]]);
    let xml = |e: &SheetEngine| {
        let t = &e.workbook().unwrap().sheets[1].tables[0];
        t.auto_filter.clone().unwrap()
    };
    assert!(xml(&e).contains("ref=\"A1:F6\""), "{}", xml(&e));
    assert!(xml(&e).contains("colId=\"5\""), "{}", xml(&e));
    let mut f = reopen(&mut e);
    assert_eq!(hidden(&f), [2, 3, 6]);
    provide(&mut f, FIRST);
    refresh(&mut f);
    assert_eq!(hidden(&f), [2]);
    assert!(e.undo().unwrap());
    assert_eq!(hidden(&e), [2]);
    assert_eq!(rows(&e, 0, "A1:A1"), [["50"]]);
    assert!(e.redo().unwrap());
    assert_eq!(hidden(&e), [2, 3, 6]);
    assert_eq!(rows(&e, 0, "A1:A1"), [["100"]]);
}

#[test]
fn a_criterion_goes_with_its_column() {
    let mut e = SheetEngine::new();
    load(&mut e);
    run(
        &mut e,
        json!({"cmd": "setFilter", "sheet": 1, "col": 1, "row": 0,
               "filter": {"kind": "values", "values": ["Pen"], "blank": false}}),
    );
    assert_eq!(hidden(&e), [3, 4]);
    provide(&mut e, "Id,Qty\n1,10\n2,20\n3,30\n");
    refresh(&mut e);
    assert_eq!(hidden(&e), Vec::<u32>::new());
}

fn steps(e: &mut SheetEngine, name: &str) -> Value {
    run(e, json!({"cmd": "queryGet", "name": name}))["steps"].clone()
}

#[test]
fn a_typed_header_is_followed_by_queries_and_the_model() {
    let mut e = SheetEngine::new();
    load(&mut e);
    // Big reads the table and is loaded; Last reads Big.
    run(
        &mut e,
        json!({"cmd": "querySave", "load": "newSheet",
               "query": {"name": "Big", "source": {"kind": "table", "table": "Stock"},
                         "steps": [{"op": "filterRows", "column": "Qty", "condition": "greaterThan", "value": "15"},
                                   {"op": "addColumn", "name": "Twice", "formula": "=[@Qty]*2"}]}}),
    );
    run(
        &mut e,
        json!({"cmd": "querySave", "load": "none",
               "query": {"name": "Last", "source": {"kind": "query", "query": "Big"},
                         "steps": [{"op": "sort", "keys": [{"column": "Qty", "descending": true}]}]}}),
    );
    run(&mut e, json!({"cmd": "modelAddTable", "name": "Stock"}));
    run(&mut e, json!({"cmd": "modelAddTable", "name": "Big"}));
    run(
        &mut e,
        json!({"cmd": "modelSetRelationship", "fromTable": "Stock", "fromColumn": "Qty",
               "toTable": "Big", "toColumn": "Qty", "active": true}),
    );
    run(
        &mut e,
        json!({"cmd": "modelSetMeasure", "name": "Total", "table": "Stock",
               "expression": "SUMX(Stock, [Qty]*Stock[Id])"}),
    );
    set(&mut e, 0, "A1", "=SUM(Big[Qty])");

    set(&mut e, 1, "C1", "Số lượng");
    let check = |e: &mut SheetEngine| {
        let s = steps(e, "Big");
        assert_eq!(s[0]["column"], "Số lượng", "{s}");
        assert!(
            s[1]["formula"].as_str().unwrap().contains("[@[Số lượng]]"),
            "{s}"
        );
        assert_eq!(steps(e, "Last")[0]["keys"][0]["column"], "Số lượng");
        let info = run(e, json!({"cmd": "modelInfo"}));
        assert_eq!(
            info["measures"][0]["expression"],
            "SUMX(Stock, [Số lượng]*Stock[Id])"
        );
        let r = &info["relationships"][0];
        assert_eq!(
            (&r["fromColumn"], &r["toColumn"]),
            (&json!("Số lượng"), &json!("Số lượng")),
            "{info}"
        );
        provide(e, FIRST);
        refresh(e);
        assert_eq!(rows(e, 2, "C1:C3").concat(), ["Số lượng", "20", "30"]);
        assert_eq!(rows(e, 0, "A1:A1"), [["50"]]);
        // The source's own values change as well: still the same column.
        provide(e, &FIRST.replace("Lamp,30", "Lamp,31"));
        refresh(e);
        run(e, json!({"cmd": "queryRefresh", "names": ["Big"]}));
        assert_eq!(rows(e, 2, "C1:C3").concat(), ["Số lượng", "20", "31"]);
        assert_eq!(rows(e, 0, "A1:A1"), [["51"]]);
    };
    // One undo step takes all of it back.
    assert!(e.undo().unwrap());
    assert_eq!(steps(&mut e, "Big")[0]["column"], "Qty");
    assert_eq!(rows(&e, 2, "C1:C1"), [["Qty"]]);
    assert!(e.redo().unwrap());
    let mut f = reopen(&mut e);
    check(&mut e);
    check(&mut f);
}

#[test]
fn appended_and_merged_columns_keep_their_name() {
    let mut e = SheetEngine::new();
    load(&mut e);
    for q in [
        json!({"name": "Part", "source": {"kind": "table", "table": "Stock"}, "steps": []}),
        json!({"name": "All", "source": {"kind": "csv", "file": "s.csv"},
               "steps": [{"op": "promoteHeaders"}, {"op": "append", "queries": ["Part"]}]}),
        json!({"name": "Joined", "source": {"kind": "csv", "file": "s.csv"},
               "steps": [{"op": "promoteHeaders"},
                         {"op": "merge", "query": "Part", "leftKeys": ["Id"], "rightKeys": ["Id"],
                          "kind": "leftOuter", "columns": ["Note"]}]}),
    ] {
        run(
            &mut e,
            json!({"cmd": "querySave", "load": "none", "query": q}),
        );
    }
    set(&mut e, 1, "C1", "Amount");
    set(&mut e, 1, "D1", "Remark");
    let columns = |e: &mut SheetEngine, name: &str| {
        let q = run(e, json!({"cmd": "queryGet", "name": name}));
        run(e, json!({"cmd": "queryPreview", "query": q}))["columns"].clone()
    };
    assert_eq!(columns(&mut e, "All"), json!(["Id", "Item", "Qty", "Note"]));
    assert_eq!(
        columns(&mut e, "Joined"),
        json!(["Id", "Item", "Qty", "Note"])
    );
}
