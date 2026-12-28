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
/// Shorter words are never hyphenated ("wa-ter" is, measured, layout round 17).
pub(crate) const MIN_WORD: usize = 5;

/// Suffixes split off before hyphenating the stem, longest first.
const SUFFIXES: &[&str] = &[
    "ments", "ment", "nesses", "ness", "lessly", "less", "ships", "ship", "tions", "tion", "sions",
    "sion", "fully", "ful", "ings", "ing", "ly",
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
        // associ-ate, negoti-ation: -iate / -iation after c and t too.
        (b'i', b'a') if matches!(before, b'c' | b't') => {
            w.get(i + 1) == Some(&b't') || i + 1 == w.len()
        }
        (b'i', b'o' | b'a') => !matches!(before, b'c' | b's' | b't' | b'x' | b'g'),
        // audi-ence, vari-ety, soci-ety; sci-ence.
        (b'i', b'e') => match w.get(i + 1) {
            Some(b'n') => {
                !matches!(before, b'c' | b's' | b't')
                    || (before == b'c' && i >= 3 && w[i - 3] == b's')
            }
            Some(b't') => w.get(i + 2) == Some(&b'y'),
            _ => false,
        },
        // cre-ate, cre-ative.
        (b'e', b'a') => i >= 3 && w[i - 3] == b'c' && before == b'r' && w.get(i + 1) == Some(&b't'),
        _ => false,
    }
}

/// Common words the rules below divide wrongly, divided by hand after their pronunciation
/// and parts (ADR-0011: our own list); sorted by their letters. Their plurals follow.
#[rustfmt::skip]
const EXCEPTIONS: &[&str] = &[
    "ad-min-istra-tion", "al-most", "al-ready", "al-though", "al-ways", "an-oth-er", "any-body",
    "any-one", "any-thing", "at-mos-phere", "back-ground", "be-gin", "be-hav-ior", "be-tween",
    "bro-ken", "builder", "busi-ness", "ca-pa-bil-i-ty", "cap-a-ble", "cel-e-brate", "cen-tre",
    "char-ac-ter", "char-ac-ter-is-tic", "char-ac-ter-is-ti-cally", "child-hood", "col-league",
    "col-umn", "con-sid-er", "con-sid-er-a-ble", "con-sum-er", "con-tain-er", "con-tin-ue",
    "cor-re-spond", "cour-age", "cul-tur-al", "cus-tom-er", "da-ta-base", "dead-line", "dec-ade",
    "dec-la-ra-tion", "de-liv-er", "de-liv-ery", "dem-on-strate", "de-spite", "de-vel-op",
    "de-vel-op-er", "de-vel-op-ment", "dis-cov-er", "dis-cov-ery", "doc-u-men-ta-tion", "east-ern",
    "el-e-ment", "em-ploy-ee", "en-able", "en-cour-age", "every-body", "every-one", "every-thing",
    "ex-am-ine", "fa-mil-iar", "fa-ther", "folder", "for-eign", "friend", "friend-ly", "gate-way",
    "gen-tle-man", "gen-u-ine", "ge-og-ra-phy", "gov-ern", "gov-ern-ment", "gov-ern-or",
    "grad-u-al-ly", "guar-an-tee", "guide-line", "hard-ware", "holder", "home-work", "hon-our",
    "ho-tel", "house-hold", "how-ev-er", "im-ag-ine", "in-creas-ing-ly", "in-for-mation",
    "in-fra-struc-ture", "in-ter-na-tion-al", "jun-ior", "knowl-edge", "lab-o-ra-to-ry",
    "lead-er-ship", "life-time", "lit-er-al", "lit-er-a-ture", "man-age-ment", "man-u-fac-ture",
    "man-u-fac-tur-er", "max-i-mum", "mean-while", "met-ric", "met-rics", "mile-stone", "min-i-mum",
    "min-is-ter", "min-is-try", "mod-ern", "mod-est", "more-over", "nec-es-sar-i-ly", "nec-es-sary",
    "neigh-bor-hood", "net-work", "nev-er-the-less", "news-pa-per", "no-body", "north-ern",
    "on-line", "opin-ion", "or-ga-ni-za-tion", "oth-er-wise", "out-line", "over-all", "own-er-ship",
    "par-a-graph", "par-ent", "pass-word", "pat-tern", "pen-al-ty", "peo-ple", "per-cent-age",
    "per-son-al", "per-son-al-ly", "phi-los-o-phy", "place-holder", "po-lice-man", "pol-i-ti-cian",
    "pol-i-tics", "pre-ced-ing", "pres-ence", "pre-sen-ta-tion", "pri-ma-ry", "prob-a-ble",
    "prob-a-bly", "prob-lem", "pro-ce-dure", "pro-ceed-ing", "pro-fes-sion-al", "prof-it",
    "prof-it-able", "prom-ise", "prop-er-ty", "pro-pos-al", "pros-pect", "pub-lish-er",
    "re-al-i-ty", "re-al-ize", "rec-og-nize", "rec-om-mend", "rec-om-men-da-tion", "rec-ord",
    "re-cover", "reg-is-ter", "re-la-tion-ship", "re-li-gion", "re-li-gious", "re-mov-al",
    "rep-li-ca", "re-ply", "rep-re-sent", "rep-re-senta-tive", "rep-re-sent-a-tives", "re-store",
    "sat-is-fac-tion", "sat-is-fy", "sched-ule", "sec-ond", "sec-ond-ary", "sec-re-tary", "sen-ior",
    "set-tle-ment", "soft-ware", "some-body", "some-how", "some-one", "some-thing", "some-times",
    "some-where", "so-phis-ti-cat-ed", "south-ern", "spir-i-tu-al", "spo-ken", "stu-pid",
    "sub-scrip-tion", "sup-ply", "sus-tain", "sus-tain-abil-i-ty", "sus-tain-able", "tech-nical",
    "teen-ager", "the-atre", "there-fore", "to-geth-er", "to-mato", "tri-umph", "tues-day",
    "un-able", "un-em-ploy-ment", "un-ion", "un-usu-al", "val-u-able", "var-i-ous", "vis-u-al",
    "vol-ume", "vol-un-teer", "ware-house", "weap-on", "web-site", "week-end", "west-ern",
    "what-ev-er", "when-ev-er", "where-as", "who-ev-er", "with-draw", "with-in", "with-out",
    "wom-an", "work-place",
];

