//! The header line of pivot table reports (§18.10.1.49 `location`): what new reports say, and
//! the correction of the files older versions wrote.
#![allow(clippy::unwrap_used)]

use bo_model::sheet::{
    Cell, CellRange, CellRef, CellValue, PivotDataField, PivotLayout, Workbook, Worksheet,
};
use bo_opc::{Limits, Package};
use bo_sheet::pivot::{create_pivot, PivotLabels, PivotSpec};
use bo_xlsx::{read_xlsx, write_xlsx};

const PART: &str = "/xl/pivotTables/pivotTable1.xml";

fn book(values: usize, cols: Vec<u32>) -> Workbook {
    let mut ws = Worksheet::new("Data");
    for (r, (a, b, v)) in [
        ("Fruit", "City", 0.0),
        ("Apple", "East", 1.0),
        ("Pear", "West", 2.0),
        ("Plum", "East", 3.0),
    ]
    .into_iter()
    .enumerate()
    {
        let r = r as u32;
        ws.set_cell(r, 0, Cell::new(CellValue::Text(a.into())));
        ws.set_cell(r, 1, Cell::new(CellValue::Text(b.into())));
        let v = if r == 0 {
            CellValue::Text("Qty".into())
        } else {
            CellValue::Number(v)
        };
        ws.set_cell(r, 2, Cell::new(v));
    }
    let mut wb = Workbook::new();
    wb.sheets = vec![ws, Worksheet::new("Pivot")];
    let spec = PivotSpec {
        rows: vec![0],
        cols,
        values: vec![
            PivotDataField {
                field: 2,
                ..PivotDataField::default()
            };
            values
        ],
        layout: PivotLayout::Tabular,
        ..PivotSpec::default()
    };
    create_pivot(
        &mut wb,
        0,
        CellRange::parse("A1:C4").unwrap(),
        1,
        CellRef::new(4, 2),
        &spec,
        &PivotLabels::default(),
    )
    .unwrap();
    wb
}

fn part(bytes: &[u8]) -> String {
    let pkg = Package::read(bytes, &Limits::default()).unwrap();
    String::from_utf8(pkg.part(PART).unwrap().data.clone()).unwrap()
}

/// `bytes` with `from` in the pivot table part replaced by `to`.
fn with(bytes: &[u8], from: &str, to: &str) -> Vec<u8> {
    let mut pkg = Package::read(bytes, &Limits::default()).unwrap();
    let xml = part(bytes);
    assert!(xml.contains(from), "{from} in {xml}");
    pkg.put_part(PART, xml.replacen(from, to, 1).into_bytes());
    pkg.write().unwrap()
}

#[test]
fn a_tabular_report_is_not_the_classic_layout() {
    let xml = part(&write_xlsx(&book(1, vec![])).unwrap());
    assert!(!xml.contains("gridDropZones"), "{xml}");
    assert!(
        xml.contains(r#"ref="C5:D9" firstHeaderRow="1" firstDataRow="1" firstDataCol="1""#),
        "{xml}"
    );
}

#[test]
fn reports_of_older_versions_are_corrected_when_saved() {
    for values in [1, 2] {
        let good = write_xlsx(&book(values, vec![])).unwrap();
        let right = format!(r#"firstHeaderRow="{}""#, u8::from(values == 1));
        // What older versions wrote: the classic switch, and 0 as the header line.
        let old = with(&good, &right, r#"firstHeaderRow="0""#);
        let old = with(
            &old,
            r#" compactData="0""#,
            r#" compactData="0" gridDropZones="1""#,
        );
        let wb = read_xlsx(&old).unwrap();
        let pt = &wb.sheets[1].pivots[0];
        assert!(!pt.options.grid_drop_zones);
        assert_eq!(pt.first_header_row, u32::from(values == 1));
        let xml = part(&write_xlsx(&wb).unwrap());
        assert!(xml.contains(&right), "{xml}");
        assert!(xml.contains(r#"gridDropZones="0""#), "{xml}");
    }
}

#[test]
fn a_real_classic_layout_stays() {
    let zones = r#" compactData="0" gridDropZones="1""#;
    // Without column fields the reference has one line more and never 0 as the header line.
    let one = write_xlsx(&book(1, vec![])).unwrap();
    let one = with(&one, r#" compactData="0""#, zones);
    let one = with(
        &one,
        r#"firstHeaderRow="1" firstDataRow="1""#,
        r#"firstHeaderRow="2" firstDataRow="2""#,
    );
    // With them nothing tells the two apart, and nothing moves.
    let cross = write_xlsx(&book(1, vec![1])).unwrap();
    let cross = with(&cross, r#" compactData="0""#, zones);
    for file in [one, cross] {
        let wb = read_xlsx(&file).unwrap();
        assert!(wb.sheets[1].pivots[0].options.grid_drop_zones);
        assert_eq!(part(&write_xlsx(&wb).unwrap()), part(&file));
    }
}
