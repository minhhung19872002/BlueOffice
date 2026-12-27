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

/// Byte offsets where a line of `text` may end, ascending; the last is its length.
pub(crate) fn opportunities(text: &str) -> Vec<usize> {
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
    use super::opportunities;

    fn show(text: &str) -> String {
        let mut out = String::new();
        let at = opportunities(text);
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
        assert_eq!(show("ab\u{AD}cd"), "ab\u{AD}¦cd");
        assert_eq!(show("a\u{2028}b"), "a\u{2028}¦b");
        assert_eq!(opportunities("abc"), [3]);
    }
}
