//! Pivot table tests. Expected reports are worked out by hand from the source
//! data below, following the definitions of ECMA-376 Part 1, §18.10.1.73
//! (layout, subtotals, grand totals), §18.10.1.21 / §18.18.70 (`showDataAs`),
//! §18.10.1.27 / §18.10.1.77 (grouping), §18.10.1.35 (filters) and
//! §18.10.1.3 (calculated fields).

use super::*;
use bo_model::sheet::{PivotFilterType, PivotSort, PIVOT_BASE_NEXT, PIVOT_BASE_PREVIOUS};

// ------------------------------------------------------------- the small table

fn sales() -> Workbook {
    let mut wb = Workbook::new();
    let ws = &mut wb.sheets[0];
    ws.name = "Data".into();
    let rows: [(&str, &str, f64); 6] = [
        ("Bắc", "A", 10.0),
        ("Nam", "B", 5.0),
        ("Bắc", "B", 7.0),
        ("Trung", "A", 2.0),
        ("Nam", "A", 1.0),
        ("bắc", "A", 3.0),
    ];
    for (c, h) in ["Vùng", "Loại", "Doanh thu"].iter().enumerate() {
        ws.set_cell(0, c as u32, Cell::new(CellValue::Text((*h).into())));
    }
    for (i, (a, b, v)) in rows.iter().enumerate() {
        let r = i as u32 + 1;
        ws.set_cell(r, 0, Cell::new(CellValue::Text((*a).into())));
        ws.set_cell(r, 1, Cell::new(CellValue::Text((*b).into())));
        ws.set_cell(r, 2, Cell::new(CellValue::Number(*v)));
    }
    wb.sheets.push(Worksheet::new("Pivot"));
    wb
}

fn src() -> CellRange {
    CellRange::parse("A1:C7").unwrap()
}

fn text(ws: &Worksheet, a1: &str) -> String {
    ws.cell_a1(a1)
        .map(|c| value_text(&c.value))
        .unwrap_or_default()
}

fn sum_of(field: u32, function: PivotFunction) -> PivotDataField {
    PivotDataField {
        field,
        function,
        ..PivotDataField::default()
    }
}

#[test]
fn rows_and_values() {
    let mut wb = sales();
    let spec = PivotSpec {
        rows: vec![0],
        values: vec![sum_of(2, PivotFunction::Sum)],
        ..PivotSpec::default()
    };
    let i = create_pivot(
        &mut wb,
        0,
        src(),
        1,
        CellRef::new(2, 0),
        &spec,
        &PivotLabels::default(),
    )
    .unwrap();
    let ws = &wb.sheets[1];
    let pt = &ws.pivots[i];
    assert_eq!(pt.location.to_string(), "A3:B7");
    assert_eq!(
        (pt.first_header_row, pt.first_data_row, pt.first_data_col),
        (1, 1, 1)
    );
    assert_eq!(text(ws, "A3"), "Vùng");
    assert_eq!(text(ws, "B3"), "Sum of Doanh thu");
    // Case-insensitive grouping: "Bắc" and "bắc" are one item (first seen kept).
    assert_eq!(
        (text(ws, "A4"), text(ws, "B4")),
        ("Bắc".into(), "20".into())
    );
    assert_eq!((text(ws, "A5"), text(ws, "B5")), ("Nam".into(), "6".into()));
    assert_eq!(
        (text(ws, "A6"), text(ws, "B6")),
        ("Trung".into(), "2".into())
    );
    assert_eq!(
        (text(ws, "A7"), text(ws, "B7")),
        ("Grand Total".into(), "28".into())
    );
    let cache = &wb.pivot_caches[0];
    assert_eq!(cache.source_ref.as_deref(), Some("A1:C7"));
    assert_eq!(cache.fields[0].items.len(), 3);
    assert_eq!(cache.records.len(), 6);
    assert_eq!(
        pt.style.as_ref().map(|s| s.name.as_str()),
        Some("PivotStyleLight16")
    );
    assert_eq!(pt.row_items.len(), 4, "3 items + grand total");
    assert_eq!(pt.row_items[3].kind, "grand");
}

#[test]
fn columns_filters_and_functions() {
    let mut wb = sales();
    let spec = PivotSpec {
        rows: vec![0],
        cols: vec![1],
        values: vec![sum_of(2, PivotFunction::Average)],
        filters: vec![PivotFilter {
            field: 1,
            selected: vec![CellValue::Text("A".into())],
        }],
        ..PivotSpec::default()
    };
    create_pivot(
        &mut wb,
        0,
        src(),
        1,
        CellRef::new(0, 0),
        &spec,
        &PivotLabels::default(),
    )
    .unwrap();
    let ws = &wb.sheets[1];
    let pt = &ws.pivots[0];
    // Filter row, blank row, then the body.
    assert_eq!(
        (text(ws, "A1"), text(ws, "B1")),
        ("Loại".into(), "A".into())
    );
    assert_eq!(pt.location.first, CellRef::new(2, 0));
    assert_eq!(text(ws, "A3"), "Average of Doanh thu");
    assert_eq!(text(ws, "B3"), "Loại");
    assert_eq!(
        (text(ws, "B4"), text(ws, "C4")),
        ("A".into(), "Grand Total".into())
    );
    assert_eq!(text(ws, "A4"), "Vùng");
    assert_eq!(pt.location.to_string(), "A3:C8");
    // Bắc: A = (10 + 3) / 2.
    assert_eq!(
        (text(ws, "A5"), text(ws, "B5")),
        ("Bắc".into(), "6.5".into())
    );
    assert_eq!(text(ws, "A8"), "Grand Total");
    assert_eq!(text(ws, "B8"), "4");
    // Change to Count with no filter: refresh in place.
    let spec = PivotSpec {
        rows: vec![0],
        cols: vec![1],
        values: vec![sum_of(2, PivotFunction::Count)],
        ..PivotSpec::default()
    };
    update_pivot(&mut wb, 1, 0, &spec, &PivotLabels::default()).unwrap();
    let ws = &wb.sheets[1];
    assert_eq!(
        ws.pivots[0].location.first,
        CellRef::new(2, 0),
        "body stays"
    );
    assert!(ws.cell_a1("A1").is_none(), "filter area cleared");
    assert_eq!(text(ws, "A3"), "Count of Doanh thu");
    assert_eq!(
        (text(ws, "C4"), text(ws, "D4")),
        ("B".into(), "Grand Total".into())
    );
    assert_eq!(text(ws, "C7"), "", "Trung has no B");
    assert_eq!(text(ws, "D8"), "6");
}

#[test]
fn refresh_follows_source_changes() {
    let mut wb = sales();
    let spec = PivotSpec {
        rows: vec![1],
        values: vec![sum_of(2, PivotFunction::Max)],
        ..PivotSpec::default()
    };
    create_pivot(
        &mut wb,
        0,
        src(),
        1,
        CellRef::new(0, 0),
        &spec,
        &PivotLabels::default(),
    )
    .unwrap();
    wb.sheets[0].set_cell(1, 2, Cell::new(CellValue::Number(100.0)));
    refresh_pivot(&mut wb, 1, 0, &PivotLabels::default()).unwrap();
    let ws = &wb.sheets[1];
    assert_eq!((text(ws, "A2"), text(ws, "B2")), ("A".into(), "100".into()));
    assert_eq!(pivot_at(ws, 1, 1), Some(0));
    assert_eq!(pivot_at(ws, 10, 10), None);
}

#[test]
fn several_values_without_rows() {
    let mut wb = sales();
    let spec = PivotSpec {
        values: vec![
            sum_of(2, PivotFunction::Sum),
            sum_of(0, PivotFunction::Count),
        ],
        ..PivotSpec::default()
    };
    create_pivot(
        &mut wb,
        0,
        src(),
        1,
        CellRef::new(0, 0),
        &spec,
        &PivotLabels::default(),
    )
    .unwrap();
    let ws = &wb.sheets[1];
    assert_eq!(ws.pivots[0].location.to_string(), "A1:B2");
    assert_eq!((text(ws, "A2"), text(ws, "B2")), ("28".into(), "6".into()));
}

// ------------------------------------------------------------- the reference table

/// Eight sales records (Region, Product, Date, Amount, Qty). By hand:
///
/// | Region | Chè | Gạo | Total |   Qty |
/// |--------|-----|-----|-------|-------|
/// | Bắc    |  60 | 170 |   230 |  9    |
/// | Nam    |  30 | 100 |   130 |  9    |
/// | Trung  |  40 |   – |    40 |  2    |
/// | Total  | 130 | 270 |   400 | 20    |
///
/// By month: 2023-11 10, 2023-12 20, 2024-01 180, 2024-02 90, 2024-03 100.
type Record = (&'static str, &'static str, (i64, u32, u32), f64, f64);

const RECORDS: [Record; 8] = [
    ("Bắc", "Gạo", (2024, 1, 15), 100.0, 2.0),
    ("Bắc", "Chè", (2024, 2, 10), 50.0, 1.0),
    ("Nam", "Gạo", (2024, 1, 20), 80.0, 4.0),
    ("Nam", "Chè", (2024, 3, 5), 30.0, 3.0),
    ("Bắc", "Gạo", (2024, 3, 25), 70.0, 1.0),
    ("Nam", "Gạo", (2023, 12, 31), 20.0, 2.0),
    ("Trung", "Chè", (2024, 2, 28), 40.0, 2.0),
    ("Bắc", "Chè", (2023, 11, 11), 10.0, 5.0),
];

const REGION: u32 = 0;
const PRODUCT: u32 = 1;
const DATE: u32 = 2;
const AMOUNT: u32 = 3;
const QTY: u32 = 4;

fn serial(d: (i64, u32, u32)) -> f64 {
    bo_formula::date::ymd_to_serial(d.0, d.1, d.2, DateSystem::Date1900).unwrap()
}

/// The reference workbook: data on "Data" (A1:E9, dates formatted), an empty "Report".
fn book() -> Workbook {
    let mut wb = Workbook::new();
    wb.sheets[0].name = "Data".into();
    let date_xf = wb.styles.add_xf(CellXf {
        num_fmt_id: 14,
        xf_id: Some(0),
        apply_number_format: Some(true),
        ..CellXf::default()
    });
    let ws = &mut wb.sheets[0];
    for (c, h) in ["Region", "Product", "Date", "Amount", "Qty"]
        .iter()
        .enumerate()
    {
        ws.set_cell(0, c as u32, Cell::new(CellValue::Text((*h).into())));
    }
    for (i, (r, p, d, a, q)) in RECORDS.iter().enumerate() {
        let row = i as u32 + 1;
        ws.set_cell(row, 0, Cell::new(CellValue::Text((*r).into())));
        ws.set_cell(row, 1, Cell::new(CellValue::Text((*p).into())));
        ws.set_cell(
            row,
            2,
            Cell::new(CellValue::Number(serial(*d))).with_style(date_xf),
        );
        ws.set_cell(row, 3, Cell::new(CellValue::Number(*a)));
        ws.set_cell(row, 4, Cell::new(CellValue::Number(*q)));
    }
    wb.sheets.push(Worksheet::new("Report"));
    wb
}

fn source() -> CellRange {
    CellRange::parse("A1:E9").unwrap()
}

fn amount() -> PivotDataField {
    PivotDataField {
        field: AMOUNT,
        name: Some("Sum".into()),
        ..PivotDataField::default()
    }
}

fn opts(f: impl FnOnce(&mut PivotFieldOptions)) -> PivotFieldOptions {
    let mut o = PivotFieldOptions::default();
    f(&mut o);
    o
}

/// Field options for `Region` only.
fn region_opts(o: PivotFieldOptions) -> Vec<PivotFieldOptions> {
    vec![o]
}

/// Text of a report value: numbers with at most 4 decimals.
fn show(v: &CellValue) -> String {
    match v {
        CellValue::Number(n) => {
            let s = format!("{n:.4}");
            let s = s.trim_end_matches('0').trim_end_matches('.');
            if s == "-0" {
                "0".into()
            } else {
                s.to_owned()
            }
        }
        other => value_text(other),
    }
}

/// The report body (page-field rows excluded) as `|`-joined rows, trailing
/// empty cells trimmed.
fn body(lay: &Layout) -> Vec<String> {
    let mut g = vec![vec![String::new(); lay.width as usize]; lay.height as usize];
    for (r, c, v) in &lay.cells {
        if *r >= lay.page_rows {
            g[(*r - lay.page_rows) as usize][*c as usize] = show(v);
        }
    }
    g.into_iter()
        .map(|row| {
            let mut s = row.join("|");
            while s.ends_with('|') {
                s.pop();
            }
            s
        })
        .collect()
}

/// Build the cache of the reference data and compute `spec`.
fn report(spec: &PivotSpec) -> Vec<String> {
    let wb = book();
    let (names, records) = source_data(&wb.sheets[0], source(), &PivotLabels::default()).unwrap();
    let cache = PivotCache {
        fields: cache_fields(&names, &records),
        records: records.into(),
        ..PivotCache::default()
    };
    body(&layout(&cache, spec, &PivotLabels::default()).unwrap())
}

/// Create the pivot on "Report"!A1 and return the workbook.
fn created(spec: &PivotSpec) -> Workbook {
    let mut wb = book();
    create_pivot(
        &mut wb,
        0,
        source(),
        1,
        CellRef::new(0, 0),
        spec,
        &PivotLabels::default(),
    )
    .unwrap();
    wb
}

fn rows2() -> PivotSpec {
    PivotSpec {
        rows: vec![REGION, PRODUCT],
        values: vec![amount()],
        ..PivotSpec::default()
    }
}

// ------------------------------------------------------------- 1. subtotals, grand totals

#[test]
fn subtotals_and_grand_totals_table() {
    struct Case {
        what: &'static str,
        spec: PivotSpec,
        expect: &'static [&'static str],
    }
    let cases = [
        Case {
            what: "tabular, subtotals at the bottom (tabular never shows them on top)",
            spec: rows2(),
            expect: &[
                "Region|Product|Sum",
                "Bắc|Chè|60",
                "|Gạo|170",
                "Bắc Total||230",
                "Nam|Chè|30",
                "|Gạo|100",
                "Nam Total||130",
                "Trung|Chè|40",
                "Trung Total||40",
                "Grand Total||400",
            ],
        },
        Case {
            what: "no Region subtotal, no grand total row",
            spec: PivotSpec {
                fields: region_opts(opts(|o| o.subtotal = false)),
                col_grand_totals: false,
                ..rows2()
            },
            expect: &[
                "Region|Product|Sum",
                "Bắc|Chè|60",
                "|Gạo|170",
                "Nam|Chè|30",
                "|Gạo|100",
                "Trung|Chè|40",
            ],
        },
        Case {
            what: "column subtotals and the grand total column",
            spec: PivotSpec {
                cols: vec![REGION, PRODUCT],
                values: vec![amount()],
                ..PivotSpec::default()
            },
            expect: &[
                "|Region|Product",
                "|Bắc||Bắc Total|Nam||Nam Total|Trung|Trung Total|Grand Total",
                "|Chè|Gạo||Chè|Gạo||Chè",
                "Sum|60|170|230|30|100|130|40|40|400",
            ],
        },
        Case {
            what: "rows × columns without the grand total column (rowGrandTotals=0)",
            spec: PivotSpec {
                rows: vec![REGION],
                cols: vec![PRODUCT],
                values: vec![amount()],
                row_grand_totals: false,
                ..PivotSpec::default()
            },
            expect: &[
                "Sum|Product",
                "Region|Chè|Gạo",
                "Bắc|60|170",
                "Nam|30|100",
                "Trung|40",
                "Grand Total|130|270",
            ],
        },
    ];
    for c in &cases {
        assert_eq!(report(&c.spec), c.expect, "{}", c.what);
    }
}

