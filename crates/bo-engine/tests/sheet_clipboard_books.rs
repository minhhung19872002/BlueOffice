//! Cells copied in one window and pasted in another one, as measured on the reference between
//! two workbooks, and clipboards of other programs and hostile ones.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use base64::Engine as _;
use bo_engine::SheetEngine;
use bo_model::sheet::{CellRange, CellRef, CellValue};
use serde_json::{json, Value};

fn run(e: &mut SheetEngine, c: &Value) -> Value {
    let out = e
        .exec_json(&c.to_string())
        .unwrap_or_else(|m| panic!("{c}: {m}"));
    serde_json::from_str(&out).unwrap_or(Value::Null)
}

fn rng(a1: &str) -> Value {
    // `A:C` and `2:5` are whole columns and rows.
    let (a, b) = a1.split_once(':').unwrap_or((a1, a1));
    let whole = if a.bytes().all(|x| x.is_ascii_digit()) {
        format!("A{a}:XFD{b}")
    } else if a.bytes().all(|x| x.is_ascii_uppercase()) {
        format!("{a}1:{b}1048576")
    } else {
        a1.to_owned()
    };
    let r = CellRange::parse(&whole).unwrap();
    json!({ "r0": r.first.row, "c0": r.first.col, "r1": r.last.row, "c1": r.last.col })
}

fn put(e: &mut SheetEngine, sheet: usize, cells: &[(&str, &str)]) {
    let list: Vec<(u32, u32, String)> = cells
        .iter()
        .map(|(a, v)| {
            let c = CellRef::parse(a).unwrap();
            (c.row, c.col, (*v).to_owned())
        })
        .collect();
    e.set_inputs(sheet, &list).unwrap();
}

/// A workbook with the sheets `Src` and `Other one`.
fn source() -> SheetEngine {
    let mut e = SheetEngine::new();
    e.new_workbook("source.xlsx").unwrap();
    e.add_sheet(Some("Other one")).unwrap();
    e.rename_sheet(0, "Src").unwrap();
    e
}

fn target() -> SheetEngine {
    let mut e = SheetEngine::new();
    e.new_workbook("b.xlsx").unwrap();
    e.rename_sheet(0, "Dst").unwrap();
    e
}

fn data(e: &mut SheetEngine, range: &str) -> Value {
    run(
        e,
        &json!({ "cmd": "copy", "sheet": 0, "range": rng(range) }),
    );
    run(
        e,
        &json!({ "cmd": "clipData", "name": "D:\\a b\\source.xlsx" }),
    )
}

fn paste(e: &mut SheetEngine, at: &str, more: &Value) -> Value {
    let r = CellRange::parse(at).unwrap();
    let mut c = json!({ "cmd": "paste", "sheet": 0, "row": r.first.row, "col": r.first.col,
        "range": rng(at) });
    for (k, v) in more.as_object().unwrap() {
        c[k] = v.clone();
    }
    run(e, &c)
}

fn take(e: &mut SheetEngine, copied: &Value) {
    let took = run(e, &json!({ "cmd": "takeClip", "data": copied["data"] }));
    assert_eq!(took["taken"], true);
}

fn input(e: &SheetEngine, a1: &str) -> String {
    let c = CellRef::parse(a1).unwrap();
    e.cell(0, c.row, c.col).map(|c| c.input).unwrap_or_default()
}

fn value(e: &SheetEngine, a1: &str) -> CellValue {
    let ws = &e.workbook().unwrap().sheets[0];
    ws.cell_a1(a1).map_or(CellValue::Empty, |c| c.value.clone())
}

