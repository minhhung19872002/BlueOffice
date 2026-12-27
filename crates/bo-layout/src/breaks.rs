//! Where a line of text may end (ECMA-376 leaves it to the application; §17.3.3.18
//! noBreakHyphen and §17.3.3.29 softHyphen name the exceptions).
//!
//! UAX #14 decides for East Asian, complex and right-to-left text and next to objects. In
//! Latin, Greek and Cyrillic text the reference word processor is simpler (measured, layout
//! round 17: 78 signs between letters, digits, Vietnamese and capital letters): a line ends
//! after a space, a hyphen or a dash and nowhere else, not after "/", "|", "?", "…" or "%".
//! A hyphen divides whatever follows it: "2025-|2026", "-|5", "a-|(b)". A tab goes to the
//! next line with the text after it: the break is before the tab (§17.3.3.32 tab).

/// Hyphens and dashes a line may end after (not U+2011, U+2015 or the minus sign).
fn is_hyphen(c: char) -> bool {
    matches!(c, '-' | '\u{2010}' | '\u{2012}' | '\u{2013}' | '\u{2014}')
}

/// Characters whose breaks were measured: Latin, Greek, Cyrillic, their punctuation and
/// symbols; not controls, the soft hyphen or the line and paragraph separators.
fn is_plain(c: char) -> bool {
    // U+0080: a U+00AD in the text, see `paragraph::TEXT_HYPHEN`.
    matches!(c, ' '..='\u{7E}' | '\u{80}' | '\u{A0}'..='\u{58F}' | '\u{1E00}'..='\u{2BFF}')
        && !matches!(c, '\u{AD}' | '\u{200C}'..='\u{200F}' | '\u{2028}'..='\u{202E}')
}

/// Hangul: in Chinese and Japanese text it divides like Latin text, at spaces.
fn is_hangul(c: char) -> bool {
    matches!(c, '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}' | '\u{AC00}'..='\u{D7A3}')
}

/// Han, kana, bopomofo, their punctuation, full- and half-width forms.
pub(crate) fn is_wide(c: char) -> bool {
    matches!(c, '\u{2E80}'..='\u{312F}' | '\u{3190}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}'
        | '\u{F900}'..='\u{FAFF}' | '\u{FE30}'..='\u{FE4F}' | '\u{FF00}'..='\u{FFEF}'
        | '\u{20000}'..='\u{3FFFF}')
}

/// Rules of East Asian line ends (§17.3.1.16 kinsoku, §17.3.1.21 overflowPunct), by the
/// language of the text (§17.3.2.20 lang@eastAsia). The signs were measured one by one
/// between Han or kana characters (layout round 18: 110 signs, compatibility modes 14 and
/// 15, left-aligned and justified).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EastAsian {
    /// No language given: lines end anywhere beside Han or kana, whatever the signs (measured,
    /// layout round 19: 135 signs in five files). Other text follows UAX #14.
    Unknown,
    Japanese,
    Simplified,
    Traditional,
    /// Lines end at spaces and hyphens only, whatever the script.
    Korean,
}

/// Signs a line may begin with although UAX #14 keeps them on the line before.
const MAY_START: &str =
    "ー—…‥〃仝〆〇ヽヾゝゞ゛゜々・･ﾞﾟぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮヵヶ\
    ｰ~～–-‐/／|｜＋−×÷＝≠<>＞＜∞";

impl EastAsian {
    /// The rules of a language tag.
    pub(crate) fn of(tag: Option<&str>) -> Self {
        let Some(tag) = tag.map(str::to_ascii_lowercase) else {
            return EastAsian::Unknown;
        };
        match tag.split('-').next() {
            Some("ja") => EastAsian::Japanese,
            Some("ko") => EastAsian::Korean,
            Some("zh") if ["tw", "hk", "mo", "hant"].iter().any(|r| tag.contains(r)) => {
                EastAsian::Traditional
            }
            Some("zh") => EastAsian::Simplified,
            _ => EastAsian::Unknown,
        }
    }

    /// Signs no line begins with, signs no line ends with, and those of the first that may
    /// stand past the end of a line.
    fn signs(self) -> (&'static str, &'static str, &'static str) {
        match self {
            EastAsian::Japanese => (
                "、。，．・：；？！゛゜ヽヾゝゞ々’”）〕］｝〉》」』】°′″℃￠％‰｡｣､･ﾞﾟ!%),.:;?]}¢",
                "（〔［｛〈《「『【‘“$￥￡＄([{£¥｢\\",
                "、。，．’”）］｝」』】｡､,.",
            ),
            EastAsian::Simplified => (
                "、。，．：；？！〃…’”）〕］｝〉》」』】°′″℃￠％‰!%),.:;?]}¢～｜>",
                "（〔［｛〈《「『【‘“$￥￡＄([{£¥",
                "、。，：；？！〃’”）〕］｝〉》」』】°′″℃￠％‰!%),.:;?]}¢>",
            ),
            EastAsian::Traditional => (
                "、。，．：；？！…‥’”）〕］｝〉》」』】′､!),.:;?]}¢｜",
                "（〔｛〈《「『【‘“([{£¥",
                "、。，．：；？！’”）〕］｝〉》」』】′!),.:;?]}",
            ),
            EastAsian::Unknown | EastAsian::Korean => ("", "", ""),
        }
    }

