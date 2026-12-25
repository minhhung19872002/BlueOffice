//! Table styles on the page (ECMA-376 Part 1, §17.7.6): which part's shading each cell gets,
//! as the desktop word processor paints the same tables (measured on its exported pages), and
//! what the parts give to text and borders.
// Integration tests may unwrap.
#![allow(clippy::unwrap_used)]

use bo_layout::{layout_document, LayoutCache, LayoutDocument, PageItem};
use bo_model::table_style::{TablePart, TablePartKind as K};
use bo_model::write::{Raw, TableProps};
use bo_model::{
    Block, Border, Borders, Cell, Color, Document, HalfPoints, ParaProps, Paragraph, Row, Run,
    RunProps, Section, Style, StyleKind, Table, Twips,
};
use bo_text::FontManager;

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color { r, g, b }
}

const COLORS: [(K, char, Color); 8] = [
    (K::Band1Horz, 'g', rgb(0, 192, 0)),
    (K::FirstRow, 'R', rgb(255, 0, 0)),
    (K::LastRow, 'r', rgb(128, 0, 0)),
    (K::FirstCol, 'B', rgb(0, 0, 255)),
    (K::LastCol, 'b', rgb(0, 0, 128)),
    (K::NwCell, 'M', rgb(255, 0, 255)),
    (K::SeCell, 'n', rgb(128, 64, 0)),
    (K::Band2Vert, 'c', rgb(0, 255, 255)),
];

fn part(kind: K) -> TablePart {
    let mut p = TablePart::new(kind);
    p.cell.shading = COLORS.iter().find(|c| c.0 == kind).map(|c| c.2);
    p
}

