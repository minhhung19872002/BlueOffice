//! Text formatting of `.ppt` decks: the exceptions of a StyleTextPropAtom ([MS-PPT] §2.9.44)
//! over the ruler of the text (§2.9.27) over the styles of the master (TxMasterStyleAtom
//! §2.9.35).

use crate::bytes::{u16_at, u32_at};
use crate::ppt::TextKind;

/// Levels of an outline.
pub(crate) const LEVELS: usize = 5;

/// TextPFException (§2.9.18): what is not said is inherited.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Para {
    pub level: u8,
    pub align: Option<&'static str>,
    pub bullet: Option<bool>,
    /// The bullet has a font, colour or size of its own (fBulletHasFont …).
    pub own_font: Option<bool>,
    pub own_color: Option<bool>,
    pub own_size: Option<bool>,
    pub bullet_char: Option<u16>,
    pub bullet_font: Option<u16>,
    pub bullet_size: Option<i16>,
    pub bullet_color: Option<[u8; 4]>,
    pub line: Option<i16>,
    pub before: Option<i16>,
    pub after: Option<i16>,
    /// Left edge of the text and of its first line, master units.
    pub left: Option<i16>,
    pub first: Option<i16>,
}

/// TextCFException (§2.9.20).
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Char {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub size: Option<u16>,
    pub color: Option<[u8; 4]>,
    pub font: Option<u16>,
    /// Raised (positive) or lowered, percent.
    pub position: Option<i16>,
    /// Index into the runs of the StyleTextProp9Atom.
    pub run9: u8,
}

macro_rules! over {
    ($own:expr, $base:expr, { $($same:ident),* }, { $($f:ident),* }) => {
        Self { $($same: $own.$same,)* $($f: $own.$f.or($base.$f),)* }
    };
}

impl Para {
    /// These properties where they are given, else those of `base`.
    pub fn over(&self, base: &Self) -> Self {
        over!(self, base, { level }, {
            align, bullet, own_font, own_color, own_size, bullet_char, bullet_font, bullet_size,
            bullet_color, line, before, after, left, first
        })
    }
}

impl Char {
    pub fn over(&self, base: &Self) -> Self {
        over!(self, base, { run9 }, { bold, italic, underline, size, color, font, position })
    }
}

/// Bytes `n` at `p` (advancing), `None` when out of bounds.
pub(crate) fn take<'a>(b: &'a [u8], p: &mut usize, n: usize) -> Option<&'a [u8]> {
    let s = b.get(*p..p.checked_add(n)?)?;
    *p += n;
    Some(s)
}

fn take_u16(b: &[u8], p: &mut usize) -> Option<u16> {
    take(b, p, 2)?.try_into().ok().map(u16::from_le_bytes)
}

fn take_u32(b: &[u8], p: &mut usize) -> Option<u32> {
    take(b, p, 4)?.try_into().ok().map(u32::from_le_bytes)
}

/// TextPFException (§2.9.18).
pub(crate) fn pf_exception(b: &[u8], p: &mut usize) -> Option<Para> {
    let masks = take_u32(b, p)?;
    let bit = |n: u32| masks & (1 << n) != 0;
    let mut st = Para::default();
    if masks & 0xF != 0 {
        let flags = take_u16(b, p)?;
        let flag = |n: u32| bit(n).then_some(flags & (1 << n) != 0);
        (st.bullet, st.own_font, st.own_color, st.own_size) = (flag(0), flag(1), flag(2), flag(3));
    }
    let short = |p: &mut usize, on: bool| -> Option<Option<i16>> {
        if on {
            take_u16(b, p).map(|v| Some(v.cast_signed()))
        } else {
            Some(None)
        }
    };
    st.bullet_char = short(p, bit(7))?.map(i16::cast_unsigned);
    st.bullet_font = short(p, bit(4))?.map(i16::cast_unsigned);
    st.bullet_size = short(p, bit(6))?;
    if bit(5) {
        st.bullet_color = take(b, p, 4)?.try_into().ok();
    }
    st.align = short(p, bit(11))?.map(|a| match a {
        1 => "ctr",
        2 => "r",
        3 => "just",
        4 => "dist",
        _ => "l",
    });
    st.line = short(p, bit(12))?;
    st.before = short(p, bit(13))?;
    st.after = short(p, bit(14))?;
    st.left = short(p, bit(8))?;
    st.first = short(p, bit(10))?;
    short(p, bit(15))?;
    if bit(20) {
        let count = usize::from(take_u16(b, p)?);
        take(b, p, count.checked_mul(4)?)?;
    }
    short(p, bit(16))?;
    short(p, masks & (0b111 << 17) != 0)?;
    short(p, bit(21))?;
    Some(st)
}

