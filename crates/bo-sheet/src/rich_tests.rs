//! Text in several fonts against the sizes the reference gives the same thirteen cells at
//! 120 dpi (measured black-box).
use crate::fit::{fit_cell, Screen};
use crate::geometry::{SheetGeometry, SheetMetrics};
use crate::numfmt::Locale;
use crate::render::{render_viewport, RenderOptions};
use crate::viewport::Viewport;
use bo_model::sheet::{
    Cell, CellAlignment, CellValue, CellXf, Font, SheetColor, TextRun, Workbook, Worksheet,
};
use bo_render::{Command, Rgba};
use bo_text::FontManager;

const PPP: f64 = 5.0 / 3.0;

fn fonts() -> FontManager {
    let mut fm = FontManager::new();
    fm.set_kerning(false);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    fm.add_fonts_from_dir(&dir);
    fm
}

fn font(size: f64) -> Font {
    Font {
        name: Some("Calibri".into()),
        size: Some(size),
        ..Font::default()
    }
}

/// Runs of `(text, change of the font)`, in cells of 11 or of `base` points.
fn book(base: f64, wrap: bool, runs: &[(&str, &str)]) -> Workbook {
    let mut wb = Workbook::new();
    wb.styles = bo_model::sheet::Stylesheet::default_styles();
    wb.styles.fonts[0] = font(11.0);
    let font_id = wb.styles.add_font(font(base));
    let style = wb.styles.add_xf(CellXf {
        font_id,
        alignment: Some(CellAlignment {
            wrap_text: wrap,
            ..CellAlignment::default()
        }),
        ..CellXf::default()
    });
    let part = |(text, look): &(&str, &str)| {
        let mut f = font(base);
        match *look {
            "b" => f.bold = true,
            "i" => f.italic = true,
            "red" => {
                f.bold = true;
                f.color = Some(SheetColor {
                    rgb: Some("FFFF0000".into()),
                    ..SheetColor::default()
                });
            }
            "sup" => f.vert_align = Some("superscript".into()),
            "sub" => f.vert_align = Some("subscript".into()),
            "arial" => f.name = Some("Arial".into()),
            "" => {}
            size => f.size = Some(size.parse().unwrap()),
        }
        TextRun {
            text: (*text).to_owned(),
            font: (!look.is_empty()).then_some(f),
        }
    };
    let mut cell = Cell::new(CellValue::RichText(runs.iter().map(part).collect()));
    cell.style = style;
    let mut ws = Worksheet::new("S");
    ws.set_cell(0, 0, cell);
    wb.sheets = vec![ws];
    wb
}

fn fitted(wb: &Workbook, width: f64) -> (f64, f64) {
    let mut fonts = fonts();
    let screen = Screen::new(&wb.styles, &mut fonts, PPP);
    let cell = wb.sheets[0].cell(0, 0).unwrap();
    let locale = Locale::default();
    let metrics = SheetMetrics::default();
    let (w, h) = fit_cell(wb, cell, &mut fonts, &locale, metrics, screen, PPP, width);
    ((w * PPP).round(), (h * PPP).round())
}

#[test]
fn columns_and_rows_fit_text_in_several_fonts() {
    let mut facts: Vec<((f64, f64), (f64, f64))> = Vec::new();
    let one = |base: f64, runs: &[(&str, &str)]| fitted(&book(base, false, runs), 100.0);
    facts.push((
        one(11.0, &[("Red bold", "red"), (" and plain", "")]),
        (147.0, 24.0),
    ));
    facts.push((
        one(11.0, &[("Big ", ""), ("word", "20"), (" here", "")]),
        (143.0, 43.0),
    ));
    let h2o = [
        ("x", ""),
        ("2", "sup"),
        (" and H", ""),
        ("2", "sub"),
        ("O end", ""),
    ];
    facts.push((one(11.0, &h2o), (119.0, 28.0)));
    facts.push((one(20.0, &[("all eleven here", "11")]), (115.0, 24.0)));
    facts.push((
        one(20.0, &[("part", "11"), (" eleven here", "")]),
        (205.0, 43.0),
    ));
    facts.push((
        one(11.0, &[("line", "i"), (" u and strike", "")]),
        (130.0, 24.0),
    ));
    let h2o = [
        ("x", ""),
        ("2", "sup"),
        (" and H", ""),
        ("2", "sub"),
        ("O twenty", ""),
    ];
    facts.push((one(20.0, &h2o), (261.0, 52.0)));
    facts.push((
        one(11.0, &[("Arial", "arial"), (" word inside", "")]),
        (133.0, 24.0),
    ));

    // A column of twenty characters: 20 · 9 + 5 pixels.
    let lines = |runs: &[(&str, &str)]| (0.0, fitted(&book(11.0, true, runs), 187.0 / PPP).1);
    facts.push((
        lines(&[("Big", "20"), (" first line\nsecond line\nthird line", "")]),
        (0.0, 91.0),
    ));
    facts.push((
        lines(&[
            ("small line\nsecond ", ""),
            ("big", "20"),
            (" line\nthird", ""),
        ]),
        (0.0, 91.0),
    ));
    facts.push((
        lines(&[
            ("bold word that wraps", "b"),
            (" over several lines here", ""),
        ]),
        (0.0, 48.0),
    ));
    facts.push((lines(&[("a\nb\n", ""), ("c", "20")]), (0.0, 91.0)));
    facts.push((lines(&[("a", "8"), ("\nb\nc", "")]), (0.0, 72.0)));
    let wrong: Vec<_> = facts.iter().filter(|(got, want)| got != want).collect();
    assert!(wrong.is_empty(), "(got, measured): {wrong:?}");
}

