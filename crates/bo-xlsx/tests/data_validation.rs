//! Data validation rules as another spreadsheet writes them (ECMA-376 Part 1, §18.3.1.32;
//! [MS-XLSX] x14 `CT_DataValidation`, `x12ac:list`).
// Test helpers may unwrap: a panic is the desired failure mode here.
#![allow(clippy::unwrap_used)]

use bo_opc::{Limits, Package};
use bo_xlsx::{read_xlsx, write_xlsx};

const SHEET: &str = "/xl/worksheets/sheet1.xml";

fn with_sheet(body: &str) -> Vec<u8> {
    let base = write_xlsx(&bo_model::sheet::Workbook::new()).unwrap();
    let mut pkg = Package::read(&base, &Limits::default()).unwrap();
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" mc:Ignorable="xr" xmlns:xr="http://schemas.microsoft.com/office/spreadsheetml/2014/revision"><sheetData/>{body}</worksheet>"#
    );
    pkg.put_part(SHEET, xml.into_bytes());
    pkg.write().unwrap()
}

fn sheet_xml(bytes: &[u8]) -> String {
    let pkg = Package::read(bytes, &Limits::default()).unwrap();
    String::from_utf8(pkg.part(SHEET).unwrap().data.clone()).unwrap()
}

const RULES: &str = r#"<dataValidations count="4"><dataValidation type="whole" allowBlank="1" showInputMessage="1" showErrorMessage="1" errorTitle="Oops" error="1 to 10" promptTitle="Count" prompt="A whole number" sqref="B2:B5" xr:uid="{A0EF6A8B-578E-4047-BFEC-479CBA583531}"><formula1>1</formula1><formula2>10</formula2></dataValidation><dataValidation type="custom" allowBlank="1" showInputMessage="1" showErrorMessage="1" sqref="H10:H12 F20 L7:L9" xr:uid="{8B8777FB-ADAD-4F03-9F7E-32A74E4F3BAE}"><formula1>F7&gt;G7</formula1></dataValidation><dataValidation allowBlank="1" showInputMessage="1" showErrorMessage="1" errorTitle="only" error="err only" sqref="J2" xr:uid="{88C93BA0-F7BD-4B0A-84AA-5C3E64DA2EDA}"></dataValidation><dataValidation type="list" allowBlank="1" showInputMessage="1" showErrorMessage="1" sqref="K1" xr:uid="{379FD091-801B-491D-9E25-C0782E014308}"><mc:AlternateContent xmlns:x12ac="http://schemas.microsoft.com/office/spreadsheetml/2011/1/ac" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice Requires="x12ac"><x12ac:list>"1,5",2,"a ""b"""</x12ac:list></mc:Choice><mc:Fallback><formula1>"1,5,2,a ""b"""</formula1></mc:Fallback></mc:AlternateContent></dataValidation></dataValidations>"#;
const EXT: &str = r#"<ext uri="{CCE6A557-97BC-4b89-ADB6-D9C93CAAB3DF}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main"><x14:dataValidations count="1" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:dataValidation type="list" allowBlank="1" showInputMessage="1" showErrorMessage="1" xr:uid="{7155C731-428E-4A89-9547-B75285A6AA8F}"><x14:formula1><xm:f>Data!A1:A2</xm:f></x14:formula1><xm:sqref>K2</xm:sqref></x14:dataValidation></x14:dataValidations></ext>"#;

#[test]
fn rules_come_back_as_they_were() {
    let wb = read_xlsx(&with_sheet(&format!("{RULES}<extLst>{EXT}</extLst>"))).unwrap();
    let dv = &wb.sheets[0].data_validations;
    assert_eq!(dv.len(), 5);
    // The formula is written for F7, the corner of the box round the ranges.
    assert_eq!(dv[1].formula1.as_deref(), Some("H10>I10"));
    assert_eq!(dv[3].list_csv.as_deref(), Some(r#""1,5",2,"a ""b""""#));
    assert!(dv[4].ext);
    assert_eq!(dv[4].formula1.as_deref(), Some("Data!A1:A2"));
    let out = write_xlsx(&wb).unwrap();
    let xml = sheet_xml(&out);
    let plain = |s: &str| s.replace("&quot;", "\"");
    assert!(plain(&xml).contains(RULES), "{xml}");
    assert!(xml.contains(EXT), "{xml}");
    let again = read_xlsx(&out).unwrap();
    assert_eq!(&again.sheets[0].data_validations, dv);
}

#[test]
fn a_formula_the_corner_cannot_have_is_written_for_each_range() {
    let mut wb = bo_model::sheet::Workbook::new();
    let range = |s: &str| bo_model::sheet::CellRange::parse(s).unwrap();
    wb.sheets[0]
        .data_validations
        .push(bo_model::sheet::DataValidation {
            // Two columns to the left of C5; the corner is A1.
            sqref: vec![range("C5"), range("A1")],
            kind: Some("custom".into()),
            formula1: Some("C5>$A3".into()),
            ..Default::default()
        });
    let back = read_xlsx(&write_xlsx(&wb).unwrap()).unwrap();
    let dv = &back.sheets[0].data_validations;
    assert_eq!(dv.len(), 2);
    assert_eq!(dv[0].formula1.as_deref(), Some("C5>$A3"));
}

#[test]
fn an_extension_with_unknown_parts_stays_verbatim() {
    let odd = EXT.replace("<xm:sqref>", "<x14:odd/><xm:sqref>");
    let wb = read_xlsx(&with_sheet(&format!("<extLst>{odd}</extLst>"))).unwrap();
    assert_eq!(wb.sheets[0].data_validations, vec![]);
    assert!(sheet_xml(&write_xlsx(&wb).unwrap()).contains(&odd));
}
