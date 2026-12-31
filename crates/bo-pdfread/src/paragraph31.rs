//! Editing a paragraph whose own font lacks a typed character (Vietnamese letters in a subset
//! font), and going back to an earlier state of it.
//!
//! A character the font cannot show is written with, in order: a font of the page with the same
//! name that has it (word processors write one typeface as a `WinAnsi` font plus an
//! `Identity-H` one, ISO 32000-1 §9.6.2 and §9.7), or the bundled face standing in for the
//! font. In the second case the whole word moves to that face, so no word mixes two typefaces;
//! the rest of the paragraph keeps the font it had.
use super::{BlockEdit, RunStyle};
use crate::font::base_name;
use crate::resolve;
use crate::{fallback, PdfDocument};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

/// What each character measures, by style and character. A key on a paragraph of a thousand
/// lines looks up every character of it: a cheap hash (the keys come from the text, not from
/// someone who picks colliding ones to any effect).
pub(super) type Metrics = HashMap<(usize, char), super::Metric, BuildHasherDefault<KeyHash>>;

/// Multiplies and rotates the two numbers of a key.
#[derive(Default)]
pub(super) struct KeyHash(u64);

impl Hasher for KeyHash {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(u64::from(*b));
        }
    }

    fn write_u32(&mut self, v: u32) {
        self.write_u64(u64::from(v));
    }

    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64);
    }

    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(26) ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 ^= self.0 >> 32;
    }
}

