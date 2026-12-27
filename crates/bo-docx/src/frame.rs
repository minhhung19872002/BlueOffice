//! What the frame of a drawing (ECMA-376 Part 1, §20.4.2.8 inline / §20.4.2.3 anchor) says of
//! itself in its source XML, apart from what is nested in it: a picture has locks and a size of
//! its own, and so have the objects on a canvas. The writer compares it with the model.

use bo_model::Emu;
use bo_opc::xml::{attr, XmlReader};
use quick_xml::events::{BytesStart, Event};

/// Lock and size of a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Frame {
    /// `noChangeAspect` of its §20.1.2.2.19 graphicFrameLocks.
    pub lock_aspect: Option<bool>,
    /// Its §20.4.2.7 extent.
    pub size: (Emu, Emu),
}

/// `noChangeAspect` of a §20.1.2.2.19 graphicFrameLocks element.
pub(crate) fn lock_aspect(e: &BytesStart<'_>) -> Option<bool> {
    attr(e, b"noChangeAspect").map(|v| matches!(v.as_str(), "1" | "true"))
}

/// Fingerprint of what the frame of a picture says beside its size: another place or link is
/// written again.
pub(crate) fn fingerprint(img: &bo_model::Image) -> u64 {
    match img.link() {
        None => bo_model::fingerprint(&img.anchor),
        link => bo_model::fingerprint(&(&img.anchor, link)),
    }
}

/// A side of an extent, as the reader takes it.
fn side(e: &BytesStart<'_>, name: &[u8]) -> Emu {
    let v = attr(e, name).and_then(|v| v.trim().parse::<f64>().ok());
    Emu(v.map_or(0, |v| v as i64))
}

/// The frame in `xml`, a `w:drawing` or an `mc:AlternateContent` (ECMA-376 Part 3, §10.2.1)
/// around drawings: then the first one of all (`in_choice`), or else of its fallback if that has
/// one.
pub(crate) fn read(xml: &str, in_choice: bool) -> Option<Frame> {
    let mut r = XmlReader::new(xml.as_bytes(), "drawing");
    let mut wanted = in_choice || !xml.contains("AlternateContent");
    let mut out: Option<Frame> = None;
    loop {
        let e = match r.read().ok()? {
            Event::Start(e) | Event::Empty(e) => e,
            Event::Eof if out.is_none() && !in_choice => return read(xml, true),
            Event::Eof => return out,
            _ => continue,
        };
        match e.local_name().into_inner().as_bytes() {
            b"Fallback" => wanted = true,
            b"drawing" if wanted => {
                out = Some(Frame {
                    lock_aspect: None,
                    size: (Emu(0), Emu(0)),
                });
            }
            b"extent" => {
                if let Some(f) = out.as_mut() {
                    f.size = (side(&e, b"cx"), side(&e, b"cy"));
                }
            }
            b"graphicFrameLocks" => {
                if let Some(f) = out.as_mut() {
                    f.lock_aspect = lock_aspect(&e);
                }
            }
            // The object itself: the frame has said everything.
            b"graphicData" if out.is_some() => return out,
            _ => {}
        }
    }
}
