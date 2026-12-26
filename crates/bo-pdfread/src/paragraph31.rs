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
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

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
        }
    }

    /// Go back to `s`; lay out again with [`PdfDocument::block_edit_update`].
    pub fn set_state(&mut self, s: BlockState) {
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
        self.style_of
            .get(at.saturating_sub(1))
            .copied()
            .unwrap_or(0)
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
