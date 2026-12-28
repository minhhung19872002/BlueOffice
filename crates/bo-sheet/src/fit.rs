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
use std::collections::HashMap;
use std::ops::Range;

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

/// Widths of words in font units: shaping the same words for every cell and size takes long.
#[derive(Debug, Default)]
pub(crate) struct WordWidths(HashMap<FaceId, HashMap<Box<str>, f32>>);

impl WordWidths {
    /// Words remembered for a font; then it starts anew.
    const MAX: usize = 1 << 17;

    fn of(&mut self, fonts: &mut FontManager, face: FaceId, word: &str) -> f32 {
        if word.is_empty() {
            return 0.0;
        }
        let known = self.0.entry(face).or_default();
        if let Some(w) = known.get(word) {
            return *w;
        }
        if known.len() >= Self::MAX {
            known.clear();
        }
        let upem = f32::from(fonts.info(face).units_per_em);
        let w = fonts.measure(face, word, upem).round();
        known.insert(word.into(), w);
        w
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

    /// How many lines `text` has with `room` points for each. A line is measured again with
    /// every word that comes to it: only the word is, with the space before it.
    pub(crate) fn lines(
        &self,
        fonts: &mut FontManager,
        words: &mut WordWidths,
        room: f64,
        text: &str,
    ) -> usize {
        // Letters that join or come from several fonts have no width of their own.
        let plain = bo_text::is_simple_script(text)
            && text
                .split('\n')
                .all(|p| fonts.itemize(self.face, p).len() <= 1);
        let upem = f32::from(fonts.info(self.face).units_per_em);
        #[allow(clippy::cast_possible_truncation)]
        let size = self.size as f32;
        // The part measured last, in font units or pixels.
        let mut last = (0..0, 0.0f32);
        let mut measure = |r: Range<usize>| {
            if !plain {
                return self.extent(fonts, &text[r]) / self.ppp;
            }
            let more = r.start == last.0.start
                && last.0.end > r.start
                && text[r.clone()]
                    .get(last.0.len()..)
                    .is_some_and(|t| t.starts_with(' '));
            let from = if more { last.0.end } else { r.start };
            let part = &text[from..r.end];
            #[allow(clippy::cast_precision_loss)]
            let width = if self.exact {
                fonts.pixel_width(self.face, part, self.em) as f32
            } else if more {
                let word = &part[1..];
                let before = text[..from].chars().next_back().map_or(0, char::len_utf8);
                let after = word.chars().next().map_or(0, char::len_utf8);
                // The space, and what kerning takes away on both sides of it.
                let joint = words.of(fonts, self.face, &text[from - before..=from + after])
                    - words.of(fonts, self.face, &text[from - before..from])
                    - words.of(fonts, self.face, &word[..after]);
                joint + words.of(fonts, self.face, word)
            } else {
                words.of(fonts, self.face, part)
            };
            last = (r, if more { last.1 + width } else { width });
            if self.exact {
                (self.lean + f64::from(last.1)) / self.ppp
            } else {
                (self.lean + f64::from(last.1 * size / upem) * self.ppp) / self.ppp
            }
        };
        wrap_ranges(text, room, &mut measure).len()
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines measured word by word are those of whole lines, with the kerning beside spaces.
    #[test]
    fn lines_measured_by_words_are_those_of_whole_lines() {
        let texts = [
            "Item 12 has a text of some words\nin lines",
            "AV To Ty. P, A VA Yo  double  spaces ",
            " leading and Averyveryverylongwordwithoutanyspace end",
            "Tiếng Việt có dấu, từng chữ một\n\nsau dòng trống",
            "mixed עברית and हिन्दी with 漢字 here",
            "",
        ];
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        let (mut several, mut exact) = (0, std::collections::BTreeSet::new());
        for kerning in [false, true] {
            let mut fonts = FontManager::new();
            fonts.set_kerning(kerning);
            fonts.add_fonts_from_dir(&dir);
            // The same for all sizes and fonts, as it is kept for a workbook.
            let mut words = WordWidths::default();
            for name in ["Calibri", "Arial", "Times New Roman"] {
                for (size, italic) in [(8.0, false), (9.5, true), (11.0, false), (18.0, false)] {
                    let font = Font {
                        name: Some(name.into()),
                        size: Some(size),
                        italic,
                        ..Font::default()
                    };
                    for ppp in [PLAIN, 5.0 / 3.0, 2.0] {
                        let fit = FitFont::new(&font, &mut fonts, ppp).unwrap();
                        exact.insert(fit.exact());
                        for text in texts {
                            for room in (4..260).step_by(3).map(f64::from) {
                                let mut whole =
                                    |r: Range<usize>| fit.extent(&mut fonts, &text[r]) / ppp;
                                let lines = wrap_ranges(text, room, &mut whole).len();
                                let by_word = fit.lines(&mut fonts, &mut words, room, text);
                                let case = (kerning, name, size, ppp, room);
                                assert_eq!(by_word, lines, "{text:?} {case:?}");
                                several += usize::from(lines > 2);
                            }
                        }
                    }
                }
            }
        }
        assert!(several > 1000 && exact.len() == 2, "{several} {exact:?}");
    }
}
