//! Shapes, text boxes, groups and pictures beside the text of a `.doc` ([MS-DOC] §2.8.27
//! PlcfSpa, §2.9.253 Spa, §2.9.171 OfficeArtContent, §2.8.32 PlcftxbxTxt; [MS-ODRAW] §2.2.13
//! OfficeArtDgContainer) → `w:drawing` anchors (ECMA-376 Part 1, §20.4.2.3).
//!
//! A shape is a [`Shape`]; a group is the shape tree [`bo_model::diagram::group_name`] tells of.

use crate::bytes::{i32_at, slice, u16_at, u32_at};
use crate::doc::{fcl, Fib, Reader};
use crate::doc_lost::DocLost;
use crate::doc_pictures::{crop, rotation};
use crate::ppt::children;
use crate::ppt_draw::{fbse_picture, fill, line, DrawCtx, Env, PptFill, PptPicture, Props};
use crate::ppt_geom::{adjust, outline, preset_for, text_warp, wrap_points, PptPath, PptSeg};
use crate::ppt_text::Styles;
use bo_model::picture::PictureFormat;
use bo_model::shape_style::{
    LineArrow, LineFormat, ShapeGradient, ShapePicture, ShapeStop, ShapeStyle,
};
use bo_model::{
    Alignment, Anchor, AnchorFlags, Block, Color, Emu, Image, ObjectLabel, Paragraph, RunContent,
    Shape, ShapeArt, ShapeLine, TextAnchor, TextBoxLink, TextPath, Wrap, WrapText,
};
use bo_opc::xml::escape;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::ops::Range;
use std::sync::Arc;

const DGG: u16 = 0xF000;
const BSTORE: u16 = 0xF001;
const DG: u16 = 0xF002;
const SPGR: u16 = 0xF003;
const SP: u16 = 0xF004;
const FBSE: u16 = 0xF007;
const FSPGR: u16 = 0xF009;
const FSP: u16 = 0xF00A;
const FOPT: u16 = 0xF00B;
const CHILD_ANCHOR: u16 = 0xF00F;

/// EMU of a twip.
const TWIP: i64 = 635;
/// Most shapes and pictures of a document, and how deep groups nest.
const MAX_SHAPES: usize = 20_000;
const MAX_DEPTH: usize = 12;

const XMLNS: &str = concat!(
    r#"xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" "#,
    r#"xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram" "#,
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#
);

/// §2.9.253 Spa: where a shape stands.
#[derive(Debug, Clone, Copy)]
struct Spa {
    id: u32,
    /// Left, top, right, bottom in twips.
    rect: [i64; 4],
    flags: u16,
}

/// A record of a drawing: its place from the bottom, whether it is a group, and its data.
#[derive(Debug)]
struct Record {
    order: u32,
    group: bool,
    data: Vec<u8>,
}

/// The drawings of a document. Each shape and text is taken out as its anchor is met.
#[derive(Debug, Default)]
pub(crate) struct Drawings {
    pictures: Vec<Option<PptPicture>>,
    defaults: Props,
    shapes: HashMap<u32, Record>,
    /// The anchors by the position of their character.
    anchors: HashMap<usize, Spa>,
    /// The texts of the boxes by the shape each begins in.
    texts: HashMap<u32, Range<usize>>,
    groups: usize,
}

impl Drawings {
    pub(crate) fn parse(word: &[u8], table: &[u8], fib: &Fib) -> Drawings {
        let mut out = Drawings::default();
        let part = |i| fib.table_slice(table, i).unwrap_or_default();
        out.content(word, part(fcl::DGG_INFO));
        let c = &fib.ccp;
        let main = fib.ccp_text as usize;
        let headers = main + c.footnotes as usize;
        let boxes = headers + (c.headers as usize) + (c.comments as usize) + c.endnotes as usize;
        let parts = [
            (fcl::PLC_SPA_MOM, 0, fcl::PLCF_TXBX_TXT, boxes),
            (
                fcl::PLC_SPA_HDR,
                headers,
                fcl::PLCF_HDR_TXBX_TXT,
                boxes + c.boxes as usize,
            ),
        ];
        for (spa, from, txt, text_from) in parts {
            for (at, d) in plc(part(spa), 26) {
                let spa = || -> crate::Result<Spa> {
                    let mut rect = [0; 4];
                    for (k, v) in rect.iter_mut().enumerate() {
                        *v = i32_at(d, 4 + 4 * k)?.into();
                    }
                    Ok(Spa {
                        id: u32_at(d, 0)?,
                        rect,
                        flags: u16_at(d, 20)?,
                    })
                };
                if let Ok(spa) = spa() {
                    out.anchors.insert(from + at.start, spa);
                }
            }
            let texts: Vec<_> = plc(part(txt), 22).collect();
            // The last one is no text box.
            let real = texts.len().saturating_sub(1);
            for (at, d) in texts.into_iter().take(real) {
                // §2.9.106 FTXBXS: fReusable, lid
                if let (Ok(0), Ok(id)) = (u16_at(d, 8), u32_at(d, 14)) {
                    // The last mark only ends the text.
                    let end = at.end.saturating_sub(1).max(at.start);
                    out.texts.insert(id, text_from + at.start..text_from + end);
                }
            }
        }
        out
    }