fn style(parts: Vec<TablePart>, bands: bool) -> Style {
    let mut s = Style::new("T", "T", StyleKind::Table);
    s.table_parts = parts;
    let mut t = TableProps::default();
    if bands {
        t.unknown = vec![
            Raw::new(r#"<w:tblStyleRowBandSize w:val="1"/>"#, 0),
            Raw::new(r#"<w:tblStyleColBandSize w:val="1"/>"#, 0),
        ];
    }
    s.tblpr = Some(t);
    s
}

fn layout(s: Style, look: Option<&str>, rows: usize, cols: usize) -> LayoutDocument {
    layout_with(s, look, rows, cols, |_| ())
}

fn layout_with(
    s: Style,
    look: Option<&str>,
    rows: usize,
    cols: usize,
    change: impl FnOnce(&mut Table),
) -> LayoutDocument {
    let cell = || Cell {
        blocks: vec![Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![Run::text("x", RunProps::default())],
        ))],
        ..Default::default()
    };
    let mut t = Table {
        grid: vec![Twips(1600); cols],
        rows: (0..rows)
            .map(|_| Row {
                cells: (0..cols).map(|_| cell()).collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    t.props.style = Some("T".into());
    if let Some(v) = look {
        let xml = format!(r#"<w:tblLook w:val="{v}"/>"#);
        t.props.unknown = vec![Raw::new(xml, 0)];
    }
    change(&mut t);
    let mut d = Document {
        default_run: RunProps {
            font: Some("Times New Roman".into()),
            size: Some(HalfPoints(24)),
            ..Default::default()
        },
        sections: vec![Section::new(vec![Block::Table(t)])],
        ..Default::default()
    };
    d.styles.styles.push(s);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let mut fm = FontManager::new();
    fm.add_fonts_from_dir(&dir);
    layout_document(&d, &mut fm, &mut LayoutCache::new()).unwrap()
}

/// One letter per cell, `.` for no shading: the rectangle under each cell's text.
fn painted(l: &LayoutDocument, cols: usize) -> Vec<String> {
    let page = &l.pages[0];
    let cells: Vec<char> = page
        .lines
        .iter()
        .flat_map(|l| &l.fragments)
        .map(|f| {
            let hit = page.items.iter().rev().find_map(|i| match i {
                PageItem::Rect {
                    x, y, w, h, color, ..
                } if *x <= f.x && f.x < x + w && *y < f.y && f.y < y + h => Some(*color),
                _ => None,
            });
            hit.map_or('.', |c| COLORS.iter().find(|k| k.2 == c).unwrap().1)
        })
        .collect();
    cells.chunks(cols).map(|r| r.iter().collect()).collect()
}

#[test]
fn parts_are_painted_as_the_reference_paints_them() {
    let all = || COLORS[..7].iter().map(|c| part(c.0)).collect::<Vec<_>>();
    let on = |bands, look| painted(&layout(style(all(), bands), look, 6, 5), 5);
    // Every flag; the style has no band size, so no bands.
    assert_eq!(
        on(false, Some("01E0")),
        ["MRRRR", "B...b", "B...b", "B...b", "B...b", "rrrrn"]
    );
    // Without tblLook: header row and first column.
    assert_eq!(on(false, None)[..2], ["MRRRR", "B...."]);
    assert_eq!(
        on(true, Some("05E0")),
        ["MRRRR", "Bgggb", "B...b", "Bgggb", "B...b", "rrrrn"]
    );
    // Vertical bands over horizontal ones, from the top without a formatted header.
    let s = style(vec![part(K::Band1Horz), part(K::Band2Vert)], true);
    assert_eq!(
        painted(&layout(s, Some("0020"), 2, 5), 5),
        ["gcgcg", ".c.c."]
    );
}

#[test]
fn header_gives_bold_text_and_its_own_line() {
    let mut head = TablePart::new(K::FirstRow);
    head.rpr.bold = Some(true);
    head.rpr.color = Some(rgb(255, 0, 0));
    head.cell.borders = Some(Borders {
        bottom: Some(Border::single(18)),
        ..Default::default()
    });
    let mut s = style(vec![head], false);
    s.tblpr.as_mut().unwrap().borders = Some(Borders::all(&Border::single(8)));
    let l = layout(s, None, 3, 2);
    let f: Vec<_> = l.pages[0].lines.iter().flat_map(|l| &l.fragments).collect();
    assert_ne!(f[0].face, f[2].face);
    assert_eq!(f[0].color, rgb(255, 0, 0));
    assert_eq!(f[2].face, f[4].face);
    assert_eq!(f[2].color, Color::BLACK);
    let thick = |y0: f32, y1: f32| {
        l.pages[0].items.iter().any(|i| {
            matches!(i, PageItem::Rule { y1: a, y2: b, width, .. }
                if *width > 2.0 && (a - b).abs() < 0.01 && *a > y0 && *a < y1)
        })
    };
    assert!(thick(f[0].y, f[2].y), "line under the header");
    assert!(!thick(f[2].y, f[4].y));
}

/// Two columns, three rows, 1 pt lines; `cells` override the borders of single cells.
/// Returns the baselines of the five texts of the first column and below, and the rules.
fn bordered(cells: &[(usize, usize, Borders)]) -> (Vec<f32>, Vec<(f32, f32)>) {
    let mut s = style(vec![], false);
    s.tblpr.as_mut().unwrap().borders = Some(Borders::all(&Border::single(8)));
    let cells = cells.to_vec();
    let l = layout_with(s, None, 3, 2, move |t| {
        for (r, c, b) in cells {
            t.rows[r].cells[c].props.borders = Some(b);
        }
    });
    let f: Vec<_> = l.pages[0].lines.iter().flat_map(|l| &l.fragments).collect();
    let rules = l.pages[0].items.iter().filter_map(|i| match i {
        PageItem::Rule {
            x1,
            x2,
            y1,
            y2,
            width,
            style,
            ..
        } if (y1 - y2).abs() < 0.01 && x2 - x1 > 20.0 => {
            let half = width * if style == "double" { 1.5 } else { 0.5 };
            Some((y1 - half, y1 + half))
        }
        _ => None,
    });
    (f.iter().map(|f| f.y).collect(), rules.collect())
}

fn top(b: Border) -> Borders {
    Borders {
        top: Some(b),
        ..Default::default()
    }
}

fn bottom(b: Border) -> Borders {
    Borders {
        bottom: Some(b),
        ..Default::default()
    }
}

/// Extra distance between the first two rows, against the reference's exported pages.
#[test]
fn wider_border_between_rows_makes_room_for_itself() {
    let plain = bordered(&[]).0;
    let line = plain[2] - plain[0];
    let double = Border {
        style: "double".into(),
        ..Border::single(12)
    };
    let nil = Border {
        style: "nil".into(),
        ..Border::single(0)
    };
    let gap = |c: &[(usize, usize, Borders)]| {
        let y = bordered(c).0;
        assert!((y[2] - y[3]).abs() < 0.01, "both cells of the row move");
        y[2] - y[0] - line
    };
    let thick = || bottom(Border::single(18));
    for (cells, extra) in [
        (vec![(0, 0, thick()), (0, 1, thick())], 1.25),
        (vec![(1, 0, top(Border::single(24)))], 2.0),
        (vec![(0, 0, thick()), (1, 0, top(nil))], 1.25),
        (vec![(0, 0, bottom(Border::single(36)))], 3.5),
        (vec![(0, 0, bottom(double))], 3.5),
    ] {
        let got = gap(&cells);
        assert!((got - extra).abs() < 0.02, "{got} for {extra}: {cells:?}");
    }
}

/// No line may cover the text above it (the tails of `g` were cut off).
#[test]
fn lines_between_rows_stay_clear_of_the_text_above() {
    let (y, rules) = bordered(&[(0, 0, bottom(Border::single(18)))]);
    let descent = 12.0 * 0.21;
    for base in &y {
        for (a, b) in &rules {
            assert!(*b < *base || *a >= base + descent, "{a}..{b} over {base}");
        }
    }
}
