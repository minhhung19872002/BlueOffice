//! Number formats of spreadsheet cells: ECMA-376 Part 1 §18.8.31 format codes ↔ ODF 1.3
//! Part 3 §16.29 data styles (`number:number-style`, `number:percentage-style`,
//! `number:date-style`, `number:time-style`, `number:text-style`).
//!
//! Sections (`positive;negative;zero`, or `[<0]…;…` with conditions) become one data style
//! per section, chosen by §19.477 `style:map` conditions; `[Red]`-style colours become
//! `style:text-properties` (§16.29.3); a text section (the fourth) is not kept.

use crate::dom::{escape, Element};
use crate::ns::{NUMBER, STYLE};

/// One piece of a format code.
#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Lit(String),
    /// A currency symbol and the Windows language of its locale (`[$₫-42A]`).
    Currency(String, Option<u32>),
    Year(usize),
    /// Month or (after hours / before seconds) minutes.
    M(usize),
    Day(usize),
    Hour(usize, bool),
    Minute(usize, bool),
    Second(usize, bool, usize),
    AmPm,
    Number(NumPart),
    Fraction(FracPart),
    Percent,
    TextAt,
}

/// Languages of currency symbols: the Windows language identifier of the format code
/// ([MS-LCID] §2.2), `number:language` and `number:country` (§19.351, §19.342).
const LOCALES: [(u32, &str, &str); 34] = [
    (0x42A, "vi", "VN"),
    (0x409, "en", "US"),
    (0x809, "en", "GB"),
    (0xC09, "en", "AU"),
    (0x1009, "en", "CA"),
    (0x4009, "en", "IN"),
    (0x4809, "en", "SG"),
    (0x1409, "en", "NZ"),
    (0x1809, "en", "IE"),
    (0x407, "de", "DE"),
    (0x807, "de", "CH"),
    (0xC07, "de", "AT"),
    (0x40C, "fr", "FR"),
    (0x100C, "fr", "CH"),
    (0x410, "it", "IT"),
    (0xC0A, "es", "ES"),
    (0x80A, "es", "MX"),
    (0x416, "pt", "BR"),
    (0x816, "pt", "PT"),
    (0x413, "nl", "NL"),
    (0x411, "ja", "JP"),
    (0x412, "ko", "KR"),
    (0x804, "zh", "CN"),
    (0x404, "zh", "TW"),
    (0xC04, "zh", "HK"),
    (0x419, "ru", "RU"),
    (0x415, "pl", "PL"),
    (0x41D, "sv", "SE"),
    (0x406, "da", "DK"),
    (0x41E, "th", "TH"),
    (0x421, "id", "ID"),
    (0x43E, "ms", "MY"),
    (0x453, "km", "KH"),
    (0x454, "lo", "LA"),
];

/// The digit placeholders of a number (§18.8.31 `0`, `#`, `?`, `,`, `.`, `E+`).
#[derive(Debug, Clone, Default, PartialEq)]
struct NumPart {
    int_zeros: usize,
    grouping: bool,
    decimals: usize,
    min_decimals: usize,
    exponent: Option<usize>,
}

/// A number shown as a fraction (§18.8.31 `# ?/?`, `?/?`, `# ?/8`).
#[derive(Debug, Clone, PartialEq)]
struct FracPart {
    /// Zeros of the whole number; `None` shows the fraction only.
    int_zeros: Option<usize>,
    numerator: usize,
    denominator: usize,
    /// A denominator that does not change.
    fixed: Option<u32>,
}

/// The fraction at the start of `chars` and its length.
fn fraction(chars: &[char]) -> Option<(FracPart, usize)> {
    let digits = |i: usize| {
        chars[i..]
            .iter()
            .take_while(|c| matches!(c, '0' | '#' | '?'))
            .count()
    };
    let (mut at, mut numerator, mut int_zeros) = (0, digits(0), None);
    if numerator > 0 && chars.get(numerator) == Some(&' ') {
        int_zeros = Some(chars[..numerator].iter().filter(|c| **c == '0').count());
        at = numerator + 1;
        numerator = digits(at);
    }
    at += numerator;
    if numerator == 0 || chars.get(at) != Some(&'/') {
        return None;
    }
    at += 1;
    let value: String = (chars[at..].iter())
        .take_while(|c| c.is_ascii_digit())
        .take(5)
        .collect();
    let fixed = value.parse().ok().filter(|v| *v > 0);
    let denominator = if fixed.is_some() {
        value.len()
    } else {
        digits(at)
    };
    (denominator > 0).then_some((
        FracPart {
            int_zeros,
            numerator,
            denominator,
            fixed,
        },
        at + denominator,
    ))
}