#[test]
fn formulas_become_links_to_the_source() {
    let mut a = source();
    put(
        &mut a,
        1,
        &[("A1", "7"), ("A2", "8"), ("C5", "70"), ("C6", "80")],
    );
    run(
        &mut a,
        &json!({ "cmd": "defineName", "name": "Rate", "refersTo": "='Other one'!$A$1" }),
    );
    put(
        &mut a,
        0,
        &[
            ("A1", "1"),
            ("A2", "2"),
            ("C5", "5"),
            ("B1", "='Other one'!A1"),
            ("B2", "=Src!A1"),
            ("B3", "=A1"),
            ("B4", "=SUM('Other one'!A1:A2)"),
            ("B5", "=Rate*2"),
            ("B6", "=A1+'Other one'!$A$2"),
        ],
    );
    let copied = data(&mut a, "A1:B6");
    let mut b = target();
    take(&mut b, &copied);
    let before = b.history_len();
    paste(&mut b, "C5", &json!({}));
    let wb = b.workbook().unwrap();
    assert_eq!(wb.sheets.len(), 1);
    assert_eq!(wb.external_links.len(), 1);
    assert_eq!(
        wb.external_links[0].target,
        "file:///D:\\a%20b\\source.xlsx"
    );
    let formula = |a1: &str| {
        let c = b.workbook().unwrap().sheets[0].cell_a1(a1).unwrap();
        c.formula.as_ref().unwrap().text.clone()
    };
    assert_eq!(formula("D5"), "'[1]Other one'!C5");
    assert_eq!(formula("D6"), "'[1]Src'!C5");
    assert_eq!(formula("D7"), "C5");
    assert_eq!(formula("D8"), "SUM('[1]Other one'!C5:C6)");
    assert_eq!(formula("D9"), "Rate*2");
    assert_eq!(formula("D10"), "C5+'[1]Other one'!$A$2");
    let numbers = [70.0, 5.0, 1.0, 150.0, 14.0, 9.0];
    for (i, n) in numbers.into_iter().enumerate() {
        let at = format!("D{}", i + 5);
        assert_eq!(value(&b, &at), CellValue::Number(n), "{at}");
    }
    let names = &b.workbook().unwrap().defined_names;
    assert_eq!(names.len(), 1);
    assert_eq!(names[0].formula, "'[1]Other one'!$A$1");
    // Only what is read stays with the link; it is there after saving and opening.
    let kept: usize = b.workbook().unwrap().external_links[0]
        .cells
        .iter()
        .map(Vec::len)
        .sum();
    assert_eq!(kept, 5);
    let file = b.save("xlsx", 0).unwrap();
    let mut again = SheetEngine::new();
    again.open(&file, "b.xlsx").unwrap();
    assert_eq!(value(&again, "D8"), CellValue::Number(150.0));
    // One undo step takes the cells, the name and the link.
    b.undo().unwrap();
    let wb = b.workbook().unwrap();
    assert!(wb.sheets[0].cells.is_empty() && wb.defined_names.is_empty());
    assert_eq!(wb.external_links.len(), 0);
    assert_eq!(b.history_len(), before);
    // The copied cells are still there, for other kinds of paste too.
    paste(&mut b, "A1", &json!({ "mode": "values" }));
    assert_eq!(input(&b, "B4"), "15");
    assert_eq!(b.workbook().unwrap().external_links.len(), 0);
    run(
        &mut b,
        &json!({ "cmd": "pasteAspect", "sheet": 0, "row": 0, "col": 5, "aspect": "link" }),
    );
    let ws = &b.workbook().unwrap().sheets[0];
    let link = ws.cell_a1("F2").unwrap().formula.as_ref().unwrap();
    assert_eq!(link.text, "'[1]Src'!A2");
    assert_eq!(value(&b, "F2"), CellValue::Number(2.0));
}

#[test]
fn formats_rules_notes_links_and_widths_come_along() {
    let mut a = source();
    put(&mut a, 0, &[("A1", "1"), ("A2", "2"), ("A3", "3")]);
    for c in [
        json!({ "cmd": "format", "sheet": 0, "range": rng("A1"), "patch": { "bold": true, "numFmt": "0 \"kg\"" } }),
        json!({ "cmd": "newCellStyle", "sheet": 0, "row": 0, "col": 0, "name": "Mine" }),
        json!({ "cmd": "merge", "sheet": 0, "range": rng("A3:B4") }),
        json!({ "cmd": "setHyperlink", "sheet": 0, "row": 1, "col": 0, "target": "https://example.org/" }),
        json!({ "cmd": "addCf", "sheet": 0, "range": rng("A1:A3"),
            "rule": { "kind": "expression", "formula": "=$A1>Src!$A$2", "style": { "bold": true } } }),
        json!({ "cmd": "setValidation", "sheet": 0, "range": rng("A1"),
            "spec": { "kind": "list", "formula1": "=$A$1:$A$3" } }),
        json!({ "cmd": "setValidation", "sheet": 0, "range": rng("A2"),
            "spec": { "kind": "list", "formula1": "='Other one'!$A$1:$A$2" } }),
        json!({ "cmd": "resize", "sheet": 0, "rows": false, "first": 0, "last": 0, "size": 25.0, "chars": true }),
        json!({ "cmd": "insertChart", "sheet": 0, "range": rng("A1:A3"), "kind": "column" }),
    ] {
        run(&mut a, &c);
    }
    let width = a.workbook().unwrap().sheets[0].cols[0].width;
    let copied = data(&mut a, "A:H");
    assert_eq!(copied["left"], false);
    let mut b = target();
    // Formats of its own first: the numbers of the formats differ.
    put(&mut b, 0, &[("Z1", "x")]);
    run(
        &mut b,
        &json!({ "cmd": "format", "sheet": 0, "range": rng("Z1"), "patch": { "italic": true } }),
    );
    take(&mut b, &copied);
    paste(&mut b, "C1", &json!({}));
    let wb = b.workbook().unwrap();
    let ws = &wb.sheets[0];
    let xf = wb.styles.xf(ws.cell_a1("C1").unwrap().style).unwrap();
    assert!(wb.styles.fonts[xf.font_id as usize].bold);
    assert_eq!(wb.styles.custom_num_fmt(xf.num_fmt_id), Some("0 \"kg\""));
    assert!(wb.styles.cell_styles.iter().any(|s| s.name == "Mine"));
    assert_eq!(ws.merges, [CellRange::parse("C3:D4").unwrap()]);
    assert_eq!(ws.hyperlinks[0].range.to_string(), "C2");
    let rule = &ws.conditional_formats[0].rules[0];
    assert_eq!(rule.formulas, ["$A1>$A$2"]);
    assert!(wb.styles.dxfs.get(rule.dxf_id.unwrap() as usize).is_some());
    // A list on another sheet cannot come along.
    assert_eq!(ws.data_validations.len(), 1);
    assert_eq!(ws.data_validations[0].sqref[0].to_string(), "C1");
    let col = ws.cols.iter().find(|c| c.min == 2).unwrap();
    assert_eq!(col.width, width);
    assert_eq!(ws.charts.len(), 1);
    let data_of = ws.charts[0].plots[0].series[0].val_ref.clone().unwrap();
    assert!(data_of.contains("[1]Src"), "{data_of}");
    let link = &wb.external_links[0];
    let at = link.sheets.iter().position(|s| s == "Src").unwrap();
    assert!(!link.cells[at].is_empty(), "what the chart reads is kept");
    // The parts of the chart are there once: none of the sheet the block came in on.
    let parts = |b: &SheetEngine| -> Vec<String> {
        (b.workbook().unwrap().opaque.parts.iter())
            .filter(|p| p.name.starts_with("/xl/charts/chart"))
            .map(|p| p.name.clone())
            .collect()
    };
    let own = ws.charts[0].part.clone();
    assert!(parts(&b).iter().all(|p| *p == own), "{:?}", parts(&b));

    // The values are read again from the workbook as it is now.
    put(&mut a, 0, &[("A2", "20")]);
    let now = base64::engine::general_purpose::STANDARD.encode(a.save("xlsx", 0).unwrap());
    let c =
        json!({ "cmd": "externalLinkUpdate", "index": 0, "base64": now, "name": "source.xlsx" });
    run(&mut b, &c);
    let link = &b.workbook().unwrap().external_links[0];
    assert!(link.cells[at].contains(&(1, 0, CellValue::Number(20.0))));
}

