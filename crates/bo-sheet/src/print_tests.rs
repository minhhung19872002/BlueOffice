//! Rows, columns and text of a page in dots of 600 dpi against those the reference prints
//! (measured black-box in its PDF files).
use crate::geometry::{SheetGeometry, SheetMetrics, DOTS, PAGE_PPP};
use crate::render::{render_viewport, RenderOptions};
use crate::shapes::{marker, markers_of};
use crate::viewport::Viewport;
use bo_model::sheet::{
    Cell, CellAlignment, CellRef, CellValue, CellXf, Font, RowInfo, Stylesheet, Workbook, Worksheet,
};
use bo_render::Command;
use bo_text::FontManager;

fn fonts() -> FontManager {
    let mut fm = FontManager::new();
    fm.set_kerning(false);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    fm.add_fonts_from_dir(&dir);
    fm
}

fn font(name: &str, size: f64) -> Font {
    Font {
        name: Some(name.into()),
        size: Some(size),
        ..Font::default()
    }
}

/// A sheet with rows of `px` pixels at 120 dpi under a first row of the default height.
fn book(name: &str, size: f64, px: &[f64]) -> Workbook {
    let mut wb = Workbook::new();
    wb.styles = Stylesheet::default_styles();
    wb.styles.fonts[0] = font(name, size);
    let mut ws = Worksheet::new("S");
    for (r, px) in (1..).zip(px) {
        ws.rows.insert(
            r,
            RowInfo {
                height: Some(px / PAGE_PPP),
                custom_height: true,
                ..RowInfo::default()
            },
        );
    }
    wb.sheets = vec![ws];
    wb
}

fn paper(wb: &Workbook, fonts: &mut FontManager) -> SheetGeometry {
    let ws = &wb.sheets[0];
    SheetGeometry::for_display(
        ws,
        &wb.styles,
        fonts,
        PAGE_PPP,
        &|c| c.value.as_text().unwrap_or_default(),
        &mut crate::geometry::RowFits::default(),
    )
    .for_print(ws, &wb.styles, fonts)
}

#[test]
fn rows_grow_as_a_row_of_the_default_font_does() {
    for (name, size, own, rows) in [
        (
            "Calibri",
            11.0,
            121.0,
            &[(35.0, 176.0), (43.0, 216.0), (100.0, 504.0)][..],
        ),
        ("Calibri", 8.0, 90.0, &[(35.0, 185.0), (43.0, 227.0)]),
    ] {
        let px: Vec<f64> = rows.iter().map(|r| r.0).collect();
        let g = paper(&book(name, size, &px), &mut fonts());
        let dots = |r: u32| (g.row_height(r) * DOTS * 100.0).round() / 100.0;
        assert_eq!(dots(0), own, "{name} {size}");
        for (r, (px, want)) in (1..).zip(rows) {
            assert_eq!(dots(r), *want, "{name} {size}, {px} px");
        }
    }
    // Known difference: a row of Arial 10 has 103 dots in the reference and one more here (the
    // heights are rounded from the font's design; the reference may use a table of the font).
    let g = paper(&book("Arial", 10.0, &[100.0]), &mut fonts());
    assert!((g.row_height(0) * DOTS - 103.0).abs() < 1.1);
    assert!((g.row_height(1) * DOTS - 468.0).abs() < 5.1);
}

