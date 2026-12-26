//! Built-in formats of form fields while a form is filled: numbers, percentages, dates, times
//! and the special formats that readers know by the names of their usual script calls
//! (ISO 32000-2 §12.7.6.4 JavaScript actions in `/AA /F /K /V`, §12.6.3 Table 199). Scripts are
//! read, never run. A child of `fill31`.
//!
//! What is stored in `/V` is plain: numbers with a point and no grouping, digits of a zip code,
//! a date as its format writes it; what is shown comes from the format.
use std::fmt::Write as _;

/// How a field shows and takes its value.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) enum Rule {
    /// As typed.
    #[default]
    Plain,
    Number {
        decimals: usize,
        sep: u8,
        negative: u8,
        currency: String,
        before: bool,
    },
    Percent {
        decimals: usize,
        sep: u8,
    },
    /// Date and time in a pattern (`dd/mm/yyyy`, `HH:MM`).
    Date(String),
    /// 0 zip, 1 zip + 4, 2 phone, 3 social security number.
    Special(u8),
    /// `9` digit, `A` letter, `O` letter or digit, `X` any; the rest stands as it is.
    Mask(String),
}

/// Arguments of the first `name(…)` call in `js`; strings lose their quotes and escapes.
pub(super) fn call(js: &str, name: &str) -> Option<Vec<String>> {
    let rest = js.get(js.find(name)? + name.len()..)?.trim_start();
    let mut it = rest.strip_prefix('(')?.chars();
    let (mut args, mut cur, mut depth) = (Vec::new(), String::new(), 0);
    let mut quote = None;
    while let Some(c) = it.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), '\\') => match it.next()? {
                'u' => {
                    let hex: String = it.by_ref().take(4).collect();
                    cur.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                'n' => cur.push('\n'),
                c => cur.push(c),
            },
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') if depth > 0 => depth -= 1,
            (None, ')') => {
                args.push(cur);
                return Some(args);
            }
            (None, ',') if depth == 0 => args.push(std::mem::take(&mut cur)),
            (None, c) if c.is_whitespace() => {}
            (None, c) => cur.push(c),
        }
    }
    None
}

/// The rule of a field from its format and keystroke scripts.
pub(super) fn rule(format: &str, keystroke: &str) -> Rule {
    let int = |a: &[String], i: usize| a.get(i).and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
    let decimals = |a: &[String]| usize::from(int(a, 0)).min(12);
    let either = |f: &str, k: &str| call(format, f).or_else(|| call(keystroke, k));
    if let Some(a) = either("AFNumber_Format", "AFNumber_Keystroke") {
        return Rule::Number {
            decimals: decimals(&a),
            sep: int(&a, 1),
            negative: int(&a, 2),
            currency: a.get(4).cloned().unwrap_or_default(),
            before: a.get(5).is_none_or(|s| s != "false" && s != "0"),
        };
    }
    if let Some(a) = either("AFPercent_Format", "AFPercent_Keystroke") {
        return Rule::Percent {
            decimals: decimals(&a),
            sep: int(&a, 1),
        };
    }
    for name in ["AFDate", "AFTime"] {
        let ex = either(&format!("{name}_FormatEx"), &format!("{name}_KeystrokeEx"));
        if let Some(p) = ex.and_then(|a| a.into_iter().next()) {
            return Rule::Date(p);
        }
    }
    if let Some(a) = either("AFTime_Format", "AFTime_Keystroke") {
        let p = ["HH:MM", "h:MM tt", "HH:MM:ss", "h:MM:ss tt"];
        return Rule::Date(p[usize::from(int(&a, 0)).min(3)].into());
    }
    if let Some(a) = either("AFDate_Format", "AFDate_Keystroke") {
        return super::super::DATE_FORMATS
            .get(usize::from(int(&a, 0)))
            .map_or(Rule::Plain, |p| Rule::Date((*p).into()));
    }
    if let Some(m) = call(keystroke, "AFSpecial_KeystrokeEx").and_then(|a| a.into_iter().next()) {
        return Rule::Mask(m);
    }
    if let Some(a) = either("AFSpecial_Format", "AFSpecial_Keystroke") {
        return Rule::Special(int(&a, 0).min(3));
    }
    Rule::Plain
}

