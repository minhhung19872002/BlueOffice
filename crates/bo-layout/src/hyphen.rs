//! Automatic hyphenation (ECMA-376 Part 1, §17.15.1.10 autoHyphenation).
//!
//! BlueOffice's own rules for English words (ADR-0011): no third-party pattern
//! file is used. A word is split before common suffixes, after a few long
//! prefixes and, inside the stem, between syllables found from its vowel groups
//! (one consonant goes with the next syllable, two are split unless they form a
//! digraph, a longer cluster keeps a valid onset with the next syllable).
//!
//! Only words made of ASCII letters are hyphenated: Vietnamese is written in
//! monosyllables (with diacritics), so it only ever breaks at spaces.

/// Letters kept before a hyphen at least (as in common typesetting practice).
pub(crate) const LEFT_MIN: usize = 2;
/// Letters carried to the next line at least.
pub(crate) const RIGHT_MIN: usize = 3;
/// Shorter words are never hyphenated.
pub(crate) const MIN_WORD: usize = 6;

/// Suffixes split off before hyphenating the stem, longest first.
const SUFFIXES: &[&str] = &[
    "ments", "ment", "nesses", "ness", "lessly", "less", "ships", "ship", "tions", "tion", "sions",
    "sion", "fully", "ful", "ings", "ing",
];

/// Prefixes split off when the rest is long enough.
const PREFIXES: &[&str] = &[
    "counter", "inter", "multi", "over", "semi", "super", "trans", "under",
];

/// Syllable breaks inside the prefixes (byte offsets): un-der, in-ter, coun-ter, …
/// (measured black-box: the reference word processor ends a line with "un-" of
/// "understanding", docs/ui/REPORT.md "Dàn trang vòng 7", layout-02).
const PREFIX_INNER: &[(&str, usize)] = &[
    ("counter", 4),
    ("inter", 2),
    ("multi", 3),
    ("semi", 2),
    ("super", 2),
    ("under", 2),
];

/// Endings with a break before them besides the syllable breaks (measured, layout round
/// 15: the reference ends lines with "capabil-", "crit-", "danger-", "avail-").
const END_BREAKS: &[&str] = &[
    "ically", "ical", "ities", "ity", "ously", "ous", "ance", "ence", "able", "ible", "ary", "ian",
    "ics", "ism", "ist", "ally",
];

/// Prefixes kept whole before a consonant cluster that may start a syllable or before a
/// vowel (de-scribe, re-spond, pro-gram, re-action, co-operation; measured, layout round 15).
const ONSET_PREFIXES: &[&str] = &["pre", "pro", "de", "re", "co"];

/// Two vowels at `i - 1`, `i` of `w` sounded as separate syllables: u + vowel (actu-al,
/// contin-u-ous, influ-ence), e + o (ge-ography), i + o / a not after c, s, t, x, g (vi-olence,
/// vari-able; but -tion, -cial, -sion, -gious stay together), i + e before n (audi-ence).
fn vowel_split(w: &[u8], i: usize) -> bool {
    let (a, b) = (w[i - 1], w[i]);
    let before = if i >= 2 { w[i - 2] } else { b' ' };
    match (a, b) {
        // qu / gu sound as one consonant (equal, guest).
        (b'u', b'a' | b'o' | b'e') => {
            !matches!(before, b'q' | b'g') && (b != b'e' || w.get(i + 1).is_some())
        }
        (b'e', b'o') => true,
        (b'i', b'o' | b'a') => !matches!(before, b'c' | b's' | b't' | b'x' | b'g'),
        (b'i', b'e') => w.get(i + 1) == Some(&b'n') && !matches!(before, b'c' | b's' | b't'),
        _ => false,
    }
}

/// Consonant pairs that sound as one consonant and are never split.
const DIGRAPHS: &[&str] = &["ch", "ck", "gh", "ph", "sh", "th", "wh", "qu"];

/// Consonant pairs that may start a syllable.
const ONSETS: &[&str] = &[
    "bl", "br", "ch", "cl", "cr", "dr", "fl", "fr", "gl", "gr", "ph", "pl", "pr", "sc", "sh", "sk",
    "sl", "sm", "sn", "sp", "st", "sw", "th", "tr", "tw", "wh", "wr", "qu",
];

/// Consonant triples that may start a syllable.
const ONSETS3: &[&str] = &["chr", "sch", "scr", "shr", "spl", "spr", "str", "thr"];

fn is_vowel(w: &[u8], i: usize) -> bool {
    match w[i] {
        b'a' | b'e' | b'i' | b'o' => true,
        // "qu": the u is part of the consonant.
        b'u' => !(i > 0 && w[i - 1] == b'q'),
        // y is a vowel after a consonant ("hyphen"), a consonant at the start ("yellow").
        b'y' => i > 0 && !is_vowel(w, i - 1),
        _ => false,
    }
}

