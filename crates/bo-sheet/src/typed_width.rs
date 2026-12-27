//! Columns that widen by themselves for a typed number.
//!
//! ECMA-376 Part 1, §18.3.1.13 `col/@bestFit`: when numbers are typed into a cell of a
//! column whose width was never set by hand, the column is resized to display the number,
//! and it only ever gets wider. A width set by hand (`customWidth` without `bestFit`) stays.
//! Text and formula results never widen a column.
//!
//! A number in General format shows fewer decimals when it does not fit, so only whole
//! numbers count there, with at most the eleven characters General shows (longer ones are
//! drawn in scientific notation).

use crate::geometry::SheetMetrics;
use crate::numfmt::Locale;
use bo_model::sheet::{Cell, CellRef, CellValue, Workbook, Worksheet};
use bo_text::FontManager;

/// Points of [`needed`] that are free space: a number is only drawn as `#` when the column is
/// narrower than its width without them (6 px measured, 4 px kept free when drawn).
const SLACK: f64 = 1.5;

/// Digits of the longest whole number General shows in full.
const GENERAL_DIGITS: i32 = 11;

/// Whether column `c` follows its contents and cell (`r`, `c`) holds a typed number.
#[must_use]
pub fn may_widen(wb: &Workbook, ws: &Worksheet, r: u32, c: u32) -> bool {
    let Some(cell) = ws.cell(r, c) else {
        return false;
    };
    if cell.formula.is_some() || !matches!(cell.value, CellValue::Number(_)) {
        return false;
    }
    let fixed = ws
        .col_info(c)
        .is_some_and(|i| i.hidden || i.width.is_some() && i.custom_width && !i.best_fit);
    let fitted = wb
        .styles
        .xf(cell.style)
        .and_then(|x| x.alignment.as_ref())
        .is_some_and(|a| a.shrink_to_fit || a.text_rotation.is_some_and(|t| t != 0));
    let at = CellRef::new(r, c);
    let over = crate::across::is_centred_over(ws, &wb.styles, &ws.merges, at);
    !fixed && !fitted && !over && ws.merge_at(at).is_none()
}

/// Width in points that cell (`r`, `c`) needs for its number and the one from which on the number
/// shows on a screen of `ppp` pixels a point; `None` when it adapts to its column (decimals of a
/// General number).
#[allow(clippy::too_many_arguments)]
pub fn needed(
    wb: &Workbook,
    sheet: usize,
    r: u32,
    c: u32,
    fonts: &mut FontManager,
    locale: &Locale,
    metrics: SheetMetrics,
    ppp: f64,
) -> Option<(f64, f64)> {
    let cell = wb.sheets.get(sheet)?.cell(r, c)?;
    let CellValue::Number(n) = cell.value else {
        return None;
    };
    // A number never wraps: the width of the column plays no part.
    let mut width = |cell: &Cell| {
        crate::fit::number_width(wb, cell, fonts, locale, ppp).unwrap_or_else(|| {
            let w = crate::render::measure_cell(wb, cell, fonts, locale, metrics, f64::INFINITY).0;
            (w, w - SLACK)
        })
    };
    let general = wb.styles.xf(cell.style).is_none_or(|x| x.num_fmt_id == 0);
    if !general {
        return Some(width(cell));
    }
    if n.fract() != 0.0 {
        return None;
    }
    let text = if n.abs() < 10f64.powi(GENERAL_DIGITS) {
        format!("{n:.0}")
    } else {
        // Six significant digits and the exponent, as General draws it.
        let e = n.abs().log10().floor() as i32;
        let m = format!("{:.5}", n / 10f64.powi(e));
        let m = m.trim_end_matches('0').trim_end_matches('.');
        format!("{m}E+{e:02}")
    };
    let mut drawn = Cell::new(CellValue::Text(text));
    drawn.style = cell.style;
    Some(width(&drawn))
}
