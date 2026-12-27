//! The region of the user: separators and date patterns of everything drawn from a number format
//! (ECMA-376 Part 1, §18.8.31) follow it, whatever the language of the interface is.
//!
//! A host sets it once, before it opens a file: the desktop from the Windows region settings, the
//! web from the browser. Without it (command line, servers, tests) the locale is the fixed
//! [`Locale::default`], so what they draw depends on no machine.

use std::sync::{Mutex, OnceLock, RwLock};

use serde::Deserialize;

use super::{format_code_from_windows, Locale};

/// Regional settings as the system names them; what is absent keeps the values of `language`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Region {
    /// Language tag of the region (`vi-VN`, `de-DE`): names of months and days, currency.
    pub language: String,
    /// Decimal separator.
    pub decimal: Option<String>,
    /// Thousands separator.
    pub thousands: Option<String>,
    /// Separator of lists.
    pub list: Option<String>,
    /// Short date as a Windows pattern (`dd/MM/yyyy`).
    pub short_date: Option<String>,
    /// Long date as a Windows pattern (`dddd, d MMMM yyyy`).
    pub long_date: Option<String>,
    /// Long time as a Windows pattern (`HH:mm:ss`).
    pub long_time: Option<String>,
    /// Paper of the region (`paperSize` code, §18.3.1.63); absent: the one `language` stands for.
    pub paper: Option<u32>,
}

/// Territories whose paper is Letter (CLDR supplemental data, `paperSize`); A4 elsewhere.
const LETTER: [&str; 14] = [
    "BZ", "CA", "CL", "CO", "CR", "GT", "MX", "NI", "PA", "PH", "PR", "SV", "US", "VE",
];

/// Paper of the region a language tag names: `en-US` 1 (Letter), `vi-VN` 9 (A4). A bare `en`
/// is read as American English, like its numbers.
fn paper_of(tag: &str) -> u32 {
    let letter = tag.eq_ignore_ascii_case("en")
        || tag
            .split(['-', '_'])
            .skip(1)
            .any(|part| LETTER.iter().any(|l| l.eq_ignore_ascii_case(part)));
    if letter {
        1
    } else {
        9
    }
}

/// The locale and the paper of the region ([`set_region`]).
static REGION: RwLock<Option<(Locale, u32)>> = RwLock::new(None);

/// Numbers and dates of this process follow `region`.
pub fn set_region(region: &Region) {
    if let Ok(mut r) = REGION.write() {
        let paper = region.paper.filter(|p| *p > 0);
        *r = Some((
            region.locale(),
            paper.unwrap_or_else(|| paper_of(&region.language)),
        ));
    }
}

/// The default printer's paper (`paperSize` code), which goes before the region's; nothing
/// happens without a region.
pub fn set_region_paper(paper: u32) {
    if let Ok(mut r) = REGION.write() {
        if let Some((_, p)) = r.as_mut().filter(|_| paper > 0) {
            *p = paper;
        }
    }
}

/// The locale of the region when a host has set one.
#[must_use]
pub fn region_locale() -> Option<Locale> {
    REGION.read().ok().and_then(|r| r.map(|(l, _)| l))
}

/// The paper of the region (`paperSize` code) when a host has set one: sheets without a paper
/// size of their own are printed on it.
#[must_use]
pub fn region_paper() -> Option<u32> {
    REGION.read().ok().and_then(|r| r.map(|(_, p)| p))
}

/// `code` for the life of the process: a locale keeps static patterns, and only a few distinct
/// ones exist, so each is kept once.
fn keep(code: String) -> Option<&'static str> {
    static SEEN: OnceLock<Mutex<Vec<&'static str>>> = OnceLock::new();
    let mut seen = SEEN.get_or_init(|| Mutex::new(Vec::new())).lock().ok()?;
    if let Some(s) = seen.iter().find(|s| **s == code) {
        return Some(s);
    }
    let s: &'static str = Box::leak(code.into_boxed_str());
    seen.push(s);
    Some(s)
}

/// A Windows date or time pattern as the format code a locale keeps.
fn pattern(p: Option<&str>) -> Option<&'static str> {
    let code = format_code_from_windows(p?);
    if code.is_empty() {
        None
    } else {
        keep(code)
    }
}

