//! How a number stands in the formula bar and in the cell editor, and which number formats
//! give way to what is typed.
//!
//! The text follows the kind of the cell's number format, not its digits: a percentage is
//! edited as one (`50%`), a date in the short date form of the region, a part of the day in
//! its long time form; amounts, fractions and scientific formats show the bare number.

use bo_model::sheet::Stylesheet;
use bo_sheet::numfmt::{
    format_code, format_number, FormatOptions, Locale, NumberFormat, TypedFormat,
};

/// Longest number written out; a longer one is written with an exponent.
const LONGEST: usize = 21;
/// Days after the last date (9999-12-31), §18.17.4.1.
const AFTER_LAST: f64 = 2_958_466.0;
/// Days between the 1900 and the 1904 date systems.
const SHIFT_1904: f64 = 1462.0;

/// `n` with the 15 digits a spreadsheet keeps: `0,5`, `100000000000000000000`, `1E+21`.
pub(super) fn plain(n: f64, locale: &Locale) -> String {
    if n == 0.0 || !n.is_finite() {
        return "0".to_owned();
    }
    let kept: f64 = format!("{n:.14e}").parse().unwrap_or(n);
    let all = format!("{}", kept.abs());
    let body = if all.len() <= LONGEST {
        all
    } else {
        let sci = format!("{:e}", kept.abs());
        let (digits, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
        let exp: i32 = exp.parse().unwrap_or(0);
        let sign = if exp < 0 { '-' } else { '+' };
        format!("{digits}E{sign}{:02}", exp.abs())
    };
    let sign = if n < 0.0 { "-" } else { "" };
    format!("{sign}{}", body.replace('.', &locale.decimal.to_string()))
}

/// The number `n` of a cell with the number format `fmt_id` as it is edited.
pub(super) fn number(
    n: f64,
    styles: &Stylesheet,
    fmt_id: u32,
    locale: &Locale,
    date1904: bool,
) -> String {
    if fmt_id == 0 {
        return plain(n, locale);
    }
    let format = NumberFormat::parse_with(&format_code(styles, fmt_id, locale), locale);
    if format.is_percent() {
        return format!("{}%", plain(n * 100.0, locale));
    }
    let end = AFTER_LAST - if date1904 { SHIFT_1904 } else { 0.0 };
    if !format.is_date() || n < 0.0 || n >= end {
        return plain(n, locale);
    }
    // §18.8.31: a day is named when the format shows one or the number has one, a time when
    // the format shows one or the number has a part of a day.
    let day = format.has_day() || n >= 1.0;
    let time = format.has_time() || n.fract() != 0.0;
    let opts = FormatOptions {
        locale: *locale,
        date1904,
    };
    let part = |code: &str| format_number(n, code, &opts).text;
    match (day, time) {
        // The parts are two spaces apart.
        (true, true) => part(&format!("{}  {}", locale.short_date, locale.long_time)),
        (true, false) => part(locale.short_date),
        (false, _) => part(locale.long_time),
    }
}

/// Whether what was typed changes the number format `current` of a cell, which is not
/// General: a percentage typed into a date, an amount or an exponent into a percentage.
/// Other formats stay.
pub(super) fn takes_over(
    styles: &Stylesheet,
    current: u32,
    typed: &TypedFormat,
    locale: &Locale,
) -> bool {
    let now = NumberFormat::parse_with(&format_code(styles, current, locale), locale);
    match typed {
        TypedFormat::Builtin(9 | 10) => now.is_date(),
        TypedFormat::Builtin(11) | TypedFormat::Code(_) => now.is_percent(),
        TypedFormat::Builtin(_) => false,
    }
}

impl super::SheetEngine {
    /// Whether the cell shows percentages: a digit typed over it brings its percent sign.
    #[must_use]
    pub fn is_percent(&self, sheet: usize, row: u32, col: u32) -> bool {
        let Ok(wb) = self.wb() else { return false };
        let Some(ws) = wb.sheets.get(sheet) else {
            return false;
        };
        let style = bo_sheet::style_area::style_at(ws, row, col);
        let id = wb.styles.xf(style).map_or(0, |x| x.num_fmt_id);
        NumberFormat::parse_with(&format_code(&wb.styles, id, &self.locale), &self.locale)
            .is_percent()
    }
}

#[cfg(test)]
mod tests {
    use super::super::SheetEngine;
    use super::*;
    use serde_json::json;

    fn text(n: f64, code: &str) -> String {
        let mut styles = Stylesheet::default();
        let id = bo_sheet::style::num_fmt_id(&mut styles, code);
        number(n, &styles, id, &Locale::EN_US, false)
    }

    #[test]
    fn numbers_as_measured() {
        for (n, shown) in [
            (0.5, "0.5"),
            (-1234.5, "-1234.5"),
            (1e20, "100000000000000000000"),
            (1e21, "1E+21"),
            (1.234_567_890_123_45e15, "1234567890123450"),
            (1.234_567_890_123_45e25, "1.23456789012345E+25"),
            (1.5e-9, "0.0000000015"),
            (1.234_567_89e-10, "0.000000000123456789"),
            (0.000_123_456_789_012_345, "0.000123456789012345"),
            (1e-19, "0.0000000000000000001"),
            (1e-20, "1E-20"),
            (0.1 + 0.2, "0.3"),
        ] {
            assert_eq!(plain(n, &Locale::EN_US), shown);
        }
        assert_eq!(plain(0.5, &Locale::VI_VN), "0,5");
        for code in ["$#,##0.00", "# ?/?", "0.00E+00", "#,##0", "@"] {
            assert_eq!(text(1234.5, code), "1234.5", "{code}");
        }
    }

    #[test]
    fn percentages_as_measured() {
        for (n, code, shown) in [
            (0.5, "0%", "50%"),
            (0.12345, "0%", "12.345%"),
            (0.123_456_789_012_345, "0%", "12.3456789012345%"),
            (1e-7, "0%", "0.00001%"),
            (-0.5, "0%", "-50%"),
            (12_345.678, "0.0%", "1234567.8%"),
            (0.07, "0%", "7%"),
            (0.29, "0%", "29%"),
            (0.5, "0.0%;[Red]-0.0%", "50%"),
            (0.5, "\"x \"0%", "50%"),
        ] {
            assert_eq!(text(n, code), shown, "{code}");
        }
    }

    #[test]
    fn dates_and_times_as_measured() {
        for (n, code, shown) in [
            (45_000.0, "d-mmm-yy", "3/15/2023"),
            (45_000.0, "yyyy", "3/15/2023"),
            (45_000.5, "m/d/yyyy", "3/15/2023  12:00:00 PM"),
            (45_000.123_456, "m/d/yyyy h:mm", "3/15/2023  2:57:47 AM"),
            (45_000.0, "h:mm", "3/15/2023  12:00:00 AM"),
            (0.0, "m/d/yyyy", "1/0/1900"),
            (60.0, "m/d/yyyy", "2/29/1900"),
            (0.25, "m/d/yyyy", "1/0/1900  6:00:00 AM"),
            (-1.0, "m/d/yyyy", "-1"),
            (0.5, "h:mm", "12:00:00 PM"),
            (0.0, "h:mm", "12:00:00 AM"),
            (0.123_456_7, "mm:ss.0", "2:57:47 AM"),
            (0.999_999_99, "h:mm:ss", "12:00:00 AM"),
            (1.5, "[h]:mm:ss", "1/1/1900  12:00:00 PM"),
            (2_958_465.0, "m/d/yyyy", "12/31/9999"),
            (2_958_466.0, "m/d/yyyy", "2958466"),
        ] {
            assert_eq!(text(n, code), shown, "{n} {code}");
        }
    }

    /// What the bar shows can be entered again: the value and the format stay.
    #[test]
    fn entering_the_shown_text_changes_nothing() {
        for locale in ["en-US", "vi-VN"] {
            let mut e = SheetEngine::with_bundled_fonts();
            e.set_locale(locale);
            e.new_workbook("Book1.xlsx").unwrap();
            for (row, (value, code)) in [
                ("0.123", "0%"),
                ("45000.75", "dd/mm/yyyy"),
                ("45000", "h:mm"),
                ("0.25", "h:mm"),
                ("1234.5", "#,##0.00"),
            ]
            .into_iter()
            .enumerate()
            {
                let row = row as u32;
                let typed = if locale == "vi-VN" {
                    value.replace('.', ",")
                } else {
                    value.to_owned()
                };
                e.set_input(0, row, 0, &typed).unwrap();
                let at = json!({ "r0": row, "c0": 0, "r1": row, "c1": 0 });
                let format = json!({ "cmd": "format", "sheet": 0, "range": at,
                    "patch": { "numFmt": code } });
                e.exec_json(&format.to_string()).unwrap();
                let before = e.cell(0, row, 0).unwrap();
                e.set_input(0, row, 0, &before.input).unwrap();
                let after = e.cell(0, row, 0).unwrap();
                assert_eq!(before.input, after.input, "{locale} {code}");
                assert_eq!(before.display, after.display, "{locale} {code}");
            }
        }
    }

    #[test]
    fn formats_that_give_way() {
        let mut e = SheetEngine::with_bundled_fonts();
        e.set_locale("en-US");
        e.new_workbook("Book1.xlsx").unwrap();
        for (row, (code, typed, display)) in [
            ("0%", "5%", "5%"),
            ("0%", "1/2%", "1%"),
            ("0%", "$5", "$5"),
            ("0%", "1e2%", "1.00E+00"),
            ("m/d/yyyy", "5%", "5%"),
            ("m/d/yyyy", "5", "1/5/1900"),
            ("#,##0.00", "5%", "0.05"),
            ("h:mm", "3:15 PM", "15:15"),
        ]
        .into_iter()
        .enumerate()
        {
            let row = row as u32;
            let at = json!({ "r0": row, "c0": 0, "r1": row, "c1": 0 });
            let format = json!({ "cmd": "format", "sheet": 0, "range": at,
                "patch": { "numFmt": code } });
            e.exec_json(&format.to_string()).unwrap();
            e.set_input(0, row, 0, typed).unwrap();
            let shown = e.cell(0, row, 0).unwrap().display;
            assert_eq!(shown.trim(), display, "{typed} into {code}");
        }
    }
}