/// A chart read from a file brings its parts along, once.
#[test]
fn a_chart_of_a_file_leaves_no_second_part() {
    let mut a = source();
    put(&mut a, 0, &[("A1", "1"), ("A2", "2"), ("A3", "3")]);
    run(
        &mut a,
        &json!({ "cmd": "insertChart", "sheet": 0, "range": rng("A1:A3"), "kind": "column" }),
    );
    let file = bo_xlsx::write_xlsx(a.workbook().unwrap()).unwrap();
    let mut a = SheetEngine::new();
    a.open(&file, "source.xlsx").unwrap();
    let copied = data(&mut a, "A:H");
    let mut b = target();
    take(&mut b, &copied);
    paste(&mut b, "C1", &json!({}));
    let saved = bo_xlsx::write_xlsx(b.workbook().unwrap()).unwrap();
    let again = bo_xlsx::read_xlsx(&saved).unwrap();
    assert_eq!(again.sheets[0].charts.len(), 1);
    let charts = (again.opaque.parts.iter())
        .filter(|p| p.name.starts_with("/xl/charts/chart"))
        .count();
    assert_eq!(charts, 1);
}

/// The other workbook cannot read the cells: the chart shows the values it brought, those of now
/// and not the ones stored when the file was saved.
#[test]
fn a_chart_brings_the_values_the_cells_have_now() {
    let mut a = source();
    put(&mut a, 0, &[("A1", "1"), ("A2", "2"), ("A3", "3")]);
    run(
        &mut a,
        &json!({ "cmd": "insertChart", "sheet": 0, "range": rng("A1:A3"), "kind": "column" }),
    );
    let file = a.save("xlsx", 0).unwrap();
    let mut a = SheetEngine::new();
    a.open(&file, "source.xlsx").unwrap();
    put(&mut a, 0, &[("A2", "20")]);
    let copied = data(&mut a, "A:H");
    let mut b = target();
    take(&mut b, &copied);
    paste(&mut b, "C1", &json!({}));
    let values = |wb: &bo_model::sheet::Workbook| {
        let s = wb.sheets[0].charts[0].plots[0].series[0].clone();
        bo_sheet::chart::series_data(wb, 0, &s, &bo_sheet::numfmt::Locale::EN_US).2
    };
    let now = [Some(1.0), Some(20.0), Some(3.0)];
    assert_eq!(values(b.workbook().unwrap()), now);
    let saved = b.save("xlsx", 0).unwrap();
    assert_eq!(values(&bo_xlsx::read_xlsx(&saved).unwrap()), now);
}

