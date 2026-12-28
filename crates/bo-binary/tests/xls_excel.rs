//! `.xls` files the reference spreadsheet program saved from workbooks of our own
//! (`tests/data/xls-*.xls`, no personal data): tables and pivot tables.
#![allow(clippy::unwrap_used)]

use bo_binary::{read_xls, Lost, Object, Workbook};
use bo_model::sheet::CellRange;

fn open(name: &str) -> Workbook {
    let path = format!("{}/tests/data/{name}.xls", env!("CARGO_MANIFEST_DIR"));
    let wb = read_xls(&std::fs::read(path).unwrap()).unwrap();
    for lost in [Lost::Tables, Lost::PivotTables] {
        assert!(!wb.lost.contains(&lost), "{name}");
    }
    wb
}

fn part(wb: &Workbook, name: &str) -> String {
    let mut parts = wb.pivots.parts.iter();
    let part = parts.find(|p| p.name.ends_with(name)).expect("a part");
    String::from_utf8(part.data.clone()).unwrap()
}

#[track_caller]
fn has(xml: &str, wanted: &[&str]) {
    for w in wanted {
        assert!(xml.contains(w), "{w}\n{xml}");
    }
}

#[test]
fn a_table_with_totals() {
    let wb = open("xls-table");
    let mut tables = wb.sheets.iter().flat_map(|s| &s.frame.tables);
    let t = tables.next().unwrap();
    assert_eq!(
        (&*t.display_name, &*t.range.to_string()),
        ("BangHang", "A1:C6")
    );
    assert_eq!(t.totals_row_count, Some(1));
    let names: Vec<&str> = t.columns.iter().map(|c| &*c.name).collect();
    assert_eq!(names, ["Mã", "Tên", "Số lượng"]);
    assert_eq!(t.columns[0].totals_row_label.as_deref(), Some("Tổng"));
    assert_eq!(t.columns[2].totals_row_function.as_deref(), Some("sum"));
    let style = t.style.as_ref().unwrap();
    assert_eq!(style.name.as_deref(), Some("TableStyleMedium1"));
    assert_eq!(
        t.auto_filter.as_deref(),
        Some("<autoFilter ref=\"A1:C5\"/>")
    );
}

#[test]
fn a_pivot_table_with_a_calculated_item() {
    let wb = open("xls-pivot-items");
    assert_eq!((wb.pivots.caches.len(), wb.pivots.tables.len()), (1, 1));
    has(
        &part(&wb, "pivotCacheDefinition1.xml"),
        &[
            "<worksheetSource ref=\"A1:E31\" sheet=\"Dữ liệu\"/>",
            " refreshOnLoad=\"1\"",
            " recordCount=\"30\"",
            "<s v=\"Bắc\"/><s v=\"Nam\"/><s v=\"Trung\"/><s v=\"",
            " f=\"1\"/>",
            "<calculatedItem formula=\"Bắc+Nam\">",
            "<reference field=\"0\" count=\"1\"><x v=\"3\"/></reference>",
            "<cacheField name=\"Ngày\" numFmtId=\"14\"><sharedItems containsSemiMixedTypes=\"0\" containsNonDate=\"0\" containsDate=\"1\" containsString=\"0\" minDate=\"2023-03-15T00:00:00\" maxDate=\"2025-01-10T00:00:00\" count=\"30\">",
        ],
    );
    let rows = part(&wb, "pivotCacheRecords1.xml");
    assert_eq!(rows.matches("<r>").count(), 30);
}

#[test]
fn a_pivot_table_with_groups_of_dates() {
    let wb = open("xls-pivot-groups");
    has(
        &part(&wb, "pivotCacheDefinition1.xml"),
        &[
            "<fieldGroup par=\"6\" base=\"2\"><rangePr groupBy=\"months\" startDate=\"2023-03-15T00:00:00\" endDate=\"2025-01-10T00:00:00\"/><groupItems count=\"14\"><s v=\"&lt;15/03/2023\"/>",
            "<cacheField name=\"Năm\" numFmtId=\"0\" databaseField=\"0\"><fieldGroup base=\"2\"><rangePr groupBy=\"years\"",
        ],
    );
    has(
        &part(&wb, "pivotTable1.xml"),
        &[
            "<location ref=\"A1:D37\" firstHeaderRow=\"1\" firstDataRow=\"1\" firstDataCol=\"3\"/>",
            "<rowFields count=\"3\"><field x=\"5\"/><field x=\"6\"/><field x=\"2\"/></rowFields>",
            "<rowItems count=\"36\"><i><x v=\"1\"/></i><i r=\"1\"><x v=\"1\"/></i><i r=\"2\"><x v=\"3\"/></i>",
            "<i t=\"grand\"><x/></i></rowItems><colItems count=\"1\"><i/></colItems>",
            "<dataField name=\"Tổng Doanh thu\" fld=\"3\" baseField=\"0\" baseItem=\"0\"/>",
            "<pivotTableStyleInfo name=\"PivotStyleLight16\" showRowHeaders=\"1\" showColHeaders=\"1\" showRowStripes=\"0\" showColStripes=\"0\"",
        ],
    );
}

