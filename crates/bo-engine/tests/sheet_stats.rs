//! What the ribbon asks of a workbook: Workbook Statistics, and whether there is a filter, a
//! link or a comment to act on.
#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use serde_json::{json, Value};

fn run(e: &mut SheetEngine, cmd: &Value) -> Value {
    serde_json::from_str(&e.exec_json(&cmd.to_string()).unwrap()).unwrap()
}

fn info(e: &SheetEngine) -> Value {
    serde_json::to_value(e.info().unwrap()).unwrap()
}

#[test]
fn statistics_list_what_the_workbook_has() {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("s.xlsx").unwrap();
    let ask = json!({ "cmd": "workbookStats", "sheet": 0 });
    // The box of a blank workbook, as measured in the reference application.
    let none = json!({ "cells": 0, "tables": 0, "formulas": 0 });
    let got = run(&mut e, &ask);
    assert_eq!(got["end"], Value::Null);
    assert_eq!(got["sheet"], none);
    assert_eq!(
        got["workbook"],
        json!({ "sheets": 1, "cells": 0, "tables": 0, "formulas": 0 })
    );
    let cells = json!([[0, 0, "a"], [1, 0, "1"], [0, 2, "=A2"]]);
    run(
        &mut e,
        &json!({ "cmd": "setInputs", "sheet": 0, "cells": cells }),
    );
    run(
        &mut e,
        &json!({ "cmd": "setNote", "sheet": 0, "row": 1, "col": 1, "text": "n", "author": "Lan" }),
    );
    let got = run(&mut e, &ask);
    assert_eq!(got["end"], "C2");
    assert_eq!(
        got["sheet"],
        json!({ "cells": 3, "tables": 0, "formulas": 1, "notes": 1 })
    );
    // Remarks are counted on the sheet only.
    assert_eq!(
        got["workbook"],
        json!({ "sheets": 1, "cells": 3, "tables": 0, "formulas": 1 })
    );
}

/// The numbers of the reference application's box for the same cells.
#[test]
fn a_coloured_cell_and_every_cell_of_an_array_count() {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("s.xlsx").unwrap();
    let cells = json!([[0, 0, "a"], [1, 0, "1"], [0, 2, "=A2"], [1, 6, "'"]]);
    run(
        &mut e,
        &json!({ "cmd": "setInputs", "sheet": 0, "cells": cells }),
    );
    let e9 = json!({ "r0": 8, "c0": 4, "r1": 8, "c1": 4 });
    let red = json!({ "fillColor": "FF0000" });
    run(
        &mut e,
        &json!({ "cmd": "format", "sheet": 0, "range": e9, "patch": red }),
    );
    let ask = json!({ "cmd": "workbookStats", "sheet": 0 });
    let got = run(&mut e, &ask);
    assert_eq!(got["end"], "G9");
    assert_eq!(
        got["sheet"],
        json!({ "cells": 4, "tables": 0, "formulas": 1 })
    );
    let i1 = json!({ "r0": 0, "c0": 8, "r1": 2, "c1": 8 });
    run(
        &mut e,
        &json!({ "cmd": "setArrayFormula", "sheet": 0, "range": i1, "formula": "=ROW(1:3)" }),
    );
    let got = run(&mut e, &ask);
    assert_eq!(got["end"], "I9");
    assert_eq!(
        got["sheet"],
        json!({ "cells": 7, "tables": 0, "formulas": 4 })
    );
}

/// Hidden sheets and chart sheets are sheets of the workbook like the others.
#[test]
fn hidden_sheets_and_chart_sheets_count() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/chart-sheets.xlsx"
    );
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(&std::fs::read(path).unwrap(), "c.xlsx").unwrap();
    let ask = json!({ "cmd": "workbookStats", "sheet": 2 });
    let before = run(&mut e, &ask);
    assert_eq!(before["workbook"]["sheets"], 4);
    assert_eq!(before["workbook"]["charts"], 7);
    assert!(before["workbook"]["cells"].as_u64().unwrap() > 20);
    e.exec_json(r#"{"cmd":"setSheetHidden","sheet":3,"hidden":true}"#)
        .unwrap();
    assert_eq!(run(&mut e, &ask), before);
}

#[test]
fn the_summary_tells_of_filters_and_comments() {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("s.xlsx").unwrap();
    let cells = json!([[0, 0, "a"], [1, 0, "1"], [2, 0, "2"]]);
    run(
        &mut e,
        &json!({ "cmd": "setInputs", "sheet": 0, "cells": cells }),
    );
    let range = json!({ "r0": 0, "c0": 0, "r1": 2, "c1": 0 });
    run(
        &mut e,
        &json!({ "cmd": "toggleFilter", "sheet": 0, "range": range }),
    );
    let start = info(&e);
    assert_eq!(
        start["sheets"][0]["filtered"],
        Value::Null,
        "only the buttons"
    );
    assert_eq!(
        (&start["links"], &start["threads"]),
        (&Value::Null, &Value::Null)
    );
    run(
        &mut e,
        &json!({ "cmd": "setFilter", "sheet": 0, "col": 0, "filter": { "values": ["1"] } }),
    );
    assert_eq!(info(&e)["sheets"][0]["filtered"], true);
    run(&mut e, &json!({ "cmd": "showAllData", "sheet": 0 }));
    assert_eq!(info(&e)["sheets"][0]["filtered"], Value::Null);
    run(
        &mut e,
        &json!({ "cmd": "addComment", "sheet": 0, "row": 0, "col": 0, "text": "x", "author": "Lan" }),
    );
    assert_eq!(info(&e)["threads"], 1);
}
