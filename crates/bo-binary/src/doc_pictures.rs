//! Pictures in the line of a `.doc` ([MS-DOC] §2.9.193 PICFAndOfficeArtData, §2.9.192 PICF,
//! §2.9.194 PICMID; [MS-ODRAW] §2.2.15 OfficeArtInlineSpContainer).

use crate::bytes::{i16_at, i32_at, slice, u16_at, u32_at};
use crate::doc::Reader;
use crate::doc_format::Chp;
use crate::doc_lost::DocLost;
use crate::ppt::children;
use crate::ppt_draw::{blip_picture, fbse_picture, PptPicture, Props};
use crate::turn::turn;
use bo_model::picture::PictureFormat;
use bo_model::{Emu, Image, RunContent};
use std::sync::Arc;

/// Size of a PICF.
const PICF: usize = 68;

/// The parts of a shape that make a picture of it.
#[derive(Debug, Default)]
pub(crate) struct Art {
    pub props: Props,
    pub picture: Option<PptPicture>,
    /// §2.2.40 OfficeArtFSP
    pub flags: u32,
    /// The records of the shape.
    pub shape: Vec<u8>,
}

/// The first shape and picture among the records `d`.
fn art(d: &[u8]) -> Art {
    let mut out = Art::default();
    for (h, body) in children(d) {
        match h.typ {
            // OfficeArtSpContainer §2.2.14: its OfficeArtFOPT and the further tables
            0xF004 => {
                out.shape = body.to_vec();
                for (h, body) in children(body) {
                    match h.typ {
                        0xF00A => out.flags = u32_at(body, 4).unwrap_or(0),
                        0xF00B | 0xF121 | 0xF122 => out.props.read(&h, body),
                        _ => {}
                    }
                }
            }
            // OfficeArtFBSE §2.2.32, or the picture itself
            0xF007 if out.picture.is_none() => out.picture = fbse_picture(body, None),
            0xF018..=0xF117 if out.picture.is_none() => {
                let head = [
                    (h.instance << 4 | u16::from(h.ver)).to_le_bytes(),
                    h.typ.to_le_bytes(),
                ];
                let len = u32::try_from(body.len()).unwrap_or(0).to_le_bytes();
                let rec = [&head.concat(), &len[..], body].concat();
                out.picture = blip_picture(&rec);
            }
            _ => {}
        }
    }
    out
}

impl Reader {
    /// A media part for `p`: its name.
    pub(crate) fn media(&mut self, p: PptPicture) -> String {
        let data = Arc::new(p.data);
        if let Some((name, _)) = self.pictures.iter().find(|(_, d)| **d == data) {
            return name.clone();
        }
        let name = format!("/word/media/image{}.{}", self.pictures.len() + 1, p.ext);
        self.pictures.insert(name.clone(), data);
        name
    }

    /// The picture the character with `chp` stands for.
    pub(crate) fn picture(&mut self, chp: &Chp) -> Option<RunContent> {
        // sprmCFData: data of a field, not a picture.
        let at = chp.place.filter(|_| !chp.data)? as usize;
        let image = self.inline_picture(at);
        if image.is_none() {
            self.unread.insert(DocLost::Pictures);
        }
        image.map(|i| RunContent::Image(Box::new(i)))
    }

    fn inline_picture(&mut self, at: usize) -> Option<Image> {
        let size = usize::try_from(i32_at(&self.data, at).ok()?).ok()?;
        let d = slice(&self.data, at, size).ok()?;
        let mut from = usize::from(u16_at(d, 4).ok()?).max(PICF);
        // MM_SHAPEFILE: the name of the file comes first.
        if u16_at(d, 6).ok()? == 0x66 {
            from += 1 + usize::from(*d.get(from)?);
        }
        let art = art(d.get(from..)?);
        let picture = art.picture;
        // PICMID: the size in twips and its scale in tenths of a percent.
        let side = |goal: usize, scale: usize| -> Option<Emu> {
            let goal = i64::from(i16_at(d, goal).ok()?).max(1);
            let scale = i64::from(u16_at(d, scale).ok()?);
            Some(Emu((goal * scale * 635 / 1000).max(635)))
        };
        let (width, height) = (side(28, 32)?, side(30, 34)?);
        let Some(picture) = picture else {
            return self.inline_shape(&art.shape, (width.0, height.0));
        };
        let p = art.props;
        Some(Image {
            media: self.media(picture),
            width,
            height,
            anchor: None,
            crop: crop(&p),
            rotation: turn(&p, art.flags).angle(),
            description: p.words(0x0381).unwrap_or_default(),
            shape: None,
            format: mirrored(art.flags),
            ole: None,
            label: bo_model::ObjectLabel::read(&p.words(0x0380).unwrap_or_default(), false),
            src: None,
        })
    }
}

/// The format of a picture with the `flags` of its OfficeArtFSP: fFlipH, fFlipV.
pub(crate) fn mirrored(flags: u32) -> Option<Box<PictureFormat>> {
    let (flip_h, flip_v) = (flags & 0x40 != 0, flags & 0x80 != 0);
    (flip_h || flip_v).then(|| {
        Box::new(PictureFormat {
            flip_h,
            flip_v,
            ..PictureFormat::default()
        })
    })
}

/// [MS-ODRAW] §2.3.23.1 cropFromTop … cropFromRight: shares of the picture.
pub(crate) fn crop(p: &Props) -> Option<[i32; 4]> {
    let edges = [0x0102, 0x0100, 0x0103, 0x0101].map(|id| {
        let v = p.get(id).map_or(0, |v| i64::from(v.cast_signed()));
        i32::try_from(v * 100_000 / 65_536).unwrap_or(0)
    });
    (edges != [0; 4]).then_some(edges)
}