#[test]
fn tables_of_other_programs() {
    let mut b = target();
    b.set_locale("en-US");
    let page = "<style>.x{mso-number-format:\"0\\.0\"}</style><table><tr>\
        <td class=x x:num='1.25'>1.3</td><td style='font-weight:700'>1,234.5</td></tr>\
        <tr><td colspan=2 data-formula='=1+1'>=1+1</td></tr></table>";
    let took = run(&mut b, &json!({ "cmd": "takeClip", "html": page }));
    assert_eq!(took["taken"], true);
    paste(&mut b, "B2", &json!({}));
    assert_eq!(value(&b, "B2"), CellValue::Number(1.25));
    assert_eq!(value(&b, "C2"), CellValue::Number(1234.5));
    // What looks like a formula on a page is text.
    assert_eq!(value(&b, "B3"), CellValue::Text("=1+1".into()));
    let ws = &b.workbook().unwrap().sheets[0];
    assert!(ws.cell_a1("B3").unwrap().formula.is_none());
    assert_eq!(ws.merges.len(), 1);
    let none = run(&mut b, &json!({ "cmd": "takeClip", "html": "<p>x</p>" }));
    assert_eq!(none["taken"], false);
}

#[test]
fn a_whole_table_is_a_table_in_the_other_workbook() {
    let mut a = source();
    put(
        &mut a,
        0,
        &[("A1", "a"), ("B1", "b"), ("A2", "1"), ("A3", "2")],
    );
    run(
        &mut a,
        &json!({ "cmd": "createTable", "sheet": 0, "range": rng("A1:B3") }),
    );
    let name = a.workbook().unwrap().sheets[0].tables[0].name.clone();
    put(
        &mut a,
        0,
        &[("B2", "=[@a]*2"), ("D1", &format!("=SUM({name}[a])"))],
    );
    let clip = data(&mut a, "A1:D3");
    let mut b = target();
    run(&mut b, &json!({ "cmd": "takeClip", "data": clip["data"] }));
    for (at, sum) in [("C3", "F3"), ("C13", "F13")] {
        paste(&mut b, at, &json!({}));
        assert_eq!(value(&b, sum), CellValue::Number(3.0));
    }
    let ws = &b.workbook().unwrap().sheets[0];
    assert_eq!(ws.tables.len(), 2);
    assert_eq!(ws.tables[0].range.to_string(), "C3:D5");
    // The first one has its name, the next one another.
    assert_eq!(ws.tables[0].name, name);
    assert_ne!(ws.tables[1].name, name);
    assert_eq!(b.workbook().unwrap().external_links.len(), 0);
}

#[test]
fn a_workbook_as_xml_brings_values_and_formulas() {
    let xml =
        "<?xml version=\"1.0\"?><Workbook xmlns=\"urn:schemas-microsoft-com:office:spreadsheet\"\
        xmlns:ss=\"urn:schemas-microsoft-com:office:spreadsheet\"><Worksheet ss:Name=\"S\"><Table>\
        <Row><Cell><Data ss:Type=\"Number\">1.23456</Data></Cell>\
        <Cell ss:Formula=\"=RC[-1]*2\"><Data ss:Type=\"Number\">2.46912</Data></Cell>\
        <Cell ss:Formula=\"=Other!R1C1\"><Data ss:Type=\"Number\">9</Data></Cell></Row>\
        </Table></Worksheet></Workbook>\0";
    let mut b = target();
    let took = run(&mut b, &json!({ "cmd": "takeClip", "xml": xml }));
    assert_eq!(took["taken"], true);
    paste(&mut b, "C3", &json!({}));
    assert_eq!(value(&b, "C3"), CellValue::Number(1.23456));
    assert_eq!(input(&b, "D3"), "=C3*2");
    assert_eq!(value(&b, "E3"), CellValue::Number(9.0));
    assert_eq!(input(&b, "E3"), "9");
    let bad = json!({ "cmd": "takeClip", "xml": "<x/>" }).to_string();
    assert!(b.exec_json(&bad).is_err());
}

#[test]
fn hostile_data_is_refused_or_harmless() {
    let mut a = source();
    put(&mut a, 0, &[("A1", "1"), ("B1", "='Other one'!A1")]);
    let good: Value =
        serde_json::from_str(data(&mut a, "A1:B1")["data"].as_str().unwrap()).unwrap();
    let mut b = target();
    let mut refused = |d: Value| {
        let c = json!({ "cmd": "takeClip", "data": d.to_string() });
        assert!(b.exec_json(&c.to_string()).is_err(), "{d}");
    };
    refused(json!({}));
    refused(json!("x"));
    for (k, v) in [
        ("v", json!(2)),
        ("book", json!("AAAA")),
        ("range", json!([5, 0, 1, 0])),
        ("range", json!([0, 0, 4_000_000_000_u32, 1])),
        ("links", json!([{ "target": 1 }])),
    ] {
        let mut d = good.clone();
        d[k] = v;
        refused(d);
    }
    // The nothing-to-paste state is as before.
    assert_eq!(paste(&mut b, "A1", &json!({})), Value::Null);
    // Objects that are none, and values nowhere: the cells still come or nothing changes.
    for (k, v) in [
        ("links", json!([])),
        (
            "links",
            json!([{ "target": "x", "sheets": [{ "name": "Other one",
                "cells": [[4_000_000_000_u32, 1, { "Number": 1.0 }]] }] }]),
        ),
        (
            "objects",
            json!([{ "xml": "<a", "rect": [0, 0, 1, 1], "placement": "Move", "images": [] }]),
        ),
        ("range", json!([0, 0, 1_048_575, 16_383])),
    ] {
        let mut d = good.clone();
        d[k] = v;
        let c = json!({ "cmd": "takeClip", "data": d.to_string() });
        if b.exec_json(&c.to_string()).is_err() {
            continue;
        }
        let c = json!({ "cmd": "paste", "sheet": 0, "row": 0, "col": 0 });
        let done = b.exec_json(&c.to_string()).is_ok();
        let sheets = &b.workbook().unwrap().sheets;
        assert_eq!(sheets.len(), 1);
        assert_eq!(sheets[0].cells.is_empty(), !done, "{k}");
        if done {
            b.undo().unwrap();
        }
        assert!(b.workbook().unwrap().sheets[0].cells.is_empty());
    }
    // A picture of a zip that grows without end is the file reader's to refuse.
    let mut d = good;
    d["book"] = json!(base64::engine::general_purpose::STANDARD.encode(b"PK\x03\x04junk"));
    let c = json!({ "cmd": "takeClip", "data": d.to_string() });
    assert!(b.exec_json(&c.to_string()).is_err());
}