/// Grouping and decimal marks of a separator style.
fn marks(sep: u8) -> (Option<char>, char) {
    match sep {
        0 => (Some(','), '.'),
        1 => (None, '.'),
        2 => (Some('.'), ','),
        3 => (None, ','),
        _ => (Some('\''), '.'),
    }
}

/// `text` as a plain number (`-1234.5`): grouping, blanks and the currency are left out.
/// `None` when it is not a number.
fn plain_number(text: &str, sep: u8, currency: &str) -> Option<String> {
    let mut t = text.trim().to_owned();
    if !currency.trim().is_empty() {
        t = t.replace(currency.trim(), "");
    }
    let t: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    let (t, brackets) = match t.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        Some(t) => (t, true),
        None => (t.as_str(), false),
    };
    let (t, minus) = match t.strip_prefix(['-', '\u{2212}']) {
        Some(t) => (t, true),
        None => (t.strip_prefix('+').unwrap_or(t), false),
    };
    let (group, point) = marks(sep);
    let (int, frac) = t.split_once(point).unwrap_or((t, ""));
    let group = group.unwrap_or(if point == ',' { '.' } else { ',' });
    let mut frac = frac.to_owned();
    let int = if int.contains(group) {
        // A grouping mark stands before three digits; one before another number of digits can
        // only be the other decimal mark (the key pad's).
        let parts: Vec<&str> = int.split(group).collect();
        let grouped = matches!(parts[0].len(), 1..=3) && parts[1..].iter().all(|p| p.len() == 3);
        match parts.as_slice() {
            _ if grouped => parts.concat(),
            [int, tail] if frac.is_empty() && !t.contains(point) => {
                (*tail).clone_into(&mut frac);
                (*int).to_owned()
            }
            _ => return None,
        }
    } else {
        int.to_owned()
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if !digits(&int) || !digits(&frac) || (int.is_empty() && frac.is_empty()) {
        return None;
    }
    let int = int.trim_start_matches('0');
    let mut out = String::new();
    if minus != brackets && !(int.is_empty() && frac.bytes().all(|b| b == b'0')) {
        out.push('-');
    }
    out.push_str(if int.is_empty() { "0" } else { int });
    if !frac.is_empty() {
        out.push('.');
        out.push_str(&frac);
    }
    Some(out)
}

/// The number a stored value means: plain, or written by another program with the marks of the
/// field's style.
pub(super) fn stored_number(v: &str, rule: &Rule) -> Option<f64> {
    if let Ok(n) = v.trim().parse::<f64>() {
        return n.is_finite().then_some(n);
    }
    let (sep, currency) = match rule {
        Rule::Number { sep, currency, .. } => (*sep, currency.as_str()),
        Rule::Percent { sep, .. } => (*sep, ""),
        _ => (0, "$"),
    };
    let (v, share) = match v.trim().strip_suffix('%') {
        Some(v) => (v, 0.01),
        None => (v, 1.0),
    };
    let n = plain_number(v, sep, currency)?.parse::<f64>().ok()?;
    Some(n * share)
}

/// `v` (not negative) with `decimals` places, halves away from zero, in a separator style.
fn number(v: f64, decimals: usize, sep: u8) -> String {
    let p = 10f64.powi(i32::try_from(decimals).unwrap_or(0));
    let scaled = v * p;
    let v = if scaled < 1e15 {
        (scaled * (1.0 + 1e-14)).round() / p
    } else {
        v
    };
    let s = format!("{v:.decimals$}");
    let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
    let (group, point) = marks(sep);
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if let Some(g) = group.filter(|_| i > 0 && (int.len() - i).is_multiple_of(3)) {
            out.push(g);
        }
        out.push(c);
    }
    if !frac.is_empty() {
        out.push(point);
        out.push_str(frac);
    }
    out
}

