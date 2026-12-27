//! Bidirectional text of a paragraph (Unicode UAX #9; ECMA-376 Part 1, §17.3.1.6 bidi,
//! §17.3.2.30 rtl): embedding levels, reordering of a line, mirrored characters.
//!
//! The lines of a right-to-left paragraph are laid out in *logical* coordinates (x grows
//! from the start edge, the right one) and mirrored when they are drawn, so indents, tab
//! stops, list labels and hanging spaces all work from the start edge.

use unicode_bidi::{BidiClass, BidiInfo, Level};

/// Embedding level of every byte of the paragraph text (UAX #9 via `unicode-bidi`), base
/// level 1 for a `w:bidi` paragraph (§17.3.1.6), with the part of rule L1 that does not
/// depend on the lines: tabs, column breaks and the whitespace before them are at the
/// paragraph level, as is whitespace at the end of the paragraph ([`visual_order`] does
/// the ends of the lines). `None` when the paragraph is left to right with no
/// right-to-left characters (nothing to reorder).
///
/// `rtl_runs`: byte ranges of the runs with §17.3.2.30 rtl. Every stretch of runs of one
/// direction is resolved on its own, as an embedding when the paragraph runs the other way
/// (measured, layout round 18: 6 648 lines of Hebrew and Arabic with every common sign):
/// the full stop ending a Hebrew run in a left-to-right paragraph stands left of its word,
/// and text without the property reads from the left also in a right-to-left paragraph.
pub(crate) fn bidi_levels(
    text: &str,
    rtl: bool,
    rtl_runs: &[std::ops::Range<usize>],
) -> Option<Vec<u8>> {
    if !rtl
        && rtl_runs.is_empty()
        && !text.chars().any(|c| {
            matches!(
                unicode_bidi::bidi_class(c),
                BidiClass::R | BidiClass::AL | BidiClass::RLE | BidiClass::RLO | BidiClass::RLI
            )
        })
    {
        return None;
    }
    let base = if rtl { Level::rtl() } else { Level::ltr() };
    let mut out = directed_levels(text, base.number(), rtl_runs);
    // L1: segment separators and the whitespace before them, trailing whitespace.
    let mut reset = true;
    for (i, c) in text.char_indices().rev() {
        reset = is_separator(c) || (reset && is_l1_space(c));
        if reset {
            for v in &mut out[i..i + c.len_utf8()] {
                *v = base.number();
            }
        }
    }
    Some(out)
}

fn levels_of(text: &str, base: Level) -> Vec<u8> {
    BidiInfo::new(text, Some(base))
        .levels
        .iter()
        .map(Level::number)
        .collect()
}

/// Levels of `text` at the paragraph level `base`, one direction of runs after the other.
fn directed_levels(text: &str, base: u8, rtl_runs: &[std::ops::Range<usize>]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut start = 0;
    let mut dir = None;
    let mut flush = |range: std::ops::Range<usize>, rtl: bool| {
        let level = base + u8::from(rtl != (base % 2 == 1));
        out.extend(sequence_levels(&text[range], level));
    };
    for (i, c) in text.char_indices() {
        // An object (picture, field, note mark) goes with the text around it.
        if c == '\u{FFFC}' {
            continue;
        }
        let rtl = rtl_runs.iter().any(|r| r.contains(&i));
        if dir.is_some_and(|d| d != rtl) {
            flush(start..i, !rtl);
            start = i;
        }
        dir = Some(rtl);
    }
    flush(start..text.len(), dir.unwrap_or(base % 2 == 1));
    out
}