/// TextCFException (§2.9.20).
pub(crate) fn cf_exception(b: &[u8], p: &mut usize) -> Option<Char> {
    let masks = take_u32(b, p)?;
    let bit = |n: u32| masks & (1 << n) != 0;
    let mut st = Char::default();
    // fontStyle: bold, italic, underline, shadow, fehint, kumi, emboss, pp9rt.
    if masks & 0x3EB7 != 0 {
        let fs = take_u16(b, p)?;
        let flag = |n: u32| bit(n).then_some(fs & (1 << n) != 0);
        (st.bold, st.italic, st.underline) = (flag(0), flag(1), flag(2));
        st.run9 = ((fs >> 10) & 0xF) as u8;
    }
    if bit(16) {
        st.font = Some(take_u16(b, p)?);
    }
    for n in [21, 22, 23] {
        if bit(n) {
            take(b, p, 2)?;
        }
    }
    if bit(17) {
        st.size = Some(take_u16(b, p)?);
    }
    if bit(18) {
        st.color = take(b, p, 4)?.try_into().ok();
    }
    if bit(19) {
        st.position = Some(take_u16(b, p)?.cast_signed());
    }
    Some(st)
}

/// ColorIndexStruct (§2.12.2): a colour of the scheme or its own.
pub(crate) fn color(c: [u8; 4], scheme: &[u32; 8]) -> Option<u32> {
    match c[3] {
        0xFE => Some((u32::from(c[0]) << 16) | (u32::from(c[1]) << 8) | u32::from(c[2])),
        i => scheme.get(usize::from(i)).copied(),
    }
}

/// The styles of a master by TextTypeEnum (§2.13.33).
#[derive(Debug, Default, Clone)]
pub(crate) struct Styles([Vec<(Para, Char)>; 9]);

impl Styles {
    /// A TxMasterStyleAtom (§2.9.35) of text type `instance`.
    pub fn read(&mut self, instance: u16, b: &[u8]) {
        let Some(slot) = self.0.get_mut(usize::from(instance)) else {
            return;
        };
        let mut p = 0;
        let count = take_u16(b, &mut p).map_or(0, usize::from).min(LEVELS);
        let mut out: Vec<(Para, Char)> = Vec::with_capacity(count);
        for _ in 0..count {
            // The level is only said for the types that change another one.
            if instance >= 5 && take_u16(b, &mut p).is_none() {
                break;
            }
            let (Some(pf), Some(cf)) = (pf_exception(b, &mut p), cf_exception(b, &mut p)) else {
                break;
            };
            // A level says what differs from the one above it.
            let level = match out.last().filter(|_| instance < 5) {
                Some((bp, bc)) => (pf.over(bp), cf.over(bc)),
                None => (pf, cf),
            };
            out.push(level);
        }
        *slot = out;
    }

    /// Takes the types `other` has and these do not.
    pub fn fill_from(&mut self, other: &Styles) {
        for (own, o) in self.0.iter_mut().zip(&other.0) {
            if own.is_empty() {
                own.clone_from(o);
            }
        }
    }

    /// Whether a style of this text was given.
    pub fn has(&self, kind: TextKind) -> bool {
        let (own, base) = types(kind);
        !self.0[own].is_empty() || base.is_some_and(|b| !self.0[b].is_empty())
    }

    /// Formatting of `level` of text of `kind`.
    pub fn at(&self, kind: TextKind, level: u8) -> (Para, Char) {
        let get = |t: usize| {
            let l = &self.0[t];
            l.get(usize::from(level)).or(l.last()).cloned()
        };
        let (own, base) = types(kind);
        let base = base.and_then(get).unwrap_or_default();
        match get(own) {
            Some((p, c)) => (p.over(&base.0), c.over(&base.1)),
            None => base,
        }
    }
}

/// The TextTypeEnum of a kind and the type it changes.
fn types(kind: TextKind) -> (usize, Option<usize>) {
    match kind {
        TextKind::Title => (0, None),
        TextKind::Body => (1, None),
        TextKind::Notes => (2, None),
        TextKind::Other => (4, None),
        TextKind::CenterBody => (5, Some(1)),
        TextKind::CenterTitle => (6, Some(0)),
        TextKind::HalfBody => (7, Some(1)),
        TextKind::QuarterBody => (8, Some(1)),
    }
}

/// Left edge and first line of each level a TextRulerAtom (§2.9.27) says.
pub(crate) type Ruler = [(Option<i16>, Option<i16>); LEVELS];