impl Rule {
    /// The value to store for what was typed; `None` when the format does not take it.
    pub(super) fn store(&self, typed: &str) -> Option<String> {
        if typed.trim().is_empty() {
            return Some(match self {
                Rule::Plain => typed.to_owned(),
                _ => String::new(),
            });
        }
        match self {
            Rule::Plain => Some(typed.to_owned()),
            Rule::Number { sep, currency, .. } => plain_number(typed, *sep, currency),
            Rule::Percent { sep, .. } => match typed.trim().strip_suffix('%') {
                // `15 %` is what is shown, 0.15 what is stored.
                Some(t) => {
                    let v = plain_number(t, *sep, "")?.parse::<f64>().ok()? / 100.0;
                    Some(crate::calc_text(v))
                }
                None => plain_number(typed, *sep, ""),
            },
            Rule::Date(p) => Some(When::read(typed, p)?.write(p)),
            Rule::Special(k) => {
                let d: String = typed.chars().filter(char::is_ascii_digit).collect();
                let known = |c: char| c.is_ascii_digit() || " -().".contains(c);
                let fits = match k {
                    0 => d.len() == 5,
                    1 | 3 => d.len() == 9,
                    _ => d.len() == 7 || d.len() == 10,
                };
                (fits && typed.chars().all(known)).then_some(d)
            }
            Rule::Mask(m) => masked(m, typed).filter(|(_, whole)| *whole).map(|m| m.0),
        }
    }

    /// Whether typing can go on from `text` (characters the format never takes are refused as
    /// they are typed; dates and times are judged when the field is left).
    pub(super) fn takes(&self, text: &str) -> bool {
        let number = |sep: u8, more: &str| {
            let point = marks(sep).1;
            text.matches(point).count() <= 1
                && text.chars().all(|c| {
                    c.is_ascii_digit()
                        || c.is_whitespace()
                        || "-+.,'()".contains(c)
                        || more.contains(c)
                })
        };
        match self {
            Rule::Plain | Rule::Date(_) => true,
            Rule::Number { sep, currency, .. } => number(*sep, currency),
            Rule::Percent { sep, .. } => number(*sep, "%"),
            Rule::Special(k) => {
                let most = [5, 9, 10, 9][usize::from(*k).min(3)];
                text.chars().filter(char::is_ascii_digit).count() <= most
                    && text
                        .chars()
                        .all(|c| c.is_ascii_digit() || " -().".contains(c))
            }
            Rule::Mask(m) => masked(m, text).is_some(),
        }
    }

    /// What the field shows for the stored value, and whether it is a negative number in red.
    pub(super) fn show(&self, v: &str) -> (String, bool) {
        let as_is = (v.to_owned(), false);
        if v.trim().is_empty() {
            return as_is;
        }
        match self {
            Rule::Plain | Rule::Mask(_) => as_is,
            Rule::Number {
                decimals,
                sep,
                negative,
                currency,
                before,
            } => {
                let Some(x) = stored_number(v, self) else {
                    return as_is;
                };
                let mut s = number(x.abs(), *decimals, *sep);
                let less = x < 0.0 && s.bytes().any(|b| (b'1'..=b'9').contains(&b));
                if *before {
                    s.insert_str(0, currency);
                } else {
                    s.push_str(currency);
                }
                match negative {
                    0 if less => s.insert(0, '-'),
                    2 | 3 if less => s = format!("({s})"),
                    _ => {}
                }
                (s, less && matches!(negative, 1 | 3))
            }
            Rule::Percent { decimals, sep } => {
                let Some(x) = stored_number(v, self) else {
                    return as_is;
                };
                let s = number(x.abs() * 100.0, *decimals, *sep);
                let less = x < 0.0 && s.bytes().any(|b| (b'1'..=b'9').contains(&b));
                (format!("{}{s}%", if less { "-" } else { "" }), false)
            }
            Rule::Date(p) => (
                When::read(v, p).map_or_else(|| v.to_owned(), |w| w.write(p)),
                false,
            ),
            Rule::Special(k) => {
                let d: String = v.chars().filter(char::is_ascii_digit).collect();
                let s = match (k, d.len()) {
                    (1, 9) => format!("{}-{}", &d[..5], &d[5..]),
                    (2, 10) => format!("({}) {}-{}", &d[..3], &d[3..6], &d[6..]),
                    (2, 7) => format!("{}-{}", &d[..3], &d[3..]),
                    (3, 9) => format!("{}-{}-{}", &d[..3], &d[3..5], &d[5..]),
                    _ => v.to_owned(),
                };
                (s, false)
            }
        }
    }