/// Levels of the text of runs of one direction at the embedding `level` (UAX #9, rules W1
/// to I2), with the pairs of brackets of [`resolve_brackets`]. Text with explicit
/// formatting characters is left to `unicode-bidi`.
fn sequence_levels(text: &str, level: u8) -> Vec<u8> {
    use BidiClass::{AL, AN, B, BN, CS, EN, ES, ET, L, NSM, ON, R, S, WS};
    let chars: Vec<char> = text.chars().collect();
    let mut t: Vec<BidiClass> = chars.iter().map(|c| unicode_bidi::bidi_class(*c)).collect();
    let known = |k: &BidiClass| {
        matches!(
            k,
            AL | AN | B | BN | CS | EN | ES | ET | L | NSM | ON | R | S | WS
        )
    };
    if !t.iter().all(known) {
        return Level::new(level).map_or_else(|_| vec![level; text.len()], |l| levels_of(text, l));
    }
    let e = if level % 2 == 1 { R } else { L };
    let n = t.len();
    // W1, W2, W3; a slash between digits separates two numbers in right-to-left runs.
    let (mut before, mut strong) = (e, e);
    for (k, c) in t.iter_mut().zip(&chars) {
        match *k {
            NSM | BN => *k = before,
            L | R | AL => strong = *k,
            EN if strong == AL => *k = AN,
            CS if *c == '/' && e == R => *k = ON,
            _ => {}
        }
        before = *k;
    }
    for k in &mut t {
        if *k == AL {
            *k = R;
        }
    }
    // W4, W5, W6.
    for i in 1..n.saturating_sub(1) {
        let (a, b) = (t[i - 1], t[i + 1]);
        if a == b && ((a == EN && matches!(t[i], CS | ES)) || (a == AN && t[i] == CS)) {
            t[i] = a;
        }
    }
    for (a, b) in stretches(&t, |k| k == ET) {
        let number = (a > 0 && t[a - 1] == EN) || t.get(b) == Some(&EN);
        t[a..b].fill(if number { EN } else { ON });
    }
    // W7.
    let mut strong = e;
    for k in &mut t {
        match *k {
            L | R => strong = *k,
            EN if strong == L => *k = L,
            ES | CS => *k = ON,
            _ => {}
        }
    }
    resolve_brackets(&chars, &mut t, e);
    // N1, N2.
    for (a, b) in stretches(&t, |k| matches!(k, ON | WS | S | B)) {
        let left = if a > 0 { side(t[a - 1]) } else { Some(e) };
        let right = t.get(b).map_or(Some(e), |k| side(*k));
        t[a..b].fill(left.filter(|_| left == right).unwrap_or(e));
    }
    // I1, I2.
    let mut out = Vec::with_capacity(text.len());
    for (k, c) in t.iter().zip(&chars) {
        let up = match (*k, e == R) {
            (EN | AN, false) => 2,
            (R, false) | (L | EN | AN, true) => 1,
            _ => 0,
        };
        out.extend(std::iter::repeat_n(level + up, c.len_utf8()));
    }
    out
}

/// Stretches (from, to) of classes that satisfy `is`.
fn stretches(t: &[BidiClass], is: impl Fn(BidiClass) -> bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut from = None;
    for (i, k) in t.iter().enumerate() {
        match (is(*k), from) {
            (true, None) => from = Some(i),
            (false, Some(a)) => {
                out.push((a, i));
                from = None;
            }
            _ => {}
        }
    }
    if let Some(a) = from {
        out.push((a, t.len()));
    }
    out
}

/// Direction of a class for the neutral characters beside it (rule N1: numbers count as
/// right to left).
fn side(k: BidiClass) -> Option<BidiClass> {
    match k {
        BidiClass::L => Some(BidiClass::L),
        BidiClass::R | BidiClass::EN | BidiClass::AN => Some(BidiClass::R),
        _ => None,
    }
}

/// Direction of the pairs of brackets in text of the direction `e`: like rule N0, but the
/// text after a pair counts as much as the text before it, and in left-to-right text a
/// number in brackets joins right-to-left words only when they stand on both sides
/// (measured, layout round 18: 3 544 of 3 564 lines with brackets in right-to-left runs).
fn resolve_brackets(chars: &[char], t: &mut [BidiClass], e: BidiClass) {
    use BidiClass::{AN, EN, L, ON, R};
    let mut open: Vec<(char, usize)> = Vec::new();
    let mut pairs = Vec::new();
    for (i, c) in chars.iter().enumerate() {
        if t[i] != ON {
            continue;
        }
        match c {
            '(' | '[' | '{' => open.push((mirror(*c), i)),
            ')' | ']' | '}' => {
                if let Some(k) = open.iter().rposition(|o| o.0 == *c) {
                    pairs.push((open[k].1, i));
                    open.truncate(k);
                }
            }
            _ => {}
        }
    }
    pairs.sort_unstable();
    let other = if e == R { L } else { R };
    for (a, b) in pairs {
        let inside = &t[a + 1..b];
        let has = |k: BidiClass| inside.contains(&k);
        let before = t[..a].iter().rev().find_map(|k| side(*k)).unwrap_or(e);
        let after = t[b + 1..]
            .iter()
            .filter(|k| e == R || **k != EN)
            .find_map(|k| side(*k))
            .unwrap_or(e);
        let d = if has(e) || (e == R && (has(EN) || has(AN))) {
            e
        } else if has(other) || (other == R && has(AN)) {
            if before == other || after == other {
                other
            } else {
                e
            }
        } else if has(EN) {
            if before == other && after == other {
                other
            } else {
                e
            }
        } else {
            continue;
        };
        t[a] = d;
        t[b] = d;
    }
}

