//! Cube functions and RTD (ECMA-376 Part 1, §18.17.7) in a workbook file (SHEET-FN-CUBE):
//! BlueSheet has no OLAP connection, so the formula and the result saved in the file are
//! kept through opening, editing, recalculating and saving; dependents use the saved result.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use bo_model::sheet::{Cell, CellError, CellValue, Workbook, Worksheet};
use serde_json::json;

const CUBE: &str = r#"CUBEVALUE("Sales","[Measures].[Amount]","[Date].[2025]")"#;
const MEMBER: &str = r#"CUBEMEMBER("Sales","[Product].[All]")"#;

fn file() -> Vec<u8> {
    let mut wb = Workbook::new();
    wb.sheets.clear();
    let mut ws = Worksheet::new("Sheet1");
    ws.set_cell(
        0,
        0,
        Cell::new(CellValue::Number(1250.5)).with_formula(CUBE),
    );
    ws.set_cell(
        1,
        0,
        Cell::new(CellValue::Text("All".into())).with_formula(MEMBER),
    );
    ws.set_cell(
        0,
        1,
        Cell::new(CellValue::Number(2501.0)).with_formula("A1*2"),
    );
    ws.set_cell(0, 2, Cell::new(CellValue::Number(1.0)));
    wb.sheets.push(ws);
    bo_xlsx::write_xlsx(&wb).unwrap()
}

fn value(e: &SheetEngine, row: u32, col: u32) -> CellValue {
    e.workbook().unwrap().sheets[0]
        .cell(row, col)
        .map_or(CellValue::Empty, |c| c.value.clone())
}

fn formula(e: &SheetEngine, row: u32, col: u32) -> String {
    e.workbook().unwrap().sheets[0]
        .cell(row, col)
        .and_then(|c| c.formula.as_ref())
        .map(|f| f.text.clone())
        .unwrap_or_default()
}

fn check_kept(e: &SheetEngine) {
    assert_eq!(formula(e, 0, 0), CUBE);
    assert_eq!(value(e, 0, 0), CellValue::Number(1250.5));
    assert_eq!(formula(e, 1, 0), MEMBER);
    assert_eq!(value(e, 1, 0), CellValue::Text("All".into()));
}

#[test]
fn cube_formulas_keep_formula_and_saved_result() {
    let mut e = SheetEngine::new();
    e.open(&file(), "cube.xlsx").unwrap();
    check_kept(&e);

    // Editing cells that depend on the cube cell uses its saved result.
    e.set_inputs(0, &[(0, 2, "5".into()), (0, 3, "=A1+C1".into())])
        .unwrap();
    check_kept(&e);
    assert_eq!(value(&e, 0, 3), CellValue::Number(1255.5));
    assert_eq!(value(&e, 0, 1), CellValue::Number(2501.0));

    // A full recalculation does not turn it into an error either.
    e.exec_json(&json!({"cmd": "calculate"}).to_string())
        .unwrap();
    check_kept(&e);
    assert_eq!(value(&e, 0, 1), CellValue::Number(2501.0));

    // Saved and opened again: formula and result are still there.
    let bytes = e.save("xlsx", 0).unwrap();
    let mut again = SheetEngine::new();
    again.open(&bytes, "cube.xlsx").unwrap();
    check_kept(&again);
    assert_eq!(value(&again, 0, 3), CellValue::Number(1255.5));
}

#[test]
fn a_cube_formula_typed_here_has_no_connection() {
    let mut e = SheetEngine::new();
    e.new_workbook("t.xlsx").unwrap();
    e.set_inputs(0, &[(0, 0, format!("={CUBE}"))]).unwrap();
    assert_eq!(formula(&e, 0, 0), CUBE);
    // No workbook connection of that name: #NAME?.
    assert_eq!(value(&e, 0, 0), CellValue::Error(CellError::Name));
}

fn run(e: &mut SheetEngine, cmd: &serde_json::Value) {
    e.exec_json(&cmd.to_string()).unwrap();
}

fn text(e: &SheetEngine, row: u32, col: u32) -> String {
    match value(e, row, col) {
        CellValue::Text(t) => t,
        CellValue::Error(x) => x.as_str().to_owned(),
        CellValue::Number(n) => n.to_string(),
        v => format!("{v:?}"),
    }
}