    /// §2.9.171 OfficeArtContent
    fn content(&mut self, word: &[u8], d: &[u8]) {
        let Ok(head) = crate::ppt::header(d, 0) else {
            return;
        };
        let end = head.len.saturating_add(8).min(d.len());
        for (_, group) in children(&d[..end]).iter().filter(|(h, _)| h.typ == DGG) {
            for (h, body) in children(group) {
                match h.typ {
                    FOPT => self.defaults.read(&h, body),
                    BSTORE => {
                        for (h, d) in children(body).into_iter().take(MAX_SHAPES) {
                            // The pictures are in the WordDocument stream.
                            let picture = (h.typ == FBSE).then(|| fbse_picture(d, Some(word)));
                            self.pictures.push(picture.flatten());
                        }
                    }
                    _ => {}
                }
            }
        }
        // §2.9.172 OfficeArtWordDrawing: one byte, then the container.
        let mut at = end + 1;
        while let Ok(h) = crate::ppt::header(d, at) {
            let end = at.saturating_add(8).saturating_add(h.len).min(d.len());
            for (_, drawing) in children(&d[at..end]).iter().filter(|(h, _)| h.typ == DG) {
                for (_, all) in children(drawing).iter().filter(|(h, _)| h.typ == SPGR) {
                    self.top(all);
                }
            }
            at = end + 1;
        }
    }

    /// The shapes and groups of a drawing, the first being the drawing itself.
    fn top(&mut self, all: &[u8]) {
        for (h, body) in children(all).into_iter().skip(1) {
            let group = h.typ == SPGR;
            let first = if group {
                children(body).into_iter().next().map(|(_, d)| d)
            } else {
                (h.typ == SP).then_some(body)
            };
            let id = first.and_then(|d| {
                let of = children(d);
                let (_, d) = of.iter().find(|(h, _)| h.typ == FSP)?;
                u32_at(d, 0).ok()
            });
            let order = u32::try_from(self.shapes.len()).unwrap_or(u32::MAX);
            if let Some(id) = id.filter(|_| self.shapes.len() < MAX_SHAPES) {
                let data = body.to_vec();
                self.shapes.insert(id, Record { order, group, data });
            }
        }
    }

    /// The part number of the next group.
    fn group_name(&mut self) -> String {
        self.groups += 1;
        bo_model::diagram::group_name("/word", self.groups)
    }
}

/// The elements of a PLC with data of `size` bytes (§2.2.2), each with its characters.
fn plc(d: &[u8], size: usize) -> impl Iterator<Item = (Range<usize>, &[u8])> {
    let n = d.len().saturating_sub(4) / (4 + size);
    (0..n).filter_map(move |k| {
        let at = |k: usize| u32_at(d, 4 * k).ok().map(|v| v as usize);
        let data = slice(d, 4 * (n + 1) + size * k, size).ok()?;
        Some((at(k)?..at(k + 1)?, data))
    })
}

/// The records of one shape ([MS-ODRAW] §2.2.14 OfficeArtSpContainer).
#[derive(Debug, Default)]
struct Sp {
    /// MSOSPT
    kind: u16,
    id: u32,
    flags: u32,
    props: Props,
    /// Coordinates of the members of a group: left, top, right, bottom.
    inner: Option<[i64; 4]>,
    /// Its place in the group it is in.
    child: Option<[i64; 4]>,
}

fn rect(d: &[u8]) -> Option<[i64; 4]> {
    let mut out = [0; 4];
    for (k, v) in out.iter_mut().enumerate() {
        *v = i32_at(d, 4 * k).ok()?.into();
    }
    Some(out)
}

impl Sp {
    fn read(body: &[u8], defaults: &Props) -> Sp {
        let records = children(body);
        let kind = (records.iter().find(|(h, _)| h.typ == FSP)).map_or(0, |(h, _)| h.instance);
        let mut s = Sp {
            kind,
            // The defaults are those of drawn shapes, not of pictures.
            props: if kind == 75 {
                Props::default()
            } else {
                defaults.clone()
            },
            ..Sp::default()
        };
        for (h, d) in &records {
            match h.typ {
                FSP => {
                    s.id = u32_at(d, 0).unwrap_or(0);
                    s.flags = u32_at(d, 4).unwrap_or(0);
                }
                FOPT | 0xF121 | 0xF122 => s.props.read(h, d),
                FSPGR => s.inner = rect(d),
                CHILD_ANCHOR => s.child = rect(d),
                _ => {}
            }
        }
        s
    }

    fn is_line(&self) -> bool {
        matches!(self.kind, 20 | 32..=40)
    }

    /// §2.2.40 OfficeArtFSP fFlipH, fFlipV
    fn flips(&self) -> (bool, bool) {
        (self.flags & 0x40 != 0, self.flags & 0x80 != 0)
    }