/// The file has the text of a filled-down formula in its first cell only (ECMA-376 Part 1,
/// §18.3.1.40 `f` of type `shared`).
#[test]
fn cells_of_a_shared_formula_are_copied_like_others() {
    use bo_model::sheet::{Cell, Formula, FormulaKind, Workbook};
    let mut wb = Workbook::new();
    for r in 0..3u32 {
        let n = f64::from(r + 1);
        let cells = &mut wb.sheets[0].cells;
        cells.insert((r, 0), Cell::new(CellValue::Number(n)));
        let mut cell = Cell::new(CellValue::Number(n * 10.0));
        cell.formula = Some(Formula {
            text: if r == 0 { "A1*10" } else { "" }.into(),
            kind: FormulaKind::Shared {
                index: 0,
                range: (r == 0).then(|| "B1:B3".into()),
            },
            ..Formula::default()
        });
        cells.insert((r, 1), cell);
    }
    let mut a = SheetEngine::new();
    a.open(&bo_xlsx::write_xlsx(&wb).unwrap(), "source.xlsx")
        .unwrap();
    a.add_sheet(Some("T")).unwrap();
    let copied = data(&mut a, "A2:B3");
    let formula = |e: &SheetEngine, sheet: usize, a1: &str| {
        let ws = &e.workbook().unwrap().sheets[sheet];
        let f = ws.cell_a1(a1).and_then(|c| c.formula.as_ref());
        f.map(|f| f.text.clone()).unwrap_or_default()
    };
    // Another place, another sheet, another workbook.
    for sheet in [0, 1] {
        run(
            &mut a,
            &json!({ "cmd": "paste", "sheet": sheet, "row": 4, "col": 3 }),
        );
        assert_eq!(formula(&a, sheet, "E5"), "D5*10");
        assert_eq!(formula(&a, sheet, "E6"), "D6*10");
    }
    let mut b = target();
    take(&mut b, &copied);
    paste(&mut b, "D5", &json!({}));
    assert_eq!(formula(&b, 0, "E5"), "D5*10");
    assert_eq!(formula(&b, 0, "E6"), "D6*10");
    assert_eq!(value(&b, "E6"), CellValue::Number(30.0));
    // They read the pasted cells from now on.
    put(&mut b, 0, &[("D6", "7")]);
    assert_eq!(value(&b, "E6"), CellValue::Number(70.0));
    // One cell alone, and moved.
    run(
        &mut a,
        &json!({ "cmd": "copy", "sheet": 0, "range": rng("B3"), "cut": true }),
    );
    run(
        &mut a,
        &json!({ "cmd": "paste", "sheet": 1, "row": 0, "col": 0 }),
    );
    assert_eq!(formula(&a, 1, "A1"), "Sheet1!A3*10");
}

/// Every prefix of every XML part is declared; the parts are given back.
fn declared(bytes: &[u8]) -> Vec<(String, String)> {
    let pkg = bo_opc::Package::read(bytes, &bo_opc::Limits::default()).unwrap();
    let xml = |p: &&bo_opc::Part| p.data.starts_with(b"<");
    (pkg.parts().iter().filter(xml))
        .map(|p| {
            let missing = bo_opc::namespaces::undeclared(&p.data);
            assert!(missing.is_empty(), "{}: {missing:?}", p.name);
            let text = String::from_utf8(p.data.clone()).unwrap();
            (p.name.clone(), text)
        })
        .collect()
}