/// The listed division of the lower-case word `w`.
fn exception(w: &[u8]) -> Option<Vec<usize>> {
    let find = |w: &[u8]| {
        EXCEPTIONS
            .binary_search_by(|e| e.bytes().filter(|b| *b != b'-').cmp(w.iter().copied()))
            .ok()
    };
    let k = find(w).or_else(|| w.strip_suffix(b"s").and_then(find))?;
    let mut at = 0;
    let mut out = Vec::new();
    for b in EXCEPTIONS[k].bytes() {
        if b == b'-' {
            out.push(at);
        } else {
            at += 1;
        }
    }
    out.retain(|&p| p >= LEFT_MIN && w.len() - p >= RIGHT_MIN);
    Some(out)
}

/// Consonant pairs that sound as one consonant and are never split.
const DIGRAPHS: &[&str] = &["ch", "ck", "gh", "ph", "sh", "th", "wh", "qu"];

/// A stop or f and r between two vowels start the second syllable: inte-gration, li-brary,
/// appro-priate, de-crease.
const R_ONSETS: &[&str] = &["br", "cr", "dr", "fr", "gr", "pr", "tr"];

/// Word parts after the stressed syllable: -ic, -ity … put the stress of an English word on
/// the syllable before them.
const STRESS_BEFORE: &[&str] = &["ically", "ical", "ics", "ic", "ity", "ities", "ify"];

/// Endings of two-syllable words that leave the consonant before them to the first one.
const SHORT_ENDINGS: &[&str] = &["el", "en", "et", "ey", "id", "il", "in", "ish", "it", "ow"];