    /// The place of a shape on its side is that of what is seen; the element has its own.
    fn upright(&self, [x, y, w, h]: [i64; 4]) -> [i64; 4] {
        let turned = rotation(&self.props) / 60_000;
        if (45..135).contains(&turned) || (225..315).contains(&turned) {
            let half = (w - h) / 2;
            [x.saturating_add(half), y.saturating_sub(half), h, w]
        } else {
            [x, y, w, h]
        }
    }
}

fn color(v: u32) -> Color {
    let [_, r, g, b] = v.to_be_bytes();
    Color { r, g, b }
}

impl Reader {
    /// What the U+0008 at `at` stands for.
    pub(crate) fn beside(&mut self, chars: &[(u16, u32)], at: usize) -> Option<RunContent> {
        let image = self.anchored(chars, at);
        if image.is_none() {
            self.unread.insert(DocLost::Shapes);
        }
        image.map(|i| RunContent::Image(Box::new(i)))
    }

    fn anchored(&mut self, chars: &[(u16, u32)], at: usize) -> Option<Image> {
        let spa = self.drawings.anchors.remove(&at)?;
        let record = self.drawings.shapes.remove(&spa.id)?;
        let [l, t, r, b] = spa.rect.map(|v| v * TWIP);
        let place = [l, t, (r - l).max(TWIP), (b - t).max(TWIP)];
        let (mut image, props, place) = if record.group {
            self.group(chars, &record.data, place)?
        } else {
            let s = Sp::read(&record.data, &self.drawings.defaults);
            let place = s.upright(place);
            let image = self.shape(chars, &s, (place[2], place[3]))?;
            (image, s.props, place)
        };
        // fPseudoInline of the Diagram Boolean Properties: it stands in the line.
        if props.flag(0x053F, 0) != Some(true) {
            image.anchor = Some(anchor(&spa, &props, place, record.order));
        }
        Some(image)
    }

    /// The shape of the records `sp` in the line of the text.
    pub(crate) fn inline_shape(&mut self, sp: &[u8], size: (i64, i64)) -> Option<Image> {
        let s = Sp::read(sp, &Props::default());
        self.shape(&[], &s, size)
    }

    fn shape(&mut self, chars: &[(u16, u32)], s: &Sp, size: (i64, i64)) -> Option<Image> {
        // fDeleted
        if s.flags & 0x08 != 0 {
            return None;
        }
        let p = &s.props;
        let mut image = Image {
            media: String::new(),
            width: Emu(size.0),
            height: Emu(size.1),
            anchor: None,
            crop: None,
            rotation: rotation(p),
            description: p.words(0x0381).unwrap_or_default(),
            shape: None,
            format: None,
            ole: None,
            label: label(p),
            src: None,
        };
        // [MS-ODRAW] §2.3.23.5 pib: the number of a picture.
        if let Some(n) = p.get(0x0104).filter(|n| *n > 0) {
            let picture = (self.drawings.pictures.get(n as usize - 1).cloned()).flatten()?;
            image.media = self.media(picture);
            image.crop = crop(p);
            let (flip_h, flip_v) = s.flips();
            if flip_h || flip_v {
                image.format = Some(Box::new(PictureFormat {
                    flip_h,
                    flip_v,
                    ..PictureFormat::default()
                }));
            }
            // fOleShape: an object of another program behind the picture
            if s.flags & 0x10 != 0 {
                let text = self.drawings.texts.remove(&s.id);
                match text.and_then(|at| self.shape_field(chars, at)) {
                    Some((code, id)) => self.show(&mut image, &code, id),
                    None => {
                        self.unread.insert(DocLost::Objects);
                    }
                }
            }
            return Some(image);
        }
        if s.kind == 75 {
            return None;
        }
        image.shape = Some(Box::new(self.look(chars, s, size)));
        Some(image)
    }