impl Region {
    /// The locale numbers and dates of this region are written in. Names of months and days exist
    /// in Vietnamese and English; other regions show the English ones.
    #[must_use]
    pub fn locale(&self) -> Locale {
        let vi = self
            .language
            .get(..2)
            .is_some_and(|t| t.eq_ignore_ascii_case("vi"));
        let base = if vi { Locale::VI_VN } else { Locale::EN_US };
        base.with_dates(
            self.short_date.as_deref(),
            self.long_date.as_deref(),
            self.long_time.as_deref(),
        )
        .with_separators(
            self.decimal.as_deref(),
            self.thousands.as_deref(),
            self.list.as_deref(),
        )
    }
}

impl Locale {
    /// The locale of the user's region ([`set_region`]), the default one until it is set.
    #[must_use]
    pub fn of_region() -> Locale {
        region_locale().unwrap_or_default()
    }

    /// This locale with other separators: a missing one, a digit or a sign of numbers keeps the
    /// present one, and no two are the same character.
    #[must_use]
    pub fn with_separators(
        self,
        decimal: Option<&str>,
        thousands: Option<&str>,
        list: Option<&str>,
    ) -> Locale {
        let sign = |s: Option<&str>| {
            s.and_then(|s| s.chars().next())
                .filter(|c| !c.is_ascii_digit() && !matches!(c, '-' | '+'))
        };
        let decimal = sign(decimal).unwrap_or(self.decimal);
        let mut thousands = sign(thousands).unwrap_or(self.thousands);
        if thousands == decimal {
            thousands = if decimal == '.' { ',' } else { '.' };
        }
        // A comma cannot separate the fields of numbers that have one.
        let mut list = sign(list).unwrap_or(self.list);
        if list == decimal {
            list = if decimal == ',' { ';' } else { ',' };
        }
        Locale {
            decimal,
            thousands,
            list,
            ..self
        }
    }

    /// This locale with the date and time patterns of Windows (`M/d/yyyy`, `h:mm:ss tt`); absent
    /// or empty ones stay.
    #[must_use]
    pub fn with_dates(
        self,
        short_date: Option<&str>,
        long_date: Option<&str>,
        long_time: Option<&str>,
    ) -> Locale {
        Locale {
            short_date: pattern(short_date).unwrap_or(self.short_date),
            long_date: pattern(long_date).unwrap_or(self.long_date),
            long_time: pattern(long_time).unwrap_or(self.long_time),
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_region_gives_separators_and_patterns() {
        let l = Region {
            language: "de-DE".into(),
            decimal: Some(",".into()),
            thousands: Some(".".into()),
            short_date: Some("dd.MM.yyyy".into()),
            long_time: Some("HH:mm:ss".into()),
            ..Region::default()
        }
        .locale();
        assert_eq!((l.decimal, l.thousands), (',', '.'));
        assert_eq!((l.short_date, l.long_time), ("dd.mm.yyyy", "hh:mm:ss"));
        // The list separator of American English is the decimal sign here.
        assert_eq!(l.list, ';');
        assert_eq!(l.long_date, Locale::EN_US.long_date);
    }

    #[test]
    fn the_paper_follows_the_territory() {
        for (tag, paper) in [
            ("en-US", 1),
            ("en", 1),
            ("es-MX", 1),
            ("vi-VN", 9),
            ("en-GB", 9),
        ] {
            assert_eq!(paper_of(tag), paper, "{tag}");
        }
    }

    #[test]
    fn a_language_alone_is_enough() {
        let of = |tag: &str| {
            Region {
                language: tag.into(),
                ..Region::default()
            }
            .locale()
        };
        assert_eq!(of("vi-VN"), Locale::VI_VN);
        assert_eq!(of("en-US"), Locale::EN_US);
    }

    #[test]
    fn both_separators_never_are_the_same_sign() {
        let of = |decimal: &str, thousands: &str| {
            let l = Region {
                language: "en-US".into(),
                decimal: Some(decimal.into()),
                thousands: Some(thousands.into()),
                ..Region::default()
            }
            .locale();
            (l.decimal, l.thousands)
        };
        assert_eq!(of(",", ","), (',', '.'));
        assert_eq!(of(",", ""), (',', '.'));
        assert_eq!(of("", "."), ('.', ','));
        assert_eq!(of("5", "-"), ('.', ','));
    }
}