pub(crate) fn ruler(b: &[u8]) -> Option<Ruler> {
    let mut p = 0;
    let flags = take_u32(b, &mut p)?;
    let bit = |n: usize| flags & (1 << n) != 0;
    if bit(1) {
        take(b, &mut p, 2)?;
    }
    if bit(0) {
        take(b, &mut p, 2)?;
    }
    if bit(2) {
        let count = usize::from(take_u16(b, &mut p)?);
        take(b, &mut p, count.checked_mul(4)?)?;
    }
    let mut out = Ruler::default();
    for (i, l) in out.iter_mut().enumerate() {
        if bit(3 + i) {
            l.0 = Some(take_u16(b, &mut p)?.cast_signed());
        }
        if bit(8 + i) {
            l.1 = Some(take_u16(b, &mut p)?.cast_signed());
        }
    }
    Some(out)
}

/// An automatic number: TextAutoNumberSchemeEnum (§2.13.32) and the first number.
pub(crate) type Number = (u16, u16);

/// The numbers of the runs of a StyleTextProp9Atom (§2.9.67).
pub(crate) fn numbers(b: &[u8]) -> Vec<Option<Number>> {
    /// ANM_ArabicPeriod, what a number is that names no scheme.
    const PLAIN: Number = (3, 1);
    let mut out = Vec::new();
    let mut p = 0;
    let mut one = || -> Option<Option<Number>> {
        // TextPFException9: bulletBlipRef, fBulletHasAutoNumber, bulletAutoNumberScheme.
        let m = take_u32(b, &mut p)?;
        if m & (1 << 23) != 0 {
            take(b, &mut p, 2)?;
        }
        let on = m & (1 << 25) != 0 && take_u16(b, &mut p)? != 0;
        let mut n = PLAIN;
        if m & (1 << 24) != 0 {
            n = (take_u16(b, &mut p)?, take_u16(b, &mut p)?);
        }
        // TextCFException9.
        if take_u32(b, &mut p)? & (1 << 20) != 0 {
            take(b, &mut p, 4)?;
        }
        // TextSIException (§2.9.32).
        let m = take_u32(b, &mut p)?;
        let mut skip = 0;
        for (bit, n) in [(0, 2), (1, 2), (2, 2), (6, 2), (5, 4)] {
            if m & (1 << bit) != 0 {
                skip += n;
            }
        }
        take(b, &mut p, skip)?;
        if m & (1 << 9) != 0 {
            let count = take_u32(b, &mut p)? as usize;
            take(b, &mut p, count.checked_mul(4)?)?;
        }
        Some(on.then_some(n))
    };
    // §2.9.67: at most one for each value of pp9rt.
    while out.len() < 16 {
        match one() {
            Some(n) => out.push(n),
            None => break,
        }
    }
    out
}

/// §2.13.32 TextAutoNumberSchemeEnum → ECMA-376 Part 1, §20.1.10.61
/// ST_TextAutonumberScheme.
pub(crate) fn number_scheme(v: u16) -> &'static str {
    const NAMES: [&str; 16] = [
        "alphaLcPeriod",
        "alphaUcPeriod",
        "arabicParenR",
        "arabicPeriod",
        "romanLcParenBoth",
        "romanLcParenR",
        "romanLcPeriod",
        "romanUcPeriod",
        "alphaLcParenBoth",
        "alphaLcParenR",
        "alphaUcParenBoth",
        "alphaUcParenR",
        "arabicParenBoth",
        "arabicPlain",
        "romanUcParenBoth",
        "romanUcParenR",
    ];
    NAMES.get(usize::from(v)).copied().unwrap_or("arabicPeriod")
}

/// Runs by the character each starts at.
pub(crate) type Runs<T> = Vec<(usize, T)>;

/// Paragraph and character runs of a StyleTextPropAtom for `n` characters (its last paragraph
/// mark included).
pub(crate) fn runs(b: &[u8], n: usize) -> (Runs<Para>, Runs<Char>) {
    let mut paras: Vec<(usize, Para)> = Vec::new();
    let mut chars: Vec<(usize, Char)> = Vec::new();
    let mut p = 0;
    let mut covered = 0usize;
    while covered < n {
        let Some(count) = take_u32(b, &mut p) else {
            break;
        };
        let Some(level) = take_u16(b, &mut p) else {
            break;
        };
        let Some(mut st) = pf_exception(b, &mut p) else {
            return (paras, chars);
        };
        st.level = u8::try_from(level.min(8)).unwrap_or(0);
        let count = (count as usize).max(1);
        paras.push((count, st));
        covered = covered.saturating_add(count);
    }
    covered = 0;
    while covered < n {
        let Some(count) = take_u32(b, &mut p) else {
            break;
        };
        let Some(st) = cf_exception(b, &mut p) else {
            break;
        };
        let count = (count as usize).max(1);
        chars.push((count, st));
        covered = covered.saturating_add(count);
    }
    (paras, chars)
}