    /// Whether the language has signs of its own rules.
    pub(crate) fn has_signs(self) -> bool {
        !matches!(self, EastAsian::Unknown | EastAsian::Korean)
    }

    /// Whether `sign` after the East Asian character `before` may stand past the line end.
    pub(crate) fn hangs(self, before: char, sign: char) -> bool {
        is_wide(before) && self.signs().2.contains(sign)
    }
}

/// Byte offsets where a line of `text` may end, ascending; the last is its length.
pub(crate) fn opportunities(text: &str, rules: EastAsian) -> Vec<usize> {
    let mut out = divisions(text, rules);
    if rules == EastAsian::Unknown {
        let start = out.len();
        let mut before = None;
        for (i, c) in text.char_indices() {
            if before.is_some_and(|b| divides_unmarked(b, c)) {
                out.push(i);
            }
            before = Some(c);
        }
        if out.len() > start {
            out.sort_unstable();
            out.dedup();
        }
    }
    if !rules.has_signs() {
        return out;
    }
    let (no_start, no_end, _) = rules.signs();
    let mut added = Vec::new();
    let mut before = None;
    for (i, c) in text.char_indices() {
        if let Some(b) = before {
            let beside = is_wide(b) || is_wide(c);
            // Quotation marks open and close by themselves: UAX #14 keeps both sides.
            let may_start = MAY_START.contains(c)
                || (is_wide(b) && matches!(c, '“' | '‘'))
                || (is_wide(c) && matches!(b, '”' | '’'));
            if beside && b != c && may_start && !matches!(b, ' ' | '\t' | '\u{A0}') {
                added.push(i);
            }
        }
        before = Some(c);
    }
    if !added.is_empty() {
        out.extend(added);
        out.sort_unstable();
        out.dedup();
    }
    out.retain(|&i| {
        let (Some(a), Some(b)) = (text[..i].chars().next_back(), text[i..].chars().next()) else {
            return true;
        };
        !(is_wide(a) || is_wide(b)) || !(no_start.contains(b) || no_end.contains(a))
    });
    out
}

/// Whether text without an East Asian language may divide between `a` and `b`: beside Han and
/// kana, but not before spaces, tabs, line breaks and marks of the character before, and not
/// inside a pair of the same dash or dots.
fn divides_unmarked(a: char, b: char) -> bool {
    let bound = |c: char| {
        matches!(c, ' ' | '\t' | '\u{A0}' | '\u{AD}' | '\u{2000}'..='\u{200F}' | '\u{2011}'
            | '\u{2028}'..='\u{202F}' | '\u{2060}' | '\u{FEFF}')
            || c.is_control()
    };
    let mark = matches!(b, '\u{300}'..='\u{36F}' | '\u{3099}' | '\u{309A}'
        | '\u{FE00}'..='\u{FE0F}' | '\u{E0100}'..='\u{E01EF}');
    let pair = a == b && matches!(a, '—' | '―' | '…' | '‥');
    (is_wide(a) || is_wide(b)) && !(bound(a) || bound(b) || mark || pair)
}

