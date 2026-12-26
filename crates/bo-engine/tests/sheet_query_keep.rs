//! Refreshing a query (SHEET-PQ-001) keeps what people added to its table: their columns stay
//! with their rows, formulas and references follow, cells around the table move out of the way,
//! and renaming the table keeps the query (and the data model) linked to it.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used, clippy::needless_pass_by_value)]

use base64::Engine as _;
use bo_engine::SheetEngine;
use bo_model::sheet::CellRef;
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

/// Shown text of the rows of `range` on sheet `s`.
fn rows(e: &SheetEngine, s: usize, range: &str) -> Vec<Vec<String>> {
    let r = bo_model::sheet::CellRange::parse(range).unwrap();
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

fn input(e: &SheetEngine, s: usize, a1: &str) -> String {
    let c = CellRef::parse(a1).unwrap();
    e.cell(s, c.row, c.col).unwrap().input
}

const FIRST: &str = "Id,Item,Qty\n1,Pen,10\n2,Book,20\n3,Lamp,30\n";

/// The query loaded on sheet 1 as table `Stock` (A1:C4).
fn load(e: &mut SheetEngine) {
    e.new_workbook("k.xlsx").unwrap();
    provide(e, FIRST);
    let r = run(
        e,
        json!({"cmd": "querySave", "load": "newSheet",
               "query": {"name": "Stock", "source": {"kind": "csv", "file": "s.csv"},
                         "steps": [{"op": "promoteHeaders"},
                                   {"op": "changeType", "columns": [
                                       {"column": "Id", "type": "integer"},
                                       {"column": "Qty", "type": "integer"}]}]}}),
    );
    assert_eq!(r["table"], "Stock");
    assert_eq!(
        rows(e, 1, "A1:C2"),
        [["Id", "Item", "Qty"], ["1", "Pen", "10"]]
    );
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
        std::fs::write(
            std::path::Path::new(&dir).join(format!("q-{n}.xlsx")),
            &bytes,
        )
        .unwrap();
    }
    let mut f = SheetEngine::new();
    f.open(&bytes, "k.xlsx").unwrap();
    f
}

/// Row 3 gone, a row on top, one quantity changed, the rest in another order.
const SECOND: &str = "Id,Item,Qty\n4,Cup,40\n2,Book,25\n1,Pen,10\n";

#[test]
fn typed_columns_follow_their_rows() {
    let mut e = SheetEngine::new();
    load(&mut e);
    // Typed right of the table: the table grows by a column.
    set(&mut e, 1, "D1", "Note");
    for (a, t) in [("D2", "for Pen"), ("D3", "for Book"), ("D4", "for Lamp")] {
        set(&mut e, 1, a, t);
    }
    set(&mut e, 0, "A1", "=COUNTA(Stock[Note])");
    assert_eq!(rows(&e, 0, "A1:A1"), [["3"]]);
    let before = rows(&e, 1, "A1:D5");
    // The same source changes nothing, before or after a save.
    assert_eq!(refresh(&mut e)["lost"], 0);
    assert_eq!(rows(&e, 1, "A1:D5"), before);
    let mut e = reopen(&mut e);
    provide(&mut e, SECOND);
    let r = refresh(&mut e);
    assert_eq!((&r["rows"], &r["lost"]), (&json!(3), &json!(1)));
    let after = [
        ["Id", "Item", "Qty", "Note"],
        ["4", "Cup", "40", ""],
        ["2", "Book", "25", "for Book"],
        ["1", "Pen", "10", "for Pen"],
        ["", "", "", ""],
    ];
    assert_eq!(rows(&e, 1, "A1:D5"), after);
    assert_eq!(rows(&e, 0, "A1:A1"), [["2"]]);
    assert!(e.undo().unwrap());
    assert_eq!(rows(&e, 1, "A1:D5"), before);
    assert!(e.redo().unwrap());
    assert_eq!(rows(&e, 1, "A1:D5"), after);
    let f = reopen(&mut e);
    assert_eq!(rows(&f, 1, "A1:D5"), after);
}