#[test]
fn row_and_column_items() {
    let wb = created(&rows2());
    let pt = &wb.sheets[1].pivots[0];
    let kinds: Vec<&str> = pt.row_items.iter().map(|i| i.kind.as_str()).collect();
    assert_eq!(
        kinds,
        ["", "", "default", "", "", "default", "", "default", "grand"]
    );
    let items: Vec<Vec<u32>> = pt.row_items.iter().map(|i| i.items.clone()).collect();
    assert_eq!(
        items,
        [
            vec![0, 0],
            vec![0, 1],
            vec![0],
            vec![1, 0],
            vec![1, 1],
            vec![1],
            vec![2, 0],
            vec![2],
            vec![0]
        ]
    );
    assert_eq!(pt.col_items.len(), 1);
    assert_eq!(pt.location.to_string(), "A1:C10");
}

// ------------------------------------------------------------- 2. layouts

#[test]
fn layouts_table() {
    let cases: [(&str, PivotSpec, &[&str]); 5] = [
        (
            "outline, subtotals on the group line",
            PivotSpec {
                layout: PivotLayout::Outline,
                ..rows2()
            },
            &[
                "Region|Product|Sum",
                "Bắc||230",
                "|Chè|60",
                "|Gạo|170",
                "Nam||130",
                "|Chè|30",
                "|Gạo|100",
                "Trung||40",
                "|Chè|40",
                "Grand Total||400",
            ],
        ),
        (
            "outline, subtotals at the bottom",
            PivotSpec {
                layout: PivotLayout::Outline,
                fields: region_opts(opts(|o| o.subtotal_top = false)),
                ..rows2()
            },
            &[
                "Region|Product|Sum",
                "Bắc",
                "|Chè|60",
                "|Gạo|170",
                "Bắc Total||230",
                "Nam",
                "|Chè|30",
                "|Gạo|100",
                "Nam Total||130",
                "Trung",
                "|Chè|40",
                "Trung Total||40",
                "Grand Total||400",
            ],
        ),
        (
            "compact: one label column",
            PivotSpec {
                layout: PivotLayout::Compact,
                ..rows2()
            },
            &[
                "Row Labels|Sum",
                "Bắc|230",
                "Chè|60",
                "Gạo|170",
                "Nam|130",
                "Chè|30",
                "Gạo|100",
                "Trung|40",
                "Chè|40",
                "Grand Total|400",
            ],
        ),
        (
            "tabular, repeated labels and a blank row after each region",
            PivotSpec {
                fields: region_opts(opts(|o| {
                    o.repeat_labels = true;
                    o.blank_row = true;
                })),
                ..rows2()
            },
            &[
                "Region|Product|Sum",
                "Bắc|Chè|60",
                "Bắc|Gạo|170",
                "Bắc Total||230",
                "",
                "Nam|Chè|30",
                "Nam|Gạo|100",
                "Nam Total||130",
                "",
                "Trung|Chè|40",
                "Trung Total||40",
                "",
                "Grand Total||400",
            ],
        ),
        (
            "compact with columns: row / column label captions",
            PivotSpec {
                layout: PivotLayout::Compact,
                rows: vec![REGION],
                cols: vec![PRODUCT],
                values: vec![amount()],
                ..PivotSpec::default()
            },
            &[
                "Sum|Column Labels",
                "Row Labels|Chè|Gạo|Grand Total",
                "Bắc|60|170|230",
                "Nam|30|100|130",
                "Trung|40||40",
                "Grand Total|130|270|400",
            ],
        ),
    ];
    for (what, spec, expect) in &cases {
        assert_eq!(report(spec), *expect, "{what}");
    }
}

#[test]
fn compact_labels_are_indented() {
    let wb = created(&PivotSpec {
        layout: PivotLayout::Compact,
        ..rows2()
    });
    let ws = &wb.sheets[1];
    let indent = |a1: &str| {
        let c = ws.cell_a1(a1).unwrap();
        wb.styles
            .xf(c.style)
            .and_then(|x| x.alignment.as_ref())
            .and_then(|a| a.indent)
            .unwrap_or(0)
    };
    assert_eq!(text(ws, "A3"), "Chè");
    assert_eq!((indent("A2"), indent("A3")), (0, 1));
}

// ------------------------------------------------------------- 3. grouping

#[test]
fn date_grouping_years_and_months() {
    let mut wb = created(&PivotSpec {
        rows: vec![DATE],
        values: vec![amount()],
        ..PivotSpec::default()
    });
    let labels = PivotLabels::default();
    group_field(
        &mut wb,
        1,
        0,
        DATE,
        &GroupRequest::Dates {
            years: true,
            quarters: false,
            months: true,
            days: false,
        },
        &labels,
    )
    .unwrap();
    let cache = &wb.pivot_caches[0];
    assert_eq!(cache.fields.len(), 6, "a Years field is added");
    let years = &cache.fields[5];
    assert_eq!((years.name.as_str(), years.derived), ("Years", true));
    let g = cache.fields[DATE as usize].group.as_ref().unwrap();
    assert_eq!(g.par, Some(5));
    assert_eq!(g.range.as_ref().unwrap().group_by, PivotGroupBy::Months);
    // 2023-11-11 … 2024-03-25.
    assert_eq!(g.range.as_ref().unwrap().start, serial((2023, 11, 11)));
    let pt = &wb.sheets[1].pivots[0];
    assert_eq!(pt.rows, vec![5, DATE]);
    let spec = PivotSpec::of(pt);
    let lay = layout(cache, &spec, &labels).unwrap();
    assert_eq!(
        body(&lay),
        [
            "Years|Date|Sum",
            "2023|Nov|10",
            "|Dec|20",
            "2023 Total||30",
            "2024|Jan|180",
            "|Feb|90",
            "|Mar|100",
            "2024 Total||370",
            "Grand Total||400",
        ]
    );
    // Months alone merge the years; ungrouping restores the dates.
    group_field(
        &mut wb,
        1,
        0,
        DATE,
        &GroupRequest::Dates {
            years: false,
            quarters: false,
            months: true,
            days: false,
        },
        &labels,
    )
    .unwrap();
    assert_eq!(wb.pivot_caches[0].fields.len(), 5);
    let ws = &wb.sheets[1];
    let col: Vec<String> = (2..=7).map(|r| text(ws, &format!("A{r}"))).collect();
    assert_eq!(col, ["Jan", "Feb", "Mar", "Nov", "Dec", "Grand Total"]);
    assert_eq!(text(ws, "B2"), "180");
    group_field(&mut wb, 1, 0, DATE, &GroupRequest::None, &labels).unwrap();
    let ws = &wb.sheets[1];
    assert_eq!(text(ws, "A2"), serial((2023, 11, 11)).to_string());
    // Item labels keep the date format of the source column.
    let style = ws.cell_a1("A2").unwrap().style;
    assert_eq!(wb.styles.xf(style).map(|x| x.num_fmt_id), Some(14));
}

#[test]
fn quarter_grouping_and_numeric_ranges() {
    let labels = PivotLabels::default();
    let mut wb = created(&PivotSpec {
        rows: vec![DATE],
        values: vec![amount()],
        ..PivotSpec::default()
    });
    group_field(
        &mut wb,
        1,
        0,
        DATE,
        &GroupRequest::Dates {
            years: false,
            quarters: true,
            months: false,
            days: false,
        },
        &labels,
    )
    .unwrap();
    // Q1 = Jan–Mar 2024 (370), Q4 = Nov–Dec 2023 (30).
    let ws = &wb.sheets[1];
    assert_eq!(
        (text(ws, "A2"), text(ws, "B2")),
        ("Qtr1".into(), "370".into())
    );
    assert_eq!(
        (text(ws, "A3"), text(ws, "B3")),
        ("Qtr4".into(), "30".into())
    );
    // Amounts in ranges of 50: 0-49 → 10, 20, 30, 40; 50-100 → 50, 70, 80, 100.
    let mut wb = created(&PivotSpec {
        rows: vec![AMOUNT],
        values: vec![PivotDataField {
            field: QTY,
            function: PivotFunction::Count,
            name: Some("N".into()),
            ..PivotDataField::default()
        }],
        ..PivotSpec::default()
    });
    group_field(
        &mut wb,
        1,
        0,
        AMOUNT,
        &GroupRequest::Numbers {
            start: Some(0.0),
            end: Some(100.0),
            interval: 50.0,
        },
        &labels,
    )
    .unwrap();
    let ws = &wb.sheets[1];
    let rows: Vec<(String, String)> = (2..=4)
        .map(|r| (text(ws, &format!("A{r}")), text(ws, &format!("B{r}"))))
        .collect();
    assert_eq!(
        rows,
        [
            ("0-49".into(), "4".into()),
            ("50-100".into(), "4".into()),
            ("Grand Total".into(), "8".into())
        ]
    );
    // A refresh keeps the grouping.
    wb.sheets[0].set_cell(1, 3, Cell::new(CellValue::Number(5.0)));
    refresh_pivot(&mut wb, 1, 0, &labels).unwrap();
    let ws = &wb.sheets[1];
    assert_eq!(
        (text(ws, "A2"), text(ws, "B2")),
        ("0-49".into(), "5".into())
    );
    // Text cannot be grouped by range.
    assert!(group_field(
        &mut wb,
        1,
        0,
        REGION,
        &GroupRequest::Numbers {
            start: None,
            end: None,
            interval: 1.0
        },
        &labels
    )
    .is_err());
}

// ------------------------------------------------------------- 4. calculated fields

#[test]
fn calculated_field_uses_sums() {
    let labels = PivotLabels::default();
    let mut wb = created(&PivotSpec {
        rows: vec![REGION],
        values: vec![amount()],
        ..PivotSpec::default()
    });
    let f = set_calculated_field(&mut wb, 1, 0, None, "Price", "=Amount/Qty", &labels).unwrap();
    assert_eq!(f, 5);
    let cache = &wb.pivot_caches[0];
    assert_eq!(cache.fields[5].formula.as_deref(), Some("Amount/Qty"));
    // Bắc 230/9, Nam 130/9, Trung 40/2, total 400/20 (sums, not record averages).
    let lay = layout(cache, &PivotSpec::of(&wb.sheets[1].pivots[0]), &labels).unwrap();
    assert_eq!(
        body(&lay),
        [
            "Region|Sum|Sum of Price",
            "Bắc|230|25.5556",
            "Nam|130|14.4444",
            "Trung|40|20",
            "Grand Total|400|20",
        ]
    );
    // Rename + new formula; quoted names; then remove.
    set_calculated_field(
        &mut wb,
        1,
        0,
        Some(5),
        "Bonus",
        "'Amount'*0.1+IF(Qty>5,1,0)",
        &labels,
    )
    .unwrap();
    let ws = &wb.sheets[1];
    assert_eq!(text(ws, "C1"), "Sum of Bonus");
    assert_eq!(text(ws, "C2"), "24");
    assert!(set_calculated_field(&mut wb, 1, 0, None, "Bad", "Price*2", &labels).is_err());
    assert!(set_calculated_field(&mut wb, 1, 0, None, "Region", "Qty", &labels).is_err());
    remove_calculated_field(&mut wb, 1, 0, 5, &labels).unwrap();
    assert_eq!(wb.pivot_caches[0].fields.len(), 5);
    assert_eq!(wb.sheets[1].pivots[0].values.len(), 1);
    assert_eq!(text(&wb.sheets[1], "C1"), "");
}

// ------------------------------------------------------------- 5. show values as

#[test]
fn show_values_as_table() {
    let matrix = |show_as: PivotShowAs, base_field: u32, base_item: u32| PivotSpec {
        rows: vec![REGION],
        cols: vec![PRODUCT],
        values: vec![PivotDataField {
            show_as,
            base_field,
            base_item,
            ..amount()
        }],
        ..PivotSpec::default()
    };
    let by_region = |show_as: PivotShowAs, base_item: u32| PivotSpec {
        rows: vec![REGION],
        values: vec![PivotDataField {
            show_as,
            base_field: REGION,
            base_item,
            ..amount()
        }],
        ..PivotSpec::default()
    };
    let nested = |show_as: PivotShowAs| PivotSpec {
        values: vec![PivotDataField {
            show_as,
            base_field: REGION,
            ..amount()
        }],
        ..rows2()
    };
    let cases: Vec<(&str, PivotSpec, Vec<&str>)> = vec![
        (
            "% of grand total: 60/400, 170/400, 230/400 …",
            matrix(PivotShowAs::PercentOfTotal, 0, 0),
            vec![
                "Sum|Product",
                "Region|Chè|Gạo|Grand Total",
                "Bắc|0.15|0.425|0.575",
                "Nam|0.075|0.25|0.325",
                "Trung|0.1||0.1",
                "Grand Total|0.325|0.675|1",
            ],
        ),
        (
            "% of row total: 60/230, 170/230 …",
            matrix(PivotShowAs::PercentOfRow, 0, 0),
            vec![
                "Sum|Product",
                "Region|Chè|Gạo|Grand Total",
                "Bắc|0.2609|0.7391|1",
                "Nam|0.2308|0.7692|1",
                "Trung|1||1",
                "Grand Total|0.325|0.675|1",
            ],
        ),
        (
            "% of column total: 60/130, 170/270 …",
            matrix(PivotShowAs::PercentOfCol, 0, 0),
            vec![
                "Sum|Product",
                "Region|Chè|Gạo|Grand Total",
                "Bắc|0.4615|0.6296|0.575",
                "Nam|0.2308|0.3704|0.325",
                "Trung|0.3077||0.1",
                "Grand Total|1|1|1",
            ],
        ),
        (
            "index: v·400/(row·col), e.g. 60·400/(230·130) = 0.8027",
            matrix(PivotShowAs::Index, 0, 0),
            vec![
                "Sum|Product",
                "Region|Chè|Gạo|Grand Total",
                "Bắc|0.8027|1.095|1",
                "Nam|0.7101|1.1396|1",
                "Trung|3.0769||1",
                "Grand Total|1|1|1",
            ],
        ),
        (
            "difference from Bắc: 130 − 230, 40 − 230",
            by_region(PivotShowAs::Difference, 0),
            vec!["Region|Sum", "Bắc", "Nam|-100", "Trung|-190", "Grand Total"],
        ),
        (
            "difference from the previous item",
            by_region(PivotShowAs::Difference, PIVOT_BASE_PREVIOUS),
            vec!["Region|Sum", "Bắc", "Nam|-100", "Trung|-90", "Grand Total"],
        ),
        (
            "% of the next item: 230/130, 130/40",
            by_region(PivotShowAs::Percent, PIVOT_BASE_NEXT),
            vec![
                "Region|Sum",
                "Bắc|1.7692",
                "Nam|3.25",
                "Trung",
                "Grand Total",
            ],
        ),
        (
            "% difference from the previous item: (130 − 230)/230",
            by_region(PivotShowAs::PercentDiff, PIVOT_BASE_PREVIOUS),
            vec![
                "Region|Sum",
                "Bắc",
                "Nam|-0.4348",
                "Trung|-0.6923",
                "Grand Total",
            ],
        ),
        (
            "running total in Region",
            by_region(PivotShowAs::RunTotal, 0),
            vec![
                "Region|Sum",
                "Bắc|230",
                "Nam|360",
                "Trung|400",
                "Grand Total",
            ],
        ),
        (
            "% running total in Region",
            by_region(PivotShowAs::PercentOfRunningTotal, 0),
            vec![
                "Region|Sum",
                "Bắc|0.575",
                "Nam|0.9",
                "Trung|1",
                "Grand Total",
            ],
        ),
        (
            "rank largest to smallest",
            by_region(PivotShowAs::RankDescending, 0),
            vec!["Region|Sum", "Bắc|1", "Nam|2", "Trung|3", "Grand Total"],
        ),
        (
            "rank smallest to largest",
            by_region(PivotShowAs::RankAscending, 0),
            vec!["Region|Sum", "Bắc|3", "Nam|2", "Trung|1", "Grand Total"],
        ),
        (
            "% of parent row: 60/230, 230/400",
            nested(PivotShowAs::PercentOfParentRow),
            vec![
                "Region|Product|Sum",
                "Bắc|Chè|0.2609",
                "|Gạo|0.7391",
                "Bắc Total||0.575",
                "Nam|Chè|0.2308",
                "|Gạo|0.7692",
                "Nam Total||0.325",
                "Trung|Chè|1",
                "Trung Total||0.1",
                "Grand Total||1",
            ],
        ),
        (
            "% of parent (base Region): the region line is 100 %, the total blank",
            nested(PivotShowAs::PercentOfParent),
            vec![
                "Region|Product|Sum",
                "Bắc|Chè|0.2609",
                "|Gạo|0.7391",
                "Bắc Total||1",
                "Nam|Chè|0.2308",
                "|Gạo|0.7692",
                "Nam Total||1",
                "Trung|Chè|1",
                "Trung Total||1",
                "Grand Total",
            ],
        ),
    ];
    for (what, spec, expect) in &cases {
        assert_eq!(report(spec), *expect, "{what}");
    }
}

