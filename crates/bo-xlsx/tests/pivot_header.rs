//! The header line of pivot table reports (§18.10.1.49 `location`): what new reports say, and
//! the correction of the files older versions wrote.
#![allow(clippy::unwrap_used)]

use bo_model::sheet::{
    Cell, CellRange, CellRef, CellValue, CellXf, PivotDataField, PivotLayout, Workbook, Worksheet,
};
use bo_opc::{Limits, Package};
use bo_sheet::pivot::{
    create_pivot, refresh_pivot, set_calculated_field, update_pivot, PivotLabels, PivotSpec,
};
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
        assert!(!xml.contains("gridDropZones"), "{xml}");
        assert!(xml.contains(r#"hideValuesRow="1""#), "{xml}");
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

/// `rowGrandTotals` is the total row and `colGrandTotals` the total column (what the reference
/// writes for each). Older versions had the two the other way round; the lines of the report
/// tell which it is.
#[test]
fn total_row_and_total_column_have_their_own_attribute() {
    let mut wb = book(1, vec![1]);
    let mut spec = PivotSpec::of(&wb.sheets[1].pivots[0]);
    // No total row, but a total column.
    spec.col_grand_totals = false;
    update_pivot(&mut wb, 1, 0, &spec, &PivotLabels::default()).unwrap();
    let new = write_xlsx(&wb).unwrap();
    let xml = part(&new);
    assert!(xml.contains(r#" rowGrandTotals="0""#), "{xml}");
    assert!(!xml.contains("colGrandTotals"), "{xml}");
    let old = with(&new, " rowGrandTotals=", " colGrandTotals=");
    for (mut file, corrected) in [(new, false), (old, true)] {
        for round in 0..2 {
            let wb = read_xlsx(&file).unwrap();
            let pt = &wb.sheets[1].pivots[0];
            assert!(pt.row_grand_totals && !pt.col_grand_totals);
            assert_eq!(pt.dirty, corrected && round == 0);
            file = write_xlsx(&wb).unwrap();
            let xml = part(&file);
            assert!(xml.contains(r#" rowGrandTotals="0""#), "{xml}");
            assert!(!xml.contains("colGrandTotals"), "{xml}");
        }
    }
}

/// The four combinations as the reference wrote them: read as they are and kept byte for byte.
#[test]
fn totals_of_the_reference_stay() {
    for (xml, row, column) in [
        (include_str!("fixtures/pivot-totals-both.xml"), true, true),
        (include_str!("fixtures/pivot-totals-row.xml"), true, false),
        (
            include_str!("fixtures/pivot-totals-column.xml"),
            false,
            true,
        ),
        (include_str!("fixtures/pivot-totals-none.xml"), false, false),
    ] {
        let mut pkg =
            Package::read(&write_xlsx(&book(1, vec![1])).unwrap(), &Limits::default()).unwrap();
        let own = part(&pkg.write().unwrap());
        let id = |s: &str| {
            let at = s.find("cacheId=").unwrap();
            s[at..].split('"').nth(1).unwrap().to_owned()
        };
        let xml = xml.replacen(
            &format!(r#"cacheId="{}""#, id(xml)),
            &format!(r#"cacheId="{}""#, id(&own)),
            1,
        );
        pkg.put_part(PART, xml.clone().into_bytes());
        let mut file = pkg.write().unwrap();
        for _ in 0..2 {
            let wb = read_xlsx(&file).unwrap();
            let pt = &wb.sheets[1].pivots[0];
            assert_eq!((pt.col_grand_totals, pt.row_grand_totals), (row, column));
            assert!(!pt.dirty);
            file = write_xlsx(&wb).unwrap();
            assert_eq!(part(&file), xml);
        }
    }
}

/// Attributes that contradict only one axis, or a size that does not fit the lines, prove
/// nothing: such a report is not changed.
#[test]
fn undecidable_totals_stay() {
    let mut wb = book(1, vec![1]);
    let mut spec = PivotSpec::of(&wb.sheets[1].pivots[0]);
    spec.col_grand_totals = false;
    update_pivot(&mut wb, 1, 0, &spec, &PivotLabels::default()).unwrap();
    let new = write_xlsx(&wb).unwrap();
    let old = with(&new, " rowGrandTotals=", " colGrandTotals=");
    let grand = r#"<i t="grand"><x/></i>"#;
    let one_axis = with(&old, grand, "<i><x/></i>");
    let size = with(&old, r#"ref="C5:F9""#, r#"ref="C5:F12""#);
    for file in [one_axis, size] {
        let wb = read_xlsx(&file).unwrap();
        assert!(!wb.sheets[1].pivots[0].dirty);
        assert_eq!(part(&write_xlsx(&wb).unwrap()), part(&file));
    }
}

/// A cache of another program over its data model keeps its own refresh setting.
#[test]
fn a_foreign_data_model_cache_is_kept() {
    const CACHE: &str = "/xl/pivotCache/pivotCacheDefinition1.xml";
    let bytes = write_xlsx(&book(1, vec![])).unwrap();
    for setting in ["", r#" enableRefresh="0""#, r#" enableRefresh="1""#] {
        let mut pkg = Package::read(&bytes, &Limits::default()).unwrap();
        let xml = String::from_utf8(pkg.part(CACHE).unwrap().data.clone()).unwrap();
        let from = xml.find("<cacheSource").unwrap();
        let to = xml.find("</cacheSource>").unwrap();
        let xml = format!(
            r#"{}<cacheSource type="external" connectionId="1">{}"#,
            xml[..from].replace(r#" refreshOnLoad="1""#, setting),
            &xml[to..]
        );
        pkg.put_part(CACHE, xml.clone().into_bytes());
        let mut file = pkg.write().unwrap();
        for _ in 0..2 {
            file = write_xlsx(&read_xlsx(&file).unwrap()).unwrap();
            let pkg = Package::read(&file, &Limits::default()).unwrap();
            assert_eq!(pkg.part(CACHE).unwrap().data, xml.as_bytes());
        }
    }
}

/// A source column with a date format has `d` items in the cache (§18.10.1.21), and serials
/// again after reading; a column that also holds text stays as it is.
#[test]
fn dates_are_dates_in_the_cache() {
    let cache = |bytes: &[u8]| {
        let pkg = Package::read(bytes, &Limits::default()).unwrap();
        let part = pkg.part("/xl/pivotCache/pivotCacheDefinition1.xml");
        String::from_utf8(part.unwrap().data.clone()).unwrap()
    };
    for text in [false, true] {
        let mut wb = book(1, vec![]);
        let style = wb.styles.add_xf(CellXf {
            num_fmt_id: 14,
            ..CellXf::default()
        });
        for (r, n) in [45000.0, 45001.0, 45002.5].into_iter().enumerate() {
            let mut c = Cell::new(CellValue::Number(n));
            c.style = style;
            wb.sheets[0].set_cell(r as u32 + 1, 1, c);
        }
        if text {
            let c = Cell::new(CellValue::Text("later".into()));
            wb.sheets[0].set_cell(3, 1, c);
        }
        refresh_pivot(&mut wb, 1, 0, &PivotLabels::default()).unwrap();
        let bytes = write_xlsx(&wb).unwrap();
        let xml = cache(&bytes);
        assert_eq!(
            xml.contains(r#"<d v="2023-03-15T00:00:00"/>"#),
            !text,
            "{xml}"
        );
        assert_eq!(xml.contains(r#"containsDate="1""#), !text, "{xml}");
        let back = read_xlsx(&bytes).unwrap();
        assert_eq!(
            back.pivot_caches[0].fields[1].items,
            wb.pivot_caches[0].fields[1].items
        );
    }
}

/// A calculated field without a name of its own: the reference shows no header for it unless
/// the file has one.
#[test]
fn calculated_values_have_a_name_in_the_file() {
    let mut wb = book(1, vec![]);
    let labels = PivotLabels::default();
    set_calculated_field(&mut wb, 1, 0, None, "Twice", "=Qty*2", &labels).unwrap();
    let xml = part(&write_xlsx(&wb).unwrap());
    assert!(xml.contains(r#"name="Sum of Twice""#), "{xml}");
    assert!(!xml.contains(r#"name="Sum of Qty""#), "{xml}");
}
