//! Pictures, shapes and charts on the sheets of a `.xls`: [MS-XLS] §2.4.170 MsoDrawing,
//! §2.4.181 Obj and §2.4.329 TxO around the records of [MS-ODRAW].
//!
//! An object becomes the DrawingML element an `.xlsx` has for it (ECMA-376 Part 1, §20.5). When
//! the file has that element itself (`metroBlob`, [MS-ODRAW] §2.3.2.12: a package beside the
//! older properties), it is taken as it is; else it is written from the properties.

use crate::bytes::{i32_at, slice, u16_at, u32_at, utf16};
use crate::ppt::{children, Hdr};
use crate::ppt_geom::preset_for;
use crate::sheet::Lost;
use crate::xls::{records, CONTINUE, EOF, OBJ};
use crate::xls_formula::FormulaCtx;
use crate::xls_look::Look;
use bo_model::sheet::{Chart, SheetColor, TextRun};
use bo_opc::xml::escape;
use bo_opc::{Limits, Package};
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

/// Records of drawings ([MS-ODRAW] §2.2).
const OA_DGG: u16 = 0xF000;
const OA_BSTORE: u16 = 0xF001;
const OA_DG: u16 = 0xF002;
const OA_SPGR: u16 = 0xF003;
const OA_SP: u16 = 0xF004;
const OA_FBSE: u16 = 0xF007;
const OA_FSPGR: u16 = 0xF009;
const OA_FSP: u16 = 0xF00A;
const OA_FOPT: u16 = 0xF00B;
const OA_CHILD_ANCHOR: u16 = 0xF00F;
const OA_CLIENT_ANCHOR: u16 = 0xF010;
const OA_CLIENT_DATA: u16 = 0xF011;
const OA_TERTIARY_FOPT: u16 = 0xF122;

/// Most shapes of a workbook, how deep groups nest, points of one outline.
const MAX_SHAPES: usize = 20_000;
const MAX_DEPTH: usize = 12;
const MAX_POINTS: usize = 20_000;
/// Most bytes of the drawings of one workbook.
const MAX_BYTES: usize = 256 << 20;

/// An object of a sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    /// Cells of the corners: left column, offset (1024ths of it), top row, offset (256ths of
    /// it), then the same for right and bottom.
    pub anchor: [u16; 8],
    /// Stays where it is when cells move.
    pub keeps_place: bool,
    /// Keeps its size when cells change theirs.
    pub keeps_size: bool,
    /// Turned on its side: its own width is the height of what is seen.
    pub on_its_side: bool,
    /// What it is.
    pub object: Object,
}

/// Place and size of an element right on a sheet, until its anchor is known in EMU.
const OPEN_SIZE: &str = r#"<a:off x="0" y="0"/><a:ext/>"#;

impl Drawn {
    /// The element with the size (EMU) its anchor gives it.
    pub fn sized(&self, xml: &str, (w, h): (i64, i64)) -> String {
        let (w, h) = if self.on_its_side { (h, w) } else { (w, h) };
        let size = format!(r#"<a:off x="0" y="0"/><a:ext cx="{w}" cy="{h}"/>"#);
        xml.replacen(OPEN_SIZE, &size, 1)
    }
}

/// What an object of a sheet is.
#[derive(Debug, Clone, PartialEq)]
pub enum Object {
    /// A shape, a picture or a group of them: its element. Pictures name their part
    /// (`r:embed="/xl/media/…"`), one of [`crate::Workbook::images`].
    Element(String),
    /// A chart.
    Chart(Box<Chart>),
    /// A form control, without its anchor.
    Control(Box<bo_model::sheet::FormControl>),
}

/// Pictures of the workbook, by their number in the file, and what shapes have when they do
/// not say (both from MsoDrawingGroup).
#[derive(Debug, Default)]
pub(crate) struct Gallery {
    /// Part name of each picture; `None` for a kind that is not kept.
    names: Vec<Option<String>>,
    pub images: Vec<(String, Vec<u8>)>,
    defaults: Props,
    /// Shapes and bytes still allowed.
    shapes: usize,
    bytes: usize,
}

/// Properties of a shape ([MS-ODRAW] §2.3): the values, and the data of those with more.
#[derive(Debug, Default, Clone)]
struct Props {
    values: HashMap<u16, u32>,
    data: HashMap<u16, Vec<u8>>,
}

impl Props {
    /// OfficeArtRGFOPTE: ids and values, then the data of the complex ones in their order.
    fn read(&mut self, h: &Hdr, body: &[u8]) {
        let count = usize::from(h.instance);
        let mut at = count * 6;
        for k in 0..count {
            let (Ok(id), Ok(v)) = (u16_at(body, k * 6), u32_at(body, k * 6 + 2)) else {
                break;
            };
            if id & 0x8000 == 0 {
                self.values.insert(id & 0x3FFF, v);
                continue;
            }
            let Ok(data) = slice(body, at, v as usize) else {
                break;
            };
            self.data.insert(id & 0x3FFF, data.to_vec());
            at += data.len();
        }
    }