fn drawn(wb: &Workbook, paper: bool) -> Vec<(String, f32, f32, Rgba, u32)> {
    let mut fonts = fonts();
    let geom = SheetGeometry::for_display(
        &wb.sheets[0],
        &wb.styles,
        &mut fonts,
        PPP,
        &|c| c.value.as_text().unwrap_or_default(),
        &mut crate::geometry::RowFits::default(),
    );
    let geom = if paper {
        geom.for_print(&wb.sheets[0], &wb.styles, &mut fonts)
    } else {
        geom
    };
    let view = Viewport::new(400.0, 200.0);
    let opts = RenderOptions {
        paper,
        headers: Some(false),
        ..RenderOptions::default()
    };
    render_viewport(wb, 0, &geom, &view, &opts, &mut fonts)
        .commands
        .into_iter()
        .filter_map(|c| match c {
            Command::Glyphs {
                text,
                size,
                y,
                color,
                face,
                ..
            } => Some((text, size, y, color, face)),
            _ => None,
        })
        .collect()
}

#[test]
fn parts_are_drawn_in_their_own_fonts_on_screen_and_on_paper() {
    for paper in [false, true] {
        let got = drawn(&book(11.0, false, &[("Đỏ đậm", "red"), (" và", "")]), paper);
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got[0].0, "Đỏ đậm");
        assert_eq!(got[0].3, Rgba(255, 0, 0, 255));
        assert_eq!(got[1].3, Rgba(0, 0, 0, 255));
        assert_ne!(got[0].4, got[1].4, "bold is another face");

        let got = drawn(
            &book(20.0, false, &[("x", ""), ("2", "sup"), ("y", "sub")]),
            paper,
        );
        assert!((got[1].1 - 13.33).abs() < 0.01, "{got:?}");
        assert!((got[0].2 - got[1].2 - 10.0).abs() < 0.01, "{got:?}");
        assert!((got[2].2 - got[0].2 - 4.0).abs() < 0.01, "{got:?}");

        // The second line is as far below the first as its large word needs.
        let got = drawn(&book(11.0, true, &[("a\nb ", ""), ("big", "20")]), paper);
        assert_eq!(got.len(), 3, "{got:?}");
        assert!(got[1].2 - got[0].2 > 20.0, "{got:?}");
        assert_eq!(got[1].2, got[2].2);
    }
}

/// Columns fitted to eight italic letters (Calibri 11, 14 and 20): 6, 8 and 12 pixels more than
/// for upright ones.
#[test]
fn italic_text_gets_room_for_its_lean() {
    for (size, px) in [(11.0, 87.0), (14.0, 113.0), (20.0, 162.0)] {
        let mut wb = book(size, false, &[("nnnnnnnn", "")]);
        wb.sheets[0].cells.get_mut(&(0, 0)).unwrap().value = CellValue::Text("nnnnnnnn".into());
        let style = wb.sheets[0].cell(0, 0).unwrap().style;
        let font = wb.styles.xf(style).unwrap().font_id as usize;
        wb.styles.fonts[font].italic = true;
        assert_eq!(fitted(&wb, 100.0).0, px, "{size} pt");
    }
}

/// Turned text takes all its parts, as high as the largest (measured black-box, in points; ours
/// fits turned text on the fractional widths of the fonts, up to two points off).
// source: ECMA-376 Part 1, §18.8.1 textRotation, §18.4.4 r
#[test]
fn turned_text_in_several_fonts_is_fitted_in_them() {
    let small: [(&str, &str); 3] = [("Small", "b"), (" and ", ""), ("large", "")];
    let large: [(&str, &str); 3] = [("Small", "b"), (" and ", ""), ("large", "20")];
    for (runs, turn, want) in [
        (&small, 45, (63.0, 60.6)),
        (&large, 45, (85.2, 82.2)),
        (&small, 90, (19.2, 73.2)),
        (&large, 90, (30.6, 93.0)),
        (&small, 180, (19.2, 73.2)),
        (&small, 30, (71.4, 49.2)),
        (&large, 30, (94.2, 68.4)),
    ] {
        let mut wb = book(11.0, false, runs);
        let old = wb.sheets[0].cells[&(0, 0)].style;
        let font_id = wb.styles.xf(old).unwrap().font_id;
        let style = wb.styles.add_xf(CellXf {
            font_id,
            alignment: Some(CellAlignment {
                text_rotation: Some(turn),
                ..CellAlignment::default()
            }),
            ..CellXf::default()
        });
        wb.sheets[0].cells.get_mut(&(0, 0)).unwrap().style = style;
        let (w, h) = fitted(&wb, 100.0);
        let got = (w / PPP, h / PPP);
        assert!(
            (got.0 - want.0).abs() < 2.5 && (got.1 - want.1).abs() < 2.5,
            "{turn} {}: {got:?} for {want:?}",
            runs[2].1
        );
    }
}