#[test]
fn percentages_get_a_percent_format() {
    let wb = created(&PivotSpec {
        rows: vec![REGION],
        values: vec![PivotDataField {
            show_as: PivotShowAs::PercentOfTotal,
            ..amount()
        }],
        ..PivotSpec::default()
    });
    let ws = &wb.sheets[1];
    let fmt = |a1: &str| {
        wb.styles
            .xf(ws.cell_a1(a1).unwrap().style)
            .map(|x| x.num_fmt_id)
    };
    assert_eq!(fmt("B2"), Some(10));
    // An explicit format wins.
    let mut wb = created(&PivotSpec {
        rows: vec![REGION],
        values: vec![PivotDataField {
            num_fmt_id: Some(4),
            ..amount()
        }],
        ..PivotSpec::default()
    });
    assert_eq!(
        wb.styles
            .xf(wb.sheets[1].cell_a1("B2").unwrap().style)
            .map(|x| x.num_fmt_id),
        Some(4)
    );
    wb.sheets[1].pivots[0].values[0].num_fmt_id = None;
    assert_eq!(
        value_format(&wb.pivot_caches[0], &wb.sheets[1].pivots[0].values[0]),
        0
    );
}

// ------------------------------------------------------------- 6. sorting and filters

#[test]
fn sorting_table() {
    let base = || PivotSpec {
        rows: vec![REGION],
        values: vec![amount()],
        ..PivotSpec::default()
    };
    let cases: [(&str, PivotFieldOptions, &[&str]); 4] = [
        (
            "descending by label",
            opts(|o| o.sort = PivotSort::Descending),
            &[
                "Region|Sum",
                "Trung|40",
                "Nam|130",
                "Bắc|230",
                "Grand Total|400",
            ],
        ),
        (
            "ascending by label",
            opts(|o| o.sort = PivotSort::Ascending),
            &[
                "Region|Sum",
                "Bắc|230",
                "Nam|130",
                "Trung|40",
                "Grand Total|400",
            ],
        ),
        (
            "ascending by Sum",
            opts(|o| {
                o.sort = PivotSort::Ascending;
                o.sort_by = Some(0);
            }),
            &[
                "Region|Sum",
                "Trung|40",
                "Nam|130",
                "Bắc|230",
                "Grand Total|400",
            ],
        ),
        (
            "descending by Sum",
            opts(|o| {
                o.sort = PivotSort::Descending;
                o.sort_by = Some(0);
            }),
            &[
                "Region|Sum",
                "Bắc|230",
                "Nam|130",
                "Trung|40",
                "Grand Total|400",
            ],
        ),
    ];
    for (what, o, expect) in &cases {
        let spec = PivotSpec {
            fields: region_opts(o.clone()),
            ..base()
        };
        assert_eq!(report(&spec), *expect, "{what}");
    }
    // Inner items sort within their parent: products by Sum, descending.
    let spec = PivotSpec {
        fields: vec![
            PivotFieldOptions::default(),
            opts(|o| {
                o.sort = PivotSort::Descending;
                o.sort_by = Some(0);
            }),
        ],
        ..rows2()
    };
    assert_eq!(&report(&spec)[1..3], ["Bắc|Gạo|170", "|Chè|60"]);
}

#[test]
fn filters_table() {
    let filter =
        |kind: PivotFilterType, v1: &str, v2: &str, count: f64, top: bool| PivotFieldFilter {
            field: REGION,
            kind,
            measure: 0,
            value1: v1.into(),
            value2: v2.into(),
            top,
            count,
        };
    let base = |f: PivotFieldFilter| PivotSpec {
        rows: vec![REGION],
        values: vec![amount()],
        field_filters: vec![f],
        ..PivotSpec::default()
    };
    let cases: [(&str, PivotFieldFilter, &[&str]); 9] = [
        (
            "top 2 by Sum (grand total of the visible items)",
            filter(PivotFilterType::Count, "", "", 2.0, true),
            &["Region|Sum", "Bắc|230", "Nam|130", "Grand Total|360"],
        ),
        (
            "bottom 1",
            filter(PivotFilterType::Count, "", "", 1.0, false),
            &["Region|Sum", "Trung|40", "Grand Total|40"],
        ),
        (
            "top 50 %: Bắc alone reaches 200 of 400",
            filter(PivotFilterType::Percent, "", "", 50.0, true),
            &["Region|Sum", "Bắc|230", "Grand Total|230"],
        ),
        (
            "top items summing to 300",
            filter(PivotFilterType::Sum, "", "", 300.0, true),
            &["Region|Sum", "Bắc|230", "Nam|130", "Grand Total|360"],
        ),
        (
            "label begins with \"n\" (case-insensitive)",
            filter(PivotFilterType::CaptionBeginsWith, "n", "", 0.0, true),
            &["Region|Sum", "Nam|130", "Grand Total|130"],
        ),
        (
            "label does not equal Trung",
            filter(PivotFilterType::CaptionNotEqual, "trung", "", 0.0, true),
            &["Region|Sum", "Bắc|230", "Nam|130", "Grand Total|360"],
        ),
        (
            "label contains \"a\"",
            filter(PivotFilterType::CaptionContains, "a", "", 0.0, true),
            &["Region|Sum", "Nam|130", "Grand Total|130"],
        ),
        (
            "value greater than 100",
            filter(PivotFilterType::ValueGreaterThan, "100", "", 0.0, true),
            &["Region|Sum", "Bắc|230", "Nam|130", "Grand Total|360"],
        ),
        (
            "value between 30 and 150",
            filter(PivotFilterType::ValueBetween, "30", "150", 0.0, true),
            &["Region|Sum", "Nam|130", "Trung|40", "Grand Total|170"],
        ),
    ];
    for (what, f, expect) in &cases {
        assert_eq!(report(&base(f.clone())), *expect, "{what}");
    }
    // Top 1 product per region: Gạo 170, Gạo 100, Chè 40; subtotals follow.
    let spec = PivotSpec {
        field_filters: vec![PivotFieldFilter {
            field: PRODUCT,
            ..filter(PivotFilterType::Count, "", "", 1.0, true)
        }],
        ..rows2()
    };
    assert_eq!(
        report(&spec),
        [
            "Region|Product|Sum",
            "Bắc|Gạo|170",
            "Bắc Total||170",
            "Nam|Gạo|100",
            "Nam Total||100",
            "Trung|Chè|40",
            "Trung Total||40",
            "Grand Total||310",
        ]
    );
    // Hidden items (item/@h) are left out of totals too.
    let spec = PivotSpec {
        rows: vec![REGION],
        values: vec![amount()],
        fields: region_opts(opts(|o| o.hidden = vec![CellValue::Text("nam".into())])),
        ..PivotSpec::default()
    };
    assert_eq!(
        report(&spec),
        ["Region|Sum", "Bắc|230", "Trung|40", "Grand Total|270"]
    );
}

// ------------------------------------------------------------- 7. delete, move, source, refresh all, style

#[test]
fn delete_move_and_change_source() {
    let labels = PivotLabels::default();
    let mut wb = created(&PivotSpec {
        rows: vec![REGION],
        values: vec![amount()],
        ..PivotSpec::default()
    });
    // Move to Report!D5.
    let i = move_pivot(&mut wb, 1, 0, 1, CellRef::new(4, 3), &labels).unwrap();
    let ws = &wb.sheets[1];
    assert!(ws.cell_a1("A1").is_none());
    assert_eq!(text(ws, "D5"), "Region");
    assert_eq!(text(ws, "E6"), "230");
    assert_eq!(ws.pivots[i].location.to_string(), "D5:E9");
    // Onto its own source: refused.
    assert!(move_pivot(&mut wb, 1, i, 0, CellRef::new(1, 1), &labels).is_err());
    // To another sheet.
    wb.sheets.push(Worksheet::new("Other"));
    let j = move_pivot(&mut wb, 1, i, 2, CellRef::new(0, 0), &labels).unwrap();
    assert_eq!(wb.sheets[1].pivots.len(), 0);
    assert!(wb.sheets[1].cell_a1("D5").is_none());
    assert_eq!(text(&wb.sheets[2], "B2"), "230");
    // Change the source to the first five records only: Bắc 220, Nam 110.
    change_source(
        &mut wb,
        2,
        j,
        0,
        CellRange::parse("A1:E6").unwrap(),
        &labels,
    )
    .unwrap();
    let ws = &wb.sheets[2];
    assert_eq!(wb.pivot_caches[0].source_ref.as_deref(), Some("A1:E6"));
    assert_eq!(
        (text(ws, "B2"), text(ws, "B3"), text(ws, "A4")),
        ("220".into(), "110".into(), "Grand Total".into())
    );
    assert!(ws.cell_a1("A5").is_none(), "the old Trung row is cleared");
    // Refresh all after an edit.
    wb.sheets[0].set_cell(1, 3, Cell::new(CellValue::Number(0.0)));
    assert_eq!(refresh_all(&mut wb, &labels).unwrap(), 1);
    assert_eq!(text(&wb.sheets[2], "B2"), "120");
    // Delete: cells and cache go.
    delete_pivot(&mut wb, 2, j).unwrap();
    assert_eq!(wb.sheets[2].pivots.len(), 0);
    assert!(wb.sheets[2].cells.is_empty());
    assert_eq!(wb.pivot_caches.len(), 0);
}

#[test]
fn pivot_style_formats_headers_and_totals() {
    let mut wb = created(&rows2());
    let fill = |wb: &Workbook, a1: &str| {
        let ws = &wb.sheets[1];
        let xf = wb.styles.xf(ws.cell_a1(a1).unwrap().style).unwrap();
        wb.styles.fills.get(xf.fill_id as usize).cloned()
    };
    let bold = |wb: &Workbook, a1: &str| {
        let ws = &wb.sheets[1];
        let xf = wb.styles.xf(ws.cell_a1(a1).unwrap().style).unwrap();
        wb.styles
            .fonts
            .get(xf.font_id as usize)
            .is_some_and(|f| f.bold)
    };
    // Header row filled, subtotal and grand total rows bold, data plain.
    assert_ne!(fill(&wb, "A1"), fill(&wb, "B2"));
    assert!(bold(&wb, "A4"), "Bắc Total");
    assert!(bold(&wb, "C10"), "grand total");
    assert!(!bold(&wb, "C2"));
    // A medium style fills the header with its colour and white text; Medium15 bands
    // rows with two tints (as measured on the reference).
    let mut spec = PivotSpec::of(&wb.sheets[1].pivots[0]);
    spec.style = Some(PivotStyleInfo {
        name: "PivotStyleMedium15".into(),
        show_row_stripes: true,
        ..default_style()
    });
    update_pivot(&mut wb, 1, 0, &spec, &PivotLabels::default()).unwrap();
    let ws = &wb.sheets[1];
    let xf = wb.styles.xf(ws.cell_a1("A1").unwrap().style).unwrap();
    let font = &wb.styles.fonts[xf.font_id as usize];
    assert_eq!(
        font.color.as_ref().and_then(|c| c.rgb.clone()).as_deref(),
        Some("FFFFFFFF")
    );
    // Banded rows: the second data line (A3) differs from the first (A2).
    assert_ne!(fill(&wb, "B2"), fill(&wb, "B3"));
}

/// Report cells as the reference writes them: without the formatting of the style.
fn bare(wb: &mut Workbook) {
    for cell in wb.sheets[1].cells.values_mut() {
        cell.style = 0;
    }
}

// source: ECMA-376 Part 1, §18.10.1 pivotTableStyleInfo; looks measured black-box
#[test]
fn a_report_read_from_a_file_looks_like_one_made_here() {
    for layout in [
        PivotLayout::Compact,
        PivotLayout::Outline,
        PivotLayout::Tabular,
    ] {
        for name in ["PivotStyleLight16", "PivotStyleMedium15", "PivotStyleDark2"] {
            let mut wb = sales();
            let spec = PivotSpec {
                rows: vec![0, 1],
                values: vec![
                    sum_of(2, PivotFunction::Sum),
                    sum_of(2, PivotFunction::Count),
                ],
                layout,
                style: Some(PivotStyleInfo {
                    name: name.into(),
                    show_row_stripes: true,
                    ..default_style()
                }),
                ..PivotSpec::default()
            };
            let i = pivot_on(&mut wb, &spec);
            let area = wb.sheets[1].pivots[i].location;
            let look = |wb: &Workbook, r: u32, c: u32| {
                let cell = wb.sheets[1].cell(r, c).cloned().unwrap_or_default();
                let xf = wb.styles.xf(cell.style).unwrap().clone();
                (
                    crate::color::cell_fill_rgb(wb, &cell).map(crate::color::hex),
                    wb.styles.fonts[xf.font_id as usize].bold,
                )
            };
            let places: Vec<CellRef> = (area.first.row..=area.last.row)
                .flat_map(|r| (area.first.col..=area.last.col).map(move |c| CellRef::new(r, c)))
                .collect();
            let made: Vec<_> = places.iter().map(|at| look(&wb, at.row, at.col)).collect();
            bare(&mut wb);
            // Whole, and from the middle on: the bands stay where they are.
            for from in [0, area.first.row + 3, area.first.row + 4] {
                let seen = style::looks(&wb, 1, &(from..100), &(0..50));
                for (at, want) in places.iter().zip(&made) {
                    let l = seen.iter().find(|l| (l.0, l.1) == (at.row, at.col));
                    let got = l.map(|l| (l.2.fill.clone(), l.2.bold)).unwrap_or_default();
                    if at.row >= from {
                        assert_eq!(&got, want, "{layout:?} {name} {at:?} from {from}");
                    } else {
                        assert!(l.is_none());
                    }
                }
            }
            // No style, no look; lines that do not fit the report neither.
            wb.sheets[1].pivots[i].row_items.pop();
            assert_eq!(style::looks(&wb, 1, &(0..100), &(0..50)).len(), 0);
        }
    }
}