/// The sections of `code`, split at `;` outside quotes and brackets.
fn sections(code: &str) -> Vec<&str> {
    let (mut quoted, mut bracket, mut escaped) = (false, false, false);
    let mut out = Vec::new();
    let mut start = 0;
    for (i, c) in code.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if !quoted => escaped = true,
            '"' => quoted = !quoted,
            '[' if !quoted => bracket = true,
            ']' if !quoted => bracket = false,
            ';' if !quoted && !bracket => {
                out.push(&code[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&code[start..]);
    out
}

/// §18.8.31 colours by name.
const COLORS: [(&str, &str); 8] = [
    ("black", "000000"),
    ("blue", "0000FF"),
    ("cyan", "00FFFF"),
    ("green", "00FF00"),
    ("magenta", "FF00FF"),
    ("red", "FF0000"),
    ("white", "FFFFFF"),
    ("yellow", "FFFF00"),
];

/// A section's leading `[Colour]` and `[op value]` condition.
fn section_head(sec: &str) -> (Option<&'static str>, Option<String>) {
    let (mut color, mut cond) = (None, None);
    let mut rest = sec;
    while let Some(inner) = rest.strip_prefix('[') {
        let Some(end) = inner.find(']') else { break };
        let b = &inner[..end];
        let l = b.to_ascii_lowercase();
        if let Some(&(_, hex)) = COLORS.iter().find(|(n, _)| *n == l) {
            color = Some(hex);
        } else if let Some(op) = ["<=", ">=", "<>", "<", ">", "="]
            .iter()
            .find(|op| b.starts_with(**op))
        {
            let v = b[op.len()..].trim();
            if v.parse::<f64>().is_ok() {
                let op = if *op == "<>" { "!=" } else { op };
                cond = Some(format!("value(){op}{v}"));
            }
        }
        rest = &inner[end + 1..];
    }
    (color, cond)
}

fn push_lit(toks: &mut Vec<Tok>, s: &str) {
    if let Some(Tok::Lit(prev)) = toks.last_mut() {
        prev.push_str(s);
    } else {
        toks.push(Tok::Lit(s.to_owned()));
    }
}

fn tokenize(code: &str) -> Vec<Tok> {
    let chars: Vec<char> = code.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    let run = |i: usize, c: char| {
        chars[i..]
            .iter()
            .take_while(|x| x.eq_ignore_ascii_case(&c))
            .count()
    };
    while i < chars.len() {
        let c = chars[i];
        let lower = c.to_ascii_lowercase();
        match lower {
            '"' => {
                let end = chars[i + 1..]
                    .iter()
                    .position(|&x| x == '"')
                    .map_or(chars.len(), |p| i + 1 + p);
                let s: String = chars[i + 1..end].iter().collect();
                push_lit(&mut toks, &s);
                i = end + 1;
            }
            '\\' => {
                if let Some(n) = chars.get(i + 1) {
                    push_lit(&mut toks, &n.to_string());
                }
                i += 2;
            }
            // Padding and fill characters take no text of their own here.
            '_' | '*' => i += 2,
            '[' => {
                let end = chars[i..]
                    .iter()
                    .position(|&x| x == ']')
                    .map_or(chars.len(), |p| i + p);
                let inner: String = chars[i + 1..end].iter().collect();
                let l = inner.to_ascii_lowercase();
                if let Some(sym) = inner.strip_prefix('$') {
                    // [$₫-42A]: currency symbol, then the locale.
                    let (sym, id) = sym.rsplit_once('-').unwrap_or((sym, ""));
                    if !sym.is_empty() {
                        let id = u32::from_str_radix(id, 16).ok();
                        toks.push(Tok::Currency(sym.to_owned(), id));
                    }
                } else if !l.is_empty() && l.chars().all(|x| x == 'h') {
                    toks.push(Tok::Hour(l.len(), true));
                } else if !l.is_empty() && l.chars().all(|x| x == 'm') {
                    toks.push(Tok::Minute(l.len(), true));
                } else if !l.is_empty() && l.chars().all(|x| x == 's') {
                    toks.push(Tok::Second(l.len(), true, 0));
                }
                i = end + 1;
            }
            'y' => {
                let n = run(i, 'y');
                toks.push(Tok::Year(n));
                i += n;
            }
            'm' => {
                let n = run(i, 'm');
                toks.push(Tok::M(n));
                i += n;
            }
            'd' => {
                let n = run(i, 'd');
                toks.push(Tok::Day(n));
                i += n;
            }
            'h' => {
                let n = run(i, 'h');
                toks.push(Tok::Hour(n, false));
                i += n;
            }
            's' => {
                let n = run(i, 's');
                i += n;
                let mut dec = 0;
                if chars.get(i) == Some(&'.') && chars.get(i + 1) == Some(&'0') {
                    dec = chars[i + 1..].iter().take_while(|&&x| x == '0').count();
                    i += 1 + dec;
                }
                toks.push(Tok::Second(n, false, dec));
            }
            'a' if chars[i..]
                .iter()
                .take(5)
                .collect::<String>()
                .eq_ignore_ascii_case("am/pm") =>
            {
                toks.push(Tok::AmPm);
                i += 5;
            }
            'a' if chars[i..]
                .iter()
                .take(3)
                .collect::<String>()
                .eq_ignore_ascii_case("a/p") =>
            {
                toks.push(Tok::AmPm);
                i += 3;
            }
            'g' if chars[i..]
                .iter()
                .take(7)
                .collect::<String>()
                .eq_ignore_ascii_case("general") =>
            {
                toks.push(Tok::Number(NumPart {
                    int_zeros: 1,
                    ..NumPart::default()
                }));
                i += 7;
            }
            '0' | '#' | '?' if fraction(&chars[i..]).is_some() => {
                if let Some((part, n)) = fraction(&chars[i..]) {
                    toks.push(Tok::Fraction(part));
                    i += n;
                }
            }
            '0' | '#' | '?' | '.' | ',' if starts_number(&chars, i) => {
                let mut part = NumPart::default();
                let mut in_dec = false;
                while i < chars.len() {
                    match chars[i] {
                        '0' if in_dec => {
                            part.decimals += 1;
                            part.min_decimals += 1;
                        }
                        '#' | '?' if in_dec => part.decimals += 1,
                        '0' => part.int_zeros += 1,
                        '.' if !in_dec => in_dec = true,
                        ',' if !in_dec && chars.get(i + 1).is_some_and(|x| "0#?".contains(*x)) => {
                            part.grouping = true;
                        }
                        // Trailing commas scale by 1000: not kept.
                        '#' | '?' | ',' => {}
                        'e' | 'E' if matches!(chars.get(i + 1), Some('+' | '-')) => {
                            let digits = chars[i + 2..]
                                .iter()
                                .take_while(|x| "0#?".contains(**x))
                                .count();
                            part.exponent = Some(digits.max(1));
                            i += 2 + digits;
                            break;
                        }
                        _ => break,
                    }
                    i += 1;
                }
                toks.push(Tok::Number(part));
            }
            '%' => {
                toks.push(Tok::Percent);
                i += 1;
            }
            '@' => {
                toks.push(Tok::TextAt);
                i += 1;
            }
            _ => {
                push_lit(&mut toks, &c.to_string());
                i += 1;
            }
        }
    }
    // §18.8.31: `m` right after hours or right before seconds is minutes.
    let times: Vec<usize> = (0..toks.len())
        .filter(|&k| !matches!(toks[k], Tok::Lit(_) | Tok::Currency(..)))
        .collect();
    for (p, &k) in times.iter().enumerate() {
        if let Tok::M(n) = toks[k] {
            let after_hour = p > 0 && matches!(toks[times[p - 1]], Tok::Hour(..));
            let before_sec = times
                .get(p + 1)
                .is_some_and(|&q| matches!(toks[q], Tok::Second(..)));
            if after_hour || before_sec {
                toks[k] = Tok::Minute(n, false);
            }
        }
    }
    toks
}

/// A digit placeholder starts a number (a lone `.` or `,` between letters is literal text).
fn starts_number(chars: &[char], i: usize) -> bool {
    match chars[i] {
        '0' | '#' | '?' => true,
        _ => chars
            .get(i + 1)
            .is_some_and(|x| matches!(x, '0' | '#' | '?')),
    }
}

/// Writes `code` as a data style named `name` (§16.29), or nothing for `General`; other
/// sections are styles `{name}P{i}` that `style:map` elements select.
pub(crate) fn write_number_style(out: &mut String, name: &str, code: &str) {
    if code.trim().eq_ignore_ascii_case("general") || code.trim().is_empty() {
        return;
    }
    let secs: Vec<&str> = sections(code).into_iter().take(3).collect();
    let heads: Vec<_> = secs.iter().map(|s| section_head(s)).collect();
    // (section, condition) of the mapped sections; the main one is shown otherwise.
    let (maps, main): (Vec<(usize, String)>, usize) = if heads.iter().any(|h| h.1.is_some()) {
        let mapped: Vec<_> = heads
            .iter()
            .enumerate()
            .filter_map(|(i, h)| h.1.clone().map(|c| (i, c)))
            .collect();
        let main = (0..secs.len())
            .rev()
            .find(|i| heads[*i].1.is_none())
            .unwrap_or(secs.len() - 1);
        (
            mapped.into_iter().filter(|(i, _)| *i != main).collect(),
            main,
        )
    } else {
        match secs.len() {
            1 => (Vec::new(), 0),
            2 => (vec![(0, "value()>=0".to_owned())], 1),
            _ => (
                vec![(0, "value()>0".to_owned()), (1, "value()<0".to_owned())],
                2,
            ),
        }
    };
    let mut links = Vec::new();
    for (i, cond) in &maps {
        let sub = format!("{name}P{i}");
        write_section(out, &sub, secs[*i], heads[*i].0, &[]);
        links.push((cond.clone(), sub));
    }
    write_section(out, name, secs[main], heads[main].0, &links);
}

/// One section as a data style, with its colour and the `style:map` links of the main style.
fn write_section(
    out: &mut String,
    name: &str,
    code: &str,
    color: Option<&str>,
    maps: &[(String, String)],
) {
    let mut tail = String::new();
    for (cond, target) in maps {
        tail.push_str(&format!(
            r#"<style:map style:condition="{}" style:apply-style-name="{}"/>"#,
            escape(cond),
            escape(target)
        ));
    }
    let head = color.map_or_else(String::new, |c| {
        format!(r##"<style:text-properties fo:color="#{c}"/>"##)
    });
    let toks = tokenize(code);
    let is_date = toks.iter().any(|t| {
        matches!(
            t,
            Tok::Year(_) | Tok::M(_) | Tok::Day(_) | Tok::Hour(..) | Tok::Minute(..)
        ) || matches!(t, Tok::Second(..) | Tok::AmPm)
    });
    let name = escape(name);
    let name = name.as_str();
    if is_date {
        let has_date = toks
            .iter()
            .any(|t| matches!(t, Tok::Year(_) | Tok::M(_) | Tok::Day(_)));
        let elapsed = toks.iter().any(|t| {
            matches!(
                t,
                Tok::Hour(_, true) | Tok::Minute(_, true) | Tok::Second(_, true, _)
            )
        });
        let el = if has_date { "date-style" } else { "time-style" };
        out.push_str(&format!(r#"<number:{el} style:name="{name}""#));
        if elapsed && !has_date {
            // §19.369 number:truncate-on-overflow: [h] goes past 24 hours.
            out.push_str(r#" number:truncate-on-overflow="false""#);
        }
        out.push('>');
        out.push_str(&head);
        let long = |n: usize, at: usize| {
            if n >= at {
                r#" number:style="long""#
            } else {
                ""
            }
        };
        for t in &toks {
            match t {
                Tok::Lit(s) | Tok::Currency(s, _) => text(out, s),
                Tok::Year(n) => out.push_str(&format!("<number:year{}/>", long(*n, 3))),
                Tok::M(n) => match n {
                    1 | 2 => out.push_str(&format!("<number:month{}/>", long(*n, 2))),
                    3 => out.push_str(r#"<number:month number:textual="true"/>"#),
                    _ => {
                        out.push_str(
                            r#"<number:month number:style="long" number:textual="true"/>"#,
                        );
                    }
                },
                Tok::Day(n) => match n {
                    1 | 2 => out.push_str(&format!("<number:day{}/>", long(*n, 2))),
                    3 => out.push_str("<number:day-of-week/>"),
                    _ => out.push_str(r#"<number:day-of-week number:style="long"/>"#),
                },
                Tok::Hour(n, _) => out.push_str(&format!("<number:hours{}/>", long(*n, 2))),
                Tok::Minute(n, _) => {
                    out.push_str(&format!("<number:minutes{}/>", long(*n, 2)));
                }
                Tok::Second(n, _, dec) => {
                    out.push_str(&format!("<number:seconds{}", long(*n, 2)));
                    if *dec > 0 {
                        out.push_str(&format!(r#" number:decimal-places="{dec}""#));
                    }
                    out.push_str("/>");
                }
                Tok::AmPm => out.push_str("<number:am-pm/>"),
                Tok::Number(_) | Tok::Fraction(_) | Tok::Percent | Tok::TextAt => {}
            }
        }
        out.push_str(&tail);
        out.push_str(&format!("</number:{el}>"));
        return;
    }
    if toks.contains(&Tok::TextAt) {
        out.push_str(&format!(r#"<number:text-style style:name="{name}">"#));
        out.push_str(&head);
        for t in &toks {
            match t {
                Tok::Lit(s) | Tok::Currency(s, _) => text(out, s),
                Tok::TextAt => out.push_str("<number:text-content/>"),
                _ => {}
            }
        }
        out.push_str(&tail);
        out.push_str("</number:text-style>");
        return;
    }
    let percent = toks.contains(&Tok::Percent);
    // §16.29.8: one symbol beside a number.
    let one = toks
        .iter()
        .filter(|t| matches!(t, Tok::Currency(..)))
        .count()
        == 1;
    let decimal = |t: &Tok| matches!(t, Tok::Number(p) if p.exponent.is_none());
    let currency = one && !percent && toks.iter().any(decimal);
    let el = if percent {
        "percentage-style"
    } else if currency {
        "currency-style"
    } else {
        "number-style"
    };
    out.push_str(&format!(r#"<number:{el} style:name="{name}">"#));
    out.push_str(&head);
    // §16.29.2: at most one text before and one after the number.
    let at = toks
        .iter()
        .position(|t| matches!(t, Tok::Number(_) | Tok::Fraction(_)));
    let piece = |range: &[Tok]| {
        range
            .iter()
            .map(|t| match t {
                Tok::Lit(s) | Tok::Currency(s, _) => s.clone(),
                Tok::Percent => "%".into(),
                _ => String::new(),
            })
            .collect::<String>()
    };
    let around = |out: &mut String, range: &[Tok]| {
        let at = range
            .iter()
            .position(|t| currency && matches!(t, Tok::Currency(..)));
        let (a, b) = range.split_at(at.unwrap_or(range.len()));
        let a = piece(a);
        if !a.is_empty() {
            text(out, &a);
        }
        if let Some((Tok::Currency(symbol, id), b)) = b.split_first() {
            // §16.29.9 number:currency-symbol.
            out.push_str("<number:currency-symbol");
            if let Some((_, l, c)) = LOCALES.iter().find(|k| Some(k.0) == *id) {
                out.push_str(&format!(r#" number:language="{l}" number:country="{c}""#));
            }
            out.push('>');
            out.push_str(&escape(symbol));
            out.push_str("</number:currency-symbol>");
            let b = piece(b);
            if !b.is_empty() {
                text(out, &b);
            }
        }
    };
    let (before, after) = match at {
        Some(k) => (&toks[..k], &toks[k + 1..]),
        None => (&toks[..], &[][..]),
    };
    around(out, before);
    if let Some(Tok::Number(p)) = at.map(|k| &toks[k]) {
        let el = if p.exponent.is_some() {
            "scientific-number"
        } else {
            "number"
        };
        out.push_str(&format!(
            r#"<number:{el} number:decimal-places="{}" number:min-decimal-places="{}" number:min-integer-digits="{}""#,
            p.decimals, p.min_decimals, p.int_zeros
        ));
        if p.grouping {
            out.push_str(r#" number:grouping="true""#);
        }
        if let Some(e) = p.exponent {
            out.push_str(&format!(r#" number:min-exponent-digits="{e}""#));
        }
        out.push_str("/>");
    }
    // §16.29.6 number:fraction.
    if let Some(Tok::Fraction(f)) = at.map(|k| &toks[k]) {
        out.push_str("<number:fraction");
        if let Some(k) = f.int_zeros {
            out.push_str(&format!(r#" number:min-integer-digits="{k}""#));
        }
        out.push_str(&format!(
            r#" number:min-numerator-digits="{}""#,
            f.numerator
        ));
        out.push_str(&match f.fixed {
            Some(v) => format!(r#" number:denominator-value="{v}"/>"#),
            None => format!(r#" number:min-denominator-digits="{}"/>"#, f.denominator),
        });
    }
    around(out, after);
    out.push_str(&tail);
    out.push_str(&format!("</number:{el}>"));
}

fn text(out: &mut String, s: &str) {
    out.push_str("<number:text>");
    out.push_str(&escape(s));
    out.push_str("</number:text>");
}

/// Characters a format code shows without quotes (§18.8.31).
fn plain(c: char) -> bool {
    " $-+/():!^&'~{}<>=,.".contains(c)
}

/// `s` as literal text of a format code; `number`: beside digits, where `/`, `,` and `.` mean
/// something of their own.
fn literal(s: &str, percent_unquoted: bool, number: bool) -> String {
    let mut out = String::new();
    let mut quoted = String::new();
    let flush = |out: &mut String, q: &mut String| {
        if !q.is_empty() {
            out.push('"');
            out.push_str(q);
            out.push('"');
            q.clear();
        }
    };
    for c in s.chars() {
        let special = number && matches!(c, '/' | ',' | '.');
        if (plain(c) && !special) || (percent_unquoted && c == '%') {
            flush(&mut out, &mut quoted);
            out.push(c);
        } else if c == '"' {
            flush(&mut out, &mut quoted);
            out.push_str("\\\"");
        } else {
            quoted.push(c);
        }
    }
    flush(&mut out, &mut quoted);
    out
}

/// Text of `number:text` as written: its spaces are significant (§16.29.26).
fn raw_text(e: &Element) -> String {
    e.children
        .iter()
        .filter_map(|n| match n {
            crate::dom::Node::Text(t) => Some(t.as_str()),
            crate::dom::Node::Element(_) => None,
        })
        .collect()
}

fn attr_n(e: &Element, name: &str) -> Option<usize> {
    e.attr(NUMBER, name).and_then(|v| v.trim().parse().ok())
}

fn is_long(e: &Element) -> bool {
    e.attr(NUMBER, "style") == Some("long")
}

fn digits(e: &Element) -> String {
    let k = attr_n(e, "min-integer-digits").unwrap_or(1).min(30);
    let mut s = if e.attr(NUMBER, "grouping") == Some("true") {
        format!(
            "#,{}{}",
            "#".repeat(3usize.saturating_sub(k)),
            "0".repeat(k)
        )
    } else if k == 0 {
        "#".to_owned()
    } else {
        "0".repeat(k)
    };
    // §19.343 number:decimal-places; §19.345 number:min-decimal-places (default: all).
    let d = attr_n(e, "decimal-places").unwrap_or(0).min(30);
    let m = attr_n(e, "min-decimal-places").unwrap_or(d).min(d);
    if d > 0 {
        s.push('.');
        s.push_str(&"0".repeat(m));
        s.push_str(&"#".repeat(d - m));
    }
    s
}

/// The format code of a data style (§16.29), or `None` for one with no counterpart.
pub(crate) fn read_number_style(st: &Element) -> Option<String> {
    let kind = st.name.as_str();
    let percent = kind == "percentage-style";
    let number = !matches!(kind, "date-style" | "time-style");
    let elapsed = st.attr(NUMBER, "truncate-on-overflow") == Some("false");
    let mut code = String::new();
    for e in st.elements() {
        if e.ns != NUMBER {
            continue;
        }
        match e.name.as_str() {
            "text" => code.push_str(&literal(&raw_text(e), percent, number)),
            "currency-symbol" => {
                let symbol = raw_text(e);
                let locale = (e.attr(NUMBER, "language"), e.attr(NUMBER, "country"));
                let id = LOCALES
                    .iter()
                    .find(|(_, l, c)| locale == (Some(*l), Some(*c)));
                match id {
                    Some((id, ..)) if !symbol.is_empty() && !symbol.contains(['[', ']']) => {
                        code.push_str(&format!("[${symbol}-{id:X}]"));
                    }
                    _ => code.push_str(&literal(&symbol, false, number)),
                }
            }
            "number" => code.push_str(&digits(e)),
            "scientific-number" => {
                code.push_str(&digits(e));
                let x = attr_n(e, "min-exponent-digits").unwrap_or(2).clamp(1, 5);
                code.push_str("E+");
                code.push_str(&"0".repeat(x));
            }
            "fraction" => {
                let marks = |name| "?".repeat(attr_n(e, name).unwrap_or(1).clamp(1, 5));
                match attr_n(e, "min-integer-digits") {
                    Some(0) => code.push_str("# "),
                    Some(k) => code.push_str(&format!("{} ", "0".repeat(k.min(30)))),
                    None => {}
                }
                code.push_str(&marks("min-numerator-digits"));
                code.push('/');
                match attr_n(e, "denominator-value").filter(|v| (1..100_000).contains(v)) {
                    Some(v) => code.push_str(&v.to_string()),
                    None => code.push_str(&marks("min-denominator-digits")),
                }
            }
            "text-content" => code.push('@'),
            "year" => code.push_str(if is_long(e) { "yyyy" } else { "yy" }),
            "month" => code.push_str(
                match (e.attr(NUMBER, "textual") == Some("true"), is_long(e)) {
                    (true, true) => "mmmm",
                    (true, false) => "mmm",
                    (false, true) => "mm",
                    (false, false) => "m",
                },
            ),
            "day" => code.push_str(if is_long(e) { "dd" } else { "d" }),
            "day-of-week" => code.push_str(if is_long(e) { "dddd" } else { "ddd" }),
            "hours" => {
                let h = if is_long(e) { "hh" } else { "h" };
                if elapsed {
                    code.push_str(&format!("[{h}]"));
                } else {
                    code.push_str(h);
                }
            }
            "minutes" => code.push_str(if is_long(e) { "mm" } else { "m" }),
            "seconds" => {
                code.push_str(if is_long(e) { "ss" } else { "s" });
                let d = attr_n(e, "decimal-places").unwrap_or(0).min(3);
                if d > 0 {
                    code.push('.');
                    code.push_str(&"0".repeat(d));
                }
            }
            "am-pm" => code.push_str("AM/PM"),
            _ => {}
        }
    }
    if percent && !code.contains('%') {
        code.push('%');
    }
    // A style that is only text, or a boolean style, has no format code here.
    (!code.is_empty() && kind != "boolean-style").then_some(code)
}

/// `[Colour]` of a section from its `style:text-properties fo:color`.
fn color_prefix(st: &Element) -> String {
    let hex = st
        .child(STYLE, "text-properties")
        .and_then(|t| t.attr(crate::ns::FO, "color"))
        .and_then(|c| c.trim().strip_prefix('#'))
        .map(str::to_ascii_uppercase);
    COLORS
        .iter()
        .find(|(_, h)| hex.as_deref() == Some(*h))
        .map_or_else(String::new, |(n, _)| {
            let mut n = n.to_string();
            n[..1].make_ascii_uppercase();
            format!("[{n}]")
        })
}

/// Every data style of `parent` by `style:name`, sections joined back from `style:map`.
pub(crate) fn read_number_styles(parent: &Element, out: &mut Vec<(String, String)>) {
    let styles: Vec<&Element> = parent
        .elements()
        .filter(|st| st.ns == NUMBER && st.name.ends_with("-style"))
        .collect();
    let single = |st: &Element| read_number_style(st).map(|c| format!("{}{c}", color_prefix(st)));
    for st in &styles {
        let Some(name) = st.attr(STYLE, "name") else {
            continue;
        };
        // An empty section (e.g. the zero part of `0;-0;`) is a style with maps only.
        let has_maps = st.children_named(STYLE, "map").next().is_some();
        let Some(main) = single(st).or_else(|| has_maps.then(String::new)) else {
            continue;
        };
        let mut mapped = Vec::new();
        for m in st.children_named(STYLE, "map") {
            let (Some(cond), Some(target)) = (
                m.attr(STYLE, "condition"),
                m.attr(STYLE, "apply-style-name"),
            ) else {
                continue;
            };
            let Some(code) = styles
                .iter()
                .find(|s| s.attr(STYLE, "name") == Some(target))
                .and_then(|s| single(s))
            else {
                continue;
            };
            let cond = cond
                .trim()
                .trim_start_matches("value()")
                .replace("!=", "<>");
            mapped.push((cond, code));
        }
        let conds: Vec<&str> = mapped.iter().map(|m| m.0.as_str()).collect();
        let code = match conds.as_slice() {
            [] => main,
            [">=0"] => format!("{};{main}", mapped[0].1),
            [">0", "<0"] => format!("{};{};{main}", mapped[0].1, mapped[1].1),
            _ => {
                let mut c: Vec<String> = mapped
                    .iter()
                    .take(2)
                    .map(|(cond, code)| format!("[{cond}]{code}"))
                    .collect();
                c.push(main);
                c.join(";")
            }
        };
        out.push((name.to_owned(), code));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(code: &str) -> String {
        let mut xml = format!(
            r#"<r xmlns:number="{NUMBER}" xmlns:style="{STYLE}" xmlns:fo="{}">"#,
            crate::ns::FO
        );
        write_number_style(&mut xml, "N1", code);
        xml.push_str("</r>");
        let doc = crate::dom::parse(xml.as_bytes(), "t").unwrap();
        let mut out = Vec::new();
        read_number_styles(&doc, &mut out);
        out.pop().map(|x| x.1).unwrap_or_default()
    }

    #[test]
    fn format_codes_round_trip_through_data_styles() {
        for (code, want) in [
            ("0", "0"),
            ("0.00", "0.00"),
            ("#,##0", "#,##0"),
            ("#,##0.00", "#,##0.00"),
            ("0%", "0%"),
            ("0.00%", "0.00%"),
            ("0.00E+00", "0.00E+00"),
            ("dd/mm/yyyy", "dd/mm/yyyy"),
            ("d-mmm-yy", "d-mmm-yy"),
            ("mmmm d, yyyy", "mmmm d, yyyy"),
            ("h:mm AM/PM", "h:mm AM/PM"),
            ("hh:mm:ss", "hh:mm:ss"),
            ("[h]:mm:ss", "[h]:mm:ss"),
            ("mm:ss.0", "mm:ss.0"),
            ("dd/mm/yyyy hh:mm", "dd/mm/yyyy hh:mm"),
            ("@", "@"),
            (r#"#,##0 "₫""#, r#"#,##0 "₫""#),
            // The language of a currency symbol (§16.29.9).
            (r"[$₫-42A]#,##0", r"[$₫-42A]#,##0"),
            (r"#,##0.00 [$€-407]", r"#,##0.00 [$€-407]"),
            (r"([$US$-409]#,##0)", r"([$US$-409]#,##0)"),
            ("[$₫-FFFF]#,##0", "\"₫\"#,##0"),
            ("[$₫-42A]0%", "\"₫\"0%"),
            ("#,##0.00;[Red]-#,##0.00", "#,##0.00;[Red]-#,##0.00"),
            (
                "[Red][<0]-#,##0.00;[Blue]#,##0.00",
                "[<0][Red]-#,##0.00;[Blue]#,##0.00",
            ),
            ("0;(0);\"zero\"", "0;(0);\"zero\""),
            ("0;-0;;@", "0;-0;"),
            ("0.0#", "0.0#"),
            // §16.29.6 number:fraction.
            ("# ?/?", "# ?/?"),
            ("# ??/??", "# ??/??"),
            ("?/?", "?/?"),
            ("0 ?/8", "0 ?/8"),
            ("-# ?/16;0", "-# ?/16;0"),
            // Beside digits these are text only in quotes.
            ("0\"/\"", "0\"/\""),
            ("0\",\"", "0\",\""),
        ] {
            assert_eq!(round(code), want, "{code}");
        }
        assert_eq!(round("General"), "");
    }
}
