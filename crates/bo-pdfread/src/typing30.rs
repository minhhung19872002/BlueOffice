//! Where a text field shows its text while it is being typed: the font, sizes, lines and places
//! of the appearance it gets afterwards (ISO 32000-2 §12.7.4.3), so nothing moves when the
//! field is left.
use super::{bundled, face_of, text_width, wrap_kept, Traits, ASCENT, LEADING};
use crate::{FormField, PdfDocument};

/// A line of a field being typed in.
#[derive(Debug, Clone, PartialEq)]
pub struct TypedLine {
    /// Character index of its start in the field's text.
    pub start: usize,
    /// Its characters as shown (`*` in password fields).
    pub text: String,
    /// Place of the caret before each character and after the last, in points from the left
    /// edge of the field.
    pub stops: Vec<f32>,
    /// Baseline in points below the top edge of the field.
    pub base: f32,
}

/// The text of a field being typed in.
#[derive(Debug, Clone, PartialEq)]
pub struct Typed {
    /// Bundled font face.
    pub face: usize,
    /// Text size in points.
    pub size: f32,
    /// Distance between baselines in points.
    pub leading: f32,
    /// Thickness of the border.
    pub inset: f32,
    /// The lines, at least one.
    pub lines: Vec<TypedLine>,
    /// One character per cell (the comb flag).
    pub comb: bool,
}

impl Traits {
    fn typed(&self, face: usize, measure: &dyn Fn(&str) -> f32) -> Typed {
        let (w, h) = (self.w, self.h);
        let pad = self.inset();
        let (iw, ih) = self.inner();
        let size = self.text_size(measure);
        let shown = if self.password {
            "*".repeat(self.text.chars().count())
        } else {
            self.text.clone()
        };
        let stops = |t: &str, extra: f32| -> Vec<f32> {
            let mut x = match self.align {
                1 => (w - measure(t) * size) / 2.0,
                2 => w - pad - extra - measure(t) * size,
                _ => pad + extra,
            };
            let mut out = vec![x];
            for c in t.chars() {
                x += measure(c.encode_utf8(&mut [0; 4])) * size;
                out.push(x);
            }
            out
        };
        // Capitals in the middle of the height, as in the appearance.
        let middle = h - (h - size * 0.7) / 2.0;
        let lines = if self.multiline {
            let down = 3.9_f32.min(((ih - size * LEADING) / 2.0).max(0.0));
            let first = pad + down + size * ASCENT;
            wrap_kept(&shown, iw - 2.0, size, measure)
                .into_iter()
                .enumerate()
                .map(|(i, (start, text))| TypedLine {
                    start,
                    stops: stops(&text, 1.0),
                    base: first + size * LEADING * i as f32,
                    text,
                })
                .collect()
        } else if self.comb > 0 {
            let cell = w / self.comb as f32;
            let len = shown.chars().count().min(self.comb);
            let skip = match self.align {
                1 => (self.comb - len) / 2,
                2 => self.comb - len,
                _ => 0,
            };
            let mut stops: Vec<f32> = shown
                .chars()
                .enumerate()
                .map(|(i, c)| {
                    let half = measure(c.encode_utf8(&mut [0; 4])) * size / 2.0;
                    cell * ((i + skip) as f32 + 0.5) - half
                })
                .collect();
            let end = shown.chars().count() + skip;
            stops.push(cell * (end as f32 + 0.5).min(self.comb as f32 - 0.1));
            vec![TypedLine {
                start: 0,
                text: shown,
                stops,
                base: middle,
            }]
        } else {
            vec![TypedLine {
                start: 0,
                stops: stops(&shown, 0.0),
                text: shown,
                base: middle,
            }]
        };
        Typed {
            face,
            size,
            leading: size * LEADING,
            inset: pad,
            lines,
            comb: self.comb > 0 && !self.multiline,
        }
    }
}

impl PdfDocument {
    /// How `f` shows `text` while it is typed; `None` when the field is gone.
    #[must_use]
    pub fn field_typing(&self, f: &FormField, text: &str) -> Option<Typed> {
        let mut t = self.traits_of(f)?;
        text.clone_into(&mut t.text);
        let face = face_of(&t.font);
        let font = bundled(face);
        Some(t.typed(face, &|s| text_width(font.as_ref(), s)))
    }

    /// Most characters the field takes (`/MaxLen`, §12.7.5.3 Table 232).
    #[must_use]
    pub fn field_limit(&self, f: &FormField) -> Option<usize> {
        let d = self.doc.get_dictionary(f.widget).ok()?;
        let n = super::attr(&self.doc, d, b"MaxLen")?.as_i64().ok()?;
        usize::try_from(n).ok().filter(|n| *n > 0)
    }
}

#[cfg(test)]
#[path = "typing30_tests.rs"]
mod tests;