/// Baselines in dots below the top of the row, and left edges, of texts in `sizes` in one row.
fn drawn(sizes: &[f64], vertical: Option<&str>) -> (Vec<(f64, f64)>, f64) {
    let mut wb = book("Calibri", 11.0, &[]);
    for (c, size) in (0..).zip(sizes) {
        let font_id = wb.styles.add_font(font("Calibri", *size));
        let style = wb.styles.add_xf(CellXf {
            font_id,
            alignment: vertical.map(|v| CellAlignment {
                vertical: Some(v.into()),
                ..CellAlignment::default()
            }),
            ..CellXf::default()
        });
        let mut cell = Cell::new(CellValue::Text("nH".into()));
        cell.style = style;
        wb.sheets[0].set_cell(0, c, cell);
    }
    let mut fonts = fonts();
    let g = paper(&wb, &mut fonts);
    let opts = RenderOptions {
        paper: true,
        headers: Some(false),
        ..RenderOptions::default()
    };
    let view = Viewport::new(400.0, 200.0);
    let page = render_viewport(&wb, 0, &g, &view, &opts, &mut fonts);
    let texts = page.commands.into_iter().filter_map(|c| match c {
        Command::Glyphs { x, y, .. } => Some((f64::from(x) * DOTS, f64::from(y) * DOTS)),
        _ => None,
    });
    let texts = (0..).zip(texts);
    let at = texts.map(|(c, (x, y))| ((x - g.col_x(c) * DOTS).round(), y.round()));
    (at.collect(), (g.row_height(0) * DOTS).round())
}

/// Four dots and a quarter of a digit of the cell's own font at the left.
#[test]
fn text_begins_a_quarter_of_a_digit_inside_its_cell() {
    let (at, _) = drawn(&[11.0, 16.0, 20.0, 28.0], None);
    let left: Vec<f64> = at.iter().map(|a| a.0).collect();
    assert_eq!(left, [16.0, 21.0, 26.0, 34.0]);
}

#[test]
fn the_texts_of_a_row_have_one_baseline_that_of_the_largest() {
    let (at, _) = drawn(&[11.0, 20.0, 8.0], None);
    assert!(at.iter().all(|a| a.1 == at[1].1), "{at:?}");
    let (alone, row) = drawn(&[11.0], None);
    // Measured 32.5 dots above the middle of the line under the row.
    assert!(
        (31.0..=33.0).contains(&(row - alone[0].1)),
        "{alone:?} {row}"
    );
}

/// Offsets of drawings count in the columns and rows of the screen.
#[test]
fn drawings_grow_with_their_rows_and_columns() {
    let wb = book("Calibri", 11.0, &[100.0]);
    let g = paper(&wb, &mut fonts());
    let at = CellRef::new(1, 1);
    // Half of a row of 60 pt and of a column of 48 pt.
    let (x, y) = marker(&g, at, (24 * 12_700, 30 * 12_700));
    assert!((x - g.col_x(1) - g.col_width(1) / 2.0).abs() < 0.01, "{x}");
    assert!((y - g.row_y(1) - 30.24).abs() < 0.01, "{y}");
    let r = crate::geometry::Rect {
        x,
        y,
        w: 0.0,
        h: 0.0,
    };
    let (cell, off) = markers_of(&g, r).0;
    assert_eq!(cell, at);
    assert!((off.0 - 24 * 12_700).abs() < 3 && (off.1 - 30 * 12_700).abs() < 3);
    // Nothing grows where nothing is printed.
    let screen = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
    assert_eq!((screen.stretch(1), screen.stretch_row(1)), (1.0, 1.0));
}

// source: ECMA-376 Part 1, §18.3.1.13 col/@width; the widths as saved at 96 and at 120 dpi
#[test]
fn widths_tell_the_screen_of_the_rows() {
    let mut fonts = fonts();
    let mut wb = Workbook::new();
    wb.styles = Stylesheet::default_styles();
    for (width, dpi) in [
        (Some(50.710_937_5), 96.0),
        (Some(50.777_343_75), 120.0),
        // Of no screen, of several, and none at all.
        (Some(50.3), 96.0),
        (Some(20.0), 96.0),
        (None, 96.0),
    ] {
        let ws = &mut wb.sheets[0];
        ws.cols = (width.iter())
            .map(|w| bo_model::sheet::ColInfo {
                min: 0,
                max: 0,
                width: Some(*w),
                ..Default::default()
            })
            .collect();
        let ppp = crate::geometry::page_ppp(ws, &wb.styles, &mut fonts);
        assert!((ppp - dpi / 72.0).abs() < 1e-9, "{width:?}: {ppp}");
    }
}