    /// What a shape that is no picture looks like, with its text.
    fn look(&mut self, chars: &[(u16, u32)], s: &Sp, size: (i64, i64)) -> Shape {
        let p = &s.props;
        #[allow(clippy::cast_precision_loss)]
        let (w, h) = (size.0 as f64, size.1 as f64);
        let word_art = text_path(s);
        let boxed = word_art.is_none();
        let (flip_h, flip_v) = s.flips();
        let side = |id: u16, or: i64| Emu(p.emu(id).unwrap_or(or));
        let mut style = ShapeStyle::default();
        let mut shape = Shape {
            preset: if word_art.is_some() || matches!(s.kind, 0 | 100 | 202) {
                "rect".into()
            } else {
                preset_for(s.kind).into()
            },
            adjust: (adjust(s.kind, p, w, h).into_iter())
                .map(|(n, v)| (n.to_owned(), v))
                .collect(),
            flip_h,
            flip_v,
            // dxTextLeft, dyTextTop, dxTextRight, dyTextBottom
            insets: [
                side(0x0081, 91_440),
                side(0x0082, 45_720),
                side(0x0083, 91_440),
                side(0x0084, 45_720),
            ],
            // §2.4.6 MSOANCHOR
            anchor: match p.get(0x0087).unwrap_or(0) {
                1 | 4 => TextAnchor::Center,
                2 | 5 | 7 | 9 => TextAnchor::Bottom,
                _ => TextAnchor::Top,
            },
            ..Shape::default()
        };
        style.cust_geom = outline(p, size.0, size.1).map(|paths| outline_xml(&paths, size));
        // §2.3.7.43 fFilled, §2.3.8.38 fLine
        if !s.is_line() && p.flag(0x01BF, 4).unwrap_or(true) {
            self.paint(p, &mut shape, &mut style);
        }
        // The line of WordArt is that of its letters.
        if boxed && p.flag(0x01FF, 3).unwrap_or(true) {
            let l = line(p, &[0; 8]);
            shape.line = Some(ShapeLine {
                width: Emu(l.width),
                color: color(l.color),
                dash: l.dash.map(str::to_owned),
            });
            style.line_alpha = Some(p.opacity(0x01C1)).filter(|a| *a < 100_000);
            let arrow = |a: Option<(&str, &str, &str)>| {
                a.map(|(kind, w, len)| LineArrow {
                    kind: kind.into(),
                    w: w.into(),
                    len: len.into(),
                })
            };
            let ends = LineFormat {
                head: arrow(l.start),
                tail: arrow(l.end),
                ..LineFormat::default()
            };
            style.line_format = Some(ends).filter(|l| !l.is_plain());
        }
        // §2.4.7 MSOTXFL
        style.vert = match p.get(0x0088).unwrap_or(0) {
            1 | 3 | 5 => Some("vert".into()),
            2 => Some("vert270".into()),
            _ => None,
        };
        // fFitShapeToText, WrapText
        style.auto_fit = p.flag(0x00BF, 1) == Some(true);
        style.no_wrap = p.get(0x0085) == Some(2);
        if let Some(text) = word_art {
            let opacity = u16::try_from(p.opacity(0x0182) / 100).unwrap_or(1000);
            style.fill_alpha = None;
            shape.art = Some(Box::new(ShapeArt {
                text: Some(text),
                opacity,
                // The names the program gives the watermarks it makes.
                watermark: (p.words(0x0380)).is_some_and(|n| n.contains("WaterMarkObject")),
                ..ShapeArt::default()
            }));
        }
        shape.style = Some(Box::new(style)).filter(|s| !s.is_empty());
        // lTxid: the number of the text, then that of the shape among those it goes on in.
        let text_id = p.get(0x0080).unwrap_or(0);
        if let Some(at) = self.drawings.texts.remove(&s.id) {
            if at.end <= chars.len() {
                shape.text = Some(self.story(chars, at));
            }
            // hspNext: the text goes on in another shape.
            if p.get(0x008A).is_some_and(|next| next > 0) {
                shape.text_link = Some(Box::new(link(text_id)));
            }
        } else if text_id & 0xFFFF != 0 {
            shape.text = Some(Vec::new());
            shape.text_link = Some(Box::new(link(text_id)));
        }
        shape
    }

    /// The fill of a shape.
    fn paint(&mut self, p: &Props, shape: &mut Shape, style: &mut ShapeStyle) {
        let ctx = DrawCtx {
            blips: (self.drawings.pictures.iter().enumerate())
                .map(|(i, p)| p.as_ref().map(|_| i))
                .collect(),
            ..DrawCtx::default()
        };
        let styles = Styles::default();
        let env = Env {
            ctx: &ctx,
            scheme: &[0; 8],
            styles: &styles,
            list: &[],
        };
        let alpha = p.opacity(0x0182);
        match fill(p, &env) {
            Some(PptFill::Solid(c, alpha)) => {
                shape.fill = Some(color(c));
                style.fill_alpha = Some(alpha).filter(|a| *a < 100_000);
            }
            Some(PptFill::Gradient {
                stops,
                angle,
                focus,
            }) => {
                shape.fill = stops.first().map(|s| color(s.1));
                style.gradient = Some(ShapeGradient {
                    kind: if angle.is_some() { "linear" } else { "rect" }.into(),
                    angle: angle.unwrap_or(0),
                    focus,
                    stops: (stops.into_iter())
                        .map(|(pos, color)| ShapeStop { pos, color, alpha })
                        .collect(),
                });
            }
            Some(PptFill::Picture(i, tile)) => {
                let picture = self.drawings.pictures.get(i).cloned().flatten();
                shape.fill = Some(Color::WHITE);
                style.picture = picture.map(|p| ShapePicture {
                    media: self.media(p),
                    tile,
                    scale: 100_000,
                    alpha,
                });
            }
            // The pattern is in a picture; its first colour stands for it.
            Some(PptFill::Pattern(_, fore, _)) => shape.fill = Some(color(fore)),
            None => {}
        }
    }

