//! Advances in whole pixels, as a screen with grid-fitted glyphs has them.
//!
//! The reference spreadsheet fits columns, breaks lines and decides whether a number shows with
//! the advances the instructions of the font give at a whole number of pixels per em (OpenType
//! `fpgm` / `prep` / `glyf` instructions), one character after the other without kerning or
//! ligatures (measured black-box). They are asked from the font that is there at run time.

use crate::{FaceId, FontManager};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::pen::NullPen;
use skrifa::outline::{DrawSettings, Engine, HintingInstance, HintingOptions, Target};
use skrifa::{FontRef, MetadataProvider};
use std::collections::HashMap;

/// Advances of one face at one size.
#[derive(Default)]
pub(crate) struct PixelFace {
    /// `None` for a font without instructions: advances are rounded.
    hinting: Option<HintingInstance>,
    advances: HashMap<char, u16>,
}

impl std::fmt::Debug for PixelFace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PixelFace({} advances)", self.advances.len())
    }
}

impl PixelFace {
    pub(crate) fn new(data: &[u8], index: u32, em: u16) -> Self {
        let hinting = FontRef::from_index(data, index).ok().and_then(|font| {
            let options = HintingOptions {
                engine: Engine::Interpreter,
                target: Target::Mono,
            };
            let size = Size::new(f32::from(em));
            HintingInstance::new(
                &font.outline_glyphs(),
                size,
                LocationRef::default(),
                options,
            )
            .ok()
        });
        Self {
            hinting,
            advances: HashMap::new(),
        }
    }

    /// Advances of `chars` not known yet.
    fn learn(&mut self, data: &[u8], index: u32, em: u16, chars: &str) {
        let Ok(font) = FontRef::from_index(data, index) else {
            return;
        };
        let size = Size::new(f32::from(em));
        let (map, plain) = (
            font.charmap(),
            font.glyph_metrics(size, LocationRef::default()),
        );
        let outlines = font.outline_glyphs();
        for c in chars.chars() {
            if self.advances.contains_key(&c) {
                continue;
            }
            let Some(id) = map.map(c) else { continue };
            let hinted = self.hinting.as_ref().and_then(|h| {
                outlines
                    .get(id)?
                    .draw(DrawSettings::hinted(h, false), &mut NullPen)
                    .ok()?
                    .advance_width
            });
            let w = hinted.or_else(|| plain.advance_width(id)).unwrap_or(0.0);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            self.advances
                .insert(c, w.round().clamp(0.0, f32::from(u16::MAX)) as u16);
        }
    }
}

impl FontManager {
    /// Width of `text` in whole pixels at `em` pixels per em, see the module.
    pub fn pixel_width(&mut self, id: FaceId, text: &str, em: u16) -> u32 {
        let mut sum = 0;
        for (range, face) in self.itemize(id, text) {
            let part = &text[range];
            // Scripts whose letters join or stack have no advance a character.
            if !crate::is_simple_script(part) {
                let w = self.measure(face, part, f32::from(em)).round();
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let w = w.max(0.0) as u32;
                sum += w;
                continue;
            }
            let (data, index) = self.face_data(face);
            let known = self
                .pixels
                .entry((face, em))
                .or_insert_with(|| PixelFace::new(&data, index, em));
            if part.chars().any(|c| !known.advances.contains_key(&c)) {
                known.learn(&data, index, em, part);
            }
            sum += part
                .chars()
                .map(|c| known.advances.get(&c).map_or(0, |w| u32::from(*w)))
                .sum::<u32>();
        }
        sum
    }

    /// Whether [`FontManager::pixel_width`] of `id` holds for a text in the font `family`: it is
    /// that font, or one made to have its widths whose instructions give the same advances
    /// (compared at 12 to 37 pixels: all sizes of Liberation Sans, Carlito from 16 on; Tinos
    /// and Carlito below only round their widths).
    #[must_use]
    pub fn has_pixels_of(&self, id: FaceId, family: &str, em: u16) -> bool {
        let own = &self.info(id).family;
        own.eq_ignore_ascii_case(family.trim())
            || own.eq_ignore_ascii_case("Liberation Sans")
                && family.trim().eq_ignore_ascii_case("Arial")
            || em >= 16
                && own.eq_ignore_ascii_case("Carlito")
                && family.trim().eq_ignore_ascii_case("Calibri")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(file: &str) -> (FontManager, FaceId) {
        let path = format!("{}/../../assets/fonts/{file}", env!("CARGO_MANIFEST_DIR"));
        let mut fm = FontManager::new();
        let ids = fm.add_font(std::fs::read(path).unwrap());
        (fm, ids[0])
    }

    /// Digits are as wide as the instructions make them, whole pixels at every size.
    #[test]
    fn advances_are_the_instructed_ones() {
        let (mut fm, id) = face("LiberationSans-Regular.ttf");
        let digit: Vec<u32> = [13, 15, 16, 17, 18, 23]
            .map(|em| fm.pixel_width(id, "0", em))
            .into();
        assert_eq!(digit, [7, 8, 9, 9, 10, 13]);
        assert_eq!(fm.pixel_width(id, "1234567890", 17), 90);
        // One after the other, no kerning.
        let pair = fm.pixel_width(id, "A", 17) + fm.pixel_width(id, "V", 17);
        assert_eq!(fm.pixel_width(id, "AV", 17), pair);
        assert_eq!(fm.pixel_width(id, "", 17), 0);
    }

    #[test]
    fn stand_ins_count_only_where_they_agree() {
        let (fm, id) = face("Carlito-Regular.ttf");
        assert!(fm.has_pixels_of(id, "Calibri", 18));
        assert!(!fm.has_pixels_of(id, "Calibri", 15));
        assert!(fm.has_pixels_of(id, "carlito", 15));
        assert!(!fm.has_pixels_of(id, "Tahoma", 18));
    }
}