// source: ECMA-376 Part 1, §18.8.40 tableStyle, §18.18.83; own_style.txt measured black-box
#[test]
fn a_style_of_the_workbook_is_drawn_over_the_report() {
    use crate::table_style::Look;
    use bo_model::sheet::{
        Dxf, Fill, PatternFill, SheetColor, TableStyleElementParts, TableStyleParts,
    };
    let mut wb = Workbook::new();
    wb.sheets = vec![Worksheet::new("Data"), Worksheet::new("Pivot")];
    let ws = &mut wb.sheets[0];
    let put = |ws: &mut Worksheet, r: u32, c: u32, v: CellValue| {
        ws.cells.insert((r, c), Cell::new(v));
    };
    for (c, h) in ["A", "B", "C", "D", "E", "P", "N"].iter().enumerate() {
        put(ws, 0, c as u32, CellValue::Text((*h).into()));
    }
    for i in 0..32_u32 {
        for (c, name) in ["a", "b", "c", "d", "e"].iter().enumerate() {
            let n = (i >> (4 - c)) % 2 + 1;
            put(ws, i + 1, c as u32, CellValue::Text(format!("{name}{n}")));
        }
        put(ws, i + 1, 5, CellValue::Text("p".into()));
        put(ws, i + 1, 6, CellValue::Number(f64::from(i + 1)));
    }
    let mut kinds: Vec<(u32, &str)> = vec![
        (0, "wholeTable"),
        (1, "headerRow"),
        (2, "totalRow"),
        (3, "firstColumn"),
        (4, "lastColumn"),
        (5, "firstRowStripe"),
        (6, "secondRowStripe"),
        (7, "firstColumnStripe"),
        (8, "secondColumnStripe"),
        (9, "firstHeaderCell"),
        (19, "blankRow"),
        (26, "pageFieldLabels"),
        (27, "pageFieldValues"),
    ];
    kinds.extend((13..).zip(style::COLUMN_TOTALS));
    kinds.extend((16..).zip(style::ROW_TOTALS));
    kinds.extend((20..).zip(style::COLUMN_HEADS));
    kinds.extend((23..).zip(style::ROW_HEADS));
    let element = |(id, kind): &(u32, &str)| TableStyleElementParts {
        kind: (*kind).to_owned(),
        size: 1,
        dxf: Some(Dxf {
            fill: Some(Fill::Pattern(PatternFill {
                bg: Some(SheetColor {
                    rgb: Some(format!("FF0000{id:02X}")),
                    ..SheetColor::default()
                }),
                ..PatternFill::default()
            })),
            ..Dxf::default()
        }),
    };
    let mut fields = vec![PivotFieldOptions::default(); 7];
    fields[0].blank_row = true;
    let i = create_pivot(
        &mut wb,
        0,
        CellRange::parse("A1:G33").unwrap(),
        1,
        CellRef::new(0, 0),
        &PivotSpec {
            rows: vec![0, 1, 2],
            cols: vec![3, 4],
            filters: vec![PivotFilter {
                field: 5,
                ..PivotFilter::default()
            }],
            values: vec![sum_of(6, PivotFunction::Sum)],
            fields,
            layout: PivotLayout::Compact,
            style: Some(PivotStyleInfo {
                name: "Của tôi".into(),
                show_row_stripes: true,
                show_col_stripes: true,
                show_last_column: true,
                ..default_style()
            }),
            ..PivotSpec::default()
        },
        &PivotLabels::default(),
    )
    .unwrap();
    let mut seen = 0;
    let measured = include_str!("own_style.txt").lines();
    for line in measured.filter(|l| !l.starts_with('#')) {
        let (form, line) = line.split_once(' ').unwrap();
        let (what, cells) = line.split_once(' ').unwrap();
        let (layout, area) = match form {
            "compact" => (PivotLayout::Compact, "A3:H22"),
            "tabular" => (PivotLayout::Tabular, "A3:J22"),
            _ => (PivotLayout::Outline, "A3:J22"),
        };
        if wb.sheets[1].pivots[i].layout != layout {
            wb.sheets[1].pivots[i].layout = layout;
            refresh_pivot(&mut wb, 1, i, &PivotLabels::default()).unwrap();
        }
        assert_eq!(wb.sheets[1].pivots[i].location.to_string(), area);
        let of = |k: &&(u32, &str)| what == "all" || k.0.to_string() == what;
        wb.styles.table_styles = vec![TableStyleParts {
            name: "của Tôi".into(),
            pivot: true,
            pivot_only: true,
            elements: kinds.iter().filter(of).map(element).collect(),
        }];
        assert!(!wb.styles.table_styles[0].elements.is_empty(), "{what}");
        let looks = style::looks(&wb, 1, &(0..100), &(0..50));
        for (r, row) in cells.split(" / ").enumerate() {
            let row: Vec<String> = if what == "all" {
                row.split(' ').map(str::to_owned).collect()
            } else {
                row.chars().map(String::from).collect()
            };
            for (c, want) in row.iter().enumerate() {
                let at = |l: &&(u32, u32, Look)| (l.0, l.1) == (r as u32, c as u32);
                let got = looks.iter().find(at).and_then(|l| l.2.fill.clone());
                let got = got.map_or(".".to_owned(), |f| {
                    if what == "all" {
                        u32::from_str_radix(&f, 16).unwrap().to_string()
                    } else {
                        "#".to_owned()
                    }
                });
                assert_eq!(&got, want, "{form}, element {what}, line {r}, column {c}");
                seen += 1;
            }
        }
    }
    assert_eq!(seen, 26 * 22 * (8 + 10 + 10));
    // Nothing of it is in the cells: another program draws the style itself.
    refresh_pivot(&mut wb, 1, i, &PivotLabels::default()).unwrap();
    assert!(wb.sheets[1]
        .cells
        .values()
        .all(|c| { crate::color::cell_fill_rgb(&wb, c).is_none() }));
}

// source: black-box measurement of the 84 built-in styles
#[test]
fn total_columns_follow_the_style() {
    let look = |name: &str| {
        let mut wb = sales();
        let spec = PivotSpec {
            rows: vec![0],
            cols: vec![1],
            values: vec![sum_of(2, PivotFunction::Sum)],
            style: Some(PivotStyleInfo {
                name: name.into(),
                ..default_style()
            }),
            ..PivotSpec::default()
        };
        let i = pivot_on(&mut wb, &spec);
        // The column of B stands for a subtotal.
        wb.sheets[1].pivots[i].col_items[1].kind = "default".into();
        let l = style::looks(&wb, 1, &(0..100), &(0..50));
        let at = |c: u32| {
            let row = wb.sheets[1].pivots[i].location.first.row + 2;
            let x = l.iter().find(|l| (l.0, l.1) == (row, c)).map(|l| &l.2);
            x.map(|x| (x.fill.clone(), x.bold)).unwrap_or_default()
        };
        (at(2), at(3))
    };
    let fill = |s: &str| (Some(s.to_owned()), false);
    let none = (None, false);
    assert_eq!(look("PivotStyleLight16"), (fill("D9D9D9"), none.clone()));
    assert_eq!(look("PivotStyleMedium9"), ((None, true), none.clone()));
    assert_eq!(look("PivotStyleLight2"), (none.clone(), none));
}

// ------------------------------------------- calculated items, manual groups

fn pivot_on(wb: &mut Workbook, spec: &PivotSpec) -> usize {
    create_pivot(
        wb,
        0,
        src(),
        1,
        CellRef::new(2, 0),
        spec,
        &PivotLabels::default(),
    )
    .unwrap()
}

// source: ECMA-376 Part 1, §18.10.1.8 calculatedItem (formula over the items of the field)
#[test]
fn calculated_items_rows_and_columns() {
    let mut wb = sales();
    let spec = PivotSpec {
        rows: vec![0],
        values: vec![sum_of(2, PivotFunction::Sum)],
        ..PivotSpec::default()
    };
    let i = pivot_on(&mut wb, &spec);
    let l = PivotLabels::default();
    assert!(set_calculated_item(&mut wb, 1, i, 0, None, "BN", "=X+1", &l).is_err());
    assert!(set_calculated_item(&mut wb, 1, i, 0, None, "Nam", "='Bắc'", &l).is_err());
    set_calculated_item(&mut wb, 1, i, 0, None, "BN", "='Bắc'+Nam", &l).unwrap();
    let ws = &wb.sheets[1];
    // Bắc 20, Nam 6, Trung 2, BN = 20 + 6; the grand total includes it.
    assert_eq!((text(ws, "A7"), text(ws, "B7")), ("BN".into(), "26".into()));
    assert_eq!(
        (text(ws, "A8"), text(ws, "B8")),
        ("Grand Total".into(), "54".into())
    );
    assert_eq!(wb.pivot_caches[0].calculated_items.len(), 1);
    // Rename + new formula, then survive a refresh.
    set_calculated_item(&mut wb, 1, i, 0, Some("BN"), "Hai miền", "Bắc*2", &l).unwrap();
    refresh_pivot(&mut wb, 1, i, &l).unwrap();
    let ws = &wb.sheets[1];
    assert_eq!(
        (text(ws, "A7"), text(ws, "B7")),
        ("Hai miền".into(), "40".into())
    );
    // On the column axis: per row item, the calculated column.
    let spec = PivotSpec {
        rows: vec![1],
        cols: vec![0],
        values: vec![sum_of(2, PivotFunction::Sum)],
        ..PivotSpec::default()
    };
    update_pivot(&mut wb, 1, i, &spec, &l).unwrap();
    let ws = &wb.sheets[1];
    // Columns: Bắc, Nam, Trung, Hai miền, Grand Total; A: Bắc 13 → 26, B: Bắc 7 → 14.
    assert_eq!(text(ws, "E4"), "Hai miền");
    assert_eq!((text(ws, "A5"), text(ws, "E5")), ("A".into(), "26".into()));
    assert_eq!((text(ws, "A6"), text(ws, "E6")), ("B".into(), "14".into()));
    remove_calculated_item(&mut wb, 1, i, 0, "Hai miền", &l).unwrap();
    assert_eq!(wb.pivot_caches[0].calculated_items.len(), 0);
    assert_eq!(text(&wb.sheets[1], "E4"), "Grand Total");
}

// source: ECMA-376 Part 1, §18.10.1.26 discretePr, §18.10.1.27 fieldGroup (base / par)
#[test]
fn manual_groups_and_ungroup() {
    let mut wb = sales();
    let spec = PivotSpec {
        rows: vec![0],
        values: vec![sum_of(2, PivotFunction::Sum)],
        ..PivotSpec::default()
    };
    let i = pivot_on(&mut wb, &spec);
    let l = PivotLabels {
        group: "Nhóm {n}".into(),
        ..PivotLabels::default()
    };
    // Items: Bắc (0), Nam (1), Trung (2) → group Bắc + Trung.
    let g = group_items(&mut wb, 1, i, 0, &[0, 2], &l).unwrap();
    assert_eq!(g, 3);
    let f = &wb.pivot_caches[0].fields[3];
    assert!(f.derived);
    assert_eq!(f.name, "Vùng2");
    let grp = f.group.as_ref().unwrap();
    assert_eq!((grp.base, grp.discrete.clone()), (Some(0), vec![0, 1, 0]));
    assert_eq!(
        grp.items,
        vec![
            CellValue::Text("Nhóm 1".into()),
            CellValue::Text("Nam".into())
        ]
    );
    assert_eq!(
        wb.pivot_caches[0].fields[0]
            .group
            .as_ref()
            .and_then(|g| g.par),
        Some(3)
    );
    let ws = &wb.sheets[1];
    assert_eq!(ws.pivots[i].rows, vec![3, 0]);
    // Tabular: Nhóm 1 / Bắc 20, Trung 2, "Nhóm 1 Total" 22; Nam / Nam 6, total; grand.
    assert_eq!(
        (text(ws, "A4"), text(ws, "B4"), text(ws, "C4")),
        ("Nhóm 1".into(), "Bắc".into(), "20".into())
    );
    assert_eq!(
        (text(ws, "B5"), text(ws, "C5")),
        ("Trung".into(), "2".into())
    );
    assert_eq!(
        (text(ws, "A6"), text(ws, "C6")),
        ("Nhóm 1 Total".into(), "22".into())
    );
    // Group the remaining item through the grouping field: two groups.
    group_items(&mut wb, 1, i, 3, &[1], &l).unwrap();
    let grp = wb.pivot_caches[0].fields[3].group.clone().unwrap();
    assert_eq!(grp.items.len(), 2);
    assert_eq!(grp.items[1], CellValue::Text("Nhóm 2".into()));
    // Ungroup both groups: the grouping field goes away.
    ungroup_items(&mut wb, 1, i, 3, &[0, 1], &l).unwrap();
    assert_eq!(wb.pivot_caches[0].fields.len(), 3);
    assert_eq!(wb.pivot_caches[0].fields[0].group, None);
    assert_eq!(wb.sheets[1].pivots[i].rows, vec![0]);
    assert_eq!(text(&wb.sheets[1], "A4"), "Bắc");
    // A field with calculated items cannot be grouped.
    set_calculated_item(&mut wb, 1, i, 0, None, "X", "Bắc", &l).unwrap();
    assert!(group_items(&mut wb, 1, i, 0, &[0, 1], &l).is_err());
}

/// `discretePr` lists groups by item position: a refresh that adds an item between the
/// members must not move them.
#[test]
fn manual_groups_keep_their_members_on_refresh() {
    let mut wb = sales();
    let spec = PivotSpec {
        rows: vec![0],
        values: vec![sum_of(2, PivotFunction::Sum)],
        ..PivotSpec::default()
    };
    let i = pivot_on(&mut wb, &spec);
    let l = PivotLabels::default();
    group_items(&mut wb, 1, i, 0, &[1, 2], &l).unwrap();
    let total = |wb: &Workbook, label: &str| {
        let ws = &wb.sheets[1];
        (3..12).find_map(|r| {
            let at = format!("A{r}");
            (text(ws, &at) == label).then(|| text(ws, &format!("C{r}")))
        })
    };
    // Nam 6 + Trung 2.
    assert_eq!(total(&wb, "Group1 Total").as_deref(), Some("8"));
    // One record of Bắc becomes "Đông", which sorts between Bắc and Nam.
    let r = (1..20)
        .find(|r| text(&wb.sheets[0], &format!("A{}", r + 1)) == "Bắc")
        .unwrap();
    wb.sheets[0].set_cell(r, 0, Cell::new(CellValue::Text("Đông".into())));
    refresh_pivot(&mut wb, 1, i, &l).unwrap();
    assert_eq!(total(&wb, "Group1 Total").as_deref(), Some("8"));
    assert!(total(&wb, "Đông Total").is_some());
}