/// Hyphenation points of `word`: byte offsets (ascending) where it may be split
/// with a hyphen; empty for short words and words that are not plain ASCII
/// letters.
pub(crate) fn points(word: &str) -> Vec<usize> {
    let n = word.len();
    if n < MIN_WORD || !word.bytes().all(|b| b.is_ascii_alphabetic()) {
        return Vec::new();
    }
    let w = word.to_ascii_lowercase().into_bytes();
    let mut out: Vec<usize> = Vec::new();
    // 1. Suffix: break before it (between doubled consonants before "-ing":
    //    run-ning, but fall-ing / miss-ing).
    let mut end = n;
    for suf in SUFFIXES {
        let s = suf.len();
        if n >= s + 3 && w.ends_with(suf.as_bytes()) {
            let mut at = n - s;
            if suf.starts_with("ing")
                && at >= 2
                && w[at - 1] == w[at - 2]
                && !is_vowel(&w, at - 1)
                && !matches!(w[at - 1], b'l' | b's' | b'f' | b'z')
            {
                at -= 1;
            }
            out.push(at);
            end = at;
            break;
        }
    }
    // 2. Prefix.
    let mut start = 0;
    for pre in PREFIXES {
        let p = pre.len();
        if end >= p + 4 && w.starts_with(pre.as_bytes()) {
            out.push(p);
            if let Some(&(_, k)) = PREFIX_INNER.iter().find(|(q, _)| q == pre) {
                out.push(k);
            }
            start = p;
            break;
        }
    }
    // 3. Syllables of the stem w[start..end].
    let stem = &w[start..end];
    let m = stem.len();
    // Vowel groups (start, end) of the stem; a final silent "e" is not one
    // ("hope-less"), except in a final consonant + "le" syllable ("ta-ble").
    let mut groups: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < m {
        if is_vowel(stem, i) {
            let mut g0 = i;
            while i < m && is_vowel(stem, i) {
                // Two vowels sounded apart start a new syllable (actu-al, vi-olence).
                if i > g0 && vowel_split(stem, i) {
                    groups.push((g0, i));
                    g0 = i;
                }
                i += 1;
            }
            groups.push((g0, i));
        } else {
            i += 1;
        }
    }
    let le = m >= 3 && stem.ends_with(b"le") && !is_vowel(stem, m - 3);
    if let Some(&(g0, g1)) = groups.last() {
        if g1 == m && g1 - g0 == 1 && stem[g0] == b'e' && !le && groups.len() > 1 {
            groups.pop();
        }
    }
    for pair in groups.windows(2) {
        let (a, b) = (pair[0].1, pair[1].0);
        let c = &stem[a..b];
        let at = match c.len() {
            // Two vowels sounded apart (see `vowel_split`): split between them.
            0 => a,
            // V-CV, but x stays with the first syllable (ex-am-ple).
            1 => {
                if c[0] == b'x' {
                    b
                } else {
                    a
                }
            }
            // A final consonant + "le" syllable takes its consonant: possi-ble, obsta-cle,
            // princi-ple (measured, layout round 15).
            2 if le && pair[1].0 + 1 == m && c[1] == b'l' && c[0] != b'l' => a,
            2 => {
                if c == b"ck" {
                    b
                } else if DIGRAPHS.contains(&std::str::from_utf8(c).unwrap_or("")) {
                    a
                } else {
                    a + 1
                }
            }
            k => {
                let last3 = std::str::from_utf8(&c[k - 3..]).unwrap_or("");
                let last2 = std::str::from_utf8(&c[k - 2..]).unwrap_or("");
                if k >= 4 && ONSETS3.contains(&last3) {
                    b - 3
                } else if ONSETS.contains(&last2) {
                    b - 2
                } else {
                    b - 1
                }
            }
        };
        out.push(start + at);
    }
    // "-endent": in-de-pend-ent (the reference breaks "independ-ent", layout-02).
    if w.ends_with(b"endent") && n >= 9 {
        out.retain(|&p| p != n - 4);
        out.push(n - 3);
    }
    // Word endings the reference also breaks before (measured, layout round 15:
    // capabil-ity, crit-ical, danger-ous, appear-ance, avail-able, diction-ary).
    for suf in END_BREAKS {
        let at = n.saturating_sub(suf.len());
        // Not inside "qu" (conse-quence) nor "c-ally" (basi-cally, specifi-cally).
        let qu = at >= 2 && w[at - 1] == b'u' && w[at - 2] == b'q';
        let cally = *suf == "ally" && at >= 1 && w[at - 1] == b'c';
        if n >= suf.len() + 3 && w.ends_with(suf.as_bytes()) && !qu && !cally {
            out.push(at);
        }
    }
    // de-scribe / re-spond / pro-gram / re-action: the prefix keeps the cluster after it
    // whole (instead of des-cribe), or ends before a vowel.
    for pre in ONSET_PREFIXES {
        let p = pre.len();
        if n < p + 4 || !w.starts_with(pre.as_bytes()) {
            continue;
        }
        let k = (p..n).take_while(|&i| !is_vowel(&w, i)).count();
        let cluster = std::str::from_utf8(&w[p..p + k]).unwrap_or("");
        let next = &w[p..];
        let onset = match k {
            // co-operation, co-alition, re-action, re-alize (not re-ason).
            0 => match *pre {
                "co" => matches!(w[p], b'o' | b'a'),
                "re" => next.starts_with(b"ac") || next.starts_with(b"al"),
                _ => false,
            },
            // "st" / "sp" are ambiguous after de- (des-ti-na-tion, des-per-ate) and "st"
            // after re- (res-tau-rant).
            2 => {
                (ONSETS.contains(&cluster) || cluster == "qu")
                    && !(cluster == "st" && (*pre == "de" || *pre == "re"))
                    && !(cluster == "sp" && *pre == "de")
            }
            3 => ONSETS3.contains(&cluster),
            _ => false,
        };
        // "qu" counts its u as a consonant in `is_vowel`.
        if onset {
            out.retain(|&q| q <= p || q > p + k);
            out.push(p);
        }
    }
    // dis-appear, un-known: the prefix before a vowel / any consonant (not uni-).
    if n >= 7 && w.starts_with(b"dis") && is_vowel(&w, 3) {
        out.push(3);
    }
    if n >= 7 && w.starts_with(b"un") && !w.starts_with(b"uni") && !is_vowel(&w, 2) {
        out.retain(|&q| q != 3);
        out.push(2);
    }
    // "-ent" / "-ant" after d or r: differ-ent, depend-ent, appar-ent.
    if n >= 7 && (w.ends_with(b"ent") || w.ends_with(b"ant")) && matches!(w[n - 4], b'd' | b'r') {
        out.push(n - 3);
    }
    // Both parts keep a vowel and enough letters.
    let has_vowel = |r: std::ops::Range<usize>| r.into_iter().any(|i| is_vowel(&w, i));
    out.sort_unstable();
    out.dedup();
    out.retain(|&p| p >= LEFT_MIN && n - p >= RIGHT_MIN && has_vowel(0..p) && has_vowel(p..n));
    out
}

