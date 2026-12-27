//! Lists of data validations as desktop spreadsheets write them when an entry has quotes:
//! `x12ac:list` inside `mc:AlternateContent`, with `formula1` (ECMA-376 Part 1, §18.3.1.32) as
//! the fallback.

#![allow(clippy::unwrap_used)]

use bo_model::sheet::{CellRange, DataValidation, Workbook};
use bo_opc::{Limits, Package};
use bo_xlsx::{read_xlsx, write_xlsx};

const LIST: &str = r#""a,b,""c""""#;
const SHEET: &str = "/xl/worksheets/sheet1.xml";

#[test]
fn a_list_with_quotes_is_kept() {
    let mut wb = Workbook::new();
    wb.sheets[0].data_validations.push(DataValidation {
        sqref: CellRange::parse_sqref("B2:B9"),
        kind: Some("list".into()),
        formula1: Some("PLACE".into()),
        ..DataValidation::default()
    });
    let mut pkg = Package::read(&write_xlsx(&wb).unwrap(), &Limits::default()).unwrap();
    let xml = String::from_utf8(pkg.part(SHEET).unwrap().data.clone()).unwrap();
    let wrapped = format!(
        r#"<mc:AlternateContent xmlns:x12ac="http://schemas.microsoft.com/office/spreadsheetml/2011/1/ac" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice Requires="x12ac"><x12ac:list>{LIST}</x12ac:list></mc:Choice><mc:Fallback><formula1>{LIST}</formula1></mc:Fallback></mc:AlternateContent>"#
    );
    let xml = xml.replace("<formula1>PLACE</formula1>", &wrapped);
    assert!(xml.contains("x12ac:list"));
    pkg.put_part(SHEET, xml.into_bytes());
    let read = read_xlsx(&pkg.write().unwrap()).unwrap();
    assert_eq!(
        read.sheets[0].data_validations[0].formula1.as_deref(),
        Some(LIST)
    );
    let again = read_xlsx(&write_xlsx(&read).unwrap()).unwrap();
    assert_eq!(
        again.sheets[0].data_validations,
        read.sheets[0].data_validations
    );
}