#[test]
fn formula_columns_fill_new_rows_and_keep_exceptions() {
    let mut e = SheetEngine::new();
    load(&mut e);
    set(&mut e, 1, "D1", "Double");
    set(&mut e, 1, "D2", "=[@Qty]*2");
    set(&mut e, 1, "E1", "Plus");
    set(&mut e, 1, "E2", "=C2+1");
    assert_eq!(
        rows(&e, 1, "D2:E4"),
        [["20", "11"], ["40", "21"], ["60", "31"]]
    );
    // One value typed over the formula.
    set(&mut e, 1, "D3", "7");
    provide(&mut e, SECOND);
    refresh(&mut e);
    assert_eq!(
        rows(&e, 1, "C2:E4"),
        [["40", "80", "41"], ["25", "7", "26"], ["10", "20", "11"]]
    );
    assert_eq!(input(&e, 1, "E4"), "=C4+1");
}

#[test]
fn the_source_gains_and_loses_columns() {
    let mut e = SheetEngine::new();
    load(&mut e);
    set(&mut e, 1, "D1", "Note");
    set(&mut e, 1, "D2", "for Pen");
    set(&mut e, 1, "E1", "Plus");
    set(&mut e, 1, "E2", "=C2+1");
    let name = e.info().unwrap().sheets[1].name.clone();
    // Outside the table: right of it, below it, and on another sheet.
    set(&mut e, 1, "G2", "aside");
    set(&mut e, 0, "A1", &format!("=SUM('{name}'!C2:C4)"));
    set(&mut e, 0, "A2", &format!("='{name}'!E2"));
    assert_eq!(rows(&e, 0, "A1:A2"), [["60"], ["11"]]);
    provide(
        &mut e,
        "Id,Color,Size,Qty\n1,red,S,10\n2,blue,M,20\n3,green,L,30\n",
    );
    refresh(&mut e);
    // Item went away; Color and Size came; the user's columns stay at the end and keep reading
    // Qty; the cell at the side made room.
    assert_eq!(
        rows(&e, 1, "A1:H2"),
        [
            ["Id", "Color", "Size", "Qty", "Note", "Plus", "", ""],
            ["1", "red", "S", "10", "for Pen", "11", "aside", ""],
        ]
    );
    assert_eq!(rows(&e, 0, "A1:A2"), [["60"], ["11"]]);
    assert_eq!(input(&e, 1, "F3"), "=D3+1");
}

#[test]
fn renamed_headers_and_clashing_names() {
    let mut e = SheetEngine::new();
    load(&mut e);
    set(&mut e, 1, "C1", "Quantity");
    set(&mut e, 1, "D1", "Color");
    set(&mut e, 1, "D2", "mine");
    set(&mut e, 0, "A1", "=SUM(Stock[Quantity])");
    // The source now has a column of the same name as the user's.
    provide(&mut e, "Id,Item,Qty,Color\n1,Pen,11,red\n2,Book,20,blue\n");
    refresh(&mut e);
    let want = [
        ["Id", "Item", "Quantity", "Color2", "Color"],
        ["1", "Pen", "11", "red", "mine"],
    ];
    assert_eq!(rows(&e, 1, "A1:E2"), want);
    assert_eq!(rows(&e, 0, "A1:A1"), [["31"]]);
    // And again: every column is still recognized.
    let mut e = reopen(&mut e);
    provide(&mut e, "Id,Item,Qty,Color\n1,Pen,11,red\n2,Book,20,blue\n");
    refresh(&mut e);
    assert_eq!(rows(&e, 1, "A1:E2"), want);
    assert_eq!(rows(&e, 1, "F1:F1"), [[""]]);
}

#[test]
fn cells_below_the_table_are_not_overwritten() {
    let mut e = SheetEngine::new();
    load(&mut e);
    // A blank row between the table and the note.
    set(&mut e, 1, "A6", "keep me");
    provide(
        &mut e,
        "Id,Item,Qty\n1,Pen,10\n2,Book,20\n3,Lamp,30\n4,Cup,40\n5,Hat,50\n6,Bag,60\n",
    );
    refresh(&mut e);
    let col: Vec<String> = rows(&e, 1, "A5:A10").concat();
    assert_eq!(col, ["4", "5", "6", "", "keep me", ""]);
}