/// [`opportunities`] without the signs of a language.
fn divisions(text: &str, rules: EastAsian) -> Vec<usize> {
    let is_plain = |c: char| {
        is_plain(c)
            || (is_hangul(c) && rules != EastAsian::Unknown)
            || (is_wide(c) && rules == EastAsian::Korean)
    };
    let around = |i: usize| (text[..i].chars().next_back(), text[i..].chars().next());
    let mut out: Vec<usize> = unicode_linebreak::linebreaks(text)
        .map(|(i, _)| i)
        .filter(|&i| match around(i) {
            (Some(a), Some(b)) if is_plain(a) && is_plain(b) => {
                is_hyphen(a) && b != '\u{A0}'
                    || matches!(a, ' ' | '\u{2002}' | '\u{2003}' | '\u{2005}' | '\u{200B}')
            }
            (Some('\t'), Some(_)) => false,
            _ => true,
        })
        .collect();
    let before = out.len();
    out.extend(text.match_indices('\t').map(|(i, _)| i).filter(|&i| i > 0));
    for (i, _) in text.match_indices(' ') {
        // UAX #14 keeps a space before some signs ("1 /2", "a )"); the reference does not.
        if text[i + 1..].chars().next().is_some_and(|n| {
            is_plain(n) && !matches!(n, ' ' | '\u{300}'..='\u{36F}' | '\u{2000}'..='\u{200B}')
        }) {
            out.push(i + 1);
        }
    }
    for (i, c) in text.char_indices().filter(|(_, c)| is_hyphen(*c)) {
        let next = i + c.len_utf8();
        if text[next..].chars().next().is_some_and(|n| {
            is_plain(n)
                && !matches!(n, ' ' | '\u{A0}' | '\u{300}'..='\u{36F}' | '\u{2000}'..='\u{200B}')
        }) {
            out.push(next);
        }
    }
    if out.len() > before {
        out.sort_unstable();
        out.dedup();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{opportunities, EastAsian};

    fn show(text: &str) -> String {
        show_as(text, EastAsian::Unknown)
    }

    fn show_as(text: &str, rules: EastAsian) -> String {
        let mut out = String::new();
        let at = opportunities(text, rules);
        for (i, c) in text.char_indices() {
            if i > 0 && at.contains(&i) {
                out.push('¦');
            }
            out.push(c);
        }
        out
    }

    /// Measured, layout round 17 (Courier New, one paragraph per possible width).
    #[test]
    fn latin_lines_end_after_spaces_and_hyphens_only() {
        for t in [
            "http://a.bc/de/fg",
            "www.ab.cd/ef.html?x=1&y=2",
            "C:\\ab\\cd.txt",
            "12/03/2026",
            "và/hoặc",
            "abcde…fghij",
            "abcde|fghij",
            "abc!def",
            "50%off",
            "1.234,56",
            "abc)(def",
            "“abc”def",
            "ab\u{A0}cd",
            "ab\u{2009}cd",
            "ab-\u{A0}cd",
            "ab\u{2011}cd",
            "ab\u{2212}cd",
        ] {
            assert_eq!(show(t), t);
        }
        for t in [
            "12-¦03-¦2026",
            "a1-¦b2",
            "COVID-¦19",
            "x ¦-¦5 ¦y",
            "-¦-¦abc",
            "a–¦b",
            "A–¦B—¦C",
            "ab-¦(cd)",
            "ab-¦/cd",
            "ab-¦\"cd\"",
            "ab-¦>cd",
            "ab- ¦cd",
            "ab  ¦cd",
            "1 ¦/2",
            "ab\u{2003}¦cd",
            "ab\u{200B}¦cd",
        ] {
            assert_eq!(show(&t.replace('¦', "")), t);
        }
    }

    /// Measured, layout round 17: tabs before a word that does not fit.
    #[test]
    fn a_tab_stays_with_the_text_after_it() {
        assert_eq!(show("a\tb c\t\td"), "a¦\tb ¦c¦\t¦\td");
        assert_eq!(show("\ta\t"), "\ta¦\t");
    }

    /// Other scripts, soft hyphens and line breaks keep the breaks of UAX #14.
    #[test]
    fn other_text_follows_uax_14() {
        assert_eq!(show("中文字"), "中¦文¦字");
        assert_eq!(show("(ab)c"), "(ab)c");
        assert_eq!(show("ab\u{AD}cd"), "ab\u{AD}¦cd");
        assert_eq!(show("a\u{2028}b"), "a\u{2028}¦b");
        assert_eq!(opportunities("abc", EastAsian::Unknown), [3]);
    }

    /// §17.3.2.20 lang@eastAsia missing: no sign is kept from the start or end of a line.
    #[test]
    fn signs_are_free_without_a_language() {
        assert_eq!(show("サー、「花」。"), "サ¦ー¦、¦「¦花¦」¦。");
        assert_eq!(show("重(ab)重"), "重¦(ab)¦重");
        assert_eq!(show("重 重\u{A0}重"), "重 ¦重\u{A0}重");
        assert_eq!(show("か\u{3099}き\u{FE00}く"), "か\u{3099}¦き\u{FE00}¦く");
        assert_eq!(show("重\t重"), "重¦\t重");
    }

    /// §17.3.1.16 kinsoku, measured in four languages.
    #[test]
    fn east_asian_signs_follow_the_language() {
        let ja = |t| show_as(t, EastAsian::of(Some("ja-JP")));
        assert_eq!(ja("データのバックアップ"), "デ¦ー¦タ¦の¦バ¦ッ¦ク¦ア¦ッ¦プ");
        assert_eq!(ja("鍵は、「花」。"), "鍵¦は、¦「花」。");
        assert_eq!(
            ja("12.5kg で、3,800 円（税別）"),
            "12.5kg ¦で、¦3,800 ¦円¦（税¦別）"
        );
        assert_eq!(ja("重・重"), "重・¦重");
        let zh = |t| show_as(t, EastAsian::of(Some("zh-CN")));
        assert_eq!(zh("重・重…重"), "重¦・¦重…¦重");
        assert_eq!(zh("가나 다라重"), "가나 ¦다라¦重");
        assert_eq!(zh("重。“重”，重"), "重。¦“重”，¦重");
        assert_eq!(zh("重”重"), "重”¦重");
        let ko = |t| show_as(t, EastAsian::of(Some("ko-KR")));
        assert_eq!(ko("학교, 시장을(重) 두-세"), "학교, ¦시장을(重) ¦두-¦세");
        assert_eq!(EastAsian::of(Some("zh-Hant-HK")), EastAsian::Traditional);
        assert!(EastAsian::Japanese.hangs('重', '、'));
        assert!(!EastAsian::Japanese.hangs('a', '.'));
        assert!(!EastAsian::Japanese.hangs('重', '・'));
    }
}