/// Vowel groups of `stem` whose single following consonant (or digraph) closes their
/// syllable: the stressed ones with a short vowel (ben-efit, crit-ical, techn-ol-ogy),
/// where an unstressed or long vowel leaves it to the next one (de-cision, stu-dent).
///
/// English has no written stress; it is placed as Latin words have it: on the syllable
/// before -ic / -ity / -ify, on the -a- of -ation with a second stress two syllables
/// before, otherwise on the third syllable from the end when the one after it is light.
/// A stressed vowel is short there, except u and a vowel before consonant + i + vowel
/// (se-rious, me-dia).
fn closed_groups(stem: &[u8], groups: &[(usize, usize)], suffix: &str) -> Vec<bool> {
    let n = groups.len();
    let mut out = vec![false; n];
    let mut mark = |k: Option<usize>| {
        let Some(k) = k else { return };
        let (a, b) = groups[k];
        let Some(&(c, d)) = groups.get(k + 1) else {
            return;
        };
        let short = b - a == 1 && stem[a] != b'u';
        let lengthened =
            d - c == 1 && stem[c] == b'i' && groups.get(k + 2).is_some_and(|g| g.0 == d);
        if short && !lengthened {
            out[k] = true;
        }
    };
    let light = |k: usize| {
        let (a, b) = groups[k];
        b - a == 1 && groups.get(k + 1).is_none_or(|g| g.0 - b <= 1)
    };
    if let Some(end) = STRESS_BEFORE.iter().find(|e| stem.ends_with(e.as_bytes())) {
        // The group of the ending's own i, then the stressed one before it.
        let i = groups.iter().position(|g| g.0 == stem.len() - end.len());
        if let Some(i) = i.filter(|i| *i >= 1) {
            mark(Some(i - 1));
            mark(i.checked_sub(3));
        }
    } else if matches!(suffix, "tion" | "tions" | "sion" | "sions") {
        let last = groups.last().is_some_and(|g| g.1 == stem.len());
        if last && n >= 3 {
            let k = n - 3;
            // qual-ification, class-ification: the i before -fication is light.
            let k = if k >= 1 && stem[groups[k].0] == b'i' && stem.ends_with(b"ifica") {
                k - 1
            } else {
                k
            };
            mark(Some(k));
        }
    } else {
        // docu-ment, experi-ment: the ending is a syllable of the word.
        let open = groups
            .last()
            .is_some_and(|g| g.1 == stem.len() && stem[g.0] != b'e');
        let extra = usize::from(suffix.starts_with("ment") && open);
        // cat-egory, mil-itary: -ory and -ary count as one syllable.
        let ory = stem.ends_with(b"ory") || stem.ends_with(b"ary");
        // compli-cated, reli-able, valu-able: -ed after -at- and -able do not count.
        let free = if stem.ends_with(b"able") {
            2
        } else {
            usize::from(stem.ends_with(b"ated") || (ory && n >= 4))
        };
        let m = n + extra - free.min(n);
        if m >= 3 && light(m - 2) {
            mark(Some(m - 3));
        }
    }
    for k in 0..n.saturating_sub(1) {
        let (a, b) = groups[k];
        let (c, _) = groups[k + 1];
        // An unstressed -er- keeps its r: gen-er-al, op-er-ate, dif-fer-ent.
        if k >= 1
            && c - b == 1
            && b - a == 1
            && stem[a] == b'e'
            && stem[b] == b'r'
            && stem[c] != b'i'
        {
            out[k] = true;
        }
        // A short i before consonant + u: fig-ure, min-ute, dis-trib-ute, sim-u-late; not
        // furni-ture, longi-tude, agri-cul-ture.
        if c - b == 1
            && b - a == 1
            && stem[a] == b'i'
            && stem[c] == b'u'
            && !matches!(stem[b], b't' | b'c')
        {
            out[k] = true;
        }
        // -age is an ending of its own: drain-age, stor-age, her-it-age.
        if c - b == 1 && c > 1 && k + 2 == n && matches!(&stem[c..], b"age" | b"ages" | b"aged") {
            out[k] = true;
        }
        let tail = std::str::from_utf8(&stem[c..]).unwrap_or("");
        let tail = tail.strip_suffix('s').unwrap_or(tail);
        // Two syllables with one consonant before a short ending: fin-ish, head-ers, and no break
        // in lev-el, cab-in, lead-er, whose last part is too short (measured, layout round 17:
        // 31 of 36 words; broken, spoken, hotel, rebel, violin are divided before it).
        if n == 2 && c - b == 1 && (SHORT_ENDINGS.contains(&tail) || b - a == 2 && tail == "er") {
            out[k] = true;
        }
        // na-tion-al, re-gion-al.
        if c - b == 1 && b - a == 2 && &stem[a..b] == b"io" && stem[b] == b'n' {
            out[k] = true;
        }
    }
    out
}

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