    /// A group: its shape tree, its properties and its place.
    fn group(
        &mut self,
        chars: &[(u16, u32)],
        body: &[u8],
        place: [i64; 4],
    ) -> Option<(Image, Props, [i64; 4])> {
        let own = Sp::read(children(body).first()?.1, &Props::default());
        let place = own.upright(place);
        let size = (place[2], place[3]);
        let mut n = 0;
        let inside = self.members(chars, body, &own, [0, 0, size.0, size.1], &mut n, 0);
        if inside.is_empty() {
            return None;
        }
        let (w, h) = size;
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><dsp:drawing {XMLNS}><dsp:spTree><dsp:nvGrpSpPr><dsp:cNvPr id="0" name=""/><dsp:cNvGrpSpPr/></dsp:nvGrpSpPr><dsp:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{w}" cy="{h}"/><a:chOff x="0" y="0"/><a:chExt cx="{w}" cy="{h}"/></a:xfrm></dsp:grpSpPr>{inside}</dsp:spTree></dsp:drawing>"#
        );
        let media = self.drawings.group_name();
        self.pictures
            .insert(media.clone(), Arc::new(xml.into_bytes()));
        let p = own.props;
        let image = Image {
            media,
            width: Emu(w),
            height: Emu(h),
            anchor: None,
            crop: None,
            rotation: rotation(&p),
            description: p.words(0x0381).unwrap_or_default(),
            shape: None,
            format: None,
            ole: None,
            label: label(&p),
            src: None,
        };
        Some((image, p, place))
    }

    /// The members of the group `own` standing at `to` (left, top, width, height).
    fn members(
        &mut self,
        chars: &[(u16, u32)],
        body: &[u8],
        own: &Sp,
        to: [i64; 4],
        n: &mut usize,
        depth: usize,
    ) -> String {
        let from = own.inner.unwrap_or([0, 0, to[2], to[3]]);
        let mut out = String::new();
        for (h, body) in children(body).into_iter().skip(1) {
            *n += 1;
            let xml = match h.typ {
                SP => {
                    let s = Sp::read(body, &self.drawings.defaults);
                    let at = s.upright(within(s.child.unwrap_or(from), from, to));
                    self.member(chars, &s, at, *n)
                }
                SPGR if depth < MAX_DEPTH => self
                    .nested(chars, body, (from, to), n, depth)
                    .filter(|x| !x.is_empty()),
                _ => None,
            };
            match xml {
                Some(xml) => out.push_str(&xml),
                None => {
                    self.unread.insert(DocLost::Shapes);
                }
            }
        }
        out
    }

    /// A group within a group.
    fn nested(
        &mut self,
        chars: &[(u16, u32)],
        body: &[u8],
        (from, to): ([i64; 4], [i64; 4]),
        n: &mut usize,
        depth: usize,
    ) -> Option<String> {
        let own = Sp::read(children(body).first()?.1, &Props::default());
        let [x, y, w, h] = own.upright(within(own.child.unwrap_or(from), from, to));
        let id = *n;
        let inside = self.members(chars, body, &own, [x, y, w, h], n, depth + 1);
        let xfrm = turned(&own);
        let (name, more) = (name(&own.props), descr(&own.props));
        Some(format!(
            r#"<dsp:grpSp><dsp:nvGrpSpPr><dsp:cNvPr id="{id}" name="{name}"{more}/><dsp:cNvGrpSpPr/></dsp:nvGrpSpPr><dsp:grpSpPr><a:xfrm{xfrm}><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/><a:chOff x="{x}" y="{y}"/><a:chExt cx="{w}" cy="{h}"/></a:xfrm></dsp:grpSpPr>{inside}</dsp:grpSp>"#
        ))
    }

    /// A shape or picture of a group.
    fn member(
        &mut self,
        chars: &[(u16, u32)],
        s: &Sp,
        [x, y, w, h]: [i64; 4],
        id: usize,
    ) -> Option<String> {
        let image = self.shape(chars, s, (w, h))?;
        let (name, more) = (name(&s.props), descr(&s.props));
        let xfrm = format!(
            r#"<a:xfrm{}><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm>"#,
            turned(s)
        );
        // A picture of a group has no object behind it.
        if image.ole.is_some() {
            self.unread.insert(DocLost::Objects);
        }
        let Some(shape) = image.shape else {
            let crop = image.crop.map_or_else(String::new, |[l, t, r, b]| {
                format!(r#"<a:srcRect l="{l}" t="{t}" r="{r}" b="{b}"/>"#)
            });
            return Some(format!(
                r#"<dsp:pic><dsp:nvPicPr><dsp:cNvPr id="{id}" name="{name}"{more}/><dsp:cNvPicPr/></dsp:nvPicPr><dsp:blipFill><a:blip r:embed="{}"/>{crop}<a:stretch><a:fillRect/></a:stretch></dsp:blipFill><dsp:spPr>{xfrm}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></dsp:spPr></dsp:pic>"#,
                escape(&image.media)
            ));
        };
        let text = shape.text.as_deref().map(|b| text_body(b, &shape));
        Some(format!(
            r#"<dsp:sp modelId="{id}"><dsp:nvSpPr><dsp:cNvPr id="{id}" name="{name}"{more}/><dsp:cNvSpPr/></dsp:nvSpPr><dsp:spPr>{xfrm}{}</dsp:spPr>{}</dsp:sp>"#,
            look_xml(&shape),
            text.unwrap_or_default()
        ))
    }
}