/// Write `v` with at most four decimals and a space after it (a content stream number).
pub(super) fn push_num(out: &mut Vec<u8>, v: f32) {
    let x = (f64::from(v) * 1e4).round();
    if !x.is_finite() || x.abs() > 1e15 {
        out.extend_from_slice(b"0 ");
        return;
    }
    #[allow(clippy::cast_possible_truncation)]
    let x = x as i64;
    if x < 0 {
        out.push(b'-');
    }
    let x = x.unsigned_abs();
    let (whole, mut part) = (x / 10_000, x % 10_000);
    let mut digits = [0_u8; 20];
    let mut at = digits.len();
    let mut rest = whole;
    loop {
        at -= 1;
        digits[at] = b'0' + (rest % 10) as u8;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    out.extend_from_slice(&digits[at..]);
    if part > 0 {
        out.push(b'.');
        let mut place = 1000;
        while part > 0 {
            out.push(b'0' + (part / place) as u8);
            part %= place;
            place /= 10;
        }
    }
    out.push(b' ');
}

/// Text and styles of a paragraph at one moment ([`BlockEdit::state`]).
#[derive(Debug, Clone)]
pub struct BlockState {
    text: Vec<char>,
    style_of: Vec<usize>,
    styles: Vec<RunStyle>,
    align: super::Align,
    pitch: f32,
    origin: (f32, f32),
    width: f32,
    /// Characters before and after `text` that are those of the state after this one
    /// ([`BlockState::trim_to`]).
    outside: Option<(usize, usize)>,
}

impl BlockState {
    /// Keep only what differs from `next`, the state that followed this one: a list of states
    /// of a long paragraph stays small. [`BlockEdit::set_state`] then needs the paragraph to
    /// be in that state.
    pub fn trim_to(&mut self, next: &BlockEdit) {
        if self.outside.is_some() {
            return;
        }
        let (n, m) = (self.text.len(), next.text.len());
        let same = |i: usize, j: usize| {
            self.text[i] == next.text[j] && self.style_of.get(i) == next.style_of.get(j)
        };
        let most = n.min(m);
        let a = (0..most).take_while(|&i| same(i, i)).count();
        let b = (1..=most - a).take_while(|&i| same(n - i, m - i)).count();
        self.text = self.text[a..n - b].to_vec();
        self.style_of = self.style_of[a..n - b].to_vec();
        self.outside = Some((a, b));
    }
}

impl BlockEdit {
    /// The paragraph as it is now, to go back to with [`BlockEdit::set_state`].
    #[must_use]
    pub fn state(&self) -> BlockState {
        BlockState {
            text: self.text.clone(),
            style_of: self.style_of.clone(),
            styles: self.styles.clone(),
            align: self.align,
            pitch: self.pitch,
            origin: self.origin,
            width: self.width,
            outside: None,
        }
    }

    /// Go back to `s`; lay out again with [`PdfDocument::block_edit_update`].
    pub fn set_state(&mut self, mut s: BlockState) {
        if let Some((a, b)) = s.outside {
            let n = self.text.len();
            let (a, b) = (a.min(n), n - b.min(n));
            s.text.splice(0..0, self.text[..a].iter().copied());
            s.text.extend_from_slice(&self.text[b..]);
            s.style_of.splice(0..0, self.style_of[..a].iter().copied());
            s.style_of.extend_from_slice(&self.style_of[b..]);
        }
        // What was measured for a style that is another one now (or gone) does not hold: its
        // character codes belong to a different font.
        let now = &self.styles;
        self.metrics
            .retain(|(k, _), _| s.styles.get(*k).is_some_and(|x| now.get(*k) == Some(x)));
        self.text = s.text;
        self.style_of = s.style_of;
        self.styles = s.styles;
        self.align = s.align;
        self.pitch = s.pitch;
        self.origin = s.origin;
        self.width = s.width;
        self.replaced = None;
    }

    /// Style of a character put in at `at`: the one of the text it replaces, else of the
    /// character before it (after it at the start).
    pub(super) fn style_for_insert(&mut self, at: usize) -> usize {
        if let Some((_, k)) = self.replaced.take().filter(|r| r.0 == at) {
            return k;
        }
        // At the start of a line that stays one, that of the line.
        let k = match self.text.get(at) {
            Some(c) if *c != '\n' && at > 0 && self.text[at - 1] == '\n' => at,
            _ => at.saturating_sub(1),
        };
        self.style_of.get(k).copied().unwrap_or(0)
    }

    /// Before characters `a..b` go: text typed in place of a selection, or into the emptied
    /// paragraph, keeps their style.
    pub(super) fn note_removed(&mut self, a: usize, b: usize) {
        let whole = a == 0 && b >= self.text.len();
        self.replaced = (whole || b - a > 1)
            .then(|| Some((a, *self.style_of.get(a)?)))
            .flatten();
    }

    /// Join the combining mark `c` to the character before `at` when the two have one
    /// precomposed form (keyboards that send tone marks on their own, decomposed pastes).
    pub(super) fn join_mark(&mut self, at: usize, c: char) -> bool {
        if !is_combining_mark(c) || at == 0 {
            return false;
        }
        let mut both = [self.text[at - 1], c].into_iter().nfc();
        let (Some(one), None) = (both.next(), both.next()) else {
            return false;
        };
        self.text[at - 1] = one;
        true
    }

    /// Give the characters `chars` of style `k` the style `new` (shared with an equal one).
    fn restyle(&mut self, k: usize, new: RunStyle, chars: &[usize]) {
        let to = self
            .styles
            .iter()
            .position(|s| *s == new)
            .unwrap_or_else(|| {
                self.styles.push(new);
                self.styles.len() - 1
            });
        for &i in chars {
            if self.style_of[i] == k {
                self.style_of[i] = to;
            }
        }
    }
}

impl PdfDocument {
    /// `c` of style `k` has no glyph in the style's font: move the characters it takes to
    /// another font (measure again after).
    pub(super) fn move_to_other_font(
        &mut self,
        e: &mut BlockEdit,
        k: usize,
        c: char,
    ) -> Result<(), String> {
        let font = e.styles[k].ts.font.clone();
        let is_c = |i: &usize| e.text[*i] == c && e.style_of[*i] == k;
        let at: Vec<usize> = (0..e.text.len()).filter(is_c).collect();
        let mut new = e.styles[k].clone();
        if let Some(twin) = self.same_font_with(e.page, &font, c) {
            new.ts.font = twin;
            e.restyle(k, new, &at);
            return Ok(());
        }
        let face = self.fallback_face(e.page, &font);
        self.give_face(e.page, &mut new, face)?;
        // The whole words.
        let mut chars = Vec::new();
        let mut done = 0;
        for i in at {
            if i < done {
                continue;
            }
            let word = |j: &usize| !e.text[*j].is_whitespace();
            let a = (0..i).rev().take_while(word).last().unwrap_or(i);
            done = (i..e.text.len()).take_while(word).last().unwrap_or(i) + 1;
            chars.extend(a..done);
        }
        e.restyle(k, new, &chars);
        Ok(())
    }

    /// Embed the bundled `face` for page `page` and put it in `st`.
    pub(super) fn give_face(
        &mut self,
        page: usize,
        st: &mut RunStyle,
        face: usize,
    ) -> Result<(), String> {
        let (fid, _) = self.embed_text(face, "")?;
        st.ts.font = self.add_resource(page, b"Font", "BoF", fid)?;
        st.face = Some(face);
        st.bold = face & 1 != 0;
        st.italic = face & 2 != 0;
        st.family = if face < fallback::SANS {
            super::FAMILY_SERIF
        } else if face >= fallback::MONO {
            super::FAMILY_MONO
        } else {
            super::FAMILY_SANS
        }
        .into();
        Ok(())
    }

    /// Another font resource of the page with the name of font `name` that can show `c`.
    fn same_font_with(&mut self, page: usize, name: &[u8], c: char) -> Option<Vec<u8>> {
        let id = self.pages.get(page)?.id;
        let doc = &self.doc;
        let res = crate::inherited(doc, doc.get_dictionary(id).ok()?, b"Resources")?;
        let fonts = resolve(doc, res.as_dict().ok()?.get(b"Font").ok()?)
            .as_dict()
            .ok()?;
        let called = |d: &lopdf::Object| {
            let base = resolve(doc, d).as_dict().ok()?.get(b"BaseFont").ok()?;
            let base = String::from_utf8_lossy(base.as_name().ok()?).into_owned();
            let base = base_name(&base);
            Some(base.strip_suffix("-Identity-H").unwrap_or(base).to_owned())
        };
        let own = called(fonts.get(name).ok()?)?;
        let twins: Vec<Vec<u8>> = fonts
            .iter()
            .filter(|(n, d)| n.as_slice() != name && called(d).as_ref() == Some(&own))
            .map(|(n, _)| n.clone())
            .collect();
        let s = c.to_string();
        twins
            .into_iter()
            .find(|n| self.encode_in_font(page, n, &s).is_some())
    }
}

#[cfg(test)]
#[path = "paragraph31_tests.rs"]
mod tests;
