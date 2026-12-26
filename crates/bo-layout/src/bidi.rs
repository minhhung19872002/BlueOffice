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
/// `rtl_runs`: byte ranges of the runs with §17.3.2.30 rtl. The property overrides the
/// direction of their neutral characters (rule HL3): the full stop ending a Hebrew run in
/// a left-to-right paragraph stands left of its word. Digits and the separators inside a
/// number keep their class.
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
    let mut out: Vec<u8> = if rtl_runs.is_empty() {
        levels_of(text, base)
    } else {
        overridden_levels(text, base, rtl_runs)
    };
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

/// Levels of `text` with the neutral characters of `runs` taken as right-to-left ones: the
/// algorithm runs over a copy holding U+200F RIGHT-TO-LEFT MARK in their place.
fn overridden_levels(text: &str, base: Level, runs: &[std::ops::Range<usize>]) -> Vec<u8> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let digit = |k: Option<usize>| {
        k.and_then(|k| chars.get(k))
            .is_some_and(|c| c.1.is_ascii_digit())
    };
    let mut copy = String::with_capacity(text.len());
    let mut at = Vec::with_capacity(chars.len());
    for (k, &(i, c)) in chars.iter().enumerate() {
        at.push(copy.len());
        let neutral = match unicode_bidi::bidi_class(c) {
            BidiClass::WS | BidiClass::ON => true,
            BidiClass::CS | BidiClass::ES => !(digit(k.checked_sub(1)) && digit(Some(k + 1))),
            _ => false,
        };
        // An object (picture, field, note mark) takes its place from the text around it.
        let neutral = neutral && c != '\u{FFFC}' && runs.iter().any(|r| r.contains(&i));
        copy.push(if neutral { '\u{200F}' } else { c });
    }
    let levels = levels_of(&copy, base);
    let mut out = vec![base.number(); text.len()];
    for (&(i, c), &j) in chars.iter().zip(&at) {
        if let Some(&l) = levels.get(j) {
            out[i..i + c.len_utf8()].fill(l);
        }
    }
    out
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

    #[test]
    fn neutrals_at_line_ends_follow_the_paragraph() {
        // The space a right-to-left line ends with hangs off its left end, whatever stands
        // on the next line; the sign after an amount stands left of it.
        assert_eq!(
            show("אבג abc def", true, &[], &["אבג abc ".len()]),
            [" abc גבא", "def"]
        );
        assert_eq!(show("אב 1,250.50 ₪", true, &[], &[]), ["₪ 1,250.50 בא"]);
        assert_eq!(show("אב abc.", true, &[], &[]), [".abc בא"]);
        // Left to right: the space stays at the right end.
        assert_eq!(
            show("abc אב גד", false, &[], &["abc אב ".len()]),
            ["abc בא ", "דג"]
        );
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
        // A number keeps its separators.
        let t = "אב 1,250.50";
        assert_eq!(
            show(t, false, std::slice::from_ref(&(0..t.len())), &[]),
            ["1,250.50 בא"]
        );
    }

    #[test]
    fn words_of_an_object_keep_their_order() {
        assert_eq!(object_levels(&["Page", " ", "5"], 1), [2, 2, 2]);
        assert_eq!(object_levels(&["אב", " ", "5"], 1), [1, 1, 2]);
    }
}