    /// What the format wants, for the message when it does not take a value.
    pub(super) fn example(&self) -> String {
        match self {
            Rule::Plain => String::new(),
            Rule::Number { .. } => self.show("1234.5").0,
            Rule::Percent { .. } => self.show("0.125").0,
            Rule::Date(p) | Rule::Mask(p) => p.clone(),
            Rule::Special(k) => ["12345", "12345-6789", "(123) 456-7890", "123-45-6789"]
                [usize::from(*k).min(3)]
            .into(),
        }
    }

    /// The stored value as it is edited: numbers with the field's own decimal mark.
    pub(super) fn edit(&self, v: &str) -> String {
        match self {
            Rule::Number { sep, .. } | Rule::Percent { sep, .. }
                if marks(*sep).1 == ',' && v.trim().parse::<f64>().is_ok() =>
            {
                v.replace('.', ",")
            }
            _ => v.to_owned(),
        }
    }
}

/// `typed` laid into the mask (its fixed characters may be left out), and whether it is
/// complete; `None` when a character does not fit.
fn masked(mask: &str, typed: &str) -> Option<(String, bool)> {
    let mut out = String::new();
    let mut it = typed.chars().peekable();
    for m in mask.chars() {
        let Some(&c) = it.peek() else {
            return Some((out, false));
        };
        let fits = match m {
            '9' => c.is_ascii_digit(),
            'A' => c.is_alphabetic(),
            'O' => c.is_alphanumeric(),
            'X' => true,
            m => {
                out.push(m);
                if c == m {
                    it.next();
                }
                continue;
            }
        };
        if !fits {
            return None;
        }
        out.push(c);
        it.next();
    }
    it.next().is_none().then_some((out, true))
}

const MONTHS: [&str; 12] = [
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
];
const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// A date and a time of day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct When {
    y: i64,
    mo: u32,
    d: u32,
    h: u32,
    mi: u32,
    s: u32,
}

/// Runs of the same letter, and the characters between them, of a date pattern.
fn tokens(p: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut from = 0;
    let mut last = None;
    for (i, c) in p.char_indices() {
        if last.is_some_and(|l| l != c || !c.is_ascii_alphabetic()) {
            out.push(&p[from..i]);
            from = i;
        }
        last = Some(c);
    }
    if from < p.len() {
        out.push(&p[from..]);
    }
    out
}

fn is_number(t: &str) -> bool {
    matches!(
        t,
        "d" | "dd"
            | "m"
            | "mm"
            | "mmm"
            | "mmmm"
            | "yy"
            | "yyyy"
            | "H"
            | "HH"
            | "h"
            | "hh"
            | "M"
            | "MM"
            | "s"
            | "ss"
    )
}

