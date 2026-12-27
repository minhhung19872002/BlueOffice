//! Large pictures decoded ahead on a worker thread (round 28): a scanned page is one picture of
//! several million pixels, and decoding it when the page scrolls into reach held a frame for
//! about 100 ms. The view asks for the pictures of the page it will need next and draws that
//! page once they are ready.
use crate::color::ColorSpace;
use crate::image::{self, Cut, Params};
use crate::store::Document;
use crate::{inherited, page_content, resolve, PdfDocument};
use lopdf::{Dictionary, Object, ObjectId, Stream};
use std::thread::JoinHandle;

/// Pictures below this many pixels are decoded with the page.
const LARGE: i64 = 700 * 700;
/// Most pictures decoded ahead at once.
const MOST: usize = 3;
/// Most objects a picture refers to (masks, decoder tables).
const MOST_PARTS: usize = 64;

/// A picture being decoded.
pub(crate) type Pending = JoinHandle<Option<Cut>>;

/// Entries of an image dictionary that decoding does not read (the colour space is resolved by
/// the caller).
const UNREAD: [&[u8]; 7] = [
    b"ColorSpace",
    b"Metadata",
    b"Alternates",
    b"OPI",
    b"OC",
    b"Parent",
    b"PieceInfo",
];

fn references(o: &Object, out: &mut Vec<ObjectId>) {
    match o {
        Object::Reference(id) => out.push(*id),
        Object::Array(a) => a.iter().for_each(|o| references(o, out)),
        Object::Dictionary(d) => d.iter().for_each(|(_, o)| references(o, out)),
        Object::Stream(s) => s.dict.iter().for_each(|(_, o)| references(o, out)),
        _ => {}
    }
}

fn without_unread(s: &Stream) -> Stream {
    let mut s = s.clone();
    for k in UNREAD {
        s.dict.remove(k);
    }
    s
}

/// The picture and the objects it needs, apart from the document.
fn alone(doc: &Document, s: &Stream) -> Option<(lopdf::Document, Stream)> {
    let own = without_unread(s);
    let mut out = lopdf::Document::new();
    let mut todo = Vec::new();
    own.dict.iter().for_each(|(_, o)| references(o, &mut todo));
    while let Some(id) = todo.pop() {
        if out.objects.contains_key(&id) {
            continue;
        }
        if out.objects.len() >= MOST_PARTS {
            return None;
        }
        let o = match doc.get_object(id).ok()? {
            Object::Stream(s) => Object::Stream(doc.whole_stream(&without_unread(s)).ok()?),
            o => o.clone(),
        };
        references(&o, &mut todo);
        out.objects.insert(id, o);
    }
    Some((out, doc.whole_stream(&own).ok()?))
}

/// Whether the page content draws the XObject `name` (`/name Do`).
fn draws(content: &[u8], name: &[u8]) -> bool {
    let mut from = 0;
    while let Some(p) = content[from..].windows(name.len()).position(|w| w == name) {
        let at = from + p;
        from = at + name.len();
        let rest = &content[from..];
        let gap = rest.iter().take_while(|c| c.is_ascii_whitespace()).count();
        if gap > 0 && at > 0 && content[at - 1] == b'/' && rest[gap..].starts_with(b"Do") {
            return true;
        }
    }
    false
}

/// A large picture of a page.
struct Large {
    key: String,
    name: Vec<u8>,
    id: ObjectId,
    space: Option<ColorSpace>,
}

/// The large pictures among the resources of `page` (stencil masks need the fill colour and
/// stay with the page).
fn large(doc: &Document, page: &Dictionary) -> Vec<Large> {
    let res = inherited(doc, page, b"Resources").and_then(|o| o.as_dict().ok());
    let part = |k: &[u8]| {
        res.and_then(|r| r.get(k).ok())
            .and_then(|o| resolve(doc, o).as_dict().ok())
    };
    let (Some(list), spaces) = (part(b"XObject"), part(b"ColorSpace")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name, o) in list {
        let Ok(id) = o.as_reference() else { continue };
        let Ok(Object::Stream(s)) = doc.get_object(id) else {
            continue;
        };
        let n = |k: &[u8]| {
            let v = s.dict.get(k).ok().map(|o| resolve(doc, o));
            v.and_then(|o| o.as_i64().ok()).unwrap_or(0)
        };
        let stencil = s.dict.get(b"ImageMask");
        if s.dict.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Image")
            || stencil.is_ok_and(|o| o.as_bool().unwrap_or(false))
            || n(b"Width").saturating_mul(n(b"Height")) < LARGE
        {
            continue;
        }
        let lookup = |n: &[u8]| spaces.and_then(|d| d.get(n).ok()).cloned();
        let space = s.dict.get(b"ColorSpace").ok();
        out.push(Large {
            key: format!("x{}_{}", id.0, id.1),
            name: name.clone(),
            id,
            space: space.and_then(|o| ColorSpace::parse(doc, o, &lookup, 0)),
        });
    }
    out
}

impl PdfDocument {
    /// Decode the large pictures of page `index` ahead, to be drawn at `scale` device pixels per
    /// point (0: at full size); `true` while one is not ready. Rendering the page takes what is
    /// ready and waits for the rest.
    pub fn pictures_pending(&mut self, index: usize, scale: f32) -> bool {
        let Some(info) = self.pages.get(index) else {
            return false;
        };
        // A scan fills its page.
        let (w, h) = if info.rotate % 180 == 0 {
            (info.width, info.height)
        } else {
            (info.height, info.width)
        };
        let want = (scale > 0.0).then_some((w * scale, h * scale));
        let doc = &self.doc;
        let Ok(page) = doc.get_dictionary(info.id) else {
            return false;
        };
        let images = &mut self.images;
        let mut list = large(doc, page);
        list.retain(|l| !images.has(&l.key, want));
        let known =
            |p: &std::collections::HashMap<String, Pending>, l: &Large| p.contains_key(&l.key);
        if list.iter().any(|l| !known(&images.pending, l)) {
            // Some files list the pictures of every page in one shared dictionary.
            let content = page_content(doc, page);
            list.retain(|l| known(&images.pending, l) || draws(&content, &l.name));
        }
        let mut busy = false;
        for l in list {
            if !images.pending.contains_key(&l.key) {
                if images.pending.len() >= MOST {
                    // Pages that were passed by: their finished pictures go.
                    images.pending.retain(|_, h| !h.is_finished());
                }
                if images.pending.len() >= MOST {
                    return true;
                }
                let Some(h) = start(doc, l.id, l.space, want) else {
                    continue;
                };
                images.pending.insert(l.key.clone(), h);
            }
            busy |= images.pending.get(&l.key).is_some_and(|h| !h.is_finished());
        }
        busy
    }

    /// Read the whole file on a worker thread, so that the first edit does not wait for it.
    /// Does nothing when that was done.
    pub fn warm_edit(&self) {
        self.doc.warm();
    }
}

/// Start decoding; `None` where threads are not available (the page decodes it then).
fn start(
    doc: &Document,
    id: ObjectId,
    space: Option<ColorSpace>,
    want: Option<(f32, f32)>,
) -> Option<Pending> {
    let Ok(Object::Stream(s)) = doc.get_object(id) else {
        return None;
    };
    let (parts, own) = alone(doc, s)?;
    std::thread::Builder::new()
        .name("pdf-picture".into())
        .spawn(move || {
            image::decode(&Params {
                doc: &Document::from(parts),
                dict: &own.dict,
                data: &own.content,
                space,
                fill: [0.0; 3],
            })
            .map(|i| Cut::new(i, want))
        })
        .ok()
}
