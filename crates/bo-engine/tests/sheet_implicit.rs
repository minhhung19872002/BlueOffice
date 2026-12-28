//! Formulas that take one cell of a range (implicit intersection, ECMA-376 Part 1, §18.17.2.4):
//! shown with `@`, saved without it; formulas on whole ranges are saved as array formulas.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use bo_model::sheet::CellValue;
use std::io::Read as _;

fn engine() -> SheetEngine {
    let mut e = SheetEngine::new();
    e.new_workbook("a.xlsx").unwrap();
    let mut cells: Vec<(u32, u32, String)> = Vec::new();
    for r in 0..5u32 {
        cells.push((r, 0, (r + 1).to_string()));
        cells.push((r, 1, ((r + 1) * 10).to_string()));
    }
    for (r, c, f) in [
        (2, 3, "=@A1:A5"),
        (2, 4, "=@A1:A5*2"),
        (7, 4, "=@A1:A5*2"),
        (2, 5, "=SUM(A1:A5*B1:B5)"),
        (2, 6, "=SUM(A1:A5)"),
        (2, 7, "=VLOOKUP(@A:A,A:B,2,FALSE)"),
        (0, 9, "=A1:A5"),
        (2, 8, "=IFERROR(@A1:A5,0)"),
    ] {
        cells.push((r, c, f.into()));
    }
    e.set_inputs(0, &cells).unwrap();
    e
}

fn seen(e: &SheetEngine) -> Vec<(String, CellValue)> {
    let at = [
        (2, 3),
        (2, 4),
        (7, 4),
        (2, 5),
        (2, 6),
        (2, 7),
        (0, 9),
        (4, 9),
        (2, 8),
    ];
    at.iter()
        .map(|&(r, c)| {
            let v = e.workbook().unwrap().sheets[0].cells[&(r, c)].value.clone();
            (e.cell(0, r, c).unwrap().input, v)
        })
        .collect()
}

fn sheet_xml(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    let mut part = zip.by_name("xl/worksheets/sheet1.xml").unwrap();
    part.read_to_string(&mut xml).unwrap();
    xml
}

#[test]
fn a_file_says_it_without_the_operator() {
    let mut e = engine();
    let before = seen(&e);
    assert_eq!(before[0], ("=@A1:A5".into(), CellValue::Number(3.0)));
    assert_eq!(before[3].1, CellValue::Number(550.0));
    assert_eq!(before[5].1, CellValue::Number(30.0));
    let bytes = e.save("xlsx", 0).unwrap();
    let xml = sheet_xml(&bytes);
    for plain in [
        "<f>A1:A5</f>",
        "<f>A1:A5*2</f>",
        "<f>SUM(A1:A5)</f>",
        "<f>VLOOKUP(A:A,A:B,2,FALSE)</f>",
        "<f>IFERROR(A1:A5,0)</f>",
    ] {
        assert!(xml.contains(plain), "{plain}: {xml}");
    }
    assert!(xml.contains(r#"<f t="array" ref="F3">SUM(A1:A5*B1:B5)</f>"#));
    assert!(xml.contains(r#"<f t="array" ref="J1:J5">A1:A5</f>"#));
    assert!(!xml.contains("SINGLE"));
    let mut back = SheetEngine::new();
    back.open(&bytes, "a.xlsx").unwrap();
    assert_eq!(seen(&back), before);
    // Calculated again, they give the same.
    back.set_inputs(0, &[(2, 0, "30".into())]).unwrap();
    let after = seen(&back);
    assert_eq!(after[0].1, CellValue::Number(30.0));
    assert_eq!(after[3].1, CellValue::Number(1360.0));
}

#[test]
fn open_document_files_keep_the_difference() {
    let mut e = engine();
    let before = seen(&e);
    let bytes = e.save("ods", 0).unwrap();
    let mut back = SheetEngine::new();
    back.open(&bytes, "a.ods").unwrap();
    assert_eq!(seen(&back), before);
}

/// XML Spreadsheet 2003 has only ordinary and array formulas.
#[test]
fn an_older_format_opens_with_the_operator() {
    let xml = r#"<?xml version="1.0"?><?mso-application progid="Excel.Sheet"?>
<Workbook xmlns="urn:schemas-microsoft-com:office:spreadsheet" xmlns:ss="urn:schemas-microsoft-com:office:spreadsheet">
<Worksheet ss:Name="S"><Table>
<Row><Cell><Data ss:Type="Number">4</Data></Cell><Cell ss:Formula="=R1C1:R3C1"><Data ss:Type="Number">4</Data></Cell></Row>
<Row><Cell><Data ss:Type="Number">5</Data></Cell><Cell ss:Formula="=LEN(R1C1:R3C1)"><Data ss:Type="Number">1</Data></Cell></Row>
</Table></Worksheet></Workbook>"#;
    let mut e = SheetEngine::new();
    e.open(xml.as_bytes(), "a.xml").unwrap();
    assert_eq!(e.cell(0, 0, 1).unwrap().input, "=@$A$1:$A$3");
    assert_eq!(e.cell(0, 1, 1).unwrap().input, "=LEN(@$A$1:$A$3)");
}