/// Tabs and column breaks (class S) and paragraph separators (class B).
fn is_separator(c: char) -> bool {
    matches!(unicode_bidi::bidi_class(c), BidiClass::S | BidiClass::B)
}

/// Whitespace and the format characters rule L1 treats like it.
fn is_l1_space(c: char) -> bool {
    matches!(
        unicode_bidi::bidi_class(c),
        BidiClass::WS
            | BidiClass::BN
            | BidiClass::FSI
            | BidiClass::LRI
            | BidiClass::RLI
            | BidiClass::PDI
            | BidiClass::LRE
            | BidiClass::RLE
            | BidiClass::LRO
            | BidiClass::RLO
            | BidiClass::PDF
    )
}

/// Levels of the pieces of an inline object that shows text (a field result, a note
/// number) at the embedding level `base`: their own text decides, so the words of a
/// left-to-right result keep their order in a right-to-left paragraph.
pub(crate) fn object_levels(texts: &[&str], base: u8) -> Vec<u8> {
    let all: String = texts.concat();
    let Ok(level) = Level::new(base) else {
        return vec![base; texts.len()];
    };
    let levels = levels_of(&all, level);
    let mut at = 0;
    texts
        .iter()
        .map(|t| {
            let l = levels.get(at).copied().unwrap_or(base);
            at += t.len();
            l
        })
        .collect()
}

/// Visual order (left to right) of the pieces of a line with embedding `levels`: rule L2,
/// from the highest level down to the lowest odd one, reverse every run at that level or
/// higher. `trailing`: how many pieces at the end are whitespace or breaks, which take the
/// paragraph level `base` (rule L1): they hang off the end edge of the line, the left one
/// in a right-to-left paragraph.
pub(crate) fn visual_order(levels: &[u8], trailing: usize, base: u8) -> Vec<usize> {
    let mut lv = levels.to_vec();
    let n = lv.len();
    for v in &mut lv[n - trailing.min(n)..] {
        *v = base;
    }
    let mut order: Vec<usize> = (0..n).collect();
    let max = lv.iter().copied().max().unwrap_or(0);
    let Some(min_odd) = lv.iter().copied().filter(|l| l % 2 == 1).min() else {
        return order;
    };
    for level in (min_odd..=max).rev() {
        let mut i = 0;
        while i < n {
            if lv[order[i]] >= level {
                let mut j = i;
                while j < n && lv[order[j]] >= level {
                    j += 1;
                }
                order[i..j].reverse();
                i = j;
            } else {
                i += 1;
            }
        }
    }
    order
}

