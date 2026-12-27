//! Sizes a column or a row needs for its text on a screen, as the reference has them.
//!
//! It counts whole pixels: every character has the advance the font's instructions give it at the
//! screen's size ([`FontManager::pixel_width`]), and around the text are the pixels ECMA-376
//! Part 1, §18.3.1.13 describes for a column, `2 · ⌈digit / 4⌉ + 1`, with the digit of the cell's
//! own font. All rules here were measured black-box at 120 dpi: 953 column widths of seven
//! default fonts and ten cell fonts, 90 widths a number just shows in, 162 wrapped rows.
//!
//! Drawing keeps the advances of the font. Pages of paper have the same with the dots of the
//! printer and other margins.

use crate::cell_layout::{wrap_lines, wrap_ranges};
use crate::geometry::{row_px, SheetMetrics, PT_PER_PX};
use crate::numfmt::Locale;
use crate::render::{format_cell, measure_cell};
use crate::rich::{self, RichFit};
use bo_model::sheet::{Cell, CellValue, Font, Stylesheet, Workbook};
use bo_text::{FaceId, FontManager};

/// Device pixels a point of a 96 dpi screen.
pub const PLAIN: f64 = 1.0 / PT_PER_PX;

/// The screen texts are fitted for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    /// Device pixels a point at 100 % zoom.
    pub ppp: f64,
    /// Widest digit of the workbook's first font there, pixels.
    digit: f64,
}

impl Screen {
    /// The screen of `ppp` device pixels a point for a workbook with `styles`.
    #[must_use]
    pub fn new(styles: &Stylesheet, fonts: &mut FontManager, ppp: f64) -> Screen {
        let font = styles.fonts.first().cloned().unwrap_or_default();
        let digit = FitFont::new(&font, fonts, ppp).map_or(7.0, |f| f.digit);
        Screen { ppp, digit }
    }

    /// Pixels beside a text `extent` wide in a column fitted to it: a wide text gets more room,
    /// a pixel for four digits of the default font. Italic text leans over at both ends.
    fn beside(&self, font: &FitFont, extent: f64) -> f64 {
        font.pad() + font.lean + (extent / (4.0 * self.digit)).floor().max(2.0)
    }
}

/// A cell's font on a screen.
#[derive(Debug, Clone)]
pub struct FitFont {
    face: FaceId,
    size: f64,
    /// Pixels per em.
    em: u16,
    ppp: f64,
    /// Widest digit, pixels.
    digit: f64,
    /// Pixels italic text leans over its end: a fifth of its ascent (measured black-box in
    /// three fonts from 8 to 36 points).
    lean: f64,
    /// The advances of the instructions are those of the font asked for.
    exact: bool,
}

impl FitFont {
    /// `font` at `ppp` device pixels a point; `None` when no font is loaded.
    pub fn new(font: &Font, fonts: &mut FontManager, ppp: f64) -> Option<FitFont> {
        let size = font.size.unwrap_or(11.0);
        let name = font.name.as_deref().unwrap_or("Calibri");
        let face = fonts.resolve(name, font.bold, font.italic)?;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let em = (size * ppp).round().clamp(1.0, 4_000.0) as u16;
        let mut out = FitFont {
            face,
            size,
            em,
            ppp,
            digit: 0.0,
            lean: 0.0,
            exact: fonts.has_pixels_of(face, name, em),
        };
        out.digit = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"]
            .iter()
            .map(|d| out.extent(fonts, d).round())
            .fold(1.0, f64::max);
        if font.italic {
            let info = fonts.info(face);
            let line =
                i32::from(info.ascender) - i32::from(info.descender) + i32::from(info.line_gap);
            // The part of the line that is above the baseline, about.
            let ascent = 0.79 * f64::from(line) / f64::from(info.units_per_em.max(1));
            out.lean = ((ascent * f64::from(em)).round() / 5.0).floor();
        }
        Some(out)
    }

    /// Everything widths depend on.
    pub(crate) fn hash_to(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        (self.face, self.em, self.exact).hash(h);
        for v in [self.size, self.ppp, self.digit, self.lean] {
            v.to_bits().hash(h);
        }
    }

    /// Whether the widths are those of the font asked for, to the pixel.
    #[must_use]
    pub fn exact(&self) -> bool {
        self.exact
    }

    /// Width of `text` in pixels.
    pub fn extent(&self, fonts: &mut FontManager, text: &str) -> f64 {
        self.lean
            + if self.exact {
                f64::from(fonts.pixel_width(self.face, text, self.em))
            } else {
                self.drawn(fonts, text) * self.ppp
            }
    }

    /// Width of `text` as it is drawn, points.
    pub(crate) fn drawn(&self, fonts: &mut FontManager, text: &str) -> f64 {
        #[allow(clippy::cast_possible_truncation)]
        let size = self.size as f32;
        f64::from(fonts.measure(self.face, text, size))
    }

    /// Pixels a column has around a number that just shows (§18.3.1.13).
    #[must_use]
    pub fn pad(&self) -> f64 {
        2.0 * (self.digit / 4.0).ceil() + 1.0
    }

    /// A quarter of a digit, up to whole pixels.
    pub(crate) fn quarter(&self) -> f64 {
        (self.digit / 4.0).ceil()
    }

