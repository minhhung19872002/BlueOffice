//! The picture of a push button that only its drawing holds (ISO 32000-1 §12.5.5: no `/MK /I`),
//! taken over when the drawing is made again: the old content without its ground, border and
//! caption, so that what is left keeps its place and its clips.
use super::{attr, n, Look};
use crate::field_props::get;
use crate::filters::stream_bytes;
use crate::lexer::Lexer;
use crate::{resolve, PdfDocument};
use lopdf::{Dictionary, Object, ObjectId, Stream};
use std::fmt::Write as _;

/// Name of the picture in the drawings made here.
const NAME: &[u8] = b"BoP";
/// Deepest form within a form followed.
const DEPTH: u32 = 8;
/// Most forms looked at in one drawing.
const FORMS: u32 = 256;

/// Long names of the entries and values of an inline image (§8.9.7 Tables 93 and 94).
const LONG: [(&[u8], &[u8]); 9] = [
    (b"BPC", b"BitsPerComponent"),
    (b"CS", b"ColorSpace"),
    (b"D", b"Decode"),
    (b"DP", b"DecodeParms"),
    (b"F", b"Filter"),
    (b"H", b"Height"),
    (b"IM", b"ImageMask"),
    (b"I", b"Interpolate"),
    (b"W", b"Width"),
];
const LONG_VALUES: [(&[u8], &[u8]); 11] = [
    (b"G", b"DeviceGray"),
    (b"RGB", b"DeviceRGB"),
    (b"CMYK", b"DeviceCMYK"),
    (b"I", b"Indexed"),
    (b"AHx", b"ASCIIHexDecode"),
    (b"A85", b"ASCII85Decode"),
    (b"LZW", b"LZWDecode"),
    (b"Fl", b"FlateDecode"),
    (b"RL", b"RunLengthDecode"),
    (b"CCF", b"CCITTFaxDecode"),
    (b"DCT", b"DCTDecode"),
];

fn long(o: &Object, spaces: Option<&Dictionary>) -> Object {
    match o {
        Object::Name(v) => match LONG_VALUES.iter().find(|p| p.0 == v.as_slice()) {
            Some(p) => Object::Name(p.1.to_vec()),
            None => spaces
                .and_then(|s| s.get(v).ok())
                .cloned()
                .unwrap_or_else(|| o.clone()),
        },
        Object::Array(a) => Object::Array(a.iter().map(|o| long(o, spaces)).collect()),
        o => o.clone(),
    }
}

/// An inline image as an image object.
fn as_object(inline: &Dictionary, data: Vec<u8>, spaces: Option<&Dictionary>) -> Stream {
    let mut d = Dictionary::new();
    d.set("Type", Object::Name(b"XObject".to_vec()));
    d.set("Subtype", Object::Name(b"Image".to_vec()));
    for (k, v) in inline {
        let key = LONG
            .iter()
            .find(|p| p.0 == k.as_slice())
            .map_or(k.as_slice(), |p| p.1);
        if key == b"Length" {
            continue;
        }
        let spaces = spaces.filter(|_| key == b"ColorSpace");
        let v = if matches!(key, b"ColorSpace" | b"Filter") {
            long(v, spaces)
        } else {
            v.clone()
        };
        d.set(key.to_vec(), v);
    }
    Stream::new(d, data)
}

fn is(d: &Dictionary, subtype: &[u8]) -> bool {
    d.get(b"Subtype").and_then(Object::as_name).ok() == Some(subtype)
}

impl PdfDocument {
    /// The drawing of push button `widget` when only it holds the button's picture.
    fn drawn31(&self, widget: ObjectId) -> Option<Stream> {
        let d = self.doc.get_dictionary(widget).ok()?;
        if attr(&self.doc, d, b"FT")?.as_name().ok()? != b"Btn" {
            return None;
        }
        let mk = get(&self.doc, d, b"MK").and_then(|o| o.as_dict().ok());
        if mk.is_some_and(|m| m.has(b"I")) {
            return None;
        }
        let ap = get(&self.doc, d, b"AP")?.as_dict().ok()?;
        Some(get(&self.doc, ap, b"N")?.as_stream().ok()?.clone())
    }

    fn res31(&self, form: &Stream, key: &[u8]) -> Dictionary {
        get(&self.doc, &form.dict, b"Resources")
            .and_then(|r| get(&self.doc, r.as_dict().ok()?, key)?.as_dict().ok())
            .cloned()
            .unwrap_or_default()
    }

    /// Whether `form` draws an image, itself or in a form it shows.
    fn draws_image31(&self, form: &Stream, depth: u32, left: &mut u32) -> bool {
        if depth > DEPTH || *left == 0 {
            return false;
        }
        *left -= 1;
        let inline = || {
            let bytes = stream_bytes(&self.doc, form).unwrap_or_default();
            Lexer::new(&bytes).any(|o| o.name == b"BI")
        };
        self.res31(form, b"XObject").iter().any(|(_, o)| {
            let Ok(s) = resolve(&self.doc, o).as_stream() else {
                return false;
            };
            is(&s.dict, b"Image") || self.draws_image31(s, depth + 1, left)
        }) || inline()
    }

    /// Whether the drawing of push button `widget` holds a picture its dictionaries do not name.
    pub(crate) fn drawn_picture31(&self, widget: ObjectId) -> bool {
        self.drawn31(widget).is_some_and(|s| {
            !self.res31(&s, b"XObject").is_empty() || self.draws_image31(&s, 0, &mut { FORMS })
        })
    }