/// The run that covers character `i`.
pub(crate) fn run_at<T: Clone + Default>(runs: &[(usize, T)], i: usize) -> T {
    let mut at = 0usize;
    for (c, s) in runs {
        at = at.saturating_add(*c);
        if i < at {
            return s.clone();
        }
    }
    T::default()
}

/// Text that stands for something of the slide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PptField {
    /// The number of the slide.
    SlideNumber,
    /// The date of today.
    Date,
    /// The footer of the slide.
    Footer,
    /// The header of the page.
    Header,
}

/// The field a metacharacter atom (§2.9.50 …) puts at a character.
pub(crate) fn field(typ: u16, data: &[u8]) -> Option<(usize, PptField)> {
    let f = match typ {
        0x0FD8 => PptField::SlideNumber,
        0x0FF7 | 0x0FF8 | 0x1015 => PptField::Date,
        0x0FF9 => PptField::Header,
        0x0FFA => PptField::Footer,
        _ => return None,
    };
    Some((u32_at(data, 0).ok()? as usize, f))
}

/// What a slide shows of date, number and footer: HeadersFootersContainer (§2.4.15).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Feet {
    pub date: bool,
    pub number: bool,
    pub footer: bool,
    pub date_text: Option<String>,
    pub footer_text: Option<String>,
}

impl Feet {
    pub fn read(body: &[u8]) -> Feet {
        let mut f = Feet::default();
        let mut user_date = false;
        for (h, d) in crate::ppt::children(body) {
            match (h.typ, h.instance) {
                // HeadersFootersAtom: formatId, flags.
                (0x0FDA, _) => {
                    let v = u16_at(d, 2).unwrap_or(0);
                    f.date = v & 1 != 0;
                    user_date = v & 4 != 0;
                    f.number = v & 8 != 0;
                    f.footer = v & 32 != 0;
                }
                (0x0FBA, 0) => f.date_text = Some(crate::bytes::utf16(d)),
                (0x0FBA, 2) => f.footer_text = Some(crate::bytes::utf16(d)),
                _ => {}
            }
        }
        if !user_date {
            f.date_text = None;
        }
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_of_a_master_say_what_differs() {
        // Two levels: bullet, left edge, 28 pt; then left edge and first line, 24 pt.
        let mut b = 2u16.to_le_bytes().to_vec();
        b.extend((1u32 | 1 << 8 | 1 << 11).to_le_bytes());
        b.extend([1, 0, 1, 0, 0x90, 0]);
        b.extend((1u32 << 17 | 1).to_le_bytes());
        b.extend([1, 0, 28, 0]);
        b.extend((1u32 << 8 | 1 << 10).to_le_bytes());
        b.extend([0xB0, 1, 0x20, 1]);
        b.extend((1u32 << 17).to_le_bytes());
        b.extend([24, 0]);
        let mut s = Styles::default();
        s.read(1, &b);
        let (p, c) = s.at(TextKind::Body, 1);
        assert_eq!((p.bullet, p.align), (Some(true), Some("ctr")));
        assert_eq!((p.left, p.first), (Some(432), Some(288)));
        assert_eq!((c.bold, c.size), (Some(true), Some(24)));
        // The half body changes the body: level, then only a size.
        let mut h = 1u16.to_le_bytes().to_vec();
        h.extend([0, 0]);
        h.extend(0u32.to_le_bytes());
        h.extend((1u32 << 17).to_le_bytes());
        h.extend([20, 0]);
        s.read(7, &h);
        let (p, c) = s.at(TextKind::HalfBody, 0);
        assert_eq!((p.left, c.size), (Some(144), Some(20)));
        assert!(!s.has(TextKind::Title));
        // Cut anywhere, it is read as far as it goes.
        for n in 0..b.len() {
            Styles::default().read(1, &b[..n]);
        }
    }

    #[test]
    fn numbers_and_rulers() {
        // As a deck of the reference application has them: the second run is numbered.
        let mut b = vec![0u8; 12];
        b.extend([0, 0, 0, 2, 1, 0]);
        b.extend([0u8; 8]);
        b.extend([0, 0, 0, 3, 1, 0, 9, 0, 4, 0]);
        b.extend([0u8; 8]);
        assert_eq!(numbers(&b), [None, Some((3, 1)), Some((9, 4))]);
        assert_eq!(number_scheme(9), "alphaLcParenR");
        // f0: the left edges of the levels 2 to 5.
        let b = [0xF0, 0, 0, 0, 0xD4, 1, 0xD0, 2, 0xF0, 3, 0x10, 5];
        let r = ruler(&b).unwrap();
        assert_eq!(r[0], (None, None));
        assert_eq!(r[1], (Some(468), None));
        assert_eq!(r[4], (Some(1296), None));
    }
}