/// `at` of a group whose members have the coordinates `from`, in the box `to` (left, top,
/// width, height) of the frame.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn within(at: [i64; 4], from: [i64; 4], to: [i64; 4]) -> [i64; 4] {
    let axis = |a: i64, b: i64, lo: i64, hi: i64, start: i64, size: i64| {
        let scale = size as f64 / (hi - lo).max(1) as f64;
        let on = |v: i64| ((v - lo) as f64 * scale).round() as i64;
        (
            start.saturating_add(on(a)),
            on(b).saturating_sub(on(a)).max(0),
        )
    };
    let (x, w) = axis(at[0], at[2], from[0], from[2], to[0], to[2]);
    let (y, h) = axis(at[1], at[3], from[1], from[3], to[1], to[3]);
    [x, y, w, h]
}

fn link(id: u32) -> TextBoxLink {
    let [seq_lo, seq_hi, id_lo, id_hi] = id.to_le_bytes();
    TextBoxLink {
        id: u16::from_le_bytes([id_lo, id_hi]),
        seq: u16::from_le_bytes([seq_lo, seq_hi]),
    }
}

/// Group Shape Boolean Properties §2.3.4.44: fHidden, and the name.
fn label(p: &Props) -> Option<Box<ObjectLabel>> {
    let hidden = p.flag(0x03BF, 1) == Some(true);
    ObjectLabel::read(&p.words(0x0380).unwrap_or_default(), hidden)
}

fn name(p: &Props) -> String {
    escape(&p.words(0x0380).unwrap_or_default())
}