    /// What only the drawing of push button `widget` shows as its picture, as a form.
    pub(super) fn lift_picture31(&mut self, widget: ObjectId) -> Option<ObjectId> {
        let form = self.drawn31(widget)?;
        // Made here before: the same picture again, at its first size.
        if let Ok(id) = self.res31(&form, b"XObject").get(NAME) {
            return id.as_reference().ok();
        }
        let images = self.draws_image31(&form, 0, &mut { FORMS });
        self.picture_part31(&form, images, 0, &mut { FORMS })
    }

    /// A copy of `form` that paints only its images (`images`), or only the forms it shows.
    fn picture_part31(
        &mut self,
        form: &Stream,
        images: bool,
        depth: u32,
        left: &mut u32,
    ) -> Option<ObjectId> {
        if depth > DEPTH || *left == 0 {
            return None;
        }
        *left -= 1;
        let bytes = stream_bytes(&self.doc, form).ok()?;
        let shown = self.res31(form, b"XObject");
        let spaces = self.res31(form, b"ColorSpace");
        let mut kept = Dictionary::new();
        let mut out: Vec<u8> = Vec::new();
        // The path being made, and the operators kept, as they are written.
        let mut path: Vec<u8> = Vec::new();
        let (mut clips, mut text) = (false, false);
        let put = |to: &mut Vec<u8>, raw: &[u8]| {
            to.extend_from_slice(raw);
            to.push(b'\n');
        };
        let mut lexer = Lexer::new(&bytes);
        while let Some(op) = lexer.next() {
            let (from, to) = lexer.span();
            let raw = &bytes[from..to];
            match op.name.as_slice() {
                b"m" | b"l" | b"c" | b"v" | b"y" | b"h" | b"re" => put(&mut path, raw),
                b"W" | b"W*" => {
                    clips = true;
                    put(&mut path, raw);
                }
                // Painting a path (§8.5.3): only its clip stays.
                b"n" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"S" | b"s" => {
                    if std::mem::take(&mut clips) {
                        out.append(&mut path);
                        put(&mut out, b"n");
                    }
                    path.clear();
                }
                b"BT" => text = true,
                b"ET" => text = false,
                b"sh" => {}
                b"Do" => {
                    let Some(name) = op.args.first().and_then(|o| o.as_name().ok()) else {
                        continue;
                    };
                    let Some(o) = shown.get(name).ok().cloned() else {
                        continue;
                    };
                    let Ok(s) = resolve(&self.doc, &o).as_stream().cloned() else {
                        continue;
                    };
                    let part = if is(&s.dict, b"Image") || !images {
                        o
                    } else {
                        match self.picture_part31(&s, images, depth + 1, left) {
                            Some(id) => Object::Reference(id),
                            None => continue,
                        }
                    };
                    kept.set(name.to_vec(), part);
                    put(&mut out, raw);
                }
                b"BI" => {
                    let (Some(Object::Dictionary(d)), Some(data)) = (op.args.first(), op.data)
                    else {
                        continue;
                    };
                    let image = as_object(d, data, Some(&spaces));
                    let id = self.add(Object::Stream(image));
                    let mut k = kept.len();
                    let mut name = format!("BoI{k}");
                    while shown.has(name.as_bytes()) || kept.has(name.as_bytes()) {
                        k += 1;
                        name = format!("BoI{k}");
                    }
                    put(&mut out, format!("/{name} Do").as_bytes());
                    kept.set(name, Object::Reference(id));
                }
                o => {
                    let colour: [&[u8]; 13] = [
                        b"g", b"G", b"rg", b"RG", b"k", b"K", b"cs", b"CS", b"sc", b"SC", b"scn",
                        b"SCN", b"gs",
                    ];
                    if !text || colour.contains(&o) {
                        put(&mut out, raw);
                    }
                }
            }
        }
        if kept.is_empty() {
            return None;
        }
        let mut d = form.dict.clone();
        for k in [&b"Filter"[..], b"DecodeParms", b"Length", b"StructParents"] {
            d.remove(k);
        }
        let res = get(&self.doc, &form.dict, b"Resources").and_then(|r| r.as_dict().ok());
        let mut res = res.cloned().unwrap_or_default();
        res.remove(b"Font");
        res.remove(b"Shading");
        res.set("XObject", kept);
        d.set("Resources", res);
        if depth == 0 {
            // The new drawing turns as the old one did.
            d.remove(b"Matrix");
        }
        Some(self.add(Object::Stream(Stream::new(d, out))))
    }

    /// Put picture `id` into the new drawing `look`, as large as fits in the old proportions.
    pub(super) fn show_picture31(
        &self,
        id: ObjectId,
        look: &Look,
        content: &mut String,
        res: &mut Dictionary,
    ) {
        let own = self.doc.get_object(id).and_then(Object::as_stream).ok();
        let own: Option<Vec<f32>> = own
            .and_then(|s| get(&self.doc, &s.dict, b"BBox")?.as_array().ok())
            .map(|a| {
                let num = |o: &Object| resolve(&self.doc, o).as_float().ok();
                a.iter().filter_map(num).collect()
            });
        let Some(&[a, b, c, d]) = own.as_deref() else {
            return;
        };
        let (x, y, w, h) = (a.min(c), b.min(d), (a - c).abs(), (b - d).abs());
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let s = (look.w / w).min(look.h / h);
        let (dx, dy) = (
            (look.w - w * s) / 2.0 - x * s,
            (look.h - h * s) / 2.0 - y * s,
        );
        let _ = writeln!(
            content,
            "q {} 0 0 {} {} {} cm /{} Do Q",
            n(s),
            n(s),
            n(dx),
            n(dy),
            String::from_utf8_lossy(NAME)
        );
        let mut x = Dictionary::new();
        x.set(NAME.to_vec(), Object::Reference(id));
        res.set("XObject", x);
    }
}
