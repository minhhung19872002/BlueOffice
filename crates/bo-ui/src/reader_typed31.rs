//! A page being typed in (`BlueEditor`): its drawing is changed in place for each key
//! ([`bo_pdfread::PdfDocument::retype`]), its text layer is built when something asks for it,
//! and only what the changed band shows goes to the backend.
use crate::reader_view::ReaderView;
use bo_pdfread::{TextChar, TextLayer};
use bo_render::{Command, PageList};
use std::cell::{OnceCell, RefCell};

/// The text of a page: its characters until the first use of the layer made from them
/// (reading order and separators cost as much as drawing a page of a thousand lines).
pub(crate) struct PageText {
    chars: RefCell<Vec<TextChar>>,
    len: usize,
    layer: OnceCell<TextLayer>,
}

impl PageText {
    pub(crate) fn new(chars: Vec<TextChar>) -> Self {
        Self {
            len: chars.len(),
            chars: RefCell::new(chars),
            layer: OnceCell::new(),
        }
    }

    pub(crate) fn layer(&self) -> &TextLayer {
        self.layer.get_or_init(|| TextLayer::new(self.chars.take()))
    }

    /// Number of characters.
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    /// The characters in the order the page draws them, when that is still known.
    fn into_chars(self) -> Option<Vec<TextChar>> {
        match self.layer.into_inner() {
            Some(l) => l.into_chars(),
            None => Some(self.chars.into_inner()),
        }
    }
}

/// Append the commands of `list` that may show between `top` and `bottom` (page points).
/// Text, rectangles and lines outside go; anything under a transform and all clips, groups
/// and paths stay, so what is inside looks the same.
pub(crate) fn in_band(list: &PageList, top: f32, bottom: f32, out: &mut Vec<Command>) {
    let hit = |a: f32, b: f32| b >= top - 1.0 && a <= bottom + 1.0;
    let mut turned = 0_usize;
    for c in &list.commands {
        let shows = match c {
            Command::PushTransform { .. } => {
                turned += 1;
                true
            }
            Command::PopTransform => {
                turned = turned.saturating_sub(1);
                true
            }
            _ if turned > 0 => true,
            Command::FillRect { y, h, .. } => hit(y.min(y + h), y.max(y + h)),
            Command::Line { y1, y2, width, .. } => hit(y1.min(*y2) - width, y1.max(*y2) + width),
            Command::Glyphs {
                y, size, glyphs, ..
            } => {
                // Two ems each way take in any accent or descender.
                let (a, b) = glyphs
                    .iter()
                    .fold((0.0_f32, 0.0_f32), |(a, b), g| (a.min(g.2), b.max(g.2)));
                let room = 2.0 * size.abs() + a.abs().max(b.abs());
                hit(y - room, y + room)
            }
            _ => true,
        };
        if shows {
            out.push(c.clone());
        }
    }
}

impl ReaderView {
    /// Pages are shown as the document draws them: not turned, recoloured or marked.
    fn plain31(&self, i: usize) -> bool {
        self.plain_look31() && self.text_mark9.as_ref().is_none_or(|(p, _)| *p != i)
    }

    /// The name of the drawing of page `i` just made, when a key can change it in place.
    pub(crate) fn plain_drawing31(&self, i: usize) -> Option<u64> {
        self.doc().typed_drawing().filter(|_| self.plain31(i))
    }

    /// Bring the page typed in up to date from its last drawing; false: draw it in full.
    pub(crate) fn retyped31(&mut self, i: usize) -> bool {
        let Some((page, mut r)) = self.take_typed31() else {
            return false;
        };
        let Some(serial) = r.typed.filter(|_| page == i && !r.paths && self.plain31(i)) else {
            return false;
        };
        let Some(mut chars) = r.text.into_chars() else {
            return false;
        };
        let look = self.look31();
        if !self
            .doc_mut()
            .retype(i, look, serial, &mut r.list, &mut chars)
        {
            return false;
        }
        r.text = PageText::new(chars);
        self.put_typed31(i, r);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_render::Rgba;

    #[test]
    fn a_band_keeps_what_it_shows_and_everything_turned() {
        let black = Rgba(0, 0, 0, 255);
        let text = |y: f32| Command::Glyphs {
            face: 0,
            size: 10.0,
            x: 0.0,
            y,
            color: black,
            text: String::new(),
            glyphs: Vec::new(),
        };
        let fill = |y: f32, h: f32| Command::FillRect {
            x: 0.0,
            y,
            w: 5.0,
            h,
            color: black,
        };
        let list = PageList {
            width: 100.0,
            height: 1000.0,
            commands: vec![
                fill(0.0, 1000.0),
                fill(300.0, 10.0),
                text(100.0),
                text(500.0),
                text(519.0),
                Command::PushTransform {
                    m: [1.0, 0.0, 0.0, 1.0, 0.0, 400.0],
                },
                text(100.0),
                Command::PopTransform,
                text(900.0),
            ],
        };
        let mut out = Vec::new();
        in_band(&list, 495.0, 505.0, &mut out);
        let want: Vec<Command> = [0, 3, 4, 5, 6, 7]
            .iter()
            .map(|&k: &usize| list.commands[k].clone())
            .collect();
        assert_eq!(out, want);
    }
}