/// Sales by region and year in the data model, with a measure.
fn model() -> SheetEngine {
    let mut e = SheetEngine::new();
    e.new_workbook("m.xlsx").unwrap();
    let rows = [
        ["Region", "Year", "Amount"],
        ["North", "2024", "10"],
        ["South", "2024", "20"],
        ["North", "2025", "30"],
        ["East [1]", "2025", "5"],
    ];
    for (r, row) in rows.iter().enumerate() {
        for (c, v) in row.iter().enumerate() {
            e.set_input(0, r as u32, c as u32, v).unwrap();
        }
    }
    run(
        &mut e,
        &json!({ "cmd": "createTable", "sheet": 0, "range": { "r0": 0, "c0": 0, "r1": 4, "c1": 2 } }),
    );
    let table = e.workbook().unwrap().sheets[0].tables[0].name.clone();
    run(
        &mut e,
        &json!({ "cmd": "tableUpdate", "sheet": 0, "table": 0, "name": "Sales" }),
    );
    assert_ne!(table, "");
    run(&mut e, &json!({ "cmd": "modelAddTable", "name": "Sales" }));
    run(
        &mut e,
        &json!({ "cmd": "modelSetMeasure", "name": "Total", "table": "Sales",
            "expression": "SUM(Sales[Amount])" }),
    );
    e
}

const M: &str = "ThisWorkbookDataModel";