#[test]
fn files_without_recorded_columns_keep_unknown_columns() {
    let mut e = SheetEngine::new();
    load(&mut e);
    set(&mut e, 1, "D1", "Note");
    set(&mut e, 1, "D2", "for Pen");
    let bytes = e.save("xlsx", 0).unwrap();
    // The definition as an older version wrote it.
    let mut pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    let text = String::from_utf8(pkg.part("/customXml/item1.xml").unwrap().data.clone()).unwrap();
    let from = text
        .find(",\"columns\":[{\"name\":\"Id\",\"id\"")
        .or_else(|| {
            text.find(",&quot;columns&quot;:[{&quot;name&quot;:&quot;Id&quot;,&quot;id&quot;")
        });
    let from = from.unwrap_or_else(|| panic!("{text}"));
    let to = from + text[from..].find(']').unwrap() + 1;
    let old = format!("{}{}", &text[..from], &text[to..]);
    pkg.put_part("/customXml/item1.xml", old.into_bytes());
    let mut f = SheetEngine::new();
    f.open(&pkg.write().unwrap(), "k.xlsx").unwrap();
    provide(&mut f, SECOND);
    refresh(&mut f);
    assert_eq!(rows(&f, 1, "D1:D4").concat(), ["Note", "", "", "for Pen"]);
}

#[test]
fn renaming_the_table_keeps_the_links() {
    let mut e = SheetEngine::new();
    load(&mut e);
    // A second query reads the table; a measure of the data model names it.
    run(
        &mut e,
        json!({"cmd": "querySave", "load": "none",
               "query": {"name": "Copy", "source": {"kind": "table", "table": "Stock"}, "steps": []}}),
    );
    run(&mut e, json!({"cmd": "modelAddTable", "name": "Stock"}));
    run(
        &mut e,
        json!({"cmd": "modelSetMeasure", "name": "Total", "table": "Stock",
               "expression": "SUM(Stock[Qty])"}),
    );
    run(
        &mut e,
        json!({"cmd": "modelPivotCreate", "dest": {"sheet": 0, "row": 9, "col": 0}}),
    );
    let field = |e: &mut SheetEngine, name: &str| {
        let p = run(e, json!({"cmd": "pivots", "sheet": 0}));
        let f = p[0]["fields"].as_array().unwrap().clone();
        f.iter()
            .position(|f| f["name"] == name)
            .unwrap_or_else(|| panic!("{name}: {p}"))
    };
    let (item, total) = (field(&mut e, "Stock[Item]"), field(&mut e, "[Total]"));
    run(
        &mut e,
        json!({"cmd": "pivotUpdate", "sheet": 0, "index": 0, "rows": [item],
               "values": [{"field": total}]}),
    );
    let report = rows(&e, 0, "A10:B14");
    assert_eq!(report[4][1], "60", "{report:?}");

    let sheet = run(&mut e, json!({"cmd": "tables", "sheet": 1}));
    assert_eq!(sheet["tables"][0]["name"], "Stock", "{sheet}");
    run(
        &mut e,
        json!({"cmd": "tableUpdate", "sheet": 1, "table": 0, "name": "Kho"}),
    );
    let check = |e: &mut SheetEngine, qty: &str| {
        provide(e, &FIRST.replace("Pen,10", &format!("Pen,{qty}")));
        assert_eq!(refresh(e)["name"], "Stock");
        assert_eq!(rows(e, 1, "C2:C2"), [[qty]]);
        let list = run(e, json!({"cmd": "queryList"}));
        assert_eq!(list["queries"][0]["table"], "Kho");
        let copy = run(e, json!({"cmd": "queryGet", "name": "Copy"}));
        let p = run(e, json!({"cmd": "queryPreview", "query": copy}));
        assert_eq!(p["rowCount"], 3, "{p}");
        let info = run(e, json!({"cmd": "modelInfo"}));
        assert_eq!(info["measures"][0]["expression"], "SUM(Kho[Qty])", "{info}");
        run(e, json!({"cmd": "pivotRefreshAll"}));
        assert_eq!(field(e, "Kho[Item]"), item);
        let total = 50 + qty.parse::<i32>().unwrap();
        assert_eq!(rows(e, 0, "B14:B14"), [[total.to_string()]]);
    };
    check(&mut e, "15");
    let mut f = reopen(&mut e);
    check(&mut f, "16");
    // Undo of the rename brings the old name back everywhere.
    for _ in 0..3 {
        assert!(e.undo().unwrap());
    }
    let list = run(&mut e, json!({"cmd": "queryList"}));
    assert_eq!(list["queries"][0]["table"], "Stock");
    assert_eq!(rows(&e, 0, "A10:B14"), report);
}
