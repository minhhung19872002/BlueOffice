//! What a workbook has and plain ODF does not say, through an `.ods` and back: page breaks,
//! link tips, totals rows, pattern and gradient fills, sparklines and comment threads.
#![allow(clippy::unwrap_used)]

mod support;

use bo_engine::sheet::workbook_to_ods;
use bo_engine::SheetEngine;
use bo_model::sheet::{
    CellRange, Fill, GradientFill, PatternFill, SheetColor, SparklineAxis, SparklineColors,
    SparklineType, Workbook,
};
use support::with_content;

fn corpus(name: &str) -> Workbook {
    let path = format!(
        "{}/../../tests/corpus/sheet/{name}.xlsx",
        env!("CARGO_MANIFEST_DIR")
    );
    open(&std::fs::read(path).unwrap(), "a.xlsx")
}

fn open(bytes: &[u8], name: &str) -> Workbook {
    let mut e = SheetEngine::new();
    e.open(bytes, name).unwrap();
    e.workbook().unwrap().clone()
}

fn ods(wb: &Workbook) -> Vec<u8> {
    bo_odf::write_ods(&workbook_to_ods(wb, &bo_sheet::numfmt::Locale::default())).unwrap()
}

fn content(ods: &[u8]) -> String {
    let mut out = String::new();
    with_content(ods, |c| {
        c.clone_into(&mut out);
        String::new()
    });
    out
}