#[test]
fn a_pivot_table_with_groups_by_hand_and_one_with_a_filter() {
    let wb = open("xls-pivot-manual");
    has(
        &part(&wb, "pivotCacheDefinition1.xml"),
        &[
            "<fieldGroup par=\"5\"></fieldGroup>",
            "<fieldGroup base=\"1\"><discretePr count=\"4\"><x v=\"0\"/><x v=\"0\"/><x v=\"1\"/><x v=\"1\"/></discretePr><groupItems count=\"2\"><s v=\"Nhóm 1\"/><s v=\"Nhóm 2\"/></groupItems></fieldGroup>",
        ],
    );
    let wb = open("xls-pivot-dates");
    has(
        &part(&wb, "pivotTable1.xml"),
        &[
            "<filters count=\"1\"><filter id=\"1\" fld=\"2\" type=\"dateBetween\" evalOrder=\"-1\"><autoFilter ref=\"A1\"><filterColumn colId=\"0\"><customFilters and=\"1\"><customFilter operator=\"greaterThanOrEqual\" val=\"",
            "<customFilter operator=\"lessThanOrEqual\" val=\"",
        ],
    );
}

#[test]
fn a_pivot_table_with_conditional_formats() {
    let wb = open("xls-pivot-formats");
    let area = concat!(
        "<pivotAreas count=\"1\"><pivotArea outline=\"0\" collapsedLevelsAreSubtotals=\"1\"",
        " fieldPosition=\"0\"><references count=\"1\"><reference field=\"4294967294\"",
        " selected=\"0\" count=\"1\"><x v=\"0\"/></reference></references></pivotArea></pivotAreas>"
    );
    let mut xml = String::from("</dataFields><conditionalFormats count=\"2\">");
    for k in 1..=2 {
        let one = format!("<conditionalFormat scope=\"data\" priority=\"{k}\">{area}");
        xml += &(one + "</conditionalFormat>");
    }
    xml += "</conditionalFormats><pivotTableStyleInfo";
    has(&part(&wb, "pivotTable1.xml"), &[&xml]);
    let blocks = wb.sheets.iter().flat_map(|s| &s.frame.conditional_formats);
    let mut own: Vec<(bool, i32)> = blocks
        .flat_map(|b| b.rules.iter().map(|r| (b.pivot, r.priority)))
        .collect();
    own.sort_unstable();
    assert_eq!(own, [(true, 1), (true, 2)]);
}

/// The program writes no hidden name for a filter that came without one; it still shows the
/// filter over A1:C5.
#[test]
fn a_filter_without_its_hidden_name() {
    let wb = open("xls-filter");
    assert!(!wb.lost.contains(&Lost::Filters));
    assert!(wb.names.iter().all(|n| n.name != "_FilterDatabase"));
    let filter = wb.sheets[0].frame.auto_filter.as_ref().unwrap();
    assert_eq!(Some(filter.range), CellRange::parse("A1:C5"));
    let columns = Vec::from_iter(filter.columns.iter().map(|c| c.col_id));
    assert_eq!(columns, [1, 2]);
    assert!(wb.sheets[1].frame.auto_filter.is_none());
}

/// 36 arrows, nine angles with each way of mirroring; the names say what the spreadsheet
/// program shows (`r30h1v0`: 30°, mirrored left to right).
#[test]
fn turned_and_mirrored_shapes() {
    let path = format!("{}/tests/data/xls-turned.xls", env!("CARGO_MANIFEST_DIR"));
    let file = std::fs::read(path).unwrap();
    // metroBlob, the element of a newer version, under a number nobody reads: the shapes are
    // read from their properties then, as those of older programs.
    let mut old = file.clone();
    for at in 0..old.len() - 1 {
        if old[at..at + 2] == [0xA9, 0xC3] {
            old[at] = 0xFE;
        }
    }
    assert_ne!(old, file);
    for file in [file, old] {
        let wb = read_xls(&file).unwrap();
        assert!(!wb.lost.contains(&Lost::Shapes));
        let drawn = &wb.sheets[0].drawn;
        assert_eq!(drawn.len(), 36);
        for (n, d) in drawn.iter().enumerate() {
            let Object::Element(xml) = &d.object else {
                panic!("a shape");
            };
            let angle = [0, 30, 60, 90, 135, 200, 270, 300, 330][n % 9];
            let (h, v) = [(0, 0), (1, 0), (0, 1), (1, 1)][n / 9];
            has(xml, &[&format!(r#"name="r{angle}h{h}v{v}""#)]);
            let turned = format!(r#" rot="{}""#, angle * 60_000);
            assert_eq!(xml.contains(&turned), angle != 0, "{xml}");
            assert_eq!(xml.contains(r#" flipH="1""#), h == 1, "{xml}");
            assert_eq!(xml.contains(r#" flipV="1""#), v == 1, "{xml}");
            // At 135° the anchor is that of the shape on its side when it is mirrored once.
            let on_side = matches!(angle, 60 | 90 | 270 | 300) || angle == 135 && h != v;
            assert_eq!(d.on_its_side, on_side, "{angle} {h} {v}");
        }
    }
}