#[cfg(test)]
mod tests {
    use super::points;

    /// The word with a hyphen at every point.
    fn show(word: &str) -> String {
        let mut s = String::new();
        let pts = points(word);
        for (i, c) in word.char_indices() {
            if pts.contains(&i) {
                s.push('-');
            }
            s.push(c);
        }
        s
    }

    #[test]
    fn dictionary_words() {
        // Syllable divisions as given by English dictionaries.
        assert_eq!(show("information"), "in-for-ma-tion");
        assert_eq!(show("establishment"), "es-tab-lish-ment");
        assert_eq!(show("important"), "im-por-tant");
        assert_eq!(show("wonderful"), "won-der-ful");
        assert_eq!(show("children"), "chil-dren");
        assert_eq!(show("beautiful"), "beau-ti-ful");
        assert_eq!(show("hopeless"), "hope-less");
        assert_eq!(show("running"), "run-ning");
        assert_eq!(show("question"), "ques-tion");
        assert_eq!(show("Hundred"), "Hun-dred");
        assert_eq!(show("pumpkin"), "pump-kin");
        assert_eq!(show("monster"), "mon-ster");
        assert_eq!(show("understanding"), "un-der-stand-ing");
        assert_eq!(show("independent"), "in-de-pend-ent");
    }

    /// Breaks the reference uses that the round-15 rules added (its English word list,
    /// layout round 15): endings, final consonant + "le", vowels sounded apart, prefixes
    /// before an onset cluster.
    #[test]
    fn round15_breaks() {
        let has = |w: &str, at: &str| {
            let p = at.find('-').unwrap();
            assert_eq!(&at.replace('-', ""), w);
            assert!(points(w).contains(&p), "{at}: {:?}", points(w));
        };
        has("capability", "capabil-ity");
        has("critical", "crit-ical");
        has("dangerous", "danger-ous");
        has("appearance", "appear-ance");
        has("available", "avail-able");
        has("available", "availa-ble");
        has("possible", "possi-ble");
        has("obstacle", "obsta-cle");
        has("actually", "actu-ally");
        has("continuous", "continu-ous");
        has("violence", "vi-olence");
        has("audience", "audi-ence");
        has("describe", "de-scribe");
        has("respond", "re-spond");
        has("program", "pro-gram");
        has("cooperation", "co-operation");
        has("disappear", "dis-appear");
        has("unknown", "un-known");
        has("different", "differ-ent");
        // Not split: qu / gu, -tion, -cial, des-ti-na-tion, res-tau-rant, uni-.
        for (w, bad) in [
            ("question", 2),
            ("guesthouse", 2),
            ("national", 4),
            ("official", 6),
            ("destination", 2),
            ("restaurant", 2),
            ("uniform", 2),
        ] {
            assert!(!points(w).contains(&bad), "{w}: {:?}", points(w));
        }
    }

    #[test]
    fn not_hyphenated() {
        // Too short, or not plain ASCII letters (Vietnamese syllables, numbers).
        for w in ["table", "nghiêng", "thuyền", "2026abc"] {
            assert_eq!(points(w), Vec::<usize>::new(), "{w}");
        }
        assert!(points("rhythm").iter().all(|&p| p >= 2 && 6 - p >= 3));
    }
}