// Namespaces in XML 1.0, §5: markup with prefixes that only the root of its old part declared.
#[test]
fn kept_markup_finds_its_prefixes_where_it_lands() {
    const REV: &str = "http://schemas.microsoft.com/office/spreadsheetml/2014/revision";
    const A14: &str = "http://schemas.microsoft.com/office/drawing/2010/main";
    let mut a = source();
    put(&mut a, 0, &[("A1", "1"), ("A2", "2")]);
    for c in [
        json!({ "cmd": "setValidation", "sheet": 0, "range": rng("A1"),
            "spec": { "kind": "list", "formula1": "=$A$1:$A$2" } }),
        json!({ "cmd": "addCf", "sheet": 0, "range": rng("A1:A2"),
            "rule": { "kind": "expression", "formula": "=A1>1", "style": { "bold": true } } }),
        json!({ "cmd": "insertDrawing", "sheet": 0, "from": [3, 0], "to": [6, 2],
            "shape": "rect", "text": "t" }),
    ] {
        run(&mut a, &c);
    }
    // As another program writes them: the prefixes stand on the roots alone.
    let saved = a.save("xlsx", 0).unwrap();
    let mut pkg = bo_opc::Package::read(&saved, &bo_opc::Limits::default()).unwrap();
    let mut change = |part: &str, edits: &[(&str, String)]| {
        let mut text = String::from_utf8(pkg.part(part).unwrap().data.clone()).unwrap();
        for (old, new) in edits {
            assert!(text.contains(old), "{part}: {old} in {text}");
            text = text.replacen(old, new, 1);
        }
        pkg.put_part(part, text.into_bytes());
    };
    change(
        "/xl/worksheets/sheet1.xml",
        &[
            ("<worksheet ", format!("<worksheet xmlns:xr=\"{REV}\" ")),
            ("<dataValidation ", "<dataValidation xr:uid=\"{1}\" ".into()),
            ("<cfRule ", "<cfRule xr:uid=\"{2}\" ".into()),
        ],
    );
    let hidden = "<a:extLst><a:ext uri=\"{909E8E84-426E-40DD-AFC4-6F175D3DCCD1}\"><a14:hiddenFill><a:noFill/></a14:hiddenFill></a:ext></a:extLst></xdr:spPr>";
    change(
        "/xl/drawings/drawing1.xml",
        &[
            ("<xdr:wsDr ", format!("<xdr:wsDr xmlns:a14=\"{A14}\" ")),
            ("</xdr:spPr>", hidden.into()),
        ],
    );
    let bytes = pkg.write().unwrap();
    let open = || {
        let mut e = SheetEngine::new();
        e.open(&bytes, "source.xlsx").unwrap();
        e
    };

    let mut same = open();
    let copied = data(&mut same, "A1:D9");
    run(
        &mut same,
        &json!({ "cmd": "paste", "sheet": 1, "row": 0, "col": 0, "range": rng("A1") }),
    );
    let mut other = target();
    take(&mut other, &copied);
    paste(&mut other, "A1", &json!({}));
    for (e, sheet) in [(&mut same, 1), (&mut other, 0)] {
        let ws = &e.workbook().unwrap().sheets[sheet];
        assert_eq!(ws.data_validations.len(), 1);
        // The id names the rule that was copied.
        let ids = ws.data_validations.iter().flat_map(|d| &d.attrs);
        assert!(ids.into_iter().all(|k| k.0 != "xr:uid"));
        let parts = declared(&e.save("xlsx", 0).unwrap());
        let drawings = parts.iter().filter(|p| p.0.contains("/drawings/drawing"));
        assert_eq!(drawings.count(), sheet + 1);
    }
    // A copied sheet too.
    let mut e = open();
    run(&mut e, &json!({ "cmd": "copySheet", "sheet": 0 }));
    let parts = declared(&e.save("xlsx", 0).unwrap());
    let ids: usize = parts.iter().map(|p| p.1.matches("\"{1}\"").count()).sum();
    assert_eq!(ids, 1);
}

// ECMA-376 Part 1, §18.3.1.73 row, §18.3.1.81 sheetFormatPr: files have `x14ac:dyDescent` there.
#[test]
fn copied_cells_have_no_attributes_with_unknown_prefixes() {
    use bo_model::sheet::{Cell, RowInfo, Workbook};
    let mut wb = Workbook::new();
    let descent = vec![("x14ac:dyDescent".to_owned(), "0.25".to_owned())];
    let row = RowInfo {
        height: Some(30.0),
        custom_height: true,
        attrs: descent.clone(),
        ..RowInfo::default()
    };
    wb.sheets[0].format.attrs = descent;
    wb.sheets[0].rows.insert(0, row);
    let cell = Cell::new(CellValue::Number(1.0));
    wb.sheets[0].cells.insert((0, 0), cell);
    let mut a = SheetEngine::new();
    a.open(&bo_xlsx::write_xlsx(&wb).unwrap(), "source.xlsx")
        .unwrap();
    assert_eq!(a.workbook().unwrap().sheets[0].rows[&0].attrs.len(), 1);
    let clip = data(&mut a, "1:1");
    let clip: Value = serde_json::from_str(clip["data"].as_str().unwrap()).unwrap();
    let book = base64::engine::general_purpose::STANDARD
        .decode(clip["book"].as_str().unwrap())
        .unwrap();
    let ws = &bo_xlsx::read_xlsx(&book).unwrap().sheets[0];
    assert_eq!((ws.format.attrs.len(), ws.rows[&0].attrs.len()), (0, 0));
    assert_eq!(ws.rows[&0].height, Some(30.0));
}

