//! Locale data used by the number-format engine.

use std::sync::atomic::{AtomicBool, Ordering};

/// Separators and names used when formatting values.
///
/// Separators always come from the locale passed by the caller (the user's
/// regional settings); a locale tag inside a format code (`[$-409]`) only
/// switches month/day names and AM/PM designators, as described for
/// `numFmt` locale tags in ECMA-376 Part 1, §18.8.31.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Locale {
    /// Windows LCID (e.g. `0x42A` vi-VN, `0x409` en-US).
    pub lcid: u32,
    /// Decimal separator.
    pub decimal: char,
    /// Thousands (grouping) separator.
    pub thousands: char,
    /// Separator of lists: fields of CSV text, arguments of a typed formula.
    pub list: char,
    /// Full month names (`mmmm`).
    pub months: [&'static str; 12],
    /// Abbreviated month names (`mmm`).
    pub months_short: [&'static str; 12],
    /// Full day names, Sunday first (`dddd`).
    pub days: [&'static str; 7],
    /// Abbreviated day names, Sunday first (`ddd`).
    pub days_short: [&'static str; 7],
    /// AM designator (`AM/PM`, `A/P`).
    pub am: &'static str,
    /// PM designator (`AM/PM`, `A/P`).
    pub pm: &'static str,
    /// Format code used for built-in id 14 (short date).
    pub short_date: &'static str,
    /// Format code used for `[$-F800]` (system long date).
    pub long_date: &'static str,
    /// Format code used for `[$-F400]` (system long time).
    pub long_time: &'static str,
    /// Currency symbol used by built-in currency formats 5–8.
    pub currency: &'static str,
    /// Currency symbol placed after the number (vi-VN) or before (en-US).
    pub currency_after: bool,
    /// Text shown for the logical value TRUE.
    pub true_text: &'static str,
    /// Text shown for the logical value FALSE.
    pub false_text: &'static str,
    /// Names given to new tables, a number added (the user's interface language).
    pub table_name: &'static str,
    /// Names given to table columns without a header, a number added.
    pub column_name: &'static str,
}

impl Locale {
    /// Vietnamese (Vietnam): `.` thousands, `,` decimal, `dd/mm/yyyy`, `₫`.
    pub const VI_VN: Locale = Locale {
        lcid: 0x42A,
        decimal: ',',
        thousands: '.',
        list: ';',
        months: [
            "Tháng Một",
            "Tháng Hai",
            "Tháng Ba",
            "Tháng Tư",
            "Tháng Năm",
            "Tháng Sáu",
            "Tháng Bảy",
            "Tháng Tám",
            "Tháng Chín",
            "Tháng Mười",
            "Tháng Mười Một",
            "Tháng Mười Hai",
        ],
        months_short: [
            "Thg 1", "Thg 2", "Thg 3", "Thg 4", "Thg 5", "Thg 6", "Thg 7", "Thg 8", "Thg 9",
            "Thg 10", "Thg 11", "Thg 12",
        ],
        days: [
            "Chủ Nhật",
            "Thứ Hai",
            "Thứ Ba",
            "Thứ Tư",
            "Thứ Năm",
            "Thứ Sáu",
            "Thứ Bảy",
        ],
        days_short: ["CN", "T2", "T3", "T4", "T5", "T6", "T7"],
        am: "SA",
        pm: "CH",
        short_date: "dd/mm/yyyy",
        long_date: "dddd, dd mmmm yyyy",
        long_time: "hh:mm:ss",
        currency: "₫",
        currency_after: true,
        true_text: "TRUE",
        false_text: "FALSE",
        table_name: "Bảng",
        column_name: "Cột ",
    };

    /// English (United States): `,` thousands, `.` decimal, `m/d/yyyy`, `$`.
    pub const EN_US: Locale = Locale {
        lcid: 0x409,
        decimal: '.',
        thousands: ',',
        list: ',',
        months: [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ],
        months_short: [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ],
        days: [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ],
        days_short: ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
        am: "AM",
        pm: "PM",
        short_date: "m/d/yyyy",
        long_date: "dddd, mmmm d, yyyy",
        long_time: "h:mm:ss AM/PM",
        currency: "$",
        currency_after: false,
        true_text: "TRUE",
        false_text: "FALSE",
        table_name: "Table",
        column_name: "Column",
    };

    /// This locale with the generated names of `other`: the interface may speak another
    /// language than the numbers.
    #[must_use]
    pub fn with_names_of(self, other: &Locale) -> Locale {
        Locale {
            table_name: other.table_name,
            column_name: other.column_name,
            ..self
        }
    }

    /// The generated names are Vietnamese: texts the engine writes into a workbook
    /// (reports, subtotal labels, …) follow them, not the separators or the date patterns,
    /// which are the user's regional settings.
    #[must_use]
    pub fn vietnamese_names(&self) -> bool {
        self.table_name == Locale::VI_VN.table_name
    }

    /// Locale for a Windows LCID, if known. Only the language part is compared.
    pub fn from_lcid(lcid: u32) -> Option<Locale> {
        match lcid & 0xFFFF {
            0x42A => Some(Locale::VI_VN),
            0x409 | 0x809 | 0x0C09 | 0x1009 => Some(Locale::EN_US),
            _ => None,
        }
    }
}

impl Default for Locale {
    /// BlueOffice defaults to Vietnamese (product brief: vi-VN first).
    fn default() -> Self {
        Locale::VI_VN
    }
}

/// The interface of this process speaks English ([`set_interface_language`]).
static ENGLISH: AtomicBool = AtomicBool::new(false);

/// The language of the interface: texts that charts of documents and slides generate (`Increase`,
/// `Linear (Series 1)`, `Other`) follow it. Vietnamese until it is set.
pub fn set_interface_language(tag: &str) {
    let english = tag.get(..2).is_some_and(|t| t.eq_ignore_ascii_case("en"));
    ENGLISH.store(english, Ordering::Relaxed);
}

impl Locale {
    /// The separators of the region ([`Locale::of_region`]) with the generated names of the interface's language
    /// ([`set_interface_language`]).
    #[must_use]
    pub fn of_interface() -> Self {
        if ENGLISH.load(Ordering::Relaxed) {
            Locale::of_region().with_names_of(&Locale::EN_US)
        } else {
            Locale::of_region().with_names_of(&Locale::VI_VN)
        }
    }
}

/// Number format code (§18.8.31) for a Windows date / time pattern of the user's region
/// (`M/d/yyyy`, `dd-MMM-yy`, `h:mm:ss tt`, `HH:mm`): month `M` becomes `m`, 24-hour `H`
/// becomes `h`, `tt` / `t` becomes `AM/PM`, quoted text stays quoted, era `g` is dropped.
#[must_use]
pub fn format_code_from_windows(pattern: &str) -> String {
    let mut out = String::new();
    let mut chars = pattern.chars().peekable();
    let mut ampm = false;
    while let Some(c) = chars.next() {
        match c {
            'M' => out.push('m'),
            'H' => out.push('h'),
            'd' | 'y' | 'h' | 'm' | 's' | '/' | '-' | '.' | ':' | ' ' | ',' => out.push(c),
            't' => {
                while chars.peek() == Some(&'t') {
                    chars.next();
                }
                if !ampm {
                    out.push_str("AM/PM");
                    ampm = true;
                }
            }
            'g' => {}
            '\'' => {
                out.push('"');
                for n in chars.by_ref() {
                    if n == '\'' {
                        break;
                    }
                    out.push(n);
                }
                out.push('"');
            }
            other => {
                out.push('\\');
                out.push(other);
            }
        }
    }
    out.trim().to_owned()
}

#[cfg(test)]
mod windows_pattern_tests {
    use super::format_code_from_windows as f;

    #[test]
    fn windows_patterns_become_format_codes() {
        assert_eq!(f("M/d/yyyy"), "m/d/yyyy");
        assert_eq!(f("dd/MM/yyyy"), "dd/mm/yyyy");
        assert_eq!(f("dd-MMM-yy"), "dd-mmm-yy");
        assert_eq!(f("h:mm:ss tt"), "h:mm:ss AM/PM");
        assert_eq!(f("HH:mm"), "hh:mm");
        assert_eq!(f("'Ngày' d"), "\"Ngày\" d");
    }
}