/// Days from 1970-01-01 (proleptic Gregorian).
fn day_number(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let of_era = y.rem_euclid(400);
    let month = i64::from((m + 9) % 12);
    let of_year = (153 * month + 2) / 5 + i64::from(d) - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

fn days_in(y: i64, m: u32) -> u32 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn this_year() -> i64 {
    // `D:YYYY…` of the program's own dates.
    crate::annot::pdf_date()
        .get(2..6)
        .and_then(|y| y.parse().ok())
        .unwrap_or(2000)
}

impl When {
    /// Read `text` in the order of pattern `p`: any separators, month names or numbers, digits
    /// without separators when the pattern has two or four for each part; a year left out is
    /// this year.
    fn read(text: &str, p: &str) -> Option<When> {
        let want: Vec<&str> = tokens(p).into_iter().filter(|t| is_number(t)).collect();
        if want.is_empty() {
            return None;
        }
        let low = text.trim().to_lowercase();
        // Numbers in order, and a month by its name.
        let mut found: Vec<String> = Vec::new();
        let mut month = None;
        let mut pm = None;
        let mut word = String::new();
        let mut names = Vec::new();
        for c in low.chars().chain(std::iter::once(' ')) {
            if c.is_ascii_digit() {
                match found.last_mut().filter(|_| word == "0") {
                    Some(n) => n.push(c),
                    None => found.push(c.to_string()),
                }
                if word != "0" && !word.is_empty() {
                    names.push(std::mem::take(&mut word));
                }
                "0".clone_into(&mut word);
            } else {
                if word == "0" {
                    word.clear();
                }
                if c.is_alphabetic() {
                    word.push(c);
                } else if !word.is_empty() {
                    names.push(std::mem::take(&mut word));
                }
            }
        }
        for n in names {
            let named = MONTHS
                .iter()
                .position(|m| n.len() >= 3 && m.to_lowercase().starts_with(&n));
            match (named, n.as_str()) {
                (Some(i), _) => month = u32::try_from(i + 1).ok(),
                (None, "am" | "a" | "sa") => pm = Some(false),
                (None, "pm" | "p" | "ch") => pm = Some(true),
                // `25 tháng 12 năm 2026` is read by its numbers.
                (None, "tháng" | "thg" | "ngày" | "năm" | "giờ" | "phút" | "t" | "g" | "h") =>
                    {}
                (None, n)
                    if DAYS
                        .iter()
                        .any(|d| n.len() >= 3 && d.to_lowercase().starts_with(n)) => {}
                _ => return None,
            }
        }
        // `25122026`: cut by the pattern.
        if let [all] = found.as_slice() {
            let width = |t: &str| if t == "yyyy" { 4 } else { 2 };
            let of = |four: bool| -> usize {
                want.iter()
                    .map(|t| {
                        if t.starts_with('y') && !four {
                            2
                        } else {
                            width(t)
                        }
                    })
                    .sum()
            };
            let four = all.len() == of(true);
            if want.len() > 1 && month.is_none() && (four || all.len() == of(false)) {
                let mut at = 0;
                found = want
                    .iter()
                    .map(|t| {
                        let n = if t.starts_with('y') && !four {
                            2
                        } else {
                            width(t)
                        };
                        at += n;
                        all[at - n..at].to_owned()
                    })
                    .collect();
            }
        }
        let mut w = When {
            y: this_year(),
            mo: 1,
            d: 1,
            h: 0,
            mi: 0,
            s: 0,
        };
        // A year written first in four digits is read first whatever the pattern says.
        let mut want = want;
        if found.len() >= 3 && found[0].len() == 4 && month.is_none() {
            let rest: Vec<&str> = want
                .iter()
                .copied()
                .filter(|t| !matches!(t.as_bytes()[0], b'y' | b'm' | b'd'))
                .collect();
            if want.iter().any(|t| t.starts_with('y')) && want.iter().any(|t| t.starts_with('d')) {
                want = ["yyyy", "mm", "dd"].into_iter().chain(rest).collect();
            }
        }
        let mut it = found.iter();
        let mut read = 0;
        let mut needed = 0;
        for t in want {
            let c = t.as_bytes()[0];
            let optional = matches!(c, b'y' | b's' | b'M');
            if c == b'm' {
                if let Some(m) = month {
                    w.mo = m;
                    continue;
                }
            }
            needed += usize::from(!optional);
            let Some(n) = it.next() else {
                if optional {
                    continue;
                }
                return None;
            };
            read += usize::from(!optional);
            let v: u32 = n.parse().ok()?;
            match c {
                b'd' => w.d = v,
                b'm' => w.mo = v,
                b'y' => {
                    w.y = match n.len() {
                        1 | 2 if v < 50 => 2000 + i64::from(v),
                        1 | 2 => 1900 + i64::from(v),
                        4 => i64::from(v),
                        _ => return None,
                    }
                }
                b'H' | b'h' => w.h = v,
                b'M' => w.mi = v,
                _ => w.s = v,
            }
        }
        if it.next().is_some() || read < needed {
            return None;
        }
        match pm {
            Some(true) if w.h < 12 => w.h += 12,
            Some(false) if w.h == 12 => w.h = 0,
            _ => {}
        }
        let ok = (1..=12).contains(&w.mo)
            && w.d >= 1
            && w.d <= days_in(w.y, w.mo)
            && w.h < 24
            && w.mi < 60
            && w.s < 60;
        ok.then_some(w)
    }

    fn write(self, p: &str) -> String {
        let mut out = String::new();
        let mo = MONTHS[(self.mo as usize - 1).min(11)];
        let day = DAYS
            [usize::try_from((day_number(self.y, self.mo, self.d) + 4).rem_euclid(7)).unwrap_or(0)];
        let h12 = (self.h + 11) % 12 + 1;
        for t in tokens(p) {
            let _ = match t {
                "d" => write!(out, "{}", self.d),
                "dd" => write!(out, "{:02}", self.d),
                "ddd" => write!(out, "{}", &day[..3]),
                "dddd" => write!(out, "{day}"),
                "m" => write!(out, "{}", self.mo),
                "mm" => write!(out, "{:02}", self.mo),
                "mmm" => write!(out, "{}", &mo[..3]),
                "mmmm" => write!(out, "{mo}"),
                "yy" => write!(out, "{:02}", self.y.rem_euclid(100)),
                "yyyy" => write!(out, "{:04}", self.y),
                "H" => write!(out, "{}", self.h),
                "HH" => write!(out, "{:02}", self.h),
                "h" => write!(out, "{h12}"),
                "hh" => write!(out, "{h12:02}"),
                "M" => write!(out, "{}", self.mi),
                "MM" => write!(out, "{:02}", self.mi),
                "s" => write!(out, "{}", self.s),
                "ss" => write!(out, "{:02}", self.s),
                "t" => write!(out, "{}", if self.h < 12 { "a" } else { "p" }),
                "tt" => write!(out, "{}", if self.h < 12 { "am" } else { "pm" }),
                t => write!(out, "{t}"),
            };
        }
        out
    }
}

/// Work out simplified field notation (`a + b * 2`, `\` before a mark in a name); `value` gives
/// a field's number. `None` when it cannot be read or divides by nothing.
pub(super) fn notation(expr: &str, value: &dyn Fn(&str) -> f64) -> Option<f64> {
    struct P<'a> {
        s: Vec<char>,
        i: usize,
        depth: u32,
        value: &'a dyn Fn(&str) -> f64,
    }
    impl P<'_> {
        fn peek(&mut self) -> Option<char> {
            while self.s.get(self.i).is_some_and(|c| c.is_whitespace()) {
                self.i += 1;
            }
            self.s.get(self.i).copied()
        }
        fn sum(&mut self) -> Option<f64> {
            let mut v = self.product()?;
            while let Some(c @ ('+' | '-')) = self.peek() {
                self.i += 1;
                let w = self.product()?;
                v = if c == '+' { v + w } else { v - w };
            }
            Some(v)
        }
        fn product(&mut self) -> Option<f64> {
            let mut v = self.one()?;
            while let Some(c @ ('*' | '/')) = self.peek() {
                self.i += 1;
                let w = self.one()?;
                v = if c == '*' { v * w } else { v / w };
            }
            Some(v)
        }
        fn one(&mut self) -> Option<f64> {
            self.depth += 1;
            if self.depth > 200 {
                return None;
            }
            let v = match self.peek()? {
                '-' => {
                    self.i += 1;
                    -self.one()?
                }
                '(' => {
                    self.i += 1;
                    let v = self.sum()?;
                    if self.peek() != Some(')') {
                        return None;
                    }
                    self.i += 1;
                    v
                }
                _ => {
                    let mut name = String::new();
                    let mut plain = true;
                    while let Some(&c) = self.s.get(self.i) {
                        if c == '\\' {
                            self.i += 1;
                            name.push(*self.s.get(self.i)?);
                            plain = false;
                        } else if c.is_whitespace() || "+-*/()".contains(c) {
                            break;
                        } else {
                            name.push(c);
                        }
                        self.i += 1;
                    }
                    if name.is_empty() {
                        return None;
                    }
                    match name.parse::<f64>() {
                        Ok(v)
                            if plain
                                && name.starts_with(|c: char| c.is_ascii_digit() || c == '.') =>
                        {
                            v
                        }
                        _ => (self.value)(&name),
                    }
                }
            };
            self.depth -= 1;
            Some(v)
        }
    }
    let mut p = P {
        s: expr.chars().collect(),
        i: 0,
        depth: 0,
        value,
    };
    let v = p.sum()?;
    (p.peek().is_none() && v.is_finite()).then_some(v)
}