// -------------------------------------------------------------- date filters

fn dated() -> Workbook {
    let mut wb = Workbook::new();
    let ws = &mut wb.sheets[0];
    ws.set_cell(0, 0, Cell::new(CellValue::Text("Ngày".into())));
    ws.set_cell(0, 1, Cell::new(CellValue::Text("Tiền".into())));
    // 2024-01-15, 2024-02-10, 2024-02-25, 2024-03-05, 2025-01-20 (§18.17.4.1 serials).
    for (i, (d, v)) in [
        (45306.0, 1.0),
        (45332.0, 2.0),
        (45347.0, 4.0),
        (45356.0, 8.0),
        (45677.0, 16.0),
    ]
    .iter()
    .enumerate()
    {
        let r = i as u32 + 1;
        ws.set_cell(r, 0, Cell::new(CellValue::Number(*d)));
        ws.set_cell(r, 1, Cell::new(CellValue::Number(*v)));
    }
    wb.sheets.push(Worksheet::new("Pivot"));
    wb
}

fn date_filter(kind: PivotFilterType, a: &str, b: &str) -> PivotFieldFilter {
    PivotFieldFilter {
        field: 0,
        kind,
        value1: a.into(),
        value2: b.into(),
        ..PivotFieldFilter::default()
    }
}

/// Grand total of the report with one date filter (today = 2024-02-20).
fn filtered_total(kind: PivotFilterType, a: &str, b: &str) -> String {
    let mut wb = dated();
    let labels = PivotLabels {
        today: Some(45342.0),
        ..PivotLabels::default()
    };
    let spec = PivotSpec {
        rows: vec![0],
        values: vec![sum_of(1, PivotFunction::Sum)],
        field_filters: vec![date_filter(kind, a, b)],
        ..PivotSpec::default()
    };
    let r = CellRange::parse("A1:B6").unwrap();
    create_pivot(&mut wb, 0, r, 1, CellRef::new(0, 0), &spec, &labels).unwrap();
    let ws = &wb.sheets[1];
    let last = ws.pivots[0].location.last;
    ws.cell(last.row, last.col)
        .map(|c| value_text(&c.value))
        .unwrap_or_default()
}

// source: ECMA-376 Part 1, §18.18.60 ST_PivotFilterType (date filters)
#[test]
fn date_filters() {
    use PivotFilterType as T;
    assert_eq!(filtered_total(T::DateBetween, "45306", "45340"), "3");
    assert_eq!(
        filtered_total(T::DateBetween, "2024-01-15", "2024-02-28"),
        "7"
    );
    assert_eq!(filtered_total(T::DateNotBetween, "45306", "45340"), "28");
    assert_eq!(filtered_total(T::DateEqual, "45332", ""), "2");
    assert_eq!(filtered_total(T::DateOlderThan, "45332", ""), "1");
    assert_eq!(filtered_total(T::DateNewerThanOrEqual, "45356", ""), "24");
    // Relative to 2024-02-20 (a Tuesday; the week starts on Sunday 02-18).
    assert_eq!(filtered_total(T::ThisMonth, "", ""), "6");
    assert_eq!(filtered_total(T::LastMonth, "", ""), "1");
    assert_eq!(filtered_total(T::NextMonth, "", ""), "8");
    assert_eq!(filtered_total(T::ThisYear, "", ""), "15");
    assert_eq!(filtered_total(T::NextYear, "", ""), "16");
    assert_eq!(filtered_total(T::YearToDate, "", ""), "3");
    assert_eq!(filtered_total(T::ThisQuarter, "", ""), "15");
    assert_eq!(filtered_total(T::NextWeek, "", ""), "4");
    // Any year.
    assert_eq!(filtered_total(T::Q1, "", ""), "31");
    assert_eq!(filtered_total(T::M1, "", ""), "17");
    assert_eq!(filtered_total(T::M2, "", ""), "6");
    assert!(T::ThisMonth.is_relative_date() && !T::Q1.is_relative_date());
    assert!(T::DateBetween.is_fixed_date() && T::M12.is_date() && !T::ValueBetween.is_date());
    assert_eq!(T::parse("yearToDate"), Some(T::YearToDate));
}

// ------------------------------------------------------------- data on rows

// source: ECMA-376 Part 1, §18.10.1.73 dataOnRows (values pseudo-field on the row axis)
#[test]
fn values_on_rows() {
    let mut wb = sales();
    let spec = PivotSpec {
        rows: vec![0],
        values: vec![
            sum_of(2, PivotFunction::Sum),
            sum_of(2, PivotFunction::Count),
        ],
        data_on_rows: true,
        ..PivotSpec::default()
    };
    let i = pivot_on(&mut wb, &spec);
    let ws = &wb.sheets[1];
    let pt = &ws.pivots[i];
    assert!(pt.data_on_rows);
    // Header, then two lines per item and for the grand total.
    assert_eq!(pt.location.to_string(), "A3:C11");
    assert_eq!(
        (text(ws, "A3"), text(ws, "B3")),
        ("Vùng".into(), "Values".into())
    );
    assert_eq!(
        (text(ws, "A4"), text(ws, "B4"), text(ws, "C4")),
        ("Bắc".into(), "Sum of Doanh thu".into(), "20".into())
    );
    assert_eq!(
        (text(ws, "A5"), text(ws, "B5"), text(ws, "C5")),
        (String::new(), "Count of Doanh thu".into(), "3".into())
    );
    // The total lines name the value field in the caption.
    assert_eq!(
        ["A10", "B10", "C10", "A11", "B11", "C11"].map(|a| text(ws, a)),
        [
            "Total Sum of Doanh thu",
            "",
            "28",
            "Total Count of Doanh thu",
            "",
            "6"
        ]
    );
    assert_eq!(pt.row_items[1].items, vec![0, 1]);
    assert_eq!(pt.row_items[1].data_index, 1);
    let last = pt.row_items.last().unwrap();
    assert_eq!((last.items.as_slice(), last.data_index), (&[0][..], 1));
    assert_eq!(pt.col_items.len(), 1);
    // Compact: the item line, then the value names below it.
    let mut spec2 = PivotSpec::of(pt);
    spec2.layout = PivotLayout::Compact;
    update_pivot(&mut wb, 1, i, &spec2, &PivotLabels::default()).unwrap();
    let ws = &wb.sheets[1];
    assert_eq!(
        (text(ws, "A4"), text(ws, "B4")),
        ("Bắc".into(), String::new())
    );
    assert_eq!(
        (text(ws, "A5"), text(ws, "B5")),
        ("Sum of Doanh thu".into(), "20".into())
    );
    assert_eq!(
        (text(ws, "A6"), text(ws, "B6")),
        ("Count of Doanh thu".into(), "3".into())
    );
    // With column fields: no value-name header row.
    let spec3 = PivotSpec {
        rows: vec![0],
        cols: vec![1],
        values: spec.values.clone(),
        data_on_rows: true,
        ..PivotSpec::default()
    };
    update_pivot(&mut wb, 1, i, &spec3, &PivotLabels::default()).unwrap();
    let ws = &wb.sheets[1];
    // Rows: caption/col field, col items, then Bắc · Sum (A 13, B 7, total 20).
    assert_eq!(
        (
            text(ws, "A5"),
            text(ws, "B5"),
            text(ws, "C5"),
            text(ws, "E5")
        ),
        (
            "Bắc".into(),
            "Sum of Doanh thu".into(),
            "13".into(),
            "20".into()
        )
    );
}

// ------------------------------------------- report totals vs. a naive computation

/// A random list: region (text, 5 values), year (number, 4 values), kind (text,
/// 3 values), amount (integer, so that sums are exact in any order), some blanks.
fn random_list(n: u32) -> Workbook {
    let regions = ["Bắc", "Trung", "Nam", "Tây Nguyên", "Đông Nam Bộ"];
    let kinds = ["A", "B", "C"];
    let mut wb = Workbook::new();
    let ws = &mut wb.sheets[0];
    ws.name = "Data".into();
    for (c, h) in ["Vùng", "Năm", "Loại", "Số tiền"].iter().enumerate() {
        ws.set_cell(0, c as u32, Cell::new(CellValue::Text((*h).into())));
    }
    let mut s = 3u64;
    let mut rnd = |m: u64| {
        s = s
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (s >> 33) % m
    };
    for r in 1..=n {
        ws.set_cell(
            r,
            0,
            Cell::new(CellValue::Text(regions[rnd(5) as usize].into())),
        );
        ws.set_cell(r, 1, Cell::new(CellValue::Number(2020.0 + rnd(4) as f64)));
        ws.set_cell(
            r,
            2,
            Cell::new(CellValue::Text(kinds[rnd(3) as usize].into())),
        );
        if rnd(10) > 0 {
            ws.set_cell(r, 3, Cell::new(CellValue::Number(rnd(1000) as f64 - 200.0)));
        }
    }
    wb.sheets.push(Worksheet::new("Pivot"));
    wb
}

/// Naive aggregate of the amounts of the records matching `pred`:
/// (sum, count, min, max).
fn naive(ws: &Worksheet, n: u32, pred: impl Fn(&str, f64) -> bool) -> (f64, f64, f64, f64) {
    let mut out = (0.0, 0.0, f64::INFINITY, f64::NEG_INFINITY);
    for r in 1..=n {
        let region = text(ws, &CellRef::new(r, 0).to_string());
        let year = match ws.cell(r, 1).map(|c| &c.value) {
            Some(CellValue::Number(y)) => *y,
            _ => f64::NAN,
        };
        if !pred(&region, year) {
            continue;
        }
        if let Some(CellValue::Number(v)) = ws.cell(r, 3).map(|c| &c.value) {
            out.0 += v;
            out.1 += 1.0;
            out.2 = out.2.min(*v);
            out.3 = out.3.max(*v);
        }
    }
    out
}

fn num(ws: &Worksheet, r: u32, c: u32) -> f64 {
    match ws.cell(r, c).map(|c| &c.value) {
        Some(CellValue::Number(v)) => *v,
        _ => f64::NAN,
    }
}