#[test]
fn page_breaks_are_on_the_row_and_column_after_them() {
    let mut wb = corpus("page-1");
    let p = &mut wb.sheets[0].page_setup;
    p.row_breaks = vec![1, 2, 40];
    p.col_breaks = vec![0, 6];
    let file = ods(&wb);
    assert!(content(&file).contains(r#"fo:break-before="page""#));
    let back = open(&file, "a.ods");
    let p = &back.sheets[0].page_setup;
    assert_eq!(p.row_breaks, [1, 2, 40]);
    assert_eq!(p.col_breaks, [0, 6]);
    // Rows without a height of their own keep the automatic one.
    assert!(back.sheets[0]
        .rows
        .get(&41)
        .is_none_or(|r| !r.custom_height));
}

#[test]
fn a_break_after_a_row_is_one_before_the_next() {
    let mut wb = corpus("page-1");
    wb.sheets[0].page_setup.row_breaks = vec![4];
    wb.sheets[0].page_setup.col_breaks = Vec::new();
    let file = with_content(&ods(&wb), |c| {
        c.replace(r#"fo:break-before="page""#, r#"fo:break-after="page""#)
    });
    assert_eq!(open(&file, "a.ods").sheets[0].page_setup.row_breaks, [5]);
}

#[test]
fn link_tips_come_back() {
    let mut wb = corpus("page-1");
    let at = *wb.sheets[0].cells.keys().next().unwrap();
    let tip = "Mở \"trang\" <này>\ndòng 2";
    wb.sheets[0].hyperlinks = vec![bo_model::sheet::Hyperlink {
        range: CellRange::single(bo_model::sheet::CellRef::new(at.0, at.1)),
        target: Some("https://example.com/".into()),
        tooltip: Some(tip.into()),
        ..Default::default()
    }];
    let back = open(&ods(&wb), "a.ods");
    assert_eq!(back.sheets[0].hyperlinks[0].tooltip.as_deref(), Some(tip));
}

#[test]
fn a_table_keeps_its_totals_row() {
    let mut seen = 0;
    for name in ["tables-1", "tables-2", "tables-3", "writer-pivot-totals-1"] {
        let wb = corpus(name);
        let back = open(&ods(&wb), "a.ods");
        for (a, b) in wb.sheets.iter().zip(&back.sheets) {
            for t in a.tables.iter().filter(|t| t.totals_row_count == Some(1)) {
                let u = b.tables.iter().find(|u| u.name == t.name).unwrap();
                assert_eq!(u.range, t.range, "{name}");
                assert_eq!(u.totals_row_count, Some(1));
                let totals = |t: &bo_model::sheet::Table| -> Vec<_> {
                    t.columns
                        .iter()
                        .map(|c| (c.totals_row_function.clone(), c.totals_row_label.clone()))
                        .collect()
                };
                assert_eq!(totals(u), totals(t), "{name}");
                seen += 1;
            }
        }
    }
    assert!(seen > 0);
}

fn filled(fill: Fill) -> (Workbook, (u32, u32)) {
    let mut wb = corpus("page-1");
    let at = *wb.sheets[0].cells.keys().next().unwrap();
    let mut xf = wb.styles.cell_xfs[0].clone();
    xf.fill_id = wb.styles.add_fill(fill);
    xf.apply_fill = Some(true);
    let id = wb.styles.add_xf(xf);
    wb.sheets[0].cells.get_mut(&at).unwrap().style = id;
    (wb, at)
}

fn fill_at(wb: &Workbook, at: (u32, u32)) -> Fill {
    let xf = wb.styles.xf(wb.sheets[0].cells[&at].style).unwrap();
    wb.styles.fills[xf.fill_id as usize].clone()
}

#[test]
fn pattern_and_gradient_fills_come_back_and_show_a_colour_elsewhere() {
    let pattern = Fill::Pattern(PatternFill {
        pattern: Some("darkUp".into()),
        fg: Some(SheetColor::rgb("FF0000")),
        bg: Some(SheetColor::rgb("0000FF")),
    });
    let gradient = |kind: Option<&str>, degree, left| {
        Fill::Gradient(GradientFill {
            kind: kind.map(str::to_owned),
            degree,
            left,
            stops: vec![
                (0.0, SheetColor::rgb("FFFFFF")),
                (0.4, SheetColor::rgb("112233")),
                (1.0, SheetColor::rgb("4472C4")),
            ],
            ..GradientFill::default()
        })
    };
    for (fill, shown) in [
        (pattern, "#800080"),
        (gradient(None, Some(90.0), None), "#A2B9E2"),
        (gradient(Some("path"), None, Some(0.5)), "#A2B9E2"),
    ] {
        let (wb, at) = filled(fill.clone());
        let file = ods(&wb);
        assert!(
            content(&file).contains(&format!(r#"fo:background-color="{shown}""#)),
            "{shown}"
        );
        assert_eq!(fill_at(&open(&file, "a.ods"), at), fill);
        // Another program that keeps only what it knows leaves the colour.
        let plain = with_content(&file, |c| {
            let mut out = String::new();
            let mut rest = c;
            while let Some(i) = rest.find(" bo:fill") {
                out.push_str(&rest[..i]);
                let value = rest[i..].find('"').unwrap() + i + 1;
                rest = &rest[value + rest[value..].find('"').unwrap() + 1..];
            }
            out + rest
        });
        assert_eq!(
            fill_at(&open(&plain, "a.ods"), at),
            Fill::solid(shown.trim_start_matches('#'))
        );
    }
}

#[test]
fn sparklines_keep_their_settings() {
    for name in ["sparklines-1", "sparklines-2", "writer-sparklines-1"] {
        let wb = corpus(name);
        let mut groups = wb.sheets[0].sparkline_groups.clone();
        assert_ne!(groups, []);
        let back = open(&ods(&wb), "a.ods");
        let mut after = back.sheets[0].sparkline_groups.clone();
        // Colours resolved to RGB, sheet names always quoted, foreign attributes gone.
        let plain = |s: &str| s.replace(['\'', '$'], "");
        for g in groups.iter_mut().chain(&mut after) {
            g.attrs.clear();
            g.colors = SparklineColors::default();
            g.date_range = g.date_range.as_deref().map(plain);
            for s in &mut g.sparklines {
                s.formula = s.formula.as_deref().map(plain);
            }
        }
        assert_eq!(after, groups, "{name}");
    }
}

#[test]
fn sparklines_of_libreoffice_are_read() {
    let wb = corpus("page-1");
    let name = wb.sheets[0].name.clone();
    let file = with_content(&ods(&wb), |c| {
        c.replacen(
            "</table:table>",
            &format!(
                concat!(
                    r#"<calcext:sparkline-groups><calcext:sparkline-group calcext:id="{{0}}" "#,
                    r##"calcext:type="column" calcext:line-width="0.0313in" calcext:display-empty-cells-as="gap" "##,
                    r##"calcext:negative="true" calcext:min-axis-type="custom" calcext:max-axis-type="group" "##,
                    r##"calcext:manual-min="-10" calcext:color-series="#2f6fb5"><calcext:sparklines>"##,
                    r#"<calcext:sparkline calcext:cell-address="'{0}'.F1" calcext:data-range="'{0}'.A1:'{0}'.D1"/>"#,
                    r#"</calcext:sparklines></calcext:sparkline-group></calcext:sparkline-groups></table:table>"#
                ),
                name
            ),
            1,
        )
    });
    let back = open(&file, "a.ods");
    let g = &back.sheets[0].sparkline_groups[0];
    assert_eq!(g.kind, SparklineType::Column);
    assert!(g.negative && !g.high);
    assert_eq!(
        (g.min_axis, g.max_axis),
        (SparklineAxis::Custom, SparklineAxis::Group)
    );
    assert_eq!(g.manual_min, Some(-10.0));
    assert_eq!(g.colors.series, Some(SheetColor::rgb("2F6FB5")));
    assert_eq!(g.sparklines[0].location.to_string(), "F1");
    assert_eq!(
        g.sparklines[0].formula.as_deref(),
        Some(format!("'{name}'!A1:D1").as_str())
    );
}

#[test]
fn threads_come_back_and_their_talk_is_in_the_note() {
    let mut seen = 0;
    for name in ["threaded-1", "threaded-2", "threaded-3"] {
        let wb = corpus(name);
        let file = ods(&wb);
        let back = open(&file, "a.ods");
        for (a, b) in wb.sheets.iter().zip(&back.sheets) {
            let threads = |w: &bo_model::sheet::Worksheet| {
                let mut v = w.threaded_comments.clone();
                for c in &mut v {
                    c.mentions.clear();
                    c.task = None;
                }
                v.sort_by(|x, y| x.id.cmp(&y.id));
                v
            };
            assert_eq!(threads(b), threads(a), "{name}");
            seen += a.threaded_comments.len();
        }
        for p in wb.persons.iter().filter(|p| {
            wb.sheets
                .iter()
                .flat_map(|s| &s.threaded_comments)
                .any(|c| c.person_id == p.id)
        }) {
            assert!(back.persons.contains(p), "{name}");
        }
        // A program that does not know the comments leaves their words in a note.
        let plain = open(
            &with_content(&file, |c| {
                let mut out = String::new();
                let mut rest = c;
                while let Some(i) = rest.find("<bo:comment ") {
                    out.push_str(&rest[..i]);
                    rest = &rest[i + rest[i..].find("/>").unwrap() + 2..];
                }
                out + rest
            }),
            "a.ods",
        );
        for (a, b) in wb.sheets.iter().zip(&plain.sheets) {
            assert_eq!(b.threaded_comments, []);
            for c in &a.threaded_comments {
                let note = b.comments.iter().find(|n| n.cell == c.cell).unwrap();
                let first_line = c.text.lines().next().unwrap_or_default();
                assert!(
                    note.plain().contains(first_line),
                    "{name}: {}",
                    note.plain()
                );
                assert!(!note.author.starts_with("tc="));
            }
        }
        // Edited there, the note is what counts.
        let edited = open(
            &with_content(&file, |c| {
                c.replace("</text:p><bo:comment ", " thêm</text:p><bo:comment ")
            }),
            "a.ods",
        );
        assert!(edited.sheets.iter().all(|s| s.threaded_comments.is_empty()));
    }
    assert!(seen > 0);
}

#[test]
fn spaces_of_a_linked_cell_are_outside_its_link() {
    // Calc keeps only the characters of a link: a text:s or text:tab in it would be lost.
    let mut doc = bo_odf::SpreadsheetDoc::default();
    let text = "Xem  trang  chủ ";
    let span = |text: &str, style: Option<&str>| bo_odf::TextSpan {
        text: text.into(),
        style: style.map(str::to_owned),
    };
    doc.text_styles.push(bo_odf::TextStyle {
        name: "T1".into(),
        bold: Some(true),
        ..Default::default()
    });
    doc.sheets.push(bo_odf::Sheet {
        name: "A".into(),
        cells: vec![bo_odf::Cell {
            value: bo_odf::CellValue::String(text.into()),
            link: Some("https://example.com/".into()),
            spans: vec![span("Xem", Some("T1")), span("  trang  chủ ", None)],
            row: 0,
            col: 0,
            formula: None,
            matrix: None,
            style: None,
            link_title: None,
        }],
        ..Default::default()
    });
    let file = bo_odf::write_ods(&doc).unwrap();
    let xml = content(&file);
    let mut links = 0;
    for l in xml.split("<text:a ").skip(1) {
        let l = &l[..l.find("</text:a>").unwrap()];
        assert!(!l.contains("<text:"), "{l}");
        links += 1;
    }
    assert!(links > 1);
    let back = bo_odf::read_ods(&file).unwrap();
    let c = &back.sheets[0].cells[0];
    assert_eq!(c.value, bo_odf::CellValue::String(text.into()));
    assert_eq!(c.link.as_deref(), Some("https://example.com/"));
}
