//! Engine tests of SHEET-TABLE-001: totals row, calculated columns, automatic expansion and their
//! undo steps, header renames, convert to range and the `.xlsx` round trip. Expected values are
//! worked out by hand in the comments.

use crate::sheet::SheetEngine;
use serde_json::{json, Value};

/// A1:B4 = Mặt hàng / Giá with 10, 20, 30; table over A1:B4.
fn engine() -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("Book1.xlsx").unwrap();
    for (r, (a, b)) in [
        ("Mặt hàng", "Giá"),
        ("bút", "10"),
        ("vở", "20"),
        ("thước", "30"),
    ]
    .iter()
    .enumerate()
    {
        e.set_input(0, r as u32, 0, a).unwrap();
        e.set_input(0, r as u32, 1, b).unwrap();
    }
    run(
        &mut e,
        json!({ "cmd": "createTable", "sheet": 0, "range": { "r0": 0, "c0": 0, "r1": 3, "c1": 1 } }),
    );
    e
}

#[allow(clippy::needless_pass_by_value)]
fn run(e: &mut SheetEngine, v: Value) -> Value {
    let s = e.exec_json(&v.to_string()).unwrap();
    serde_json::from_str(&s).unwrap()
}

fn table(e: &mut SheetEngine) -> Value {
    run(e, json!({ "cmd": "tables", "sheet": 0 }))
}

fn shown(e: &SheetEngine, row: u32, col: u32) -> String {
    e.cell(0, row, col).unwrap().display
}

fn input(e: &SheetEngine, row: u32, col: u32) -> String {
    e.cell(0, row, col).unwrap().input
}

#[test]
fn typing_below_expands_and_undo_takes_back_the_expansion_first() {
    let mut e = engine();
    e.set_input(0, 4, 0, "tẩy").unwrap();
    let t = table(&mut e);
    assert_eq!(
        t["tables"][0]["range"],
        json!({ "r0": 0, "c0": 0, "r1": 4, "c1": 1 })
    );
    assert_eq!(t["lastAuto"]["kind"], "expand");
    // Undo 1: the expansion only; the typed text stays.
    assert!(e.undo().unwrap());
    let t = table(&mut e);
    assert_eq!(t["tables"][0]["range"]["r1"], 3);
    assert_eq!(shown(&e, 4, 0), "tẩy");
    // Undo 2: the typing.
    assert!(e.undo().unwrap());
    assert_eq!(shown(&e, 4, 0), "");
    // Turned off, typing below leaves the table alone.
    run(
        &mut e,
        json!({ "cmd": "tableOptions", "autoExpand": false }),
    );
    e.set_input(0, 4, 0, "tẩy").unwrap();
    assert_eq!(table(&mut e)["tables"][0]["range"]["r1"], 3);
}

#[test]
fn pasting_below_expands() {
    let mut e = engine();
    // Copy row 2 (bút, 10) and paste it at row 5 and 6 (two tiles): the table takes both rows.
    run(
        &mut e,
        json!({ "cmd": "copy", "sheet": 0, "range": { "r0": 1, "c0": 0, "r1": 1, "c1": 1 } }),
    );
    run(
        &mut e,
        json!({ "cmd": "paste", "sheet": 0, "row": 4, "col": 0,
                "range": { "r0": 4, "c0": 0, "r1": 5, "c1": 1 } }),
    );
    assert_eq!(table(&mut e)["tables"][0]["range"]["r1"], 5);
    // Undo the expansion only: the pasted cells stay.
    e.undo().unwrap();
    assert_eq!(table(&mut e)["tables"][0]["range"]["r1"], 3);
    assert_eq!(shown(&e, 5, 1), "10");
}