#[test]
fn cube_functions_read_the_data_model() {
    let mut e = model();
    let mut put = |r: u32, c: u32, f: &str| e.set_input(0, r, c, &f.replace("@M", M)).unwrap();
    put(0, 5, r#"=CUBEMEMBER("@M","[Measures].[Total]")"#);
    put(1, 5, r#"=CUBEMEMBER("@M","[Sales].[Region].[North]")"#);
    put(
        2,
        5,
        r#"=CUBEMEMBER("@M","[Sales].[Region].&[south]","The south")"#,
    );
    put(3, 5, r#"=CUBEMEMBER("@M","[Sales].[Region].[West]")"#);
    // The member behind a caption, by reference; several slices; a value nowhere.
    put(0, 6, r#"=CUBEVALUE("@M",F1)"#);
    put(1, 6, r#"=CUBEVALUE("@M",F1,F2)"#);
    put(2, 6, r#"=CUBEVALUE("@M",F1,F3)"#);
    put(3, 6, r#"=CUBEVALUE("@M",F1,F2,"[Sales].[Year].&[2025]")"#);
    put(
        4,
        6,
        r#"=CUBEVALUE("@M","([Measures].[Total],[Sales].[Region].[South],[Sales].[Year].[2025])")"#,
    );
    put(
        5,
        6,
        r#"=CUBEVALUE("@M","[Measures].[Total]","[Sales].[Region].[East [1]]]")"#,
    );
    // Sets: their count, their members by rank, sorted by the measure.
    put(
        0,
        7,
        r#"=CUBESET("@M","[Sales].[Region].Children","Regions")"#,
    );
    put(1, 7, "=CUBESETCOUNT(H1)");
    put(2, 7, r#"=CUBERANKEDMEMBER("@M",H1,1)"#);
    put(3, 7, r#"=CUBERANKEDMEMBER("@M",H1,4)"#);
    put(
        4,
        7,
        r#"=CUBESET("@M","[Sales].[Region].Children","Best",2,F1)"#,
    );
    put(5, 7, r#"=CUBERANKEDMEMBER("@M",H5,1)"#);
    put(6, 7, r#"=CUBEVALUE("@M",F1,H6)"#);
    put(
        7,
        7,
        r#"=CUBESETCOUNT(CUBESET("@M","[Sales].[Region].Children"))"#,
    );
    // Another connection, no measure.
    put(8, 7, r#"=CUBEVALUE("Sales","[Measures].[Total]")"#);
    put(9, 7, r#"=CUBEVALUE("@M",F2)"#);
    let col = |c: u32, n: u32| (0..n).map(|r| text(&e, r, c)).collect::<Vec<_>>();
    assert_eq!(col(5, 4), ["Total", "North", "The south", "#N/A"]);
    assert_eq!(col(6, 6), ["65", "40", "20", "30", "", "5"]);
    let sets = col(7, 10);
    assert_eq!(
        sets[..7],
        ["Regions", "3", "East [1]", "#N/A", "Best", "North", "40"]
    );
    assert_eq!(sets[8..], ["#NAME?", "#VALUE!"]);

    // The model's rows change: the values follow; so they do after saving and opening.
    e.set_input(0, 1, 2, "110").unwrap();
    assert_eq!(text(&e, 1, 6), "140");
    let bytes = e.save("xlsx", 0).unwrap();
    let mut e = SheetEngine::new();
    e.open(&bytes, "m.xlsx").unwrap();
    assert_eq!(text(&e, 1, 6), "140");
    e.set_input(0, 1, 2, "10").unwrap();
    assert_eq!(text(&e, 1, 6), "40");
    assert_eq!(text(&e, 1, 7), "3");
    // A changed measure too.
    run(
        &mut e,
        &json!({ "cmd": "modelSetMeasure", "original": "Total", "name": "Total",
            "table": "Sales", "expression": "SUM(Sales[Amount])*2" }),
    );
    assert_eq!(text(&e, 1, 6), "80");
}

/// A file with the model of other software: its saved results stay although the workbook has a
/// model of ours as well, here and after saving; formulas typed here read ours.
#[test]
fn results_of_a_model_that_cannot_be_read_are_kept() {
    let bytes = model().save("xlsx", 0).unwrap();
    let mut wb = bo_xlsx::read_xlsx(&bytes).unwrap();
    let own = r#"CUBEVALUE("ThisWorkbookDataModel","[Measures].[Profit]")"#;
    let saved = |f: &str, v: CellValue| Cell::new(v).with_formula(f);
    let ws = &mut wb.sheets[0];
    ws.set_cell(0, 5, saved(own, CellValue::Number(77.0)));
    ws.set_cell(1, 5, saved("CUBESETCOUNT(F1)", CellValue::Number(9.0)));
    let by_name = r#"CUBEVALUE(H1,"[Measures].[Profit]")"#;
    ws.set_cell(2, 5, saved(by_name, CellValue::Number(5.0)));
    let kept = |e: &SheetEngine| [0, 1, 2].map(|r| text(e, r, 5));

    // Only ours: a measure it does not have is not there; a connection named by a cell may be
    // any other.
    let mut e = SheetEngine::new();
    e.open(&bo_xlsx::write_xlsx(&wb).unwrap(), "own.xlsx")
        .unwrap();
    run(&mut e, &json!({ "cmd": "calculate" }));
    assert_eq!(kept(&e)[0], "#N/A");
    assert_eq!(kept(&e)[2], "5");

    wb.opaque.parts.push(bo_model::sheet::OpaquePart {
        name: "/xl/model/item.data".into(),
        content_type: Some("application/vnd.openxmlformats-officedocument.model+data".into()),
        data: vec![1, 2, 3, 4],
    });
    wb.opaque.workbook_rels.push(bo_model::sheet::OpaqueRel {
        id: "rIdModel".into(),
        rel_type: "http://schemas.microsoft.com/office/2011/relationships/powerPivotData".into(),
        target: "/xl/model/item.data".into(),
        external: false,
    });
    let mut e = SheetEngine::new();
    e.open(&bo_xlsx::write_xlsx(&wb).unwrap(), "foreign.xlsx")
        .unwrap();
    run(
        &mut e,
        &json!({ "cmd": "modelSetMeasure", "name": "Second", "table": "Sales",
            "expression": "SUM(Sales[Amount])*2" }),
    );
    run(&mut e, &json!({ "cmd": "calculate" }));
    assert_eq!(kept(&e), ["77", "9", "5"]);
    e.set_input(
        0,
        3,
        5,
        r#"=CUBEVALUE("ThisWorkbookDataModel","[Measures].[Second]")"#,
    )
    .unwrap();
    assert_eq!(text(&e, 3, 5), "130");
    let bytes = e.save("xlsx", 0).unwrap();
    let mut e = SheetEngine::new();
    e.open(&bytes, "foreign.xlsx").unwrap();
    assert_eq!(kept(&e), ["77", "9", "5"]);
}