fn descr(p: &Props) -> String {
    (p.words(0x0381)).map_or_else(String::new, |d| format!(r#" descr="{}""#, escape(&d)))
}

/// ECMA-376 Part 1, §20.1.7.6 xfrm: rotation and flips.
fn turned(s: &Sp) -> String {
    let mut out = String::new();
    let rot = rotation(&s.props);
    if rot != 0 {
        let _ = write!(out, r#" rot="{rot}""#);
    }
    let (h, v) = s.flips();
    for (on, name) in [(h, "flipH"), (v, "flipV")] {
        if on {
            let _ = write!(out, r#" {name}="1""#);
        }
    }
    out
}

/// §2.3.22 Geometry Text: the text of WordArt.
fn text_path(s: &Sp) -> Option<TextPath> {
    let p = &s.props;
    // fGtext
    let on = p.flag(0x00FF, 14).unwrap_or(text_warp(s.kind).is_some());
    let text = p.words(0x00C0).filter(|_| on)?;
    Some(TextPath {
        text,
        font: p.words(0x00C5).unwrap_or_default(),
        bold: p.flag(0x00FF, 5) == Some(true),
        italic: p.flag(0x00FF, 4) == Some(true),
        trim: false,
    })
}

/// Where the shape stands, §20.4.2.3 anchor.
fn anchor(spa: &Spa, p: &Props, [x, y, ..]: [i64; 4], order: u32) -> Anchor {
    let wrap = match spa.flags >> 5 & 15 {
        1 => Wrap::TopAndBottom,
        3 => Wrap::None,
        4 => Wrap::Tight,
        5 => Wrap::Through,
        _ => Wrap::Square,
    };
    let pick = |id: u16, names: &[&str]| {
        let at = p.get(id)? as usize;
        names.get(at).map(|n| (*n).to_owned())
    };
    let relative = |id: u16, names: [&str; 4], own: u16| {
        let own = names[usize::from(own).min(2)].to_owned();
        pick(id, &names).unwrap_or(own)
    };
    let [bx, by] = [spa.flags >> 1 & 3, spa.flags >> 3 & 3];
    // MSOPH and MSOPV, §2.4.10 and §2.4.12: 0 is a distance.
    let align = |id: u16, names: &[&str]| pick(id, names).filter(|n| !n.is_empty());
    let gap = |id: u16, or: i64| Emu(p.emu(id).unwrap_or(or).max(0));
    let points = p.complex(0x0383).map(wrap_points).unwrap_or_default();
    let polygon = (!points.is_empty()).then(|| {
        points.iter().fold(
            [i64::MAX, i64::MAX, i64::MIN, i64::MIN],
            |[l, t, r, b], &(x, y)| [l.min(x), t.min(y), r.max(x), b.max(y)],
        )
    });
    let tight = matches!(wrap, Wrap::Tight | Wrap::Through);
    Anchor {
        h_relative: relative(0x0390, ["margin", "page", "column", "character"], bx),
        v_relative: relative(0x0392, ["margin", "page", "paragraph", "line"], by),
        x: Emu(x),
        y: Emu(y),
        behind: wrap == Wrap::None && spa.flags & 0x4000 != 0,
        wrap,
        wrap_text: match spa.flags >> 9 & 15 {
            1 => WrapText::Left,
            2 => WrapText::Right,
            3 => WrapText::Largest,
            _ => WrapText::BothSides,
        },
        // dyWrapDistTop, dyWrapDistBottom, dxWrapDistLeft, dxWrapDistRight
        dist: [
            gap(0x0385, 0),
            gap(0x0387, 0),
            gap(0x0384, 114_300),
            gap(0x0386, 114_300),
        ],
        polygon: polygon.filter(|_| tight),
        polygon_points: if tight { points } else { Vec::new() },
        h_align: align(
            0x038F,
            &["", "left", "center", "right", "inside", "outside"],
        ),
        v_align: align(
            0x0391,
            &["", "top", "center", "bottom", "inside", "outside"],
        ),
        // As the program numbers them, from 0x0F000000 on.
        relative_height: 251_658_240 + 1024 * order.min(1 << 20),
        flags: AnchorFlags {
            locked: spa.flags & 0x8000 != 0,
            no_overlap: p.flag(0x03BF, 9) == Some(false),
            out_of_cell: p.flag(0x03BF, 15) == Some(false),
        },
        ..Anchor::default()
    }
}

/// §20.1.9.8 custGeom of the outline of a shape of `w` × `h` EMU.
fn outline_xml(paths: &[PptPath], (w, h): (i64, i64)) -> String {
    let mut out = String::from(
        r#"<a:custGeom xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst>"#,
    );
    for p in paths {
        let _ = write!(out, r#"<a:path w="{w}" h="{h}""#);
        if p.no_fill {
            out.push_str(r#" fill="none""#);
        }
        if p.no_line {
            out.push_str(r#" stroke="0""#);
        }
        out.push('>');
        let pt = |x: i64, y: i64| format!(r#"<a:pt x="{x}" y="{y}"/>"#);
        for s in &p.segs {
            let _ = match *s {
                PptSeg::Move(x, y) => write!(out, "<a:moveTo>{}</a:moveTo>", pt(x, y)),
                PptSeg::Line(x, y) => write!(out, "<a:lnTo>{}</a:lnTo>", pt(x, y)),
                PptSeg::Curve([a, b, c, d, x, y]) => write!(
                    out,
                    "<a:cubicBezTo>{}{}{}</a:cubicBezTo>",
                    pt(a, b),
                    pt(c, d),
                    pt(x, y)
                ),
                PptSeg::Close => write!(out, "<a:close/>"),
            };
        }
        out.push_str("</a:path>");
    }
    out.push_str("</a:pathLst></a:custGeom>");
    out
}

/// Geometry, fill and line of a member of a group (§20.1.2.2.35 spPr after its xfrm).
fn look_xml(s: &Shape) -> String {
    let style = s.style.as_deref();
    let rgb = |c: Color, alpha: Option<i32>| {
        let alpha = alpha.map_or_else(String::new, |a| format!(r#"<a:alpha val="{a}"/>"#));
        format!(r#"<a:srgbClr val="{}">{alpha}</a:srgbClr>"#, c.to_hex())
    };
    let mut out = (style.and_then(|s| s.cust_geom.clone())).unwrap_or_else(|| {
        let mut av = String::new();
        for (n, v) in &s.adjust {
            let _ = write!(av, r#"<a:gd name="{n}" fmla="val {v}"/>"#);
        }
        let preset = &s.preset;
        format!(r#"<a:prstGeom prst="{preset}"><a:avLst>{av}</a:avLst></a:prstGeom>"#)
    });
    if let Some(p) = style.and_then(|s| s.picture.as_ref()) {
        let how = if p.tile {
            r#"<a:tile tx="0" ty="0" sx="100000" sy="100000" flip="none" algn="tl"/>"#
        } else {
            "<a:stretch><a:fillRect/></a:stretch>"
        };
        let part = escape(&p.media);
        let _ = write!(
            out,
            r#"<a:blipFill><a:blip r:embed="{part}"/>{how}</a:blipFill>"#
        );
    } else if let Some(g) = style.and_then(|s| s.gradient.as_ref()) {
        out.push_str("<a:gradFill><a:gsLst>");
        for s in &g.stops {
            let alpha = Some(s.alpha).filter(|a| *a < 100_000);
            let _ = write!(
                out,
                r#"<a:gs pos="{}">{}</a:gs>"#,
                s.pos,
                rgb(color(s.color), alpha)
            );
        }
        out.push_str("</a:gsLst>");
        if g.kind == "linear" {
            let _ = write!(out, r#"<a:lin ang="{}" scaled="0"/>"#, g.angle);
        } else {
            let [l, t, r, b] = g.focus;
            let _ = write!(
                out,
                r#"<a:path path="{}"><a:fillToRect l="{l}" t="{t}" r="{r}" b="{b}"/></a:path>"#,
                g.kind
            );
        }
        out.push_str("</a:gradFill>");
    } else if let Some(c) = s.fill {
        let c = rgb(c, style.and_then(|s| s.fill_alpha));
        let _ = write!(out, "<a:solidFill>{c}</a:solidFill>");
    } else {
        out.push_str("<a:noFill/>");
    }
    let Some(l) = &s.line else {
        out.push_str("<a:ln><a:noFill/></a:ln>");
        return out;
    };
    let c = rgb(l.color, style.and_then(|s| s.line_alpha));
    let _ = write!(
        out,
        r#"<a:ln w="{}"><a:solidFill>{c}</a:solidFill>"#,
        l.width.0
    );
    if let Some(d) = &l.dash {
        let _ = write!(out, r#"<a:prstDash val="{d}"/>"#);
    }
    let ends = style.and_then(|s| s.line_format.as_ref());
    for (name, end) in [
        ("headEnd", ends.and_then(|e| e.head.as_ref())),
        ("tailEnd", ends.and_then(|e| e.tail.as_ref())),
    ] {
        if let Some(a) = end {
            let _ = write!(
                out,
                r#"<a:{name} type="{}" w="{}" len="{}"/>"#,
                a.kind, a.w, a.len
            );
        }
    }
    out.push_str("</a:ln>");
    out
}

/// The text of a member of a group as a DrawingML text body (§21.1.2).
fn text_body(blocks: &[Block], s: &Shape) -> String {
    let anchor = match s.anchor {
        TextAnchor::Top => "t",
        TextAnchor::Center => "ctr",
        TextAnchor::Bottom => "b",
    };
    let [l, t, r, b] = s.insets.map(|e| e.0);
    let vert = (s.style.as_deref().and_then(|s| s.vert.as_deref())).unwrap_or("horz");
    let mut out = format!(
        r#"<dsp:txBody><a:bodyPr vert="{vert}" wrap="square" lIns="{l}" tIns="{t}" rIns="{r}" bIns="{b}" anchor="{anchor}"/><a:lstStyle/>"#
    );
    let mut any = false;
    paragraphs(blocks, &mut |p| {
        any = true;
        text_paragraph(&mut out, p);
    });
    if !any {
        out.push_str("<a:p/>");
    }
    out.push_str("</dsp:txBody>");
    out
}

/// The paragraphs, those of tables too: a text body has no table.
fn paragraphs(blocks: &[Block], each: &mut dyn FnMut(&Paragraph)) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => each(p),
            Block::Table(t) => {
                for c in t.rows.iter().flat_map(|r| &r.cells) {
                    paragraphs(&c.blocks, each);
                }
            }
            Block::Opaque(_) => {}
        }
    }
}

fn text_paragraph(out: &mut String, p: &Paragraph) {
    let side = match p.props.align {
        Some(Alignment::Center) => "ctr",
        Some(Alignment::Right) => "r",
        Some(Alignment::Justify | Alignment::Distribute) => "just",
        _ => "l",
    };
    let _ = write!(out, r#"<a:p><a:pPr algn="{side}"/>"#);
    for r in &p.runs {
        let mut look = String::new();
        if let Some(s) = r.props.size {
            let _ = write!(look, r#" sz="{}""#, s.0 * 50);
        }
        for (on, name) in [(r.props.bold, "b"), (r.props.italic, "i")] {
            if on == Some(true) {
                let _ = write!(look, r#" {name}="1""#);
            }
        }
        look.push('>');
        if let Some(c) = r.props.color {
            let c = c.to_hex();
            let _ = write!(look, r#"<a:solidFill><a:srgbClr val="{c}"/></a:solidFill>"#);
        }
        if let Some(f) = &r.props.font {
            let _ = write!(look, r#"<a:latin typeface="{}"/>"#, escape(f));
        }
        for c in &r.content {
            let _ = match c {
                RunContent::Text(t) => write!(
                    out,
                    "<a:r><a:rPr{look}</a:rPr><a:t>{}</a:t></a:r>",
                    escape(t)
                ),
                RunContent::Tab => write!(out, "<a:r><a:rPr{look}</a:rPr><a:t>\t</a:t></a:r>"),
                RunContent::LineBreak => write!(out, "<a:br/>"),
                _ => Ok(()),
            };
        }
    }
    out.push_str("</a:p>");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_member_of_a_group_is_put_into_its_frame() {
        let at = within([10, 0, 30, 50], [0, 0, 100, 100], [500, 1000, 2000, 1000]);
        assert_eq!(at, [700, 1000, 400, 500]);
        // A group without size.
        assert_eq!(within([0, 0, 0, 0], [0; 4], [0; 4]), [0; 4]);
    }

    #[test]
    fn a_shape_on_its_side_has_its_own_size() {
        let mut s = Sp::default();
        s.props.set(0x0004, 90 << 16);
        assert_eq!(s.upright([0, 0, 100, 300]), [-100, 100, 300, 100]);
        s.props.set(0x0004, 30 << 16);
        assert_eq!(s.upright([0, 0, 100, 300]), [0, 0, 100, 300]);
    }
}