/// Whether the word `w` breaks before its ending `suf` at `at` (see [`END_BREAKS`]).
fn ending_break(w: &[u8], at: usize, suf: &str) -> bool {
    let c = w[at - 1];
    if is_vowel(w, at - 1) {
        // vari-ous, reli-able, actu-ally, influ-ence; not reli-gi-ous, spe-ci-ally.
        return at >= 2 && !matches!((w[at - 2], c), (b'c' | b's' | b't' | b'g' | b'x', b'i'));
    }
    // Not inside "qu" (conse-quence).
    if c == b'u' {
        return false;
    }
    let single = is_vowel(w, at - 2);
    let long = at >= 3 && single && is_vowel(w, at - 3);
    match suf {
        // Free endings: accept-able, consider-able.
        "able" => true,
        // crit-ical, abil-ity, econom-ics; se-cu-rity, clas-sical, iden-tity, ba-sically.
        "ical" | "ically" | "ics" | "ity" | "ities" => {
            single && !matches!(w[at - 2], b'u') && !w.starts_with(b"basic")
        }
        // incred-ible; pos-sible, eli-gible.
        "ible" => single && c != b'g',
        // insur-ance, prefer-ence, danger-ous; dis-tance, confi-dence, fa-mous.
        "ance" | "ence" | "ous" => single && (c == b'r' || c == b'l' && at < 5) || long,
        // bound-ary, diction-ary; mili-tary, pri-mary.
        "ary" => c == b'd' && !single || w[..at].ends_with(b"ion"),
        // journal-ist, capital-ism; scien-tist, politi-cian.
        "ist" | "ism" => matches!(c, b'l' | b'r' | b'n') && single,
        "ian" => !matches!(c, b'c' | b's' | b't') && single,
        // The l of fi-nally goes with it: only after a vowel.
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
    if let Some(v) = exception(&w) {
        return v;
    }
    // The e of -es and -ed is as silent as the one of the word they end: pro-vides as
    // pro-vide, han-dled as han-dle. Not after a sound that needs it (switch-es, dat-ed) or
    // -ie (measured, layout round 17).
    if let [.., a, b, b'e', b's' | b'd'] = w[..] {
        let ends = w[n - 1];
        let sounded = match ends {
            b'd' => false,
            _ => matches!(b, b'x' | b'z' | b'h' | b'c' | b'g'),
        };
        let silent =
            is_vowel(&w, n - 4) && !is_vowel(&w, n - 3) || b == b'l' && !is_vowel(&w, n - 4);
        if silent && !sounded && a != b'e' && n >= MIN_WORD {
            let mut v = points(&word[..n - 1]);
            v.retain(|&p| p + RIGHT_MIN < n);
            return v;
        }
    }
    let mut out: Vec<usize> = Vec::new();
    // 1. Suffix: break before it (between doubled consonants before "-ing":
    //    run-ning, but fall-ing / miss-ing).
    let mut end = n;
    let mut suffix = "";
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
            if *suf == "ly" && (is_vowel(&w, at - 1) && w[at - 1] != b'e' || w[at - 1] == b'l') {
                continue;
            }
            out.push(at);
            end = at;
            suffix = suf;
            break;
        }
    }
    // 2. Prefix.
    let mut start = 0;
    for pre in PREFIXES {
        let p = pre.len();
        // trans-action: a prefix before a suffix leaves less.
        if end >= p + if end < n { 2 } else { 4 } && w.starts_with(pre.as_bytes()) {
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
    let closed = closed_groups(stem, &groups, suffix);
    for (k, pair) in groups.windows(2).enumerate() {
        let (a, b) = (pair[0].1, pair[1].0);
        let c = &stem[a..b];
        let one_sound = DIGRAPHS.contains(&std::str::from_utf8(c).unwrap_or(""));
        // teach-er, fish-er: too short an ending to break before, and the word's own part.
        if one_sound && matches!(&stem[b..], b"er" | b"ers") && start + stem.len() == n {
            continue;
        }
        if closed[k] && (c.len() == 1 || one_sound) && c != b"qu" {
            out.push(start + b);
            continue;
        }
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
            // han-dle, lit-tle.
            3 if le && pair[1].0 + 1 == m && c[1] != b'k' => a + 1,
            2 => {
                if R_ONSETS.contains(&std::str::from_utf8(c).unwrap_or("")) {
                    a
                } else if c == b"ck" {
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
    // capabil-ity, crit-ical, danger-ous, appear-ance, avail-able, diction-ary): the
    // consonant before them stays with the stem instead of starting the ending's syllable.
    for suf in END_BREAKS {
        let at = n.saturating_sub(suf.len());
        if n < suf.len() + 3 || !w.ends_with(suf.as_bytes()) {
            continue;
        }
        if ending_break(&w, at, suf) {
            // Not danger-ous and dange-rous.
            if !is_vowel(&w, at - 1) {
                out.retain(|&p| p != at - 1);
            }
            out.push(at);
        }
        break;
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
        out.retain(|&q| q != 2);
        out.push(3);
    }
    if n >= 7 && w.starts_with(b"un") && !w.starts_with(b"uni") && !is_vowel(&w, 2) {
        out.retain(|&q| q != 3);
        out.push(2);
    }
    // "-ent" / "-ant" after r and nd: differ-ent, appar-ent, depend-ent; stu-dent.
    if n >= 7
        && (w.ends_with(b"ent") || w.ends_with(b"ant"))
        && (w[n - 4] == b'r' && w[n - 5] != b'u' && is_vowel(&w, n - 5)
            || w[n - 5..n - 3] == *b"nd")
    {
        out.retain(|&p| p != n - 4);
        out.push(n - 3);
    }
    // The endings -ed and -es take no consonant with them (measured, layout round 17: 57 of
    // 57 words in -ed and 35 of 36 in -es): re-ported, ap-pended, col-lated, switched.
    if w.ends_with(b"ed") || w.ends_with(b"es") {
        let sound = w.ends_with(b"hed") || w.ends_with(b"hes");
        out.retain(|&p| p != n - 3 && !(sound && p == n - 4));
    }
    // mark-ers, low-ers, fol-lower: k and w stay before -er (12 of 12 words); neu-tral-ize:
    // so does the l of -al (4 of 4).
    let er = if w.ends_with(b"ers") { n - 3 } else { n - 2 };
    if w[er..].starts_with(b"er") && matches!(w[er - 1], b'k' | b'w') {
        out.retain(|&p| p != er - 1);
        out.push(er);
    }
    if n >= 8 && (w.ends_with(b"alize") || w.ends_with(b"alise")) {
        out.retain(|&p| p != n - 4);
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
        assert_eq!(show("information"), "in-for-mation");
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

    /// Division by stress (layout round 16): a stressed short vowel keeps its consonant.
    #[test]
    fn stressed_syllables_are_closed() {
        for w in [
            "ben-e-fit",
            "cap-i-tal",
            "doc-u-ment",
            "ex-per-i-ment",
            "gen-eral",
            "op-er-a-tion",
            "tem-per-a-ture",
            "pop-u-la-tion",
            "def-i-ni-tion",
            "com-mu-ni-ca-tion",
            "ex-am-i-na-tion",
            "tech-nol-ogy",
            "econ-omy",
            "cat-e-gory",
            "crit-i-cal",
            "his-tor-i-cal",
            "math-e-mat-ics",
            "sci-en-tist",
            // Open: a long vowel, u, before consonant + i + vowel, unstressed.
            "de-ci-sion",
            "stu-dent",
            "se-cu-rity",
            "se-ri-ous",
            "ma-te-rial",
            "mo-ment",
            "in-te-gra-tion",
            "ap-pro-pri-ate",
            // Endings that take or leave their consonant.
            "in-sur-ance",
            "con-fi-dence",
            "fra-grance",
            "iden-tity",
            "uni-ver-sity",
            "na-tional",
            "com-pletely",
        ] {
            assert_eq!(show(&w.replace('-', "")), w);
        }
    }

    /// Measured in the reference (layout round 17): nothing breaks inside -ted, -ses, -ched.
    #[test]
    fn short_syllables_and_own_endings_keep_their_consonant() {
        for (word, parts) in [
            ("figures", "fig-ures"),
            ("minutes", "min-utes"),
            ("distribute", "dis-trib-ute"),
            ("furniture", "fur-ni-ture"),
            ("drainage", "drain-age"),
            ("storage", "stor-age"),
            ("message", "mes-sage"),
            ("teacher", "teacher"),
            ("weather", "weather"),
            ("builder", "builder"),
            ("vanish", "van-ish"),
            ("limits", "lim-its"),
            ("level", "level"),
            ("cabin", "cabin"),
            ("leader", "leader"),
            ("paper", "pa-per"),
            ("friend", "friend"),
        ] {
            assert_eq!(show(word), parts);
        }
    }

    #[test]
    fn silent_endings_keep_their_consonant() {
        for w in [
            "re-ported",
            "ap-pended",
            "col-lated",
            "trans-lated",
            "shifted",
            "guides",
            "bridges",
            "de-tached",
            "pro-vides",
            "re-lates",
            "han-dles",
            "mark-ers",
            "neu-tral-ised",
            "wa-ter",
        ] {
            assert_eq!(show(&w.replace('-', "")), w);
        }
    }

    #[test]
    fn listed_words() {
        let plain: Vec<String> = super::EXCEPTIONS
            .iter()
            .map(|w| w.replace('-', ""))
            .collect();
        assert!(
            plain.windows(2).all(|w| w[0] < w[1]),
            "sorted, no word twice"
        );
        assert_eq!(show("Together"), "To-gether");
        assert_eq!(show("problems"), "prob-lems");
        assert_eq!(show("development"), "de-vel-op-ment");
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
        for w in ["even", "nghiêng", "thuyền", "2026abc"] {
            assert_eq!(points(w), Vec::<usize>::new(), "{w}");
        }
        assert!(points("rhythm").iter().all(|&p| p >= 2 && 6 - p >= 3));
    }
}