/// Mirrored form of a character in right-to-left text (UAX #9 rule L4, the common pairs
/// of `BidiMirroring.txt`). Measured, layout round 14 (r14-21): "(1)" in a Hebrew
/// paragraph shows as "(1)", not ")1(".
pub(crate) fn mirror(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        '‹' => '›',
        '›' => '‹',
        '≤' => '≥',
        '≥' => '≤',
        '⁅' => '⁆',
        '⁆' => '⁅',
        '⁽' => '⁾',
        '⁾' => '⁽',
        '₍' => '₎',
        '₎' => '₍',
        '〈' => '〉',
        '〉' => '〈',
        '「' => '」',
        '」' => '「',
        '『' => '』',
        '』' => '『',
        '【' => '】',
        '】' => '【',
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The characters of `text` in display order on lines broken at `breaks`.
    fn show(
        text: &str,
        rtl: bool,
        runs: &[std::ops::Range<usize>],
        breaks: &[usize],
    ) -> Vec<String> {
        let base = u8::from(rtl);
        let levels = bidi_levels(text, rtl, runs).unwrap_or_else(|| vec![0; text.len()]);
        let mut out = Vec::new();
        let mut a = 0;
        for &b in breaks.iter().chain([&text.len()]) {
            let line: Vec<(usize, char)> =
                text[a..b].char_indices().map(|(i, c)| (a + i, c)).collect();
            let lv: Vec<u8> = line.iter().map(|c| levels[c.0]).collect();
            let trailing = line.iter().rev().take_while(|c| c.1 == ' ').count();
            out.push(
                visual_order(&lv, trailing, base)
                    .into_iter()
                    .map(|k| line[k].1)
                    .collect(),
            );
            a = b;
        }
        out
    }

    /// The whole text in runs with the rtl property.
    fn all(text: &str) -> Vec<std::ops::Range<usize>> {
        std::iter::once(0..text.len()).collect()
    }

    #[test]
    fn neutrals_at_line_ends_follow_the_paragraph() {
        // The space a right-to-left line ends with hangs off its left end, whatever stands
        // on the next line; the sign after an amount stands left of it.
        let t = "אבג abc def";
        assert_eq!(
            show(t, true, &all(t), &["אבג abc ".len()]),
            [" abc גבא", "def"]
        );
        for (t, shown) in [("אב 1,250.50 ₪", "₪ 1,250.50 בא"), ("אב abc.", ".abc בא")] {
            assert_eq!(show(t, true, &all(t), &[]), [shown]);
        }
        // Left to right: the space stays at the right end.
        assert_eq!(
            show("abc אב גד", false, &[], &["abc אב ".len()]),
            ["abc בא ", "דג"]
        );
    }

    #[test]
    fn runs_without_the_property_read_from_the_left() {
        // Measured, layout round 18: the same in both directions of the paragraph.
        for rtl in [true, false] {
            for (t, shown) in [
                ("אב 12.", "12 בא."),
                ("אב xyz גד", "בא xyz דג"),
                ("אב 12 (3) xyz", "12 בא (3) xyz"),
                ("אב (5) גד", "דג )5( בא"),
            ] {
                assert_eq!(show(t, rtl, &[], &[]), [shown], "{t}");
            }
        }
        // Numbers in runs of their own between right-to-left ones.
        let t = "אב 12 גד.";
        let runs = [0.."אב ".len(), "אב 12".len()..t.len()];
        assert_eq!(show(t, true, &runs, &[]), [".דג 12 בא"]);
    }

    #[test]
    fn brackets_go_with_the_text_on_either_side() {
        for (t, shown) in [
            ("אב (xyz) גד", "דג )xyz( בא"),
            ("אב (xyz) 12 גד", "דג (xyz) 12 בא"),
            ("12 (xyz) 34", "(xyz) 34 12"),
            ("אב (גד) xyz", "xyz )דג( בא"),
        ] {
            assert_eq!(show(t, true, &all(t), &[]), [shown], "{t}");
            assert_eq!(show(t, false, &all(t), &[]), [shown], "{t}");
        }
        assert_eq!(show("(אב) 12", false, &[], &[]), ["(בא) 12"]);
        assert_eq!(show("(אב) גד", false, &[], &[]), ["דג )בא("]);
    }

    #[test]
    fn tabs_separate_the_segments_of_a_line() {
        assert_eq!(show("abc\tdef", true, &[], &[]), ["def\tabc"]);
        assert_eq!(show("אב \tגד", false, &[], &[]), ["בא \tדג"]);
    }

    #[test]
    fn a_right_to_left_run_overrides_its_neutrals() {
        let t = "abc אב. def";
        let run = "abc ".len().."abc אב.".len();
        assert_eq!(show(t, false, &[], &[]), ["abc בא. def"]);
        assert_eq!(show(t, false, &[run], &[]), ["abc .בא def"]);
        // A number keeps its separators; a date with slashes reads from the right.
        for (t, shown) in [("אב 1,250.50", "1,250.50 בא"), ("אב 12/34", "34/12 בא")] {
            assert_eq!(show(t, false, &all(t), &[]), [shown]);
        }
    }

    #[test]
    fn words_of_an_object_keep_their_order() {
        assert_eq!(object_levels(&["Page", " ", "5"], 1), [2, 2, 2]);
        assert_eq!(object_levels(&["אב", " ", "5"], 1), [1, 1, 2]);
    }
}