#[test]
fn swapped_formulas_of_another_workbook_read_the_right_cells() {
    let mut a = source();
    put(&mut a, 1, &[("A1", "7"), ("D10", "100")]);
    put(
        &mut a,
        0,
        &[
            ("B1", "2"),
            ("B2", "='Other one'!A1"),
            ("B3", "='Other one'!$A$1*B1"),
            ("B4", "=Src!$B$1+$H20"),
        ],
    );
    let clip = data(&mut a, "A1:B5");
    let mut b = target();
    run(&mut b, &json!({ "cmd": "takeClip", "data": clip["data"] }));
    paste(&mut b, "D10", &json!({ "transpose": true }));
    let text = |at: &str| {
        let ws = &b.workbook().unwrap().sheets[0];
        let f = ws.cell_a1(at).and_then(|c| c.formula.as_ref());
        f.map(|f| f.text.replace('\'', "")).unwrap_or_default()
    };
    assert_eq!(text("E11"), "[1]Other one!D10");
    assert_eq!(text("F11"), "[1]Other one!$A$1*D11");
    assert_eq!(text("G11"), "[1]Src!$D$11+$H20");
    assert_eq!(value(&b, "F11"), CellValue::Number(14.0));
}

/// The source of the measured cut, and what is cut.
fn cut_source() -> (SheetEngine, Value) {
    let mut a = source();
    put(&mut a, 1, &[("A1", "70"), ("C1", "=Src!A2")]);
    run(
        &mut a,
        &json!({ "cmd": "defineName", "name": "Nm", "refersTo": "=Src!$A$2" }),
    );
    put(
        &mut a,
        0,
        &[
            ("A1", "1"),
            ("A2", "2"),
            ("A3", "3"),
            ("A4", "4"),
            ("A5", "5"),
            ("A6", "6"),
            ("B1", "=A1"),
            ("B2", "=A5"),
            ("B3", "=SUM(A1:A3)"),
            ("B4", "='Other one'!A1"),
            ("H1", "=A1"),
            ("H2", "=SUM(A1:A3)"),
            ("H3", "=B3"),
            ("H4", "=Nm"),
        ],
    );
    run(
        &mut a,
        &json!({ "cmd": "insertChart", "sheet": 0, "range": rng("A1:A3"), "kind": "column" }),
    );
    run(
        &mut a,
        &json!({ "cmd": "copy", "sheet": 0, "range": rng("A1:B4"), "cut": true }),
    );
    let data = run(
        &mut a,
        &json!({ "cmd": "clipData", "name": "source.xlsx", "cut": "t-1" }),
    );
    (a, data)
}

fn text_of(e: &SheetEngine, sheet: usize, a1: &str) -> String {
    let ws = &e.workbook().unwrap().sheets[sheet];
    let f = ws.cell_a1(a1).and_then(|c| c.formula.as_ref());
    f.map(|f| f.text.replace('\'', "")).unwrap_or_default()
}

#[test]
fn cut_cells_move_to_the_other_workbook() {
    let (mut a, copied) = cut_source();
    let mut b = target();
    let took = run(
        &mut b,
        &json!({ "cmd": "takeClip", "data": copied["data"] }),
    );
    assert_eq!(
        (&took["taken"], &took["cut"]),
        (&json!(true), &json!("t-1"))
    );
    paste(&mut b, "C5", &json!({}));
    for (at, f, v) in [
        ("D5", "C5", 1.0),
        ("D6", "[1]Src!A5", 5.0),
        ("D7", "SUM(C5:C7)", 6.0),
        ("D8", "[1]Other one!A1", 70.0),
    ] {
        assert_eq!(text_of(&b, 0, at), f, "{at}");
        assert_eq!(value(&b, at), CellValue::Number(v), "{at}");
    }
    // Pasted once.
    let again = json!({ "cmd": "paste", "sheet": 0, "row": 20, "col": 0 });
    assert_eq!(run(&mut b, &again), Value::Null);

    // The source is as it was until it is told.
    assert_eq!(value(&a, "A1"), CellValue::Number(1.0));
    let before = a.workbook().unwrap().clone();
    let taken = json!({ "cmd": "cutTaken", "book": "b.xlsx", "to": "Dst", "row": 4, "col": 2 });
    assert_eq!(run(&mut a, &taken)["removed"], true);
    let wb = a.workbook().unwrap();
    assert_eq!(wb.sheets.len(), 2);
    assert_eq!(wb.external_links.len(), 1);
    assert_eq!(wb.external_links[0].target, "b.xlsx");
    for at in ["A1", "A4", "B1", "B4"] {
        assert_eq!(value(&a, at), CellValue::Empty, "{at}");
    }
    for (at, f, v) in [
        ("H1", "[1]Dst!C5", 1.0),
        ("H2", "SUM([1]Dst!C5:C7)", 6.0),
        ("H3", "[1]Dst!D7", 6.0),
        ("H4", "Nm", 2.0),
    ] {
        assert_eq!(text_of(&a, 0, at), f, "{at}");
        assert_eq!(value(&a, at), CellValue::Number(v), "{at}");
    }
    assert_eq!(text_of(&a, 1, "C1"), "[1]Dst!C6");
    let name = &a.workbook().unwrap().defined_names[0].formula;
    assert_eq!(name.replace('\'', ""), "[1]Dst!$C$6");
    let file = a.save("xlsx", 0).unwrap();
    let mut saved = SheetEngine::new();
    saved.open(&file, "source.xlsx").unwrap();
    assert_eq!(value(&saved, "H2"), CellValue::Number(6.0));
    // Told once; one step back brings all of it.
    assert_eq!(run(&mut a, &taken)["removed"], false);
    a.undo().unwrap();
    assert_eq!(
        a.workbook().unwrap().sheets[0].cells,
        before.sheets[0].cells
    );
    assert_eq!(a.workbook().unwrap().external_links.len(), 0);
}