    /// Half a digit, up to whole pixels.
    pub(crate) fn half_digit(&self) -> f64 {
        (self.digit / 2.0).ceil()
    }

    /// Dots a column has around a number that just shows on paper (measured black-box in 48
    /// columns, two fonts of 8, 11 and 16 points, as [`FitFont::paper_line_room`]).
    pub(crate) fn paper_pad(&self) -> f64 {
        2.0 * self.quarter() + 5.0
    }

    /// Points lines of a wrapped text have on paper in a column with `width` points left.
    pub(crate) fn paper_line_room(&self, width: f64) -> f64 {
        (width - (2.0 * self.quarter() + 6.0) / self.ppp).max(1.0 / self.ppp) + 1e-6
    }

    /// Points lines of a wrapped text have in a column with `width` points left for them:
    /// two pixels less than a number has.
    #[must_use]
    pub fn line_room(&self, width: f64) -> f64 {
        (width - (self.pad() + 2.0) / self.ppp).max(1.0 / self.ppp) + 1e-6
    }
}

/// Points a column needs for a number, and those from which on it shows: `None` when the widths
/// of the font are not known to the pixel.
pub fn number_width(
    wb: &Workbook,
    cell: &Cell,
    fonts: &mut FontManager,
    locale: &Locale,
    ppp: f64,
) -> Option<(f64, f64)> {
    let xf = wb.styles.xf(cell.style)?;
    let font = wb.styles.fonts.get(xf.font_id as usize)?;
    let fit = FitFont::new(font, fonts, ppp).filter(FitFont::exact)?;
    let screen = Screen::new(&wb.styles, fonts, ppp);
    let extent = fit.extent(fonts, &format_cell(wb, cell, locale).text);
    let shows = (extent + fit.pad()) / ppp;
    Some(((extent + screen.beside(&fit, extent)) / ppp, shows))
}

/// Width and height in points `cell` needs in a column `col_width` wide on `screen`, whose rows
/// are fitted at `row_ppp` device pixels a point. Turned text: [`measure_cell`].
#[allow(clippy::too_many_arguments)]
pub fn fit_cell(
    wb: &Workbook,
    cell: &Cell,
    fonts: &mut FontManager,
    locale: &Locale,
    metrics: SheetMetrics,
    screen: Screen,
    row_ppp: f64,
    col_width: f64,
) -> (f64, f64) {
    let xf = wb.styles.xf(cell.style);
    let align = xf.and_then(|x| x.alignment.as_ref());
    let turned = align
        .and_then(|a| a.text_rotation)
        .is_some_and(|r| r != 0 && (r <= 180 || r == 255));
    let font = xf
        .and_then(|x| wb.styles.fonts.get(x.font_id as usize))
        .or_else(|| wb.styles.fonts.first())
        .cloned()
        .unwrap_or_default();
    let fitted = if turned {
        None
    } else {
        FitFont::new(&font, fonts, screen.ppp)
    };
    let Some(fit) = fitted else {
        return measure_cell(wb, cell, fonts, locale, metrics, col_width);
    };
    let text = format_cell(wb, cell, locale).text;
    let indent = f64::from(align.and_then(|a| a.indent).unwrap_or(0)) * metrics.indent_pt;
    let ppp = screen.ppp;
    let wraps = align.is_some_and(|a| a.wrap_text) && !matches!(cell.value, CellValue::Number(_));
    let runs = rich::runs(cell, &text, &font);
    if let Some((runs, parts)) =
        runs.and_then(|r| RichFit::new(&r, fonts, ppp).map(|parts| (r, parts)))
    {
        let room = if wraps {
            fit.line_room(col_width - indent)
        } else {
            f64::INFINITY
        };
        let lines = wrap_ranges(&text, room, &mut |r| parts.extent(fonts, &text, &r) / ppp);
        // The margins are those of the font the text begins with (measured black-box).
        let first = parts.first().unwrap_or(&fit);
        let (mut width, mut height) = (0.0_f64, 0.0);
        for l in &lines {
            let extent = parts.extent(fonts, &text, l).round();
            let drawn = parts.drawn(fonts, &text, l);
            width = width
                .max(extent + screen.beside(first, extent))
                .max((drawn * ppp + 4.0 * PT_PER_PX * ppp).ceil());
            height += rich::line_px(&runs, &text, l, fonts, row_ppp);
        }
        return (width / ppp + indent, height / row_ppp);
    }
    let lines: Vec<String> = if wraps {
        let room = fit.line_room(col_width - indent);
        wrap_lines(&text, room, &mut |t| fit.extent(fonts, t) / ppp)
    } else {
        text.split('\n').map(str::to_owned).collect()
    };
    let (mut extent, mut drawn) = (0.0_f64, 0.0_f64);
    for l in &lines {
        extent = extent.max(fit.extent(fonts, l).round());
        drawn = drawn.max(fit.drawn(fonts, l));
    }
    // Never less than what is drawn needs with its margins.
    let width =
        (extent + screen.beside(&fit, extent)).max((drawn * ppp + 4.0 * PT_PER_PX * ppp).ceil());
    let name = font.name.as_deref().unwrap_or("Calibri");
    let line = row_px(name, font.size.unwrap_or(11.0), fonts, row_ppp);
    #[allow(clippy::cast_precision_loss)]
    let count = lines.len().max(1) as f64;
    (width / ppp + indent, line * count / row_ppp)
}