/// Every cell, row total, column total and the grand total of a rows × columns
/// report equals the naive aggregate of its records, for sum, count, min and max.
#[test]
fn report_cells_equal_naive_aggregates() {
    let n = 5000;
    for (function, pick) in [
        (PivotFunction::Sum, 0),
        (PivotFunction::Count, 1),
        (PivotFunction::Min, 2),
        (PivotFunction::Max, 3),
    ] {
        let mut wb = random_list(n);
        let spec = PivotSpec {
            rows: vec![0],
            cols: vec![1],
            values: vec![sum_of(3, function)],
            ..PivotSpec::default()
        };
        let source = CellRange::new(CellRef::new(0, 0), CellRef::new(n, 3));
        create_pivot(
            &mut wb,
            0,
            source,
            1,
            CellRef::new(0, 0),
            &spec,
            &PivotLabels::default(),
        )
        .unwrap();
        let (data, rep) = (&wb.sheets[0], &wb.sheets[1]);
        let loc = rep.pivots[0].location;
        let pick = |a: (f64, f64, f64, f64)| [a.0, a.1, a.2, a.3][pick];
        // Row 1: column items then "Grand Total"; column A: row items then "Grand Total".
        let header = loc.first.row + 1;
        let cols: Vec<(u32, String)> = (loc.first.col + 1..=loc.last.col)
            .map(|c| (c, text(rep, &CellRef::new(header, c).to_string())))
            .collect();
        let rows: Vec<(u32, String)> = (header + 1..=loc.last.row)
            .map(|r| (r, text(rep, &CellRef::new(r, loc.first.col).to_string())))
            .collect();
        assert_eq!(cols.len(), 5, "4 years + grand total");
        assert_eq!(rows.len(), 6, "5 regions + grand total");
        let mut checked = 0;
        for (r, region) in &rows {
            for (c, year) in &cols {
                let want = naive(data, n, |reg, y| {
                    (region == "Grand Total" || reg == region)
                        && (year == "Grand Total" || y.to_string() == *year)
                });
                assert_eq!(
                    num(rep, *r, *c),
                    pick(want),
                    "{function:?} {region} / {year}"
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 30);
    }
}

/// Subtotals of the outer row field and the grand total of a two-level report
/// equal the naive sums; a refresh after the source changes recomputes them.
#[test]
fn nested_subtotals_equal_naive_sums_and_refresh() {
    let n = 3000;
    let mut wb = random_list(n);
    let spec = PivotSpec {
        rows: vec![0, 2],
        values: vec![sum_of(3, PivotFunction::Sum)],
        ..PivotSpec::default()
    };
    let source = CellRange::new(CellRef::new(0, 0), CellRef::new(n, 3));
    let labels = PivotLabels::default();
    create_pivot(&mut wb, 0, source, 1, CellRef::new(0, 0), &spec, &labels).unwrap();
    let check = |wb: &Workbook| {
        let (data, rep) = (&wb.sheets[0], &wb.sheets[1]);
        let loc = rep.pivots[0].location;
        let mut subtotals = 0;
        for r in loc.first.row..=loc.last.row {
            let label = text(rep, &CellRef::new(r, loc.first.col).to_string());
            let value = num(rep, r, loc.last.col);
            if label == "Grand Total" {
                assert_eq!(value, naive(data, n, |_, _| true).0);
            } else if let Some(region) = label.strip_suffix(" Total") {
                assert_eq!(value, naive(data, n, |reg, _| reg == region).0, "{region}");
                subtotals += 1;
            }
        }
        assert_eq!(subtotals, 5);
    };
    check(&wb);
    wb.sheets[0].set_cell(1, 3, Cell::new(CellValue::Number(123_456.0)));
    refresh_pivot(&mut wb, 1, 0, &labels).unwrap();
    check(&wb);
}

// ------------------------------------------------- drill-down, shared caches, slicers, timelines

/// Rows × columns report of the small table at Pivot!A1:
/// ```text
///        A        B   C   D
/// 1  Sum of …  Loại
/// 2  Vùng      A   B   Grand Total
/// 3  Bắc       13  7   20
/// 4  Nam       1   5   6
/// 5  Trung     2       2
/// 6  Grand T.  16  12  28
/// ```
fn cross() -> Workbook {
    let mut wb = sales();
    let spec = PivotSpec {
        rows: vec![0],
        cols: vec![1],
        values: vec![sum_of(2, PivotFunction::Sum)],
        ..PivotSpec::default()
    };
    create_pivot(
        &mut wb,
        0,
        src(),
        1,
        CellRef::new(0, 0),
        &spec,
        &PivotLabels::default(),
    )
    .unwrap();
    wb
}

#[test]
fn active_field_of_a_report_cell() {
    let wb = cross();
    let at = |r: u32, c: u32| active_field(&wb, 1, r, c).unwrap();
    // Row labels, their heading and the total line: the row field.
    for (r, c) in [(2, 0), (1, 0), (5, 0)] {
        assert_eq!((at(r, c).name.as_str(), at(r, c).field), ("Vùng", Some(0)));
    }
    // Column labels and their heading: the column field.
    for (r, c) in [(0, 1), (1, 1), (1, 2)] {
        assert_eq!((at(r, c).name.as_str(), at(r, c).field), ("Loại", Some(1)));
    }
    // Values and totals: the value field, by its shown name.
    for (r, c) in [(2, 1), (4, 2), (5, 3)] {
        assert_eq!((at(r, c).value, at(r, c).field), (Some(0), None));
        assert!(at(r, c).name.contains("Doanh thu"), "{}", at(r, c).name);
    }
    assert_eq!(active_field(&wb, 1, 20, 20), None);
    assert_eq!(active_field(&wb, 0, 0, 0), None);
}

#[test]
fn style_gallery_lists_the_built_in_styles_with_colours() {
    let g = style::gallery(None);
    assert_eq!(g.len(), 84);
    assert_eq!(g[0].name, "PivotStyleLight1");
    assert_eq!(g[83].name, "PivotStyleDark28");
    let light16 = g.iter().find(|s| s.name == style::DEFAULT_STYLE).unwrap();
    assert!(light16.header.is_some() && light16.totals.is_some());
    // The rows tell styles without a header fill apart by their lines and fonts.
    assert!(g.iter().all(|s| s.rows.len() == 8));
    let rows = |n: &str| &g.iter().find(|s| s.name == n).unwrap().rows;
    assert!(rows("PivotStyleLight14")[0].top.is_some());
    assert_ne!(rows("PivotStyleLight13"), rows("PivotStyleLight14"));
}

/// The detail sheet as rows of texts.
fn sheet_rows(ws: &Worksheet) -> Vec<Vec<String>> {
    let last = ws.used_range().unwrap().last;
    (0..=last.row)
        .map(|r| {
            (0..=last.col)
                .map(|c| {
                    ws.cell(r, c)
                        .map(|x| value_text(&x.value))
                        .unwrap_or_default()
                })
                .collect()
        })
        .collect()
}

// Double-clicking a value cell lists the source records it summarises (the records are read
// off the source table in `sales`, in source order).
#[test]
fn drill_down_lists_the_records_behind_a_cell() {
    let mut wb = cross();
    let labels = PivotLabels::default();
    {
        let ws = &wb.sheets[1];
        assert_eq!(text(ws, "A3"), "Bắc");
        assert_eq!(text(ws, "B2"), "A");
        assert_eq!(text(ws, "B3"), "13");
        assert_eq!(text(ws, "D6"), "28");
    }
    // Bắc × A: the records (Bắc, A, 10) and (bắc, A, 3) — items compare without case.
    let at = drill_down(&mut wb, 1, 2, 1, "Chi tiết", &labels).unwrap();
    assert_eq!(at, 2);
    assert_eq!(wb.sheets[at].name, "Chi tiết1");
    assert_eq!(
        sheet_rows(&wb.sheets[at]),
        [
            ["Vùng", "Loại", "Doanh thu"],
            ["Bắc", "A", "10"],
            ["bắc", "A", "3"]
        ]
    );
    // The header row is bold.
    let head = wb.sheets[at].cell(0, 0).unwrap();
    let font = wb
        .styles
        .xf(head.style)
        .and_then(|x| wb.styles.fonts.get(x.font_id as usize))
        .unwrap();
    assert!(font.bold);
    // A row total (Bắc): three records; a column total (B): two; the grand total: all six.
    let rows_of = |wb: &mut Workbook, r: u32, c: u32| {
        let at = drill_down(wb, 1, r, c, "Chi tiết", &labels).unwrap();
        sheet_rows(&wb.sheets[at])[1..].to_vec()
    };
    assert_eq!(
        rows_of(&mut wb, 2, 3),
        [["Bắc", "A", "10"], ["Bắc", "B", "7"], ["bắc", "A", "3"]]
    );
    assert_eq!(
        rows_of(&mut wb, 5, 2),
        [["Nam", "B", "5"], ["Bắc", "B", "7"]]
    );
    assert_eq!(rows_of(&mut wb, 5, 3).len(), 6);
    assert_eq!(wb.sheets.last().unwrap().name, "Chi tiết4");
    // Labels, headers, empty value cells and cells outside the report have no detail.
    for (r, c) in [(2, 0), (0, 1), (1, 1), (9, 9)] {
        assert!(drill_down(&mut wb, 1, r, c, "Chi tiết", &labels).is_err());
    }
    let err = drill_down(&mut wb, 1, 4, 2, "Chi tiết", &labels).unwrap_err();
    assert_eq!(err, "the cell has no source records");
}

// Hidden items and report filters narrow the detail the same way they narrow the report.
#[test]
fn drill_down_follows_the_filters_of_the_report() {
    let mut wb = sales();
    let labels = PivotLabels::default();
    let spec = PivotSpec {
        rows: vec![0],
        values: vec![sum_of(2, PivotFunction::Sum)],
        filters: vec![PivotFilter {
            field: 1,
            selected: vec![CellValue::Text("A".into())],
        }],
        ..PivotSpec::default()
    };
    create_pivot(&mut wb, 0, src(), 1, CellRef::new(0, 0), &spec, &labels).unwrap();
    // Report filter on rows 1–2, the body from row 3: header, Bắc, Nam, Trung, Grand Total.
    let ws = &wb.sheets[1];
    let body = ws.pivots[0].location;
    assert_eq!(body.first, CellRef::new(2, 0));
    assert_eq!(text(ws, "A7"), "Grand Total");
    assert_eq!(text(ws, "B7"), "16");
    let at = drill_down(&mut wb, 1, 6, 1, "Detail", &labels).unwrap();
    assert_eq!(
        sheet_rows(&wb.sheets[at])[1..],
        [
            ["Bắc", "A", "10"],
            ["Trung", "A", "2"],
            ["Nam", "A", "1"],
            ["bắc", "A", "3"]
        ]
    );
}

// §18.10.1.67: pivot tables over the same source range reference one cache definition.
#[test]
fn pivots_over_the_same_source_share_a_cache() {
    let mut wb = cross();
    let labels = PivotLabels::default();
    let by_kind = PivotSpec {
        rows: vec![1],
        values: vec![sum_of(2, PivotFunction::Sum)],
        ..PivotSpec::default()
    };
    assert_eq!(shareable_cache(&wb, 0, src()), Some((1, true)));
    create_pivot(&mut wb, 0, src(), 1, CellRef::new(9, 0), &by_kind, &labels).unwrap();
    assert_eq!(wb.pivot_caches.len(), 1);
    let ids: Vec<u32> = wb.sheets[1].pivots.iter().map(|p| p.cache_id).collect();
    assert_eq!(ids, [1, 1]);
    // A10 "Loại" / A11 A 16 / A12 B 12 / A13 Grand Total 28.
    assert_eq!(text(&wb.sheets[1], "B11"), "16");
    // Another range gets its own cache.
    let part = CellRange::parse("A1:C5").unwrap();
    assert_eq!(shareable_cache(&wb, 0, part), None);
    create_pivot(&mut wb, 0, part, 1, CellRef::new(16, 0), &by_kind, &labels).unwrap();
    assert_eq!(wb.pivot_caches.len(), 2);
    // Refreshing one pivot table of the shared cache re-renders the other one too:
    // (Bắc, A) 10 → 110 raises Bắc × A to 113 and the total of A to 116.
    wb.sheets[0].set_cell(1, 2, Cell::new(CellValue::Number(110.0)));
    refresh_pivot(&mut wb, 1, 0, &labels).unwrap();
    assert_eq!(text(&wb.sheets[1], "B3"), "113");
    assert_eq!(text(&wb.sheets[1], "B11"), "116");
    // The third pivot table keeps its own snapshot (A1:C5: A = 10 + 2).
    assert_eq!(text(&wb.sheets[1], "B18"), "12");
    // Deleting one user keeps the cache for the other.
    delete_pivot(&mut wb, 1, 0).unwrap();
    assert!(wb.pivot_caches.iter().any(|c| c.cache_id == 1));
    // A renamed source column: the shared cache is refreshed before a new pivot table uses
    // it, so that the field indexes of the new one are those of the source columns.
    wb.sheets[0].set_cell(0, 1, Cell::new(CellValue::Text("Nhóm".into())));
    assert_eq!(shareable_cache(&wb, 0, src()), Some((1, false)));
    create_pivot(&mut wb, 0, src(), 1, CellRef::new(24, 0), &by_kind, &labels).unwrap();
    assert_eq!(wb.pivot_caches[0].fields[1].name, "Nhóm");
    assert_eq!(text(&wb.sheets[1], "A25"), "Nhóm");
    assert_eq!(text(&wb.sheets[1], "B26"), "116");
    assert_eq!(shareable_cache(&wb, 0, src()), Some((1, true)));
}

// A slicer filters its field wherever it is — here "Vùng" is not in the report at all — and
// every connected pivot table follows; expected sums are read off the source table.
#[test]
fn pivot_slicer_filters_a_field_outside_the_report() {
    let mut wb = sales();
    let labels = PivotLabels::default();
    let locale = crate::numfmt::Locale::VI_VN;
    let by_kind = PivotSpec {
        rows: vec![1],
        values: vec![sum_of(2, PivotFunction::Sum)],
        ..PivotSpec::default()
    };
    create_pivot(&mut wb, 0, src(), 1, CellRef::new(0, 0), &by_kind, &labels).unwrap();
    create_pivot(&mut wb, 0, src(), 1, CellRef::new(9, 0), &by_kind, &labels).unwrap();
    let first = wb.sheets[1].pivots[0].name.clone();
    let second = wb.sheets[1].pivots[1].name.clone();
    // A1 "Loại" / A2 A 16 / A3 B 12 / A4 Grand Total 28.
    assert_eq!(text(&wb.sheets[1], "B4"), "28");
    let i = crate::slicer::insert_pivot_slicer(&mut wb, 1, 1, 0, 0, CellRef::new(0, 4), &labels)
        .unwrap();
    assert_eq!(wb.pivot_caches[0].ext_id, Some(1));
    let s = &wb.sheets[1].slicers[i];
    assert_eq!(
        (s.caption.as_str(), s.cache.as_str()),
        ("Vùng", "Slicer_Vùng")
    );
    assert!(wb.defined_names.iter().any(|d| d.name == "Slicer_Vùng"));
    let shown = |wb: &Workbook| -> Vec<(String, bool)> {
        crate::slicer::items(wb, 1, i, &locale)
            .into_iter()
            .map(|x| (x.label, x.selected))
            .collect()
    };
    assert_eq!(
        shown(&wb),
        [
            ("Bắc".to_owned(), true),
            ("Nam".to_owned(), true),
            ("Trung".to_owned(), true)
        ]
    );
    // Nam only: (Nam, B, 5) and (Nam, A, 1).
    crate::slicer::select(&mut wb, 1, i, &["Nam".into()], &locale, &labels).unwrap();
    assert_eq!(text(&wb.sheets[1], "B2"), "1");
    assert_eq!(text(&wb.sheets[1], "B3"), "5");
    assert_eq!(text(&wb.sheets[1], "B4"), "6");
    // The second pivot table is not connected yet.
    assert_eq!(text(&wb.sheets[1], "B13"), "28");
    let list = crate::slicer::connectable(&wb, std::slice::from_ref(&first));
    assert_eq!(
        list.iter().map(|x| (x.2.as_str(), x.3)).collect::<Vec<_>>(),
        [(first.as_str(), true), (second.as_str(), false)]
    );
    crate::slicer::connect(&mut wb, 1, i, &[first.clone(), second.clone()], &labels).unwrap();
    assert_eq!(text(&wb.sheets[1], "B13"), "6");
    // Disconnecting the first one shows all of its data again; the second stays filtered.
    crate::slicer::connect(&mut wb, 1, i, std::slice::from_ref(&second), &labels).unwrap();
    assert_eq!(text(&wb.sheets[1], "B4"), "28");
    assert_eq!(text(&wb.sheets[1], "B13"), "6");
    assert!(crate::slicer::connect(&mut wb, 1, i, &[], &labels).is_err());
    assert!(crate::slicer::connect(&mut wb, 1, i, &["Nope".into()], &labels).is_err());
    // A refresh indexes the items afresh: a new region sorts first, the choice stays "Nam"
    // and the new item is selected (it was not filtered out).
    wb.sheets[0].set_cell(4, 0, Cell::new(CellValue::Text("An Giang".into())));
    refresh_pivot(&mut wb, 1, 1, &labels).unwrap();
    assert_eq!(
        shown(&wb),
        [
            ("An Giang".to_owned(), true),
            ("Bắc".to_owned(), false),
            ("Nam".to_owned(), true)
        ]
    );
    // Clearing the slicer shows everything in the connected pivot table.
    crate::slicer::select(&mut wb, 1, i, &[], &locale, &labels).unwrap();
    assert_eq!(text(&wb.sheets[1], "B13"), "28");
    // A field the cache does not have takes no slicer.
    assert!(
        crate::slicer::insert_pivot_slicer(&mut wb, 1, 1, 0, 9, CellRef::new(0, 8), &labels)
            .is_err()
    );
}

/// Text, numbers, dates, booleans and blanks, as measured in the reference spreadsheet on
/// 2026-12-28: the slicers of a pivot table and those of a table list the items the same way.
#[test]
fn slicers_list_by_value_and_those_without_data_last() {
    let text_ = |s: &str| CellValue::Text(s.into());
    let n = CellValue::Number;
    let rows: [[CellValue; 5]; 8] = [
        [
            text_("b"),
            n(10.0),
            n(45292.0),
            CellValue::Bool(true),
            n(1.0),
        ],
        [
            text_("A"),
            n(9.0),
            n(45300.0),
            CellValue::Bool(false),
            n(2.0),
        ],
        [
            text_("c 10"),
            n(100.0),
            n(45293.0),
            CellValue::Bool(true),
            n(3.0),
        ],
        [
            text_("c 9"),
            n(-2.5),
            n(45658.0),
            CellValue::Bool(false),
            n(4.0),
        ],
        [
            text_("Zed"),
            n(1000.0),
            n(45292.0),
            CellValue::Bool(true),
            n(5.0),
        ],
        [
            CellValue::Empty,
            n(9.0),
            n(45300.0),
            CellValue::Empty,
            n(6.0),
        ],
        [
            text_("a2"),
            n(1_234_567.891),
            n(45301.5),
            CellValue::Bool(true),
            n(7.0),
        ],
        [
            text_("12"),
            CellValue::Empty,
            CellValue::Empty,
            CellValue::Bool(false),
            n(8.0),
        ],
    ];
    let mut wb = Workbook::new();
    let mut format = |id: u32, code: &str| {
        wb.styles.num_fmts.push(bo_model::sheet::NumFmt {
            id,
            code: code.into(),
        });
        wb.styles.add_xf(CellXf {
            num_fmt_id: id,
            xf_id: Some(0),
            apply_number_format: Some(true),
            ..CellXf::default()
        })
    };
    let styles = [0, format(170, "0.0"), format(171, "yyyy\\-mm\\-dd"), 0, 0];
    let names = ["Name", "Num", "Day", "Flag", "Val"];
    let ws = &mut wb.sheets[0];
    for (c, h) in names.iter().enumerate() {
        ws.set_cell(0, c as u32, Cell::new(text_(h)));
    }
    for (r, row) in rows.into_iter().enumerate() {
        for (c, v) in row.into_iter().enumerate() {
            if v != CellValue::Empty {
                let mut cell = Cell::new(v);
                cell.style = styles[c];
                ws.set_cell(r as u32 + 1, c as u32, cell);
            }
        }
    }
    let range = CellRange::parse("A1:E9").unwrap();
    ws.tables.push(bo_model::sheet::Table {
        id: 1,
        name: "Tbl".into(),
        display_name: "Tbl".into(),
        range,
        columns: (names.iter().zip(1..))
            .map(|(name, id)| bo_model::sheet::TableColumn {
                id,
                name: (*name).into(),
                ..bo_model::sheet::TableColumn::default()
            })
            .collect(),
        ..bo_model::sheet::Table::default()
    });
    wb.sheets.push(Worksheet::new("Pivot"));
    let labels = PivotLabels::default();
    let locale = crate::numfmt::Locale::EN_US;
    let spec = PivotSpec {
        rows: vec![0],
        values: vec![sum_of(4, PivotFunction::Sum)],
        ..PivotSpec::default()
    };
    create_pivot(&mut wb, 0, range, 1, CellRef::new(0, 0), &spec, &labels).unwrap();
    let at = CellRef::new(0, 4);
    for f in 0..4 {
        crate::slicer::insert_pivot_slicer(&mut wb, 1, 1, 0, f, at, &labels).unwrap();
    }
    for c in 1..=4 {
        crate::slicer::insert_table_slicer(&mut wb, 1, 1, c, at).unwrap();
    }
    // The labels of slicer `i`, those without data in brackets.
    let shown = |wb: &Workbook, i: usize| -> Vec<String> {
        (crate::slicer::items(wb, 1, i, &locale).into_iter())
            .map(|x| {
                if x.no_data {
                    format!("[{}]", x.label)
                } else {
                    x.label
                }
            })
            .collect()
    };
    let all: [&[&str]; 4] = [
        &["12", "A", "a2", "b", "c 10", "c 9", "Zed", ""],
        &["-2.5", "9.0", "10.0", "100.0", "1000.0", "1234567.9", ""],
        &[
            "2024-01-01",
            "2024-01-02",
            "2024-01-09",
            "2024-01-10",
            "2025-01-01",
            "",
        ],
        &["FALSE", "TRUE", ""],
    ];
    for (f, want) in all.iter().enumerate() {
        assert_eq!(shown(&wb, f), *want, "pivot {f}");
        assert_eq!(shown(&wb, f + 4), *want, "table {f}");
    }
    // Only the rows with TRUE are left: b, c 10, Zed and a2.
    let left: [&[&str]; 4] = [
        &["a2", "b", "c 10", "Zed", "[12]", "[A]", "[c 9]", "[]"],
        &[
            "10.0",
            "100.0",
            "1000.0",
            "1234567.9",
            "[-2.5]",
            "[9.0]",
            "[]",
        ],
        &[
            "2024-01-01",
            "2024-01-02",
            "2024-01-10",
            "[2024-01-09]",
            "[2025-01-01]",
            "[]",
        ],
        &["FALSE", "TRUE", ""],
    ];
    for i in [3, 7] {
        crate::slicer::select(&mut wb, 1, i, &["TRUE".into()], &locale, &labels).unwrap();
    }
    for (f, want) in left.iter().enumerate() {
        assert_eq!(shown(&wb, f), *want, "pivot {f}");
        assert_eq!(shown(&wb, f + 4), *want, "table {f}");
    }
    let on = |wb: &Workbook, i: usize| -> Vec<bool> {
        let items = crate::slicer::items(wb, 1, i, &locale);
        items.iter().map(|x| x.selected).collect()
    };
    assert_eq!(
        (on(&wb, 3), on(&wb, 7)),
        (vec![false, true, false], vec![false, true, false])
    );
    assert!(on(&wb, 0).iter().all(|x| *x));
    // A choice by the text shown; the blank item of a table is an attribute of its filter.
    for i in [1, 5] {
        let chosen = ["10.0".into(), String::new()];
        crate::slicer::select(&mut wb, 1, i, &chosen, &locale, &labels).unwrap();
        let want = [true, false, false, false, false, false, true];
        assert_eq!(on(&wb, i), want, "slicer {i}");
    }
    let filter = wb.sheets[0].tables[0].auto_filter.clone().unwrap();
    assert!(
        filter.contains("<filters blank=\"1\"><filter val=\"10.0\"/></filters>"),
        "{filter}"
    );
    // Without a filter all have data again.
    for i in [1, 3] {
        crate::slicer::select(&mut wb, 1, i, &[], &locale, &labels).unwrap();
    }
    assert_eq!(shown(&wb, 0), all[0]);
}

/// [`dated`] with the dates formatted as dates (§18.8.30 built-in format 14).
fn dated_formatted() -> Workbook {
    let mut wb = dated();
    let xf = wb.styles.add_xf(CellXf {
        num_fmt_id: 14,
        xf_id: Some(0),
        apply_number_format: Some(true),
        ..CellXf::default()
    });
    for r in 1..=5 {
        if let Some(c) = wb.sheets[0].cells.get_mut(&(r, 0)) {
            c.style = xf;
        }
    }
    wb
}

// A timeline filters the records by their dates also when the date field is grouped (its
// items are then captions) or is not in the report. Dates and amounts: 2024-01-15 → 1,
// 2024-02-10 → 2, 2024-02-25 → 4, 2024-03-05 → 8, 2025-01-20 → 16.
#[test]
fn timeline_filters_grouped_and_unplaced_date_fields() {
    let labels = PivotLabels::default();
    let r = CellRange::parse("A1:B6").unwrap();
    let total = |wb: &Workbook| {
        let ws = &wb.sheets[1];
        let last = ws.pivots[0].location.last;
        ws.cell(last.row, last.col)
            .map(|c| value_text(&c.value))
            .unwrap_or_default()
    };
    // February 2024 is serials 45323 (02-01) to 45351 (02-29).
    let feb = Some((45323.0, 45351.0));
    for grouped in [true, false] {
        let mut wb = dated_formatted();
        let spec = PivotSpec {
            rows: if grouped { vec![0] } else { Vec::new() },
            values: vec![sum_of(1, PivotFunction::Sum)],
            ..PivotSpec::default()
        };
        create_pivot(&mut wb, 0, r, 1, CellRef::new(0, 0), &spec, &labels).unwrap();
        if grouped {
            let req = GroupRequest::Dates {
                years: true,
                quarters: false,
                months: true,
                days: false,
            };
            group_field(&mut wb, 1, 0, 0, &req, &labels).unwrap();
        }
        assert_eq!(total(&wb), "31", "grouped: {grouped}");
        assert_eq!(crate::timeline::date_fields(&wb, 1, 0), [0]);
        let i = crate::timeline::insert_timeline(&mut wb, 1, 1, 0, 0, CellRef::new(0, 4), &labels)
            .unwrap();
        let t = &wb.sheets[1].timelines[i];
        assert_eq!((t.cache.as_str(), t.level), ("NativeTimeline_Ngày", 2));
        assert!(wb.pivot_caches[0].timeline_data);
        assert_eq!(wb.pivot_caches[0].ext_id, Some(1));
        // Months from January 2024 to January 2025.
        let p = crate::timeline::periods(&wb, 1, i, false);
        assert_eq!(p.len(), 13);
        assert_eq!(p[1].label, "02/2024");
        assert_eq!((p[1].start, p[1].end), (45323.0, 45351.0));
        crate::timeline::select(&mut wb, 1, i, feb, &labels).unwrap();
        assert_eq!(total(&wb), "6", "grouped: {grouped}");
        // Years: two periods; the selection covers 2024.
        crate::timeline::set_options(&mut wb, 1, i, Some(0), None, None).unwrap();
        let years = crate::timeline::periods(&wb, 1, i, false);
        assert_eq!(
            years
                .iter()
                .map(|x| (x.label.as_str(), x.selected))
                .collect::<Vec<_>>(),
            [("2024", true), ("2025", false)]
        );
        assert!(crate::timeline::set_options(&mut wb, 1, i, Some(4), None, None).is_err());
        crate::timeline::select(&mut wb, 1, i, None, &labels).unwrap();
        assert_eq!(total(&wb), "31", "grouped: {grouped}");
    }
    // The amount column holds no dates.
    let mut wb = dated_formatted();
    let spec = PivotSpec {
        values: vec![sum_of(1, PivotFunction::Sum)],
        ..PivotSpec::default()
    };
    create_pivot(&mut wb, 0, r, 1, CellRef::new(0, 0), &spec, &labels).unwrap();
    let err = crate::timeline::insert_timeline(&mut wb, 1, 1, 0, 1, CellRef::new(0, 4), &labels)
        .unwrap_err();
    assert_eq!(err, "a timeline needs a date field");
}

// The colours of the built-in style names come from the theme accents (indexes 4–9).
#[test]
fn frame_styles_take_the_theme_accents() {
    let wb = Workbook::new();
    let hex = |i: u32| {
        let (r, g, b) = crate::color::theme_rgb(i, wb.theme.as_ref());
        format!("#{r:02X}{g:02X}{b:02X}")
    };
    let light2 = crate::slicer::frame_colors(&wb, Some("SlicerStyleLight2"));
    assert_eq!(light2.selected, hex(5));
    assert_eq!(light2.header, "#FFFFFF");
    let dark6 = crate::slicer::frame_colors(&wb, Some("SlicerStyleDark6"));
    assert_eq!((dark6.selected.clone(), dark6.header), (hex(9), hex(9)));
    let time = crate::slicer::frame_colors(&wb, Some("TimeSlicerStyleLight3"));
    assert_eq!(time.selected, hex(6));
    // No style, or one this build does not know: the first light style.
    let none = crate::slicer::frame_colors(&wb, None);
    assert_eq!(none.selected, hex(4));
    assert_eq!(crate::slicer::frame_colors(&wb, Some("Custom")), none);
}

#[test]
fn getpivotdata_reads_the_report() {
    use crate::calc::FormulaEngine;
    use bo_model::sheet::{CellError, Formula};
    // §18.17.7 GETPIVOTDATA over `cross()`: Bắc A 13 B 7, Nam A 1 B 5, Trung A 2; column
    // totals A 16 B 12, grand total 28 (worked by hand from `sales()`).
    let mut wb = cross();
    let cases: [(&str, CellValue); 9] = [
        (
            "GETPIVOTDATA(\"Doanh thu\",Pivot!A1,\"Vùng\",\"Nam\",\"Loại\",\"B\")",
            CellValue::Number(5.0),
        ),
        (
            "GETPIVOTDATA(\"Sum of Doanh thu\",Pivot!A1)",
            CellValue::Number(28.0),
        ),
        (
            "GETPIVOTDATA(\"doanh thu\",Pivot!$B$3,\"Vùng\",\"BẮC\")",
            CellValue::Number(20.0),
        ),
        (
            "GETPIVOTDATA(\"Doanh thu\",Pivot!A3,\"Loại\",\"A\")",
            CellValue::Number(16.0),
        ),
        (
            "GETPIVOTDATA(\"Doanh thu\",Pivot!A3,\"Loại\",\"A\",\"Vùng\",\"Trung\")",
            CellValue::Number(2.0),
        ),
        (
            "GETPIVOTDATA(\"Doanh thu\",Pivot!A3,\"Vùng\",\"Huế\")",
            CellValue::Error(CellError::Ref),
        ),
        (
            "GETPIVOTDATA(\"Doanh thu\",Data!A1)",
            CellValue::Error(CellError::Ref),
        ),
        (
            "GETPIVOTDATA(\"Số lượng\",Pivot!A1)",
            CellValue::Error(CellError::Ref),
        ),
        (
            "GETPIVOTDATA(\"Doanh thu\",Pivot!A1,\"Vùng\")",
            CellValue::Error(CellError::Ref),
        ),
    ];
    for (i, (f, _)) in cases.iter().enumerate() {
        wb.sheets[0].set_cell(
            i as u32,
            6,
            Cell {
                formula: Some(Formula::normal(f)),
                ..Cell::default()
            },
        );
    }
    let check = |wb: &Workbook| {
        for (i, (f, want)) in cases.iter().enumerate() {
            let got = wb.sheets[0].cell(i as u32, 6).map(|c| c.value.clone());
            assert_eq!(got.as_ref(), Some(want), "{f}");
        }
    };
    crate::formula::BoFormula::new().recalculate(&mut wb);
    check(&wb);
    // A cache read from a file has no records loaded: they are read from the source.
    for c in &mut wb.pivot_caches {
        c.records = std::sync::Arc::default();
        c.dirty = false;
    }
    for c in wb.sheets[0].cells.values_mut() {
        if c.formula.is_some() {
            c.value = CellValue::Empty;
        }
    }
    crate::formula::BoFormula::new().recalculate(&mut wb);
    check(&wb);
    assert_eq!(*wb.pivot_caches[0].records, Vec::<Vec<CellValue>>::new());
}

/// `location/@firstHeaderRow`, `@firstDataRow`, `@firstDataCol` and the size of the report for
/// each shape, as the reference saves them (black-box measurement of 2026-12-27). A wrong header
/// line gives the last item the look of the grand total there.
#[test]
fn header_lines_are_the_ones_of_the_reference() {
    // rows, columns, values, values on rows, classic → place
    type Shape<'a> = (&'a [u32], &'a [u32], usize, bool, bool);
    let cases: [(Shape, (u32, u32, u32), &str); 10] = [
        ((&[0], &[], 1, false, false), (1, 1, 1), "A3:B7"),
        ((&[0], &[], 2, false, false), (0, 1, 1), "A3:C7"),
        ((&[0], &[], 2, true, false), (1, 1, 2), "A3:C11"),
        ((&[0], &[1], 1, false, false), (1, 2, 1), "A3:D8"),
        ((&[0], &[1], 2, false, false), (1, 3, 1), "A3:G9"),
        // Classic: one more line, only where there is no column field.
        ((&[0], &[], 1, false, true), (2, 2, 1), "A3:B8"),
        ((&[0], &[], 2, false, true), (1, 2, 1), "A3:C8"),
        ((&[0], &[], 2, true, true), (1, 1, 2), "A3:C11"),
        ((&[0], &[1], 1, false, true), (1, 2, 1), "A3:D8"),
        ((&[0], &[1], 2, false, true), (1, 3, 1), "A3:G9"),
    ];
    for ((rows, cols, values, on_rows, classic), want, area) in cases {
        let mut wb = sales();
        let spec = PivotSpec {
            rows: rows.to_vec(),
            cols: cols.to_vec(),
            values: vec![sum_of(2, PivotFunction::Sum); values],
            data_on_rows: on_rows,
            ..PivotSpec::default()
        };
        let labels = PivotLabels::default();
        let at = CellRef::new(2, 0);
        let i = create_pivot(&mut wb, 0, src(), 1, at, &spec, &labels).unwrap();
        wb.sheets[1].pivots[i].options.grid_drop_zones = classic;
        refresh_pivot(&mut wb, 1, i, &labels).unwrap();
        let ws = &wb.sheets[1];
        let pt = &ws.pivots[i];
        let ctx = format!("{rows:?} {cols:?} {values} {on_rows} {classic}");
        assert_eq!(
            (pt.first_header_row, pt.first_data_row, pt.first_data_col),
            want,
            "{ctx}"
        );
        assert_eq!(pt.location.to_string(), area, "{ctx}");
        if classic && cols.is_empty() && !on_rows {
            // The value field above the row labels, "Total" above its column.
            let texts = ["A3", "B3", "A4", "B4"].map(|a| text(ws, a));
            let want = if values == 1 {
                ["Sum of Doanh thu", "", "Vùng", "Total"]
            } else {
                ["", "Values", "Vùng", "Sum of Doanh thu"]
            };
            assert_eq!(texts, want, "{ctx}");
        }
    }
}

/// Two row fields with two value fields down the rows, and two column fields with two value
/// fields side by side: lines and captions as the reference lays them out (black-box
/// measurement of 2026-12-27).
#[test]
fn several_values_have_the_lines_and_captions_of_the_reference() {
    let report = |spec: &PivotSpec| {
        let mut wb = sales();
        let i = pivot_on(&mut wb, spec);
        let ws = &wb.sheets[1];
        let pt = ws.pivots[i].clone();
        let at = pt.location;
        let lines: Vec<Vec<String>> = (at.first.row..=at.last.row)
            .map(|r| {
                let cell = |c| ws.cell(r, c).map(|x| value_text(&x.value));
                (at.first.col..=at.last.col)
                    .map(|c| cell(c).unwrap_or_default())
                    .collect()
            })
            .collect();
        (pt, lines)
    };
    let values = vec![
        sum_of(2, PivotFunction::Sum),
        sum_of(2, PivotFunction::Count),
    ];
    let down = |layout| PivotSpec {
        rows: vec![0, 1],
        values: values.clone(),
        data_on_rows: true,
        layout,
        ..PivotSpec::default()
    };
    let first = |lines: &[Vec<String>], n: usize, w: usize| -> Vec<String> {
        let line = |l: &Vec<String>| l[..w].join("|");
        lines[..n].iter().map(line).collect()
    };
    // Tabular: the first value on the line of its item.
    let (pt, lines) = report(&down(PivotLayout::Tabular));
    assert_eq!(
        first(&lines, 3, 3),
        [
            "Vùng|Loại|Values",
            "Bắc|A|Sum of Doanh thu",
            "||Count of Doanh thu"
        ]
    );
    let total = lines.iter().position(|l| l[0] == "Bắc Sum of Doanh thu");
    let total = total.expect("a subtotal line per value field");
    assert_eq!(lines[total + 1][0], "Bắc Count of Doanh thu");
    assert_eq!(lines[total][1..3], [String::new(), String::new()]);
    let item = &pt.row_items[total];
    assert_eq!(
        (item.kind.as_str(), item.items.len(), item.data_index),
        ("default", 1, 1)
    );
    // Outline: the item has a line of its own, and no subtotal above the group.
    let (_, lines) = report(&down(PivotLayout::Outline));
    assert_eq!(
        first(&lines, 5, 3),
        [
            "Vùng|Loại|Values",
            "Bắc||",
            "|A|",
            "||Sum of Doanh thu",
            "||Count of Doanh thu"
        ]
    );
    assert_eq!(lines[1][3], "");
    // Side by side below two column fields.
    let side = PivotSpec {
        cols: vec![0, 1],
        values: values.clone(),
        layout: PivotLayout::Tabular,
        ..PivotSpec::default()
    };
    let (pt, lines) = report(&side);
    assert_eq!((pt.first_data_row, pt.first_data_col), (4, 0));
    assert_eq!(lines[0][..4], ["Vùng", "Loại", "Values", ""]);
    let n = lines[1].len();
    assert_eq!(
        lines[1][n - 2..],
        ["Total Sum of Doanh thu", "Total Count of Doanh thu"]
    );
    assert!(lines[1].contains(&"Bắc Count of Doanh thu".to_owned()));
    // The value names are below the items only.
    assert_eq!(lines[3][n - 2..], [String::new(), String::new()]);
    assert_eq!(lines[3][..2], ["Sum of Doanh thu", "Count of Doanh thu"]);
}

// ------------------------------------------------------------- expand / collapse

/// `rows2` with the item "Bắc" collapsed.
fn closed(layout: PivotLayout) -> PivotSpec {
    PivotSpec {
        layout,
        fields: region_opts(opts(|o| o.collapsed = vec![CellValue::Text("Bắc".into())])),
        ..rows2()
    }
}

// source: ECMA-376 Part 1, §18.10.1.45 item/@sd; lines measured black-box in the three forms
#[test]
fn a_collapsed_item_shows_one_line_with_its_values() {
    assert_eq!(
        report(&closed(PivotLayout::Tabular)),
        [
            "Region|Product|Sum",
            "Bắc||230",
            "Nam|Chè|30",
            "|Gạo|100",
            "Nam Total||130",
            "Trung|Chè|40",
            "Trung Total||40",
            "Grand Total||400",
        ]
    );
    let compact = [
        "Row Labels|Sum",
        "Bắc|230",
        "Nam|130",
        "Chè|30",
        "Gạo|100",
        "Trung|40",
        "Chè|40",
        "Grand Total|400",
    ];
    assert_eq!(report(&closed(PivotLayout::Compact)), compact);
    // Its values show where the subtotals are at the bottom or off, too.
    let mut off = closed(PivotLayout::Compact);
    off.fields[0].subtotal = false;
    assert_eq!(report(&off)[1..4], ["Bắc|230", "Nam", "Chè|30"]);
    // On the columns it has one column and no labels below its own.
    let across = PivotSpec {
        rows: Vec::new(),
        cols: vec![REGION, PRODUCT],
        ..closed(PivotLayout::Tabular)
    };
    assert_eq!(
        report(&across),
        [
            "|Region|Product",
            "|Bắc|Nam||Nam Total|Trung|Trung Total|Grand Total",
            "||Chè|Gạo||Chè",
            "Sum|230|30|100|130|40|40|400",
        ]
    );
}

// source: rowItems of a report of the reference with values on the rows (`x v="1048832"`)
#[test]
fn a_collapsed_item_keeps_its_value_lines() {
    let twice = PivotDataField {
        name: Some("Twice".into()),
        ..amount()
    };
    let spec = PivotSpec {
        values: vec![amount(), twice],
        data_on_rows: true,
        ..closed(PivotLayout::Compact)
    };
    let wb = created(&spec);
    let ws = &wb.sheets[1];
    let col = |r: std::ops::Range<u32>| -> Vec<String> {
        r.map(|r| text(ws, &CellRef::new(r, 0).to_string()))
            .collect()
    };
    assert_eq!(col(1..6), ["Bắc", "Sum", "Twice", "Nam", "Chè"]);
    assert_eq!(ws.pivots[0].row_items[1].items, [0, drill::NO_ITEM, 0]);
    // The value names are one level below the innermost field in every item.
    let indent = |r: u32| {
        let style = ws.cell(r, 0).unwrap().style;
        let align = wb.styles.xf(style).and_then(|x| x.alignment.clone());
        align.and_then(|a| a.indent).unwrap_or(0)
    };
    assert_eq!([indent(1), indent(2), indent(5), indent(6)], [0, 2, 1, 2]);
}

#[test]
fn items_are_expanded_and_collapsed_by_their_label() {
    let mut wb = created(&PivotSpec {
        layout: PivotLayout::Compact,
        ..rows2()
    });
    let places = |wb: &Workbook| {
        drill::buttons(&wb.sheets[1].pivots[0], &wb.pivot_caches[0], 10)
            .into_iter()
            .map(|b| (b.0, b.1))
            .collect::<Vec<_>>()
    };
    assert_eq!(places(&wb), [(1, 0), (4, 0), (7, 0)]);
    // Labels make room for the buttons, the innermost ones a level deeper.
    let marks = drill::sheet_labels(&wb, 1, &(0..3), &(0..5), true);
    let shifts: Vec<_> = marks.iter().map(|l| (l.row, l.shift, l.button)).collect();
    assert_eq!(shifts.len(), 2);
    assert_eq!((shifts[0].0, shifts[0].1), (1, 10.8));
    assert_eq!((shifts[1].0, shifts[1].2), (2, None));
    assert!((shifts[1].1 - 14.4).abs() < 1e-9);
    // Not printed unless the report asks for it.
    assert_eq!(
        drill::sheet_labels(&wb, 1, &(0..3), &(0..5), false).len(),
        0
    );

    let labels = PivotLabels::default();
    let go = |wb: &mut Workbook, target, state| drill_pivot(wb, 1, 0, target, state, &labels);
    let item = drill::DrillTarget::Item { row: 1, col: 0 };
    assert_eq!(go(&mut wb, item, DrillState::Toggle), Ok(REGION));
    assert_eq!(text(&wb.sheets[1], "A3"), "Nam");
    assert_eq!(text(&wb.sheets[1], "B2"), "230");
    assert_eq!(places(&wb), [(1, 0), (2, 0), (5, 0)]);
    // A refresh keeps it.
    refresh_pivot(&mut wb, 1, 0, &labels).unwrap();
    assert_eq!(text(&wb.sheets[1], "A3"), "Nam");
    assert_eq!(go(&mut wb, item, DrillState::Toggle), Ok(REGION));
    assert_eq!(text(&wb.sheets[1], "A3"), "Chè");
    // The whole field; the innermost field and a value cell have nothing to expand.
    let all = drill::DrillTarget::Field(REGION);
    go(&mut wb, all, DrillState::Collapse).unwrap();
    assert_eq!(wb.sheets[1].pivots[0].location.rows(), 5);
    go(&mut wb, all, DrillState::Expand).unwrap();
    assert_eq!(wb.sheets[1].pivots[0].location.rows(), 10);
    let inner = drill::DrillTarget::Field(PRODUCT);
    assert!(go(&mut wb, inner, DrillState::Collapse).is_err());
    let value = drill::DrillTarget::Item { row: 1, col: 1 };
    assert!(go(&mut wb, value, DrillState::Toggle).is_err());
}

/// The list of `values_on_rows.txt`: A, B and C with two items each, X = 1–8, Y = ten times X.
fn eight_rows() -> Workbook {
    let mut wb = Workbook::new();
    let ws = &mut wb.sheets[0];
    ws.name = "Data".into();
    for (c, h) in ["A", "B", "C", "X", "Y"].iter().enumerate() {
        ws.set_cell(0, c as u32, Cell::new(CellValue::Text((*h).into())));
    }
    for i in 0..8u32 {
        for (c, (name, bit)) in [("a", 4), ("b", 2), ("c", 1)].iter().enumerate() {
            let item = format!("{name}{}", u32::from(i & bit != 0) + 1);
            ws.set_cell(i + 1, c as u32, Cell::new(CellValue::Text(item)));
        }
        let x = f64::from(i + 1);
        ws.set_cell(i + 1, 3, Cell::new(CellValue::Number(x)));
        ws.set_cell(i + 1, 4, Cell::new(CellValue::Number(x * 10.0)));
    }
    wb.sheets.push(Worksheet::new("Pivot"));
    wb
}

fn eight_rows_report(rows: u32, place: u32, layout: PivotLayout, column: bool) -> PivotSpec {
    let value = |field, name: &str| PivotDataField {
        name: Some(name.into()),
        ..sum_of(field, PivotFunction::Sum)
    };
    PivotSpec {
        rows: (0..rows).collect(),
        cols: if column { vec![2] } else { Vec::new() },
        values: vec![value(3, "SX"), value(4, "SY")],
        layout,
        data_on_rows: true,
        data_position: Some(place),
        ..PivotSpec::default()
    }
}

/// §18.10.1.73 `dataOnRows`, `dataPosition`: every place of the value names among up to two row
/// fields in the three forms, with and without a column field, as the reference lays them out
/// (measured black-box on this list).
#[test]
fn value_names_at_every_place_of_the_row_fields() {
    let mut cases = 0;
    for case in include_str!("values_on_rows.txt").split("\nv") {
        let mut lines = case.lines();
        let head: Vec<&str> = lines.next().unwrap().split(' ').collect();
        let number = |i: usize| head[i].parse::<u32>().unwrap();
        let layout = match number(7) {
            0 => PivotLayout::Compact,
            1 => PivotLayout::Tabular,
            _ => PivotLayout::Outline,
        };
        let spec = eight_rows_report(number(2), number(5) - 1, layout, head[9] == "True");
        let mut wb = eight_rows();
        let i = create_pivot(
            &mut wb,
            0,
            CellRange::parse("A1:E9").unwrap(),
            1,
            CellRef::new(0, 0),
            &spec,
            &PivotLabels::default(),
        )
        .unwrap();
        let expected: Vec<Vec<String>> = lines
            .map(|l| l.trim_start().split('|').map(str::to_owned).collect())
            .map(|mut l: Vec<String>| {
                l.pop();
                l
            })
            .collect();
        let shown = |wb: &Workbook| -> Vec<Vec<String>> {
            let area = wb.sheets[1].pivots[i].location;
            (0..=area.last.row)
                .map(|r| {
                    (0..=area.last.col)
                        .map(|c| {
                            wb.sheets[1]
                                .cell(r, c)
                                .map(|c| value_text(&c.value))
                                .unwrap_or_default()
                        })
                        .collect()
                })
                .collect()
        };
        assert_eq!(shown(&wb), expected, "{}", head.join(" "));
        // A refresh keeps the place.
        refresh_pivot(&mut wb, 1, i, &PivotLabels::default()).unwrap();
        assert_eq!(shown(&wb), expected, "refreshed {}", head.join(" "));
        cases += 1;
    }
    assert_eq!(cases, 34);
}

/// The lines name their value field (`i/@i`), and the buttons follow the items, not the levels.
#[test]
fn value_names_outside_the_items() {
    let mut wb = eight_rows();
    let labels = PivotLabels::default();
    let spec = eight_rows_report(2, 0, PivotLayout::Compact, false);
    let source = CellRange::parse("A1:E9").unwrap();
    create_pivot(&mut wb, 0, source, 1, CellRef::new(0, 0), &spec, &labels).unwrap();
    let pt = &wb.sheets[1].pivots[0];
    assert_eq!(pt.data_position, Some(0));
    let line = |i: usize| (pt.row_items[i].items.clone(), pt.row_items[i].data_index);
    assert_eq!(line(0), (vec![0], 0));
    assert_eq!(line(1), (vec![0, 0], 0));
    assert_eq!(line(7), (vec![1], 1));
    assert_eq!(line(9), (vec![1, 0, 0], 1));
    let buttons = |wb: &Workbook| -> Vec<u32> {
        drill::sheet_labels(wb, 1, &(0..30), &(0..3), true)
            .iter()
            .filter(|l| l.button.is_some())
            .map(|l| l.row)
            .collect()
    };
    // Row Labels, SX, a1, b1, b2, a2, …
    assert_eq!(buttons(&wb), [2, 5, 9, 12]);
    let item = drill::DrillTarget::Item { row: 9, col: 0 };
    drill_pivot(&mut wb, 1, 0, item, DrillState::Collapse, &labels).unwrap();
    let ws = &wb.sheets[1];
    let shown = ["A3", "B3", "A4", "A7", "A8", "B8", "A9"].map(|a| text(ws, a));
    assert_eq!(shown, ["a1", "10", "a2", "SY", "a1", "100", "a2"]);
    assert_eq!(buttons(&wb), [2, 3, 7, 8]);
    // Without its last outer field the values are innermost again.
    let mut spec = PivotSpec::of(&wb.sheets[1].pivots[0]);
    spec.data_position = Some(1);
    spec.rows = vec![0];
    update_pivot(&mut wb, 1, 0, &spec, &labels).unwrap();
    assert_eq!(wb.sheets[1].pivots[0].data_position, None);
}