    fn get(&self, id: u16) -> Option<u32> {
        self.values.get(&id).copied()
    }

    fn signed(&self, id: u16) -> Option<i64> {
        self.get(id).map(|v| i64::from(v.cast_signed()))
    }

    /// A switch among the booleans at the end of a set: `bit`, when the file says it counts.
    fn on(&self, id: u16, bit: u32, usual: bool) -> bool {
        match self.get(id) {
            Some(v) if v & (1 << (bit + 16)) != 0 => v & (1 << bit) != 0,
            _ => usual,
        }
    }

    fn text(&self, id: u16) -> Option<String> {
        let t = utf16(self.data.get(&id)?);
        let t = t.trim_end_matches('\0').to_owned();
        (!t.is_empty()).then_some(t)
    }
}

/// MsoDrawingGroup: `data` is that of all its records.
pub(crate) fn gallery(data: &[u8]) -> Gallery {
    let mut out = Gallery {
        shapes: MAX_SHAPES,
        bytes: MAX_BYTES,
        ..Gallery::default()
    };
    for (h, group) in children(data) {
        if h.typ != OA_DGG {
            continue;
        }
        for (h, body) in children(group) {
            match h.typ {
                OA_FOPT => out.defaults.read(&h, body),
                OA_BSTORE => {
                    for (h, entry) in children(body).into_iter().take(MAX_SHAPES) {
                        let image = (h.typ == OA_FBSE).then(|| crate::blip::picture(entry));
                        let image = image.flatten().filter(|i| i.data.len() <= out.bytes);
                        let name = image.map(|i| {
                            out.bytes -= i.data.len();
                            let n = out.images.len() + 1;
                            let name = format!("/xl/media/image{n}.{}", i.ext);
                            out.images.push((name.clone(), i.data));
                            name
                        });
                        out.names.push(name);
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// Obj, with the text or the chart after it.
#[derive(Debug, Default)]
struct Obj {
    /// FtCmo `ot`.
    kind: u16,
    /// The whole record, for a control.
    record: Vec<u8>,
    text: Vec<TextRun>,
    /// TxO: flags and rotation.
    text_flags: u16,
    text_turn: u16,
    /// Where its chart begins.
    chart: Option<usize>,
}

/// The drawing records of the sheet at `pos` in one piece, and its objects in their order.
fn collect(stream: &[u8], pos: usize, look: &Look) -> (Vec<u8>, Vec<Obj>) {
    const MSO_DRAWING: u16 = 0x00EC;
    const TXO: u16 = 0x01B6;
    const BOF: u16 = 0x0809;
    let mut drawing: Vec<u8> = Vec::new();
    let mut objects: Vec<Obj> = Vec::new();
    let mut depth = 0usize;
    let mut at = pos;
    // A Continue goes on with the drawing, but not right after records of other kinds.
    let mut goes_on = false;
    let mut it = records(stream, pos).peekable();
    while let Some(rec) = it.next() {
        let start = at;
        at += 4 + rec.data.len();
        match rec.typ {
            BOF => {
                depth += 1;
                if let Some(o) = objects.last_mut().filter(|o| depth == 2 && o.kind == 5) {
                    o.chart.get_or_insert(start);
                }
                continue;
            }
            EOF if depth <= 1 => break,
            EOF => {
                depth -= 1;
                continue;
            }
            _ if depth != 1 => continue,
            MSO_DRAWING => drawing.extend_from_slice(rec.data),
            CONTINUE if goes_on => drawing.extend_from_slice(rec.data),
            OBJ => {
                let kind = u16_at(rec.data, 4).unwrap_or(0xFFFF);
                objects.push(Obj {
                    kind,
                    record: match kind {
                        0x07 | 0x0B..=0x14 => rec.data.to_vec(),
                        _ => Vec::new(),
                    },
                    ..Obj::default()
                });
            }
            TXO => {
                let len = |off| u16_at(rec.data, off).map_or(0, usize::from);
                let (cch, cb_runs) = (len(10), len(12));
                let (mut text, mut chars) = (String::new(), 0);
                while chars < cch {
                    let Some(r) = it.next_if(|r| r.typ == CONTINUE) else {
                        break;
                    };
                    at += 4 + r.data.len();
                    let Some((flags, body)) = r.data.split_first() else {
                        break;
                    };
                    if flags & 1 != 0 {
                        text.push_str(&utf16(body));
                        chars += (body.len() / 2).max(1);
                    } else {
                        text.push_str(&crate::bytes::latin1(body));
                        chars += body.len().max(1);
                    }
                }
                let mut runs = Vec::new();
                while cch > 0 && runs.len() < cb_runs {
                    let Some(r) = it.next_if(|r| r.typ == CONTINUE) else {
                        break;
                    };
                    at += 4 + r.data.len();
                    if r.data.is_empty() {
                        break;
                    }
                    runs.extend_from_slice(r.data);
                }
                if let Some(o) = objects.last_mut() {
                    o.text = crate::xls::note_runs(&text, &runs, look);
                    o.text_flags = u16_at(rec.data, 0).unwrap_or(0);
                    o.text_turn = u16_at(rec.data, 2).unwrap_or(0);
                }
            }
            _ => {
                goes_on = false;
                continue;
            }
        }
        goes_on = true;
    }
    (drawing, objects)
}

/// What is needed to write the objects of a sheet.
struct Sheet<'a> {
    stream: &'a [u8],
    look: &'a Look,
    ctx: &'a FormulaCtx,
    gallery: &'a mut Gallery,
    colors: &'a dyn Fn(&SheetColor) -> Option<u32>,
    objects: std::vec::IntoIter<Obj>,
    lost: &'a mut BTreeSet<Lost>,
}

/// The objects of the sheet at `pos`. `colors`: RGB of a colour of a sheet.
pub(crate) fn read(
    stream: &[u8],
    pos: usize,
    look: &Look,
    ctx: &FormulaCtx,
    gallery: &mut Gallery,
    colors: &dyn Fn(&SheetColor) -> Option<u32>,
    lost: &mut BTreeSet<Lost>,
) -> Vec<Drawn> {
    let (drawing, objects) = collect(stream, pos, look);
    let mut sheet = Sheet {
        stream,
        look,
        ctx,
        gallery,
        colors,
        objects: objects.into_iter(),
        lost,
    };
    let mut out = Vec::new();
    for (h, body) in children(&drawing) {
        if h.typ != OA_DG {
            continue;
        }
        let groups = children(body).into_iter().filter(|(h, _)| h.typ == OA_SPGR);
        for (_, body) in groups {
            // The first shape is the sheet itself.
            for (h, body) in children(body).into_iter().skip(1) {
                out.extend(sheet.top(&h, body));
            }
        }
    }
    out
}

/// The records of one shape.
#[derive(Default)]
struct Shape {
    kind: u16,
    flags: u32,
    props: Props,
    /// Coordinates of the members of a group: left, top, right, bottom.
    inner: Option<[i64; 4]>,
    /// Place in the group it is in, the same way.
    child: Option<[i64; 4]>,
    /// Place on the sheet: flags, then the corners.
    client: Option<(u16, [u16; 8])>,
    obj: Option<Obj>,
}

fn rect(d: &[u8]) -> Option<[i64; 4]> {
    let mut out = [0; 4];
    for (k, v) in out.iter_mut().enumerate() {
        *v = i64::from(i32_at(d, 4 * k).ok()?);
    }
    Some(out)
}

impl Sheet<'_> {
    fn shape(&mut self, body: &[u8]) -> Shape {
        let mut s = Shape {
            kind: 1,
            props: self.gallery.defaults.clone(),
            ..Shape::default()
        };
        for (h, d) in children(body) {
            match h.typ {
                OA_FSP => {
                    s.kind = h.instance;
                    s.flags = u32_at(d, 4).unwrap_or(0);
                }
                OA_FOPT | OA_TERTIARY_FOPT => s.props.read(&h, d),
                OA_FSPGR => s.inner = rect(d),
                OA_CHILD_ANCHOR => s.child = rect(d),
                OA_CLIENT_ANCHOR if d.len() >= 18 => {
                    let mut a = [0; 8];
                    for (k, v) in a.iter_mut().enumerate() {
                        *v = u16_at(d, 2 + 2 * k).unwrap_or(0);
                    }
                    s.client = Some((u16_at(d, 0).unwrap_or(0), a));
                }
                OA_CLIENT_DATA => s.obj = self.objects.next(),
                _ => {}
            }
        }
        s
    }

    /// A shape or a group right on the sheet.
    fn top(&mut self, h: &Hdr, body: &[u8]) -> Option<Drawn> {
        let (element, first) = match h.typ {
            OA_SP => {
                let mut s = self.shape(body);
                // Notes are read with their cells.
                match s.obj.as_ref().map(|o| o.kind) {
                    Some(5) => {
                        let at = s.obj.as_ref().and_then(|o| o.chart);
                        let chart = at.and_then(|at| {
                            let font = |f| self.look.font(f);
                            crate::xls_chart::read(self.stream, at, &font, self.ctx, self.lost)
                        });
                        if chart.is_none() {
                            self.lost.insert(Lost::Charts);
                        }
                        let object = Object::Chart(Box::new(chart?));
                        return place(&s, object);
                    }
                    Some(0x07 | 0x0B..=0x14) => return self.control(&s),
                    Some(0x19) => return None,
                    _ => {}
                }
                (self.element(&mut s, None)?, s)
            }
            OA_SPGR => self.group(body, 0)?,
            _ => return None,
        };
        place(&first, Object::Element(element))
    }

    /// A form control; the arrows of filters and validation lists are none.
    fn control(&mut self, s: &Shape) -> Option<Drawn> {
        let o = s.obj.as_ref()?;
        let read = crate::xls_control::read(&o.record, &o.text, o.text_flags, self.ctx);
        let Some(mut c) = read else {
            // Edit boxes and those of dialog sheets, and damaged ones.
            if u16_at(&o.record, 8).is_ok_and(|flags| flags & 0x0100 == 0) {
                self.lost.insert(Lost::Controls);
            }
            return None;
        };
        if let Some(name) = s.props.text(0x0380) {
            c.name = name;
        }
        place(s, Object::Control(Box::new(c)))
    }

    /// A group: its element and the shape that stands for it.
    fn group(&mut self, body: &[u8], depth: usize) -> Option<(String, Shape)> {
        let mut members = children(body).into_iter();
        let (_, own) = members.next().filter(|(h, _)| h.typ == OA_SP)?;
        let own = self.shape(own);
        let mut inside = String::new();
        for (h, body) in members {
            match h.typ {
                OA_SP => {
                    let mut s = self.shape(body);
                    let at = s.child;
                    // A group of the drawing part has no place for a control.
                    if matches!(s.obj.as_ref().map(|o| o.kind), Some(0x07 | 0x0B..=0x14)) {
                        self.lost.insert(Lost::Controls);
                        continue;
                    }
                    inside.extend(self.element(&mut s, at));
                }
                OA_SPGR if depth < MAX_DEPTH => {
                    inside.extend(self.group(body, depth + 1).map(|g| g.0));
                }
                _ => {
                    self.lost.insert(Lost::Shapes);
                }
            }
        }
        if inside.is_empty() {
            return None;
        }
        let of = own.inner.unwrap_or([0, 0, 1, 1]);
        let size = |r: [i64; 4]| ((r[2] - r[0]).max(0), (r[3] - r[1]).max(0));
        let (cw, ch) = size(of);
        let place = own.child.map_or_else(
            || OPEN_SIZE.to_owned(),
            |r| {
                let (w, h) = size(r);
                format!(
                    r#"<a:off x="{}" y="{}"/><a:ext cx="{w}" cy="{h}"/>"#,
                    r[0], r[1]
                )
            },
        );
        let out = format!(
            r#"<xdr:grpSp><xdr:nvGrpSpPr>{}<xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm{}>{place}<a:chOff x="{}" y="{}"/><a:chExt cx="{cw}" cy="{ch}"/></a:xfrm></xdr:grpSpPr>{inside}</xdr:grpSp>"#,
            named(&own, "Group"),
            turned(&own),
            of[0],
            of[1],
        );
        Some((out, own))
    }

    /// The element of a shape, a line or a picture; `at`: its place in its group.
    fn element(&mut self, s: &mut Shape, at: Option<[i64; 4]>) -> Option<String> {
        self.gallery.shapes = self.gallery.shapes.checked_sub(1)?;
        // fDeleted
        if s.flags & 0x08 != 0 {
            return None;
        }
        if let Some(xml) = s.props.data.get(&0x03A9).and_then(|d| own_element(d, s)) {
            return Some(xml);
        }
        let r = at.unwrap_or_default();
        let (mut x, mut y) = (r[0], r[1]);
        let (mut w, mut h) = ((r[2] - r[0]).max(0), (r[3] - r[1]).max(0));
        // The place of a shape on its side is that of what is seen; the element has its own.
        if on_its_side(s) {
            (x, y) = (x + (w - h) / 2, y + (h - w) / 2);
            (w, h) = (h, w);
        }
        let place = match at {
            Some(_) => format!(r#"<a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/>"#),
            None => OPEN_SIZE.to_owned(),
        };
        let xfrm = format!("<a:xfrm{}>{place}</a:xfrm>", turned(s));
        // pib: the number of a picture.
        if let Some(pib) = s.props.get(0x0104).filter(|p| *p > 0) {
            let name = self.gallery.names.get(pib as usize - 1).cloned().flatten();
            let Some(name) = name else {
                self.lost.insert(Lost::Pictures);
                return None;
            };
            return Some(format!(
                r#"<xdr:pic><xdr:nvPicPr>{}<xdr:cNvPicPr><a:picLocks noChangeAspect="1"/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="{name}"/>{}<a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr>{xfrm}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>{}</xdr:spPr></xdr:pic>"#,
                named(s, "Picture"),
                cropped(&s.props),
                self.line(s, false),
            ));
        }
        let line = matches!(s.kind, 20 | 32..=40);
        let geometry = outline(&s.props).unwrap_or_else(|| geometry(s));
        if line {
            return Some(format!(
                r#"<xdr:cxnSp macro=""><xdr:nvCxnSpPr>{}<xdr:cNvCxnSpPr/></xdr:nvCxnSpPr><xdr:spPr>{xfrm}{geometry}{}</xdr:spPr></xdr:cxnSp>"#,
                named(s, "Line"),
                self.line(s, true),
            ));
        }
        let (what, text_box) = if s.kind == 202 {
            ("TextBox", r#" txBox="1""#)
        } else {
            ("Shape", "")
        };
        Some(format!(
            r#"<xdr:sp macro="" textlink=""><xdr:nvSpPr>{}<xdr:cNvSpPr{text_box}/></xdr:nvSpPr><xdr:spPr>{xfrm}{geometry}{}{}</xdr:spPr>{}</xdr:sp>"#,
            named(s, what),
            self.fill(s),
            self.line(s, true),
            self.text(s),
        ))
    }

    /// OfficeArtCOLORREF (§2.2.2) → `RRGGBB`.
    fn color(&self, v: u32) -> String {
        let [r, g, b, flags] = v.to_le_bytes();
        // fSchemeIndex: a colour of the palette.
        if flags & 0x08 != 0 {
            let c = SheetColor {
                indexed: Some(u32::from(r)),
                ..SheetColor::default()
            };
            return format!("{:06X}", (self.colors)(&c).unwrap_or(0));
        }
        // fSysIndex: a colour of the system; the usual one of windows and of text.
        if flags & 0x10 != 0 {
            return if r == 5 { "FFFFFF" } else { "000000" }.to_owned();
        }
        format!("{r:02X}{g:02X}{b:02X}")
    }

    /// `a:solidFill` of the colour in `id`, as clear as `opacity` says.
    fn solid(&self, p: &Props, (id, usual): (u16, u32), opacity: u16) -> String {
        format!(
            "<a:solidFill>{}</a:solidFill>",
            self.srgb(p, (id, usual), opacity)
        )
    }

    fn srgb(&self, p: &Props, (id, usual): (u16, u32), opacity: u16) -> String {
        let rgb = self.color(p.get(id).unwrap_or(usual));
        // 16.16 fixed point.
        let part = u64::from(p.get(opacity).unwrap_or(0x1_0000));
        let part = part * 100_000 / 0x1_0000;
        if part >= 100_000 {
            format!(r#"<a:srgbClr val="{rgb}"/>"#)
        } else {
            format!(r#"<a:srgbClr val="{rgb}"><a:alpha val="{part}"/></a:srgbClr>"#)
        }
    }

    /// §2.3.7 Fill.
    fn fill(&self, s: &Shape) -> String {
        const WHITE: u32 = 0x00FF_FFFF;
        let p = &s.props;
        if !p.on(0x01BF, 4, true) {
            return "<a:noFill/>".into();
        }
        // fillType: 4–7 shade from one colour to the other.
        if !matches!(p.get(0x0180), Some(4..=7)) {
            return self.solid(p, (0x0181, WHITE), 0x0182);
        }
        let (from, to) = (
            self.srgb(p, (0x0181, WHITE), 0x0182),
            self.srgb(p, (0x0183, WHITE), 0x0184),
        );
        // fillAngle, 16.16 degrees; 0 goes from the bottom to the top.
        let angle = p.signed(0x018B).unwrap_or(0) / 0x1_0000;
        let angle = (90 - angle).rem_euclid(360) * 60_000;
        // fillFocus: where the second colour is; 100: the first at the top.
        let focus = p.signed(0x018C).unwrap_or(0);
        let stops: Vec<(i64, &str)> = match focus {
            0 => vec![(0, &to), (100, &from)],
            100 | -100 => vec![(0, &from), (100, &to)],
            f if f > 0 => vec![(0, &from), (f.min(100), &to), (100, &from)],
            f => vec![(0, &to), ((-f).min(100), &from), (100, &to)],
        };
        let mut out = String::from("<a:gradFill><a:gsLst>");
        for (at, c) in stops {
            let _ = write!(out, r#"<a:gs pos="{}">{c}</a:gs>"#, at * 1000);
        }
        let _ = write!(
            out,
            r#"</a:gsLst><a:lin ang="{angle}" scaled="1"/></a:gradFill>"#
        );
        out
    }

    /// §2.3.8 Line Style.
    fn line(&self, s: &Shape, usual: bool) -> String {
        const DASHES: [&str; 11] = [
            "solid",
            "sysDash",
            "sysDot",
            "sysDashDot",
            "sysDashDotDot",
            "dot",
            "dash",
            "lgDash",
            "dashDot",
            "lgDashDot",
            "lgDashDotDot",
        ];
        const ENDS: [&str; 6] = ["none", "triangle", "stealth", "diamond", "oval", "arrow"];
        let p = &s.props;
        if !p.on(0x01FF, 3, usual) {
            return "<a:ln><a:noFill/></a:ln>".into();
        }
        let width = p.get(0x01CB).unwrap_or(9525).min(20_116_800);
        let mut out = format!(
            r#"<a:ln w="{width}">{}"#,
            self.solid(p, (0x01C0, 0), 0x01C1)
        );
        let of = |list: &[&'static str], id: u16| {
            let k = p.get(id).filter(|k| *k > 0)?;
            list.get(k as usize).copied()
        };
        if let Some(d) = of(&DASHES, 0x01CE) {
            let _ = write!(out, r#"<a:prstDash val="{d}"/>"#);
        }
        for (tag, id) in [("headEnd", 0x01D0), ("tailEnd", 0x01D1)] {
            if let Some(e) = of(&ENDS, id) {
                let _ = write!(out, r#"<a:{tag} type="{e}"/>"#);
            }
        }
        out.push_str("</a:ln>");
        out
    }

    /// The text of a shape, `xdr:txBody`.
    fn text(&self, s: &Shape) -> String {
        let Some(o) = s.obj.as_ref().filter(|o| !o.text.is_empty()) else {
            return String::new();
        };
        let side = match o.text_flags >> 1 & 7 {
            2 => "ctr",
            3 => "r",
            4 | 7 => "just",
            _ => "l",
        };
        let anchor = match o.text_flags >> 4 & 7 {
            2 | 4 | 7 => "ctr",
            3 => "b",
            _ => "t",
        };
        let turn = match o.text_turn {
            1 => r#" vert="wordArtVert""#,
            2 => r#" vert="vert270""#,
            3 => r#" vert="vert""#,
            _ => "",
        };
        let mut insets = String::new();
        // dxTextLeft … dyTextBottom
        for (k, name) in ["lIns", "tIns", "rIns", "bIns"].iter().enumerate() {
            if let Some(v) = s.props.signed(0x0081 + k as u16) {
                let _ = write!(insets, r#" {name}="{v}""#);
            }
        }
        let mut out = format!(
            r#"<xdr:txBody><a:bodyPr{turn} wrap="square"{insets} anchor="{anchor}"/><a:lstStyle/><a:p><a:pPr algn="{side}"/>"#
        );
        for run in &o.text {
            for (k, piece) in run.text.split('\n').enumerate() {
                if k > 0 {
                    let _ = write!(out, r#"</a:p><a:p><a:pPr algn="{side}"/>"#);
                }
                if !piece.is_empty() {
                    let _ = write!(
                        out,
                        "<a:r>{}<a:t>{}</a:t></a:r>",
                        self.run_font(run),
                        escape(piece)
                    );
                }
            }
        }
        out.push_str("</a:p></xdr:txBody>");
        out
    }

    fn run_font(&self, run: &TextRun) -> String {
        let f = run.font.clone().unwrap_or_default();
        let mut out = String::from("<a:rPr");
        let size = f.size.unwrap_or(10.0).clamp(1.0, 4000.0);
        let _ = write!(out, r#" sz="{:.0}""#, size * 100.0);
        for (on, attr) in [
            (f.bold, r#" b="1""#),
            (f.italic, r#" i="1""#),
            (f.underline.is_some(), r#" u="sng""#),
            (f.strike, r#" strike="sngStrike""#),
        ] {
            out.push_str(if on { attr } else { "" });
        }
        let rgb = f.color.as_ref().and_then(|c| (self.colors)(c)).unwrap_or(0);
        let _ = write!(
            out,
            r#"><a:solidFill><a:srgbClr val="{rgb:06X}"/></a:solidFill>"#
        );
        if let Some(name) = &f.name {
            let _ = write!(out, r#"<a:latin typeface="{}"/>"#, escape(name));
        }
        out.push_str("</a:rPr>");
        out
    }
}

/// An object at the anchor of the shape that stands for it.
fn place(s: &Shape, object: Object) -> Option<Drawn> {
    let (flags, anchor) = s.client?;
    Some(Drawn {
        anchor,
        keeps_place: flags & 1 != 0,
        keeps_size: flags & 2 != 0,
        on_its_side: on_its_side(s),
        object,
    })
}

/// `cNvPr` with the name, the description and whether it is seen.
fn named(s: &Shape, usual: &str) -> String {
    let name = s.props.text(0x0380).unwrap_or_else(|| usual.to_owned());
    let descr =
        (s.props.text(0x0381)).map_or_else(String::new, |d| format!(r#" descr="{}""#, escape(&d)));
    // Group Shape Boolean Properties: fHidden.
    let hidden = if s.props.on(0x03BF, 1, false) {
        r#" hidden="1""#
    } else {
        ""
    };
    format!(
        r#"<xdr:cNvPr id="1" name="{}"{descr}{hidden}/>"#,
        escape(&name)
    )
}

/// Degrees the shape is turned by.
fn degrees(s: &Shape) -> f64 {
    let turn = s.props.signed(0x0004).unwrap_or(0) as f64 / 65_536.0;
    turn.rem_euclid(360.0)
}

fn on_its_side(s: &Shape) -> bool {
    let d = degrees(s);
    (45.0..135.0).contains(&d) || (225.0..315.0).contains(&d)
}

/// Attributes of `a:xfrm`.
fn turned(s: &Shape) -> String {
    let mut out = String::new();
    let turn = (degrees(s) * 60_000.0).round();
    if turn > 0.0 {
        let _ = write!(out, r#" rot="{turn}""#);
    }
    for (bit, attr) in [(0x40, r#" flipH="1""#), (0x80, r#" flipV="1""#)] {
        out.push_str(if s.flags & bit != 0 { attr } else { "" });
    }
    out
}

/// §2.3.23 Blip: how much is cut off each side.
fn cropped(p: &Props) -> String {
    let mut out = String::new();
    for (name, id) in [("l", 0x0102), ("t", 0x0100), ("r", 0x0103), ("b", 0x0101)] {
        #[allow(clippy::cast_possible_truncation)]
        let part =
            (f64::from(p.get(id).unwrap_or(0).cast_signed()) * 100_000.0 / 65_536.0).round() as i64;
        if part != 0 {
            let _ = write!(out, r#" {name}="{part}""#);
        }
    }
    if out.is_empty() {
        out
    } else {
        format!("<a:srcRect{out}/>")
    }
}

/// The ready-made outline of a shape type.
fn geometry(s: &Shape) -> String {
    let name = preset_for(s.kind);
    // How round the corners are: 21600ths of the shorter side.
    let round = (s.props.signed(0x0147)).filter(|_| s.kind == 2);
    let adjust = round.map_or_else(
        || "<a:avLst/>".to_owned(),
        |v| {
            let v = (v * 100_000 / 21_600).clamp(0, 50_000);
            format!(r#"<a:avLst><a:gd name="adj" fmla="val {v}"/></a:avLst>"#)
        },
    );
    format!(r#"<a:prstGeom prst="{name}">{adjust}</a:prstGeom>"#)
}

/// An outline of its own (§2.3.6.4 pVertices, §2.3.6.5 pSegmentInfo) → `a:custGeom`.
fn outline(p: &Props) -> Option<String> {
    let v = p.data.get(&0x0145)?;
    let count = usize::from(u16_at(v, 0).ok()?).min(MAX_POINTS);
    // 0xFFF0: two bytes for each number.
    let small = u16_at(v, 4).ok()? != 8;
    let mut points = (0..count).map_while(|k| {
        if small {
            let n = |off| u16_at(v, off).map(|n| i64::from(n.cast_signed()));
            Some((n(6 + 4 * k).ok()?, n(8 + 4 * k).ok()?))
        } else {
            let n = |off| i32_at(v, off).map(i64::from);
            Some((n(6 + 8 * k).ok()?, n(10 + 8 * k).ok()?))
        }
    });
    let left = p.signed(0x0140).unwrap_or(0);
    let top = p.signed(0x0141).unwrap_or(0);
    let w = (p.signed(0x0142).unwrap_or(21_600) - left).max(1);
    let h = (p.signed(0x0143).unwrap_or(21_600) - top).max(1);
    let mut path = String::new();
    let mut point = |out: &mut String| -> Option<()> {
        let (x, y) = points.next()?;
        let _ = write!(out, r#"<a:pt x="{}" y="{}"/>"#, x - left, y - top);
        Some(())
    };
    let segments: Vec<u16> = p.data.get(&0x0146).map_or_else(Vec::new, |s| {
        let words = s.get(6..).unwrap_or_default().chunks_exact(2);
        words.map(|w| u16::from_le_bytes([w[0], w[1]])).collect()
    });
    // Without segments: straight lines from point to point.
    let segments = if segments.is_empty() {
        vec![
            0x4000,
            u16::try_from(count.saturating_sub(1)).unwrap_or(0) & 0x1FFF,
        ]
    } else {
        segments
    };
    'all: for s in segments.into_iter().take(MAX_POINTS) {
        let (kind, times) = (s >> 13, s & 0x1FFF);
        let (tag, each) = match kind {
            0 => ("lnTo", 1),
            1 => ("cubicBezTo", 3),
            2 => ("moveTo", 1),
            3 => {
                path.push_str("<a:close/>");
                continue;
            }
            4 => break,
            // Fills and lines of parts of the outline.
            _ => continue,
        };
        for _ in 0..times.max(u16::from(kind == 2)) {
            let mut pts = String::new();
            for _ in 0..each {
                if point(&mut pts).is_none() {
                    break 'all;
                }
            }
            let _ = write!(path, "<a:{tag}>{pts}</a:{tag}>");
        }
    }
    path.starts_with("<a:moveTo>").then(|| {
        format!(
            r#"<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst><a:path w="{w}" h="{h}">{path}</a:path></a:pathLst></a:custGeom>"#
        )
    })
}

/// The element of an `.xlsx` in a `metroBlob`: the shape or the line in it. Not taken when the
/// text is not that of the older records: a program that does not know it changed the shape.
fn own_element(blob: &[u8], s: &Shape) -> Option<String> {
    let limits = Limits {
        max_total_size: 16 << 20,
        ..Limits::default()
    };
    let pkg = Package::read(blob, &limits).ok()?;
    let rels = pkg.relationships("/").ok()?;
    let rel = rels.iter().find(|r| {
        let kind = r.rel_type.rsplit('/').next();
        matches!(kind, Some("shapeXml" | "connectorXml"))
    })?;
    let name = bo_opc::resolve_target("/", &rel.target);
    let xml = std::str::from_utf8(&pkg.part(&name)?.data).ok()?;
    // Pictures in fills would need parts of this package.
    if xml.contains("r:embed") || xml.contains("r:link") || xml.contains("r:id=") {
        return None;
    }
    let cut = |tag: &str| {
        let from = xml.find(&format!("<xdr:{tag} "))?;
        let end = format!("</xdr:{tag}>");
        let to = xml.rfind(&end)? + end.len();
        xml.get(from..to)
    };
    let xml = cut("sp").or_else(|| cut("cxnSp"))?;
    let mut shown = String::new();
    for piece in xml.split("<a:t").skip(1) {
        // `<a:t>` or `<a:t xml:space=…>`, not `<a:tab…>`.
        if let Some((tag, rest)) = piece.split_once('>') {
            if tag.is_empty() || tag.starts_with(' ') {
                shown.push_str(rest.split('<').next().unwrap_or_default());
            }
        }
    }
    let plain = |t: &str| -> String { t.chars().filter(|c| !c.is_whitespace()).collect() };
    let told: String = s
        .obj
        .iter()
        .flat_map(|o| &o.text)
        .map(|r| r.text.as_str())
        .collect();
    (plain(&shown) == plain(&escape(&told))).then(|| xml.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    proptest::proptest! {
        #[test]
        fn random_drawings_never_panic(data in proptest::collection::vec(proptest::num::u8::ANY, 0..600)) {
            let mut g = gallery(&data);
            let h = Hdr { ver: 3, instance: 40, typ: OA_FOPT, len: data.len() };
            let mut s = Shape::default();
            s.props.read(&h, &data);
            s.props.data.insert(0x0145, data.clone());
            s.props.data.insert(0x0146, data.clone());
            let _ = outline(&s.props);
            let _ = own_element(&data, &s);
            let ctx = FormulaCtx::default();
            let mut lost = BTreeSet::new();
            let look = Look::default();
            let mut stream = crate::xls::tests::rec(0x0809, &[0; 16]);
            stream.extend(crate::xls::tests::rec(0x00EC, &data));
            stream.extend(crate::xls::tests::rec(OBJ, &data));
            stream.extend(crate::xls::tests::rec(0x01B6, &data));
            stream.extend(crate::xls::tests::rec(CONTINUE, &data));
            let _ = read(&stream, 0, &look, &ctx, &mut g, &|_| None, &mut lost);
        }
    }
}
