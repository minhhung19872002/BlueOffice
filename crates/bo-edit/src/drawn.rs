//! Pictures of objects that other programs cannot draw (charts, diagrams, shapes, cropped
//! pictures), for the web page and the RTF of a copy. The host draws them.

use bo_model::{Block, Document, Emu, Image, RunContent};
use std::collections::HashMap;
use std::sync::Arc;

/// Objects that are drawn for one copy; those after them are left out.
const MAX: usize = 300;

/// The picture of an object.
#[derive(Debug, Clone)]
pub struct DrawnObject {
    /// PNG.
    pub png: Arc<Vec<u8>>,
    /// Width it is shown with.
    pub width: Emu,
    /// Height it is shown with.
    pub height: Emu,
}

/// Pictures by the fingerprint of the object ([`bo_model::fingerprint`]).
pub type Drawn = HashMap<u64, DrawnObject>;

/// The kind of a picture that browsers show.
pub(crate) fn web_kind(bytes: &[u8]) -> Option<&'static str> {
    Some(match bytes {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, ..] => "jpeg",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
        _ => return None,
    })
}

/// The file of `i` is all there is to show. What was cut off a cropped one is nobody's business.
pub(crate) fn is_plain(doc: &Document, i: &Image) -> bool {
    i.shape.is_none()
        && i.crop.is_none()
        && i.rotation == 0
        && (doc.media.get(&i.media)).is_some_and(|b| web_kind(b).is_some())
}

/// The objects in `blocks` that need a picture, each once.
pub(crate) fn to_draw(doc: &Document, blocks: &[Block]) -> Vec<Image> {
    fn walk(
        doc: &Document,
        blocks: &[Block],
        out: &mut HashMap<u64, usize>,
        list: &mut Vec<Image>,
    ) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => {
                    for c in p.runs.iter().flat_map(|r| &r.content) {
                        let RunContent::Image(i) = c else { continue };
                        if list.len() < MAX && !is_plain(doc, i) {
                            let next = list.len();
                            let key = bo_model::fingerprint(&**i);
                            if *out.entry(key).or_insert(next) == next {
                                list.push((**i).clone());
                            }
                        }
                    }
                }
                Block::Table(t) => {
                    for c in t.rows.iter().flat_map(|r| &r.cells) {
                        walk(doc, &c.blocks, out, list);
                    }
                }
                Block::Opaque(_) => {}
            }
        }
    }
    let mut list = Vec::new();
    walk(doc, blocks, &mut HashMap::new(), &mut list);
    list
}

/// Put the pictures in the place of their objects in `blocks`.
pub(crate) fn replace(doc: &mut Document, blocks: &mut [Block], drawn: &Drawn) {
    if drawn.is_empty() {
        return;
    }
    crate::parts::retain_images(blocks, &mut |i| {
        let key = bo_model::fingerprint(&*i);
        if let Some(d) = drawn.get(&key) {
            let name = format!("/drawn/{key:x}.png");
            doc.media.insert(name.clone(), d.png.clone());
            i.media = name;
            (i.width, i.height) = (d.width, d.height);
            (i.shape, i.crop, i.format, i.ole) = (None, None, None, None);
            i.rotation = 0;
        }
        true
    });
}

impl crate::Session {
    /// The objects of `c`, content of this document, that need a picture for other programs.
    pub fn objects_to_draw(&self, c: &crate::ClipBlocks) -> Vec<Image> {
        let mut out = to_draw(&self.doc, &c.blocks);
        for note in c.footnotes.values().chain(c.endnotes.values()) {
            out.extend(to_draw(&self.doc, note));
        }
        out.truncate(MAX);
        out
    }

    /// Pictures of the objects of the next copies.
    pub fn set_drawn(&mut self, drawn: Drawn) {
        self.drawn = drawn;
    }
}