#[test]
fn cut_cells_stay_when_they_cannot_leave() {
    let taken = |book: &str, to: &str, row: u32| json!({ "cmd": "cutTaken", "book": book, "to": to, "row": row, "col": 0 });
    let removed = |e: &mut SheetEngine, c: &Value| {
        let out = e.exec_json(&c.to_string());
        out.is_ok_and(|t| t.contains("true"))
    };
    let (mut a, copied) = cut_source();
    let before = a.workbook().unwrap().sheets.clone();
    for c in [
        taken("", "Dst", 0),
        taken("b.xlsx", "", 0),
        taken("b.xlsx", "[2]x", 0),
        taken("b.xlsx", "Dst", 1_048_575),
    ] {
        assert!(!removed(&mut a, &c), "{c}");
        assert_eq!(a.workbook().unwrap().sheets, before);
        assert_eq!(a.workbook().unwrap().external_links.len(), 0);
    }
    // Copied there instead: the other window did not answer.
    let mut b = target();
    let took = run(
        &mut b,
        &json!({ "cmd": "takeClip", "data": copied["data"], "copy": true }),
    );
    assert_eq!(took["cut"], Value::Null);
    paste(&mut b, "C5", &json!({}));
    assert_eq!(text_of(&b, 0, "D6"), "C9");
    // Changed since they were cut.
    put(&mut a, 0, &[("A2", "20")]);
    assert!(!removed(&mut a, &taken("b.xlsx", "Dst", 0)));
    assert_eq!(value(&a, "A1"), CellValue::Number(1.0));
    // Copied cells are never taken away.
    data(&mut a, "A1:A3");
    assert!(!removed(&mut a, &taken("b.xlsx", "Dst", 0)));
    // A table other cells read.
    let mut c = source();
    put(&mut c, 0, &[("A1", "h"), ("A2", "3")]);
    run(
        &mut c,
        &json!({ "cmd": "createTable", "sheet": 0, "range": rng("A1:A2") }),
    );
    let name = c.workbook().unwrap().sheets[0].tables[0].name.clone();
    put(&mut c, 1, &[("A1", &format!("=SUM({name}[h])"))]);
    run(
        &mut c,
        &json!({ "cmd": "copy", "sheet": 0, "range": rng("A1:A2"), "cut": true }),
    );
    assert!(!removed(&mut c, &taken("b.xlsx", "Dst", 0)));
    assert_eq!(value(&c, "A2"), CellValue::Number(3.0));
}

/// A chart copied alone: the values of the cells now, its workbook as a link, one undo step.
#[test]
fn a_chart_alone_goes_to_another_workbook() {
    let mut a = source();
    put(&mut a, 0, &[("A1", "1"), ("A2", "2"), ("A3", "3")]);
    let chart =
        json!({ "cmd": "insertChart", "sheet": 0, "range": rng("A1:A3"), "kind": "column" });
    run(&mut a, &chart);
    put(&mut a, 0, &[("A2", "20")]);
    let copy = json!({ "cmd": "copyShapes", "sheet": 0, "charts": [0], "name": "source.xlsx" });
    let form = run(&mut a, &copy)["data"].clone();
    let mut b = target();
    let paste = json!({ "cmd": "pasteShapes", "sheet": 0, "data": form, "at": [4, 2],
        "foreign": true });
    run(&mut b, &paste);
    let read = |wb: &bo_model::sheet::Workbook| {
        let s = wb.sheets[0].charts[0].plots[0].series[0].clone();
        let en = bo_sheet::numfmt::Locale::EN_US;
        let values = bo_sheet::chart::series_data(wb, 0, &s, &en).2;
        // With or without quotes around the workbook and the sheet: both are the same link.
        let link = s.val_ref.unwrap_or_default().replace('\'', "");
        (link.starts_with("[1]"), values)
    };
    let now = (true, vec![Some(1.0), Some(20.0), Some(3.0)]);
    assert_eq!(read(b.workbook().unwrap()), now);
    let saved = b.save("xlsx", 0).unwrap();
    assert_eq!(read(&bo_xlsx::read_xlsx(&saved).unwrap()), now);
    assert!(b.undo().unwrap());
    let wb = b.workbook().unwrap();
    assert_eq!((wb.sheets[0].charts.len(), wb.external_links.len()), (0, 0));
}
