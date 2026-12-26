//! Damaged workbooks found by fuzzing (`fuzz_cycle`): small files that asked for hundreds of
//! gigabytes or never finished opening.
#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use bo_engine::SheetEngine;
use bo_model::sheet::CellValue;

/// `ss:ArrayRange` over the whole sheet: opening asked for 512 GiB, then visited 2^34 cells.
/// The formula is an ordinary one and the other cells keep their values.
#[test]
fn array_formula_over_the_whole_sheet() {
    let xml = r#"<?xml version="1.0"?>
<Workbook xmlns="urn:schemas-microsoft-com:office:spreadsheet" xmlns:ss="urn:schemas-microsoft-com:office:spreadsheet">
 <Worksheet ss:Name="A"><Table>
  <Row><Cell><Data ss:Type="Number">7</Data></Cell><Cell ss:Index="16384"><Data ss:Type="Number">1</Data></Cell></Row>
  <Row><Cell ss:Formula="=R[-1]C+1" ss:ArrayRange="A1:XFD1048576"><Data ss:Type="Number">2.5</Data></Cell></Row>
 </Table></Worksheet>
</Workbook>"#;
    let start = Instant::now();
    let mut s = SheetEngine::new();
    s.open(xml.as_bytes(), "a.xml").unwrap();
    let saved = s.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::new();
    back.open(&saved, "a.xlsx").unwrap();
    for e in [&s, &back] {
        let cells = &e.workbook().unwrap().sheets[0].cells;
        assert_eq!(cells[&(0, 0)].value, CellValue::Number(7.0));
        assert_eq!(cells[&(0, 16_383)].value, CellValue::Number(1.0));
        assert_eq!(cells[&(1, 0)].value, CellValue::Number(8.0));
    }
    assert!(start.elapsed() < Duration::from_secs(20));
}

/// Many array formulas over the same four columns: each one held and visited all their cells
/// (9 minutes to open).
#[test]
fn many_overlapping_array_formulas() {
    use std::fmt::Write as _;
    let mut rows = String::new();
    for r in 0..200 {
        write!(
            rows,
            "<Row><Cell ss:Formula=\"={r}+1\" ss:ArrayRange=\"R1C1:R1000000C4\"/></Row>"
        )
        .unwrap();
    }
    let xml = format!("<?xml version=\"1.0\"?><Workbook xmlns=\"urn:schemas-microsoft-com:office:spreadsheet\" xmlns:ss=\"urn:schemas-microsoft-com:office:spreadsheet\"><Worksheet ss:Name=\"A\"><Table>{rows}</Table></Worksheet></Workbook>");
    let start = Instant::now();
    let mut s = SheetEngine::new();
    s.open(xml.as_bytes(), "a.xml").unwrap();
    assert!(start.elapsed() < Duration::from_secs(60));
}