#[test]
fn new_tables_are_named_in_the_interface_language() {
    let name = |tag: Option<&str>| {
        let mut e = SheetEngine::new();
        e.new_workbook("Book1.xlsx").unwrap();
        e.set_input(0, 0, 0, "1,5").unwrap();
        e.set_input(0, 1, 0, "2").unwrap();
        if let Some(tag) = tag {
            e.exec_json(&format!(r#"{{"cmd":"setUiLanguage","language":"{tag}"}}"#))
                .unwrap();
            // The language of the numbers is another setting.
            e.set_locale("vi-VN");
        }
        e.exec_json(r#"{"cmd":"createTable","sheet":0,"range":{"r0":0,"c0":0,"r1":2,"c1":1}}"#)
            .unwrap();
        let t = table(&mut e);
        let of = |v: &serde_json::Value| v.as_str().unwrap().to_owned();
        (
            of(&t["tables"][0]["name"]),
            of(&t["tables"][0]["columns"][1]["name"]),
        )
    };
    assert_eq!(name(None), ("Bảng1".into(), "Cột 2".into()));
    assert_eq!(name(Some("en-US")), ("Table1".into(), "Column2".into()));
    assert_eq!(name(Some("vi-VN")), ("Bảng1".into(), "Cột 2".into()));
}

/// The web page names its language `en`: numbers must not fall back to the Vietnamese
/// separators.
#[test]
fn a_language_tag_without_a_region_selects_the_locale() {
    let number = |set: &dyn Fn(&mut SheetEngine)| {
        let mut e = engine();
        set(&mut e);
        e.set_input(0, 6, 0, "1.5").unwrap();
        e.set_input(0, 7, 0, "=A7*2").unwrap();
        shown(&e, 7, 0)
    };
    assert_eq!(number(&|e| e.set_locale("en")), "3");
    assert_eq!(number(&|e| e.set_locale("en-US")), "3");
    assert_ne!(number(&|e| e.set_locale("vi")), "3");
    // A host without regional settings: one command sets names and separators.
    assert_eq!(
        number(&|e| {
            e.exec_json(r#"{"cmd":"setUiLanguage","language":"en-US","numbers":true}"#)
                .unwrap();
        }),
        "3"
    );
}

/// Labels written into the sheet follow the interface, not the separators or the system's
/// date patterns.
#[test]
fn generated_labels_follow_the_interface_language() {
    let labels = |ui: &str, numbers: &str| {
        let mut e = engine();
        e.set_locale(numbers);
        e.set_ui_language(ui);
        e.set_region_dates(Some("yyyy-MM-dd"), Some("HH:mm"));
        e.exec_json(r#"{"cmd":"tableUpdate","sheet":0,"table":0,"totalsRow":true}"#)
            .unwrap();
        let t = table(&mut e);
        t["tables"][0]["columns"][0]["totalsLabel"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(labels("en-US", "vi-VN"), "Total");
    assert_eq!(labels("vi-VN", "en-US"), "Tổng");
}

#[test]
fn typing_right_adds_a_named_column() {
    let mut e = engine();
    e.set_input(0, 0, 2, "Số lượng").unwrap();
    let t = table(&mut e);
    assert_eq!(t["tables"][0]["range"]["c1"], 2);
    assert_eq!(t["tables"][0]["columns"][2]["name"], "Số lượng");
}

#[test]
fn calculated_column_is_its_own_undo_step() {
    let mut e = engine();
    e.set_input(0, 0, 2, "Thuế").unwrap(); // expands to C
    e.set_input(0, 1, 2, "=[@Giá]*0.1").unwrap();
    // C2..C4 = 1, 2, 3.
    assert_eq!(shown(&e, 2, 2), "2");
    assert_eq!(shown(&e, 3, 2), "3");
    assert_eq!(input(&e, 3, 2), "=Bảng1[[#This Row],[Giá]]*0.1");
    let t = table(&mut e);
    assert_eq!(t["lastAuto"]["kind"], "calc");
    assert_eq!(
        t["tables"][0]["columns"][2]["calculated"],
        "Bảng1[[#This Row],[Giá]]*0.1"
    );
    // Undo: the fill goes, the typed formula stays.
    e.undo().unwrap();
    assert_eq!(shown(&e, 3, 2), "");
    assert_eq!(shown(&e, 1, 2), "1");
    e.redo().unwrap();
    // An exception typed in C3 is kept; a new row gets the column formula.
    e.set_input(0, 2, 2, "99").unwrap();
    e.set_input(0, 4, 0, "tẩy").unwrap();
    e.set_input(0, 4, 1, "50").unwrap();
    assert_eq!(shown(&e, 2, 2), "99");
    assert_eq!(shown(&e, 4, 2), "5");
}

#[test]
fn header_edit_renames_the_column_and_its_references() {
    let mut e = engine();
    e.set_input(0, 0, 4, "=SUM(Bảng1[Giá])").unwrap();
    assert_eq!(shown(&e, 0, 4), "60");
    e.set_input(0, 0, 1, "Đơn giá").unwrap();
    assert_eq!(input(&e, 0, 4), "=SUM(Bảng1[Đơn giá])");
    assert_eq!(shown(&e, 0, 4), "60");
    // One undo step takes back the header and the rename.
    e.undo().unwrap();
    assert_eq!(shown(&e, 0, 1), "Giá");
    assert_eq!(table(&mut e)["tables"][0]["columns"][1]["name"], "Giá");
    assert_eq!(input(&e, 0, 4), "=SUM(Bảng1[Giá])");
}

// Workbooks of earlier versions with a damaged header row are put right when they are opened.
#[test]
fn damaged_headers_are_repaired_on_opening() {
    use bo_model::sheet::{Cell, CellValue};
    let mut e = engine();
    e.set_input(0, 0, 4, "=SUM(Bảng1[Giá])").unwrap();
    let good = e.workbook().unwrap().clone();
    let reopen = |change: &dyn Fn(&mut bo_model::sheet::Workbook)| {
        let mut wb = good.clone();
        change(&mut wb);
        let mut e = SheetEngine::with_bundled_fonts();
        e.open(&bo_xlsx::write_xlsx(&wb).unwrap(), "a.xlsx")
            .unwrap();
        e
    };
    let text = |s: &str| Cell::new(CellValue::Text(s.into()));
    let mut e = reopen(&|_| ());
    assert_eq!(headers(&mut e), ["Mặt hàng", "Giá"]);
    // Another text over a header; an emptied header; a line break is no damage.
    let mut e = reopen(&|wb| {
        wb.sheets[0].cells.insert((0, 1), text("Mặt hàng"));
    });
    assert_eq!(headers(&mut e), ["Mặt hàng", "Mặt hàng2"]);
    assert_eq!(input(&e, 0, 4), "=SUM(Bảng1[Mặt hàng2])");
    let mut e = reopen(&|wb| {
        wb.sheets[0].cells.remove(&(0, 1));
    });
    assert_eq!(headers(&mut e), ["Mặt hàng", "Giá"]);
    let mut e = reopen(&|wb| {
        wb.sheets[0].cells.insert((0, 1), text("Giá\nbán"));
        wb.sheets[0].tables[0].columns[1].name = "Giá\nbán".into();
    });
    assert_eq!(headers(&mut e), ["Mặt hàng", "Giá\nbán"]);
    // The header row was deleted: the table has none, and its rows stay.
    let e = reopen(&|wb| {
        let ws = &mut wb.sheets[0];
        ws.cells.insert((0, 0), text("bút"));
        ws.cells.insert((0, 1), Cell::new(CellValue::Number(10.0)));
    });
    let t = &e.workbook().unwrap().sheets[0].tables[0];
    assert_eq!((t.header_row_count, &t.auto_filter), (Some(0), &None));
    assert_eq!(shown(&e, 0, 1), "10");
}

/// Names of the columns and the texts of the header row, which must be the same.
fn headers(e: &mut SheetEngine) -> Vec<String> {
    let t = table(e);
    let names: Vec<String> = (t["tables"][0]["columns"].as_array().unwrap().iter())
        .map(|c| c["name"].as_str().unwrap().to_owned())
        .collect();
    let cells: Vec<String> = (0..names.len())
        .map(|c| shown(e, 0, u32::try_from(c).unwrap()))
        .collect();
    assert_eq!(names, cells);
    names
}

// ECMA-376 Part 1, §18.5.1.3 tableColumn: the names are the texts of the header cells.
#[test]
fn filled_pasted_and_cleared_headers_name_their_columns() {
    let mut e = engine();
    e.set_input(0, 0, 4, "=SUM(Bảng1[Giá])").unwrap();
    let a1 = json!({ "r0": 0, "c0": 0, "r1": 0, "c1": 0 });
    run(
        &mut e,
        json!({ "cmd": "autofill", "sheet": 0, "source": a1, "target": { "r0": 0, "c0": 0, "r1": 0, "c1": 1 } }),
    );
    assert_eq!(headers(&mut e), ["Mặt hàng", "Mặt hàng2"]);
    assert_eq!(input(&e, 0, 4), "=SUM(Bảng1[Mặt hàng2])");
    e.undo().unwrap();
    assert_eq!(headers(&mut e), ["Mặt hàng", "Giá"]);
    // A pasted number becomes a text.
    run(
        &mut e,
        json!({ "cmd": "copy", "sheet": 0, "range": { "r0": 1, "c0": 1, "r1": 1, "c1": 1 }, "cut": false }),
    );
    run(
        &mut e,
        json!({ "cmd": "paste", "sheet": 0, "row": 0, "col": 1, "mode": "all", "transpose": false, "skipBlanks": false }),
    );
    assert_eq!(headers(&mut e), ["Mặt hàng", "10"]);
}

// ECMA-376 Part 1, §18.5.1.2 table: ref, totalsRowCount, autoFilter; the rules of the desktop
// spreadsheet for deleted rows, measured.
#[test]
fn deleted_and_inserted_rows_and_columns_keep_the_table_whole() {
    let range = |e: &SheetEngine| {
        let t = &e.workbook().unwrap().sheets[0].tables[0];
        let filter = (t.auto_filter.as_deref()).and_then(bo_xlsx::parse_auto_filter_xml);
        let filter = filter.map(|f| f.range.to_string());
        (t.range.to_string(), filter, t.totals_row_count.unwrap_or(0))
    };
    let mut e = engine();
    let whole = range(&e);
    // The header row alone stays; the whole table can go.
    for n in [1, 2] {
        let err = e.structural(0, true, 0, n, true).unwrap_err();
        assert!(err.to_string().contains("part of a table"), "{err}");
    }
    assert_eq!(range(&e), whole);
    e.structural(0, true, 0, 4, true).unwrap();
    assert_eq!(e.workbook().unwrap().sheets[0].tables.len(), 0);
    e.undo().unwrap();
    // The filter grows with the table; a new column has its name in the header cell.
    e.structural(0, true, 2, 2, false).unwrap();
    assert_eq!(range(&e), ("A1:B6".into(), Some("A1:B6".into()), 0));
    e.structural(0, false, 1, 1, false).unwrap();
    assert_eq!(headers(&mut e).len(), 3);
    assert_eq!(range(&e).1.as_deref(), Some("A1:C6"));
    e.undo().unwrap();
    e.undo().unwrap();
    assert_eq!(range(&e), whole);
    // Without its data rows the table keeps an empty one, in one undo step.
    e.set_input(0, 5, 0, "below").unwrap();
    e.structural(0, true, 1, 3, true).unwrap();
    assert_eq!(range(&e).0, "A1:B2");
    assert_eq!(
        (shown(&e, 1, 0), shown(&e, 3, 0)),
        (String::new(), "below".into())
    );
    e.undo().unwrap();
    assert_eq!((range(&e), shown(&e, 3, 1)), (whole, "30".into()));
    // A deleted totals row is no longer the table's.
    run(
        &mut e,
        json!({ "cmd": "tableUpdate", "sheet": 0, "table": 0, "totalsRow": true }),
    );
    assert_eq!(range(&e).2, 1);
    e.structural(0, true, 4, 1, true).unwrap();
    assert_eq!((range(&e).0.as_str(), range(&e).2), ("A1:B4", 0));
}

#[test]
fn totals_row_functions_and_round_trip() {
    let mut e = engine();
    run(
        &mut e,
        json!({ "cmd": "tableUpdate", "sheet": 0, "table": 0, "totalsRow": true, "totalsLabel": "Cộng",
                "style": "TableStyleLight3", "bandedColumns": true, "name": "BanHang" }),
    );
    // 10 + 20 + 30 = 60 in B5, label in A5.
    assert_eq!(shown(&e, 4, 0), "Cộng");
    assert_eq!(shown(&e, 4, 1), "60");
    run(
        &mut e,
        json!({ "cmd": "tableTotal", "sheet": 0, "table": 0, "column": 1, "function": "average" }),
    );
    assert_eq!(shown(&e, 4, 1), "20");
    // Hide row 3 (20): average of 10 and 30 = 20; max = 30; countNums = 2.
    run(
        &mut e,
        json!({ "cmd": "hide", "sheet": 0, "rows": true, "first": 2, "last": 2, "hidden": true }),
    );
    assert_eq!(shown(&e, 4, 1), "20");
    run(
        &mut e,
        json!({ "cmd": "tableTotal", "sheet": 0, "table": 0, "column": 1, "function": "max" }),
    );
    assert_eq!(shown(&e, 4, 1), "30");
    run(
        &mut e,
        json!({ "cmd": "tableTotal", "sheet": 0, "table": 0, "column": 1, "function": "sum" }),
    );
    // 10 + 30 with row 3 hidden.
    assert_eq!(shown(&e, 4, 1), "40");
    run(
        &mut e,
        json!({ "cmd": "tableTotal", "sheet": 0, "table": 0, "column": 1, "function": "countNums" }),
    );
    assert_eq!(shown(&e, 4, 1), "2");
    run(
        &mut e,
        json!({ "cmd": "tableTotal", "sheet": 0, "table": 0, "column": 0, "function": "count" }),
    );
    let bytes = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::with_bundled_fonts();
    back.open(&bytes, "x.xlsx").unwrap();
    let t = table(&mut back);
    let t0 = &t["tables"][0];
    assert_eq!(t0["name"], "BanHang");
    assert_eq!(t0["totalsRow"], true);
    assert_eq!(t0["style"], "TableStyleLight3");
    assert_eq!(t0["bandedColumns"], true);
    assert_eq!(t0["columns"][0]["totalsFunction"], "count");
    assert_eq!(t0["columns"][1]["totalsFunction"], "countNums");
    assert_eq!(input(&back, 4, 1), "=SUBTOTAL(102,BanHang[Giá])");
    // Saved again unchanged, the table part is the same.
    let again = back.save("xlsx", 0).unwrap();
    assert_eq!(table_part(&bytes), table_part(&again));
}

fn table_part(xlsx: &[u8]) -> Vec<u8> {
    let pkg = bo_opc::Package::read(xlsx, &bo_opc::Limits::default()).unwrap();
    pkg.part("/xl/tables/table1.xml").unwrap().data.clone()
}

#[test]
fn resize_and_convert_to_range() {
    let mut e = engine();
    e.set_input(0, 0, 3, "=SUM(Bảng1[Giá])").unwrap();
    run(
        &mut e,
        json!({ "cmd": "tableResize", "sheet": 0, "table": 0, "range": { "r0": 0, "c0": 0, "r1": 2, "c1": 1 } }),
    );
    // Data rows 2–3: 10 + 20 = 30.
    assert_eq!(shown(&e, 0, 3), "30");
    assert!(e
        .exec_json(
            &json!({ "cmd": "tableResize", "sheet": 0, "table": 0, "range": { "r0": 1, "c0": 0, "r1": 2, "c1": 1 } })
                .to_string()
        )
        .is_err());
    run(
        &mut e,
        json!({ "cmd": "tableConvert", "sheet": 0, "table": 0 }),
    );
    assert_eq!(input(&e, 0, 3), "=SUM($B$2:$B$3)");
    assert_eq!(table(&mut e)["tables"], json!([]));
    e.undo().unwrap();
    assert_eq!(input(&e, 0, 3), "=SUM(Bảng1[Giá])");
    let styles = run(&mut e, json!({ "cmd": "tableStyles" }));
    assert_eq!(styles.as_array().map(Vec::len), Some(60));
}

#[test]
fn custom_table_style_is_made_chosen_saved_and_undone() {
    let mut e = engine();
    let r = run(
        &mut e,
        json!({
            "cmd": "createTableStyle", "sheet": 0, "name": "Kiểu bảng 1", "setDefault": true,
            "elements": {
                "headerRow": { "fill": "#1F4E79", "text": "#FFFFFF", "bold": true },
                "firstRowStripe": { "fill": "#DDEBF7" },
                "wholeTable": { "border": "#000080" },
            },
        }),
    );
    assert_eq!(r["name"], "Kiểu bảng 1");
    // Unknown element types and taken names are refused.
    for bad in [
        json!({ "cmd": "createTableStyle", "sheet": 0, "name": "X", "elements": { "nope": {} } }),
        json!({ "cmd": "createTableStyle", "sheet": 0, "name": "kiểu BẢNG 1" }),
        json!({ "cmd": "createTableStyle", "sheet": 0, "name": "TableStyleLight1" }),
    ] {
        assert!(e.exec_json(&bad.to_string()).is_err(), "{bad}");
    }
    run(
        &mut e,
        json!({ "cmd": "tableUpdate", "sheet": 0, "table": 0, "style": "Kiểu bảng 1" }),
    );
    let look = |e: &SheetEngine, r: u32| {
        let wb = e.workbook().unwrap();
        bo_sheet::table_style::look_in(wb, &wb.sheets[0].tables[0], r, 0)
    };
    // Header 1F4E79 white bold; first data row (first stripe) DDEBF7; framed in 000080.
    let h = look(&e, 0).expect("header");
    assert_eq!((h.fill.as_deref(), h.bold), (Some("1F4E79"), true));
    assert_eq!(look(&e, 1).and_then(|l| l.fill).as_deref(), Some("DDEBF7"));
    assert_eq!(look(&e, 2).and_then(|l| l.fill), None);
    assert_eq!(
        h.borders[2].as_ref().map(|b| b.color.as_str()),
        Some("000080")
    );
    // The default table style: a new table gets it.
    assert_eq!(
        e.workbook().unwrap().styles.default_table_style.as_deref(),
        Some("Kiểu bảng 1")
    );
    // Saved and read back.
    let bytes = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::with_bundled_fonts();
    back.open(&bytes, "t.xlsx").unwrap();
    let wb = back.workbook().unwrap();
    assert_eq!(wb.styles.table_styles.len(), 1);
    assert_eq!(wb.styles.table_styles[0].elements.len(), 3);
    assert_eq!(
        look(&back, 1).and_then(|l| l.fill).as_deref(),
        Some("DDEBF7")
    );
    // Undo: the style choice, then the style itself.
    e.undo().unwrap();
    e.undo().unwrap();
    assert_eq!(e.workbook().unwrap().styles.table_styles.len(), 0);
}

/// The name box lists tables by name; going to one selects its rows of data.
#[test]
fn a_table_is_listed_with_the_names_and_resolves_to_its_data() {
    let mut e = engine();
    let name = table(&mut e)["tables"][0]["name"]
        .as_str()
        .unwrap()
        .to_owned();
    let names = run(&mut e, json!({ "cmd": "names" }));
    assert!(
        names
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["name"] == name.as_str()),
        "{names}"
    );
    let at = run(
        &mut e,
        json!({ "cmd": "resolve", "sheet": 0, "text": name }),
    );
    assert_eq!(at["range"], json!({ "r0": 1, "c0": 0, "r1": 3, "c1": 1 }));
    let listed = names.as_array().unwrap();
    assert_eq!(listed.last().unwrap()["at"], at);
}

/// The Name Box shows a name for its cells: only a fixed range has some, and a name of one
/// sheet only on that sheet.
#[test]
fn names_say_which_cells_they_name() {
    let mut e = engine();
    e.add_sheet(Some("Khác")).unwrap();
    for (name, refers_to, scope) in [
        ("Lãi", "=Sheet1!$B$2:$B$4", None),
        ("Thuế", "=0,1", None),
        ("Động", "=OFFSET(Sheet1!$A$1,1,0)", None),
        ("Riêng", "=Sheet1!$A$1", Some(0)),
        ("Lạc", "=Sheet1!$A$1", Some(1)),
    ] {
        run(
            &mut e,
            json!({ "cmd": "defineName", "name": name, "refersTo": refers_to, "scope": scope }),
        );
    }
    let names = run(&mut e, json!({ "cmd": "names" }));
    let at = |name: &str| {
        let n = names.as_array().unwrap().iter();
        n.clone().find(|n| n["name"] == name).unwrap()["at"].clone()
    };
    let cells = |r0: u32, c0: u32, r1: u32, c1: u32| json!({ "sheet": 0, "range": { "r0": r0, "c0": c0, "r1": r1, "c1": c1 } });
    assert_eq!(at("Lãi"), cells(1, 1, 3, 1));
    assert_eq!(at("Riêng"), cells(0, 0, 0, 0));
    for other in ["Thuế", "Động", "Lạc"] {
        assert_eq!(at(other), Value::Null, "{other}");
    }
}

// ECMA-376 Part 1, §18.3.1.40: only the first cell of a shared formula has its text in the file.
#[test]
fn cells_of_a_shared_formula_are_edited_like_others() {
    use bo_model::sheet::{Cell, CellValue, Formula, FormulaKind, Workbook};
    let mut wb = Workbook::new();
    for r in 0..6u32 {
        let v = CellValue::Number(f64::from(r + 1));
        wb.sheets[0].cells.insert((r, 0), Cell::new(v.clone()));
        if r > 0 {
            let mut cell = Cell::new(v);
            cell.formula = Some(Formula {
                text: if r == 1 { "A1*10" } else { "" }.into(),
                kind: FormulaKind::Shared {
                    index: 0,
                    range: (r == 1).then(|| "B2:B6".into()),
                },
                ..Formula::default()
            });
            wb.sheets[0].cells.insert((r, 1), cell);
        }
    }
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(&bo_xlsx::write_xlsx(&wb).unwrap(), "a.xlsx")
        .unwrap();
    e.structural(0, true, 3, 1, false).unwrap();
    let text = |e: &SheetEngine, r: u32| {
        let ws = &e.workbook().unwrap().sheets[0];
        ws.cells[&(r, 1)].formula.as_ref().unwrap().text.clone()
    };
    // B4 read A3, which stayed where it was.
    assert_eq!(text(&e, 4), "A3*10");
    e.structural(0, true, 1, 1, true).unwrap();
    assert_eq!(text(&e, 1), "#REF!*10");
    assert_eq!(text(&e, 3), "A2*10");
}
