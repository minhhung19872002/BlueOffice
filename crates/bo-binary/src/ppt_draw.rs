//! Shapes, pictures and text formatting of `.ppt` slides.
//!
//! * Drawing: SlideContainer → PPDrawing (0x040C, [MS-PPT] §2.5.1) →
//!   OfficeArtDgContainer → OfficeArtSpgrContainer / OfficeArtSpContainer
//!   ([MS-ODRAW] §2.2.13–§2.2.17). Each shape has an OfficeArtFSP (§2.2.40:
//!   shape type = record instance, flip flags), an OfficeArtFOPT property table
//!   (§2.2.9: fill §2.3.7, line §2.3.8, rotation §2.3.18.5, `pib` §2.3.23.2),
//!   an anchor (PptOfficeArtClientAnchor [MS-PPT] §2.7.1, OfficeArtChildAnchor
//!   [MS-ODRAW] §2.2.39 inside groups, mapped through OfficeArtFSPGR §2.2.38),
//!   an OfficeArtClientData with a PlaceholderAtom ([MS-PPT] §2.13.21) and an
//!   OfficeArtClientTextbox with the text and its StyleTextPropAtom (§2.9.44).
//! * Pictures: DocumentContainer → PPDrawingGroup (0x040B) →
//!   OfficeArtDggContainer → OfficeArtBStoreContainer → OfficeArtFBSE
//!   ([MS-ODRAW] §2.2.32), whose BLIP (§2.2.23) is embedded or stored in the
//!   `Pictures` stream at `foDelay`. PNG and JPEG are kept; other BLIP types
//!   (EMF/WMF/PICT/DIB/TIFF) become a grey placeholder rectangle.
//! * Colours: OfficeArtCOLORREF (§2.2.2) RGB or index into the slide's
//!   colour scheme (SlideSchemeColorSchemeAtom, [MS-PPT] §2.4.17).

use crate::bytes::{i32_at, u16_at, u32_at, utf16};
use std::collections::HashMap;

use crate::ppt::{children, Hdr, TextKind};
use crate::ppt_geom::{adjust, outline, preset_for, text_warp, PptPath};
use crate::ppt_text::{
    color, field, number_scheme, numbers, ruler, run_at, runs, Char, Feet, Number, Para, PptField,
    Ruler, Styles, LEVELS,
};

const RT_PP_DRAWING: u16 = 0x040C;
const RT_COLOR_SCHEME: u16 = 0x07F0;
const RT_PLACEHOLDER_ATOM: u16 = 0x0BC3;
const RT_OUTLINE_TEXT_REF_ATOM: u16 = 0x0F9E;
const RT_TEXT_HEADER_ATOM: u16 = 0x0F9F;
const RT_TEXT_CHARS_ATOM: u16 = 0x0FA0;
const RT_STYLE_TEXT_PROP_ATOM: u16 = 0x0FA1;
const RT_TEXT_RULER_ATOM: u16 = 0x0FA6;
const RT_STYLE_TEXT_PROP_9_ATOM: u16 = 0x0FAC;
const RT_PROG_TAGS: u16 = 0x1388;
const RT_PROG_BINARY_TAG: u16 = 0x138A;
const RT_BINARY_TAG_DATA: u16 = 0x138B;
const RT_TEXT_BYTES_ATOM: u16 = 0x0FA8;
const RT_FONT_ENTITY_ATOM: u16 = 0x0FB7;
const RT_CSTRING: u16 = 0x0FBA;
const RT_EXTERNAL_HYPERLINK_ATOM: u16 = 0x0FD3;
const RT_EXTERNAL_HYPERLINK: u16 = 0x0FD7;
const RT_TEXT_INTERACTIVE_INFO_ATOM: u16 = 0x0FDF;
const RT_INTERACTIVE_INFO: u16 = 0x0FF2;
const RT_INTERACTIVE_INFO_ATOM: u16 = 0x0FF3;

const OA_DGG: u16 = 0xF000;
const OA_BSTORE: u16 = 0xF001;
const OA_DG: u16 = 0xF002;
const OA_SPGR: u16 = 0xF003;
const OA_SP: u16 = 0xF004;
const OA_FBSE: u16 = 0xF007;
const OA_FSPGR: u16 = 0xF009;
const OA_FSP: u16 = 0xF00A;
const OA_FOPT: u16 = 0xF00B;
/// OfficeArtSecondaryFOPT (§2.2.10) and OfficeArtTertiaryFOPT (§2.2.11).
const OA_FOPT_2: u16 = 0xF121;
const OA_FOPT_3: u16 = 0xF122;
const OA_CLIENT_TEXTBOX: u16 = 0xF00D;
const OA_CHILD_ANCHOR: u16 = 0xF00F;
const OA_CLIENT_ANCHOR: u16 = 0xF010;
const OA_CLIENT_DATA: u16 = 0xF011;

/// Shapes walked per slide (nesting and count limits, §5 of the prompt).
const MAX_SHAPES: usize = 4096;
const MAX_GROUP_DEPTH: usize = 16;
/// Default colour scheme (background, text, shadow, title text, fill,
/// accent, accent and hyperlink, accent and followed hyperlink).
pub const DEFAULT_SCHEME: [u32; 8] = [
    0xFF_FFFF, 0x00_0000, 0x80_8080, 0x00_0000, 0xBB_E0E3, 0x33_3399, 0x00_9999, 0x99_CC00,
];

/// A picture of the BLIP store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PptPicture {
    /// Picture bytes as stored (PNG or JPEG).
    pub data: Vec<u8>,
    /// `png` or `jpeg`.
    pub ext: &'static str,
}

/// Placeholder role ([MS-PPT] §2.13.21 PlaceholderEnum, grouped).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PptPlaceholder {
    /// Slide title.
    Title,
    /// Centered title of a title slide.
    CenterTitle,
    /// Subtitle of a title slide.
    SubTitle,
    /// Body text.
    Body,
    /// Date.
    Date,
    /// Footer.
    Footer,
    /// Slide number.
    Number,
    /// Header of a notes page.
    Header,
    /// Any other placeholder (object, chart, picture, …).
    Other,
}

/// A run of formatted text.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PptRun {
    /// Text of the run.
    pub text: String,
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// Underlined.
    pub underline: bool,
    /// Size in points.
    pub size: Option<u16>,
    /// `0xRRGGBB`.
    pub color: Option<u32>,
    /// Typeface name; `None` = the default font.
    pub font: Option<String>,
    /// Where a click on the text leads ([`PptShape::link`]).
    pub link: Option<String>,
    /// Where the pointer over it leads.
    pub hover: Option<String>,
    /// Raised (positive) or lowered, percent; 0: neither.
    pub position: i16,
    /// The run stands for this; `text` is what it shows.
    pub field: Option<PptField>,
}

/// A spacing of lines or paragraphs ([MS-PPT] §2.2.20 ParaSpacing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PptSpacing {
    /// Percent of a line.
    Percent(i32),
    /// 1/100 pt.
    Points(i32),
}

impl PptSpacing {
    fn of(v: i16) -> PptSpacing {
        let v = i32::from(v);
        if v < 0 {
            // Master units: 576 per inch, eight per point.
            PptSpacing::Points(-v * 100 / 8)
        } else {
            PptSpacing::Percent(v)
        }
    }
}

/// The formatting of an outline level of a master.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PptLevel {
    /// Paragraph formatting (no runs).
    pub para: PptParagraph,
    /// Character formatting (no text).
    pub run: PptRun,
}

/// A paragraph of a text box.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PptParagraph {
    /// Indent level 0–4.
    pub level: u8,
    /// `l`, `ctr`, `r`, `just`, `dist`.
    pub align: Option<&'static str>,
    /// Bullet on (`Some(true)`) or off; `None` = inherited.
    pub bullet: Option<bool>,
    /// Bullet character, when it is not `•`.
    pub bullet_char: Option<char>,
    /// Font of the bullet.
    pub bullet_font: Option<String>,
    /// Colour of the bullet, `0xRRGGBB`.
    pub bullet_color: Option<u32>,
    /// Size of the bullet, percent of the text.
    pub bullet_size: Option<i16>,
    /// Automatic number instead of the bullet: scheme (ECMA-376 Part 1, §20.1.10.61) and first
    /// number.
    pub number: Option<(&'static str, u16)>,
    /// Left edge of the text in EMU.
    pub margin_left: Option<i64>,
    /// First line from there, in EMU.
    pub indent: Option<i64>,
    /// Line spacing.
    pub line_spacing: Option<PptSpacing>,
    /// Space before.
    pub space_before: Option<PptSpacing>,
    /// Space after.
    pub space_after: Option<PptSpacing>,
    /// Formatted runs of the paragraph.
    pub runs: Vec<PptRun>,
}

/// Text of a shape.
#[derive(Debug, Clone, PartialEq)]
pub struct PptRichText {
    /// Text type of the block (title, body, notes, …).
    pub kind: TextKind,
    /// Paragraphs of the text.
    pub paragraphs: Vec<PptParagraph>,
}

/// What the inside of a shape is filled with ([MS-ODRAW] §2.3.7 Fill Style).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PptFill {
    /// A colour `0xRRGGBB` and its opacity in 1/1000 %.
    Solid(u32, i32),
    /// Colours that run into each other.
    Gradient {
        /// Place in 1/1000 % and colour.
        stops: Vec<(i32, u32)>,
        /// Direction, clockwise from left to right in 60 000ths of a degree; `None`: from
        /// `focus` outwards.
        angle: Option<i32>,
        /// Left, top, right, bottom of the innermost box in 1/1000 %.
        focus: [i32; 4],
    },
    /// A picture of [`crate::PptDeck::pictures`], stretched or (`true`) repeated.
    Picture(usize, bool),
    /// A two-colour pattern: the picture with its 8 × 8 tile, foreground and background.
    Pattern(usize, u32, u32),
}

/// An outline ([MS-ODRAW] §2.3.8 Line Style).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PptLine {
    /// `0xRRGGBB`.
    pub color: u32,
    /// Width in EMU.
    pub width: i64,
    /// Dashes as ECMA-376 Part 1, §20.1.10.49 names them; `None`: solid.
    pub dash: Option<&'static str>,
    /// Arrow at the start.
    pub start: Option<PptArrow>,
    /// Arrow at the end.
    pub end: Option<PptArrow>,
}

/// A line end: kind (ECMA-376 Part 1, §20.1.10.33), width and length (`sm`, `med`, `lg`).
pub type PptArrow = (&'static str, &'static str, &'static str);

/// A shadow ([MS-ODRAW] §2.3.13 Shadow Style).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PptShadow {
    /// `0xRRGGBB`.
    pub color: u32,
    /// 1/1000 %.
    pub opacity: i32,
    /// Offset in EMU.
    pub dx: i64,
    /// Offset in EMU.
    pub dy: i64,
    /// Blur radius in EMU.
    pub blur: i64,
}

/// A group of shapes ([MS-ODRAW] §2.2.16 OfficeArtSpgrContainer).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PptGroup {
    /// Its number in the drawing.
    pub id: u32,
    /// Its name (wzName, §2.3.4.1); empty: none.
    pub name: String,
    /// What it shows in words (wzDescription, §2.3.4.2).
    pub alt: String,
    /// Its box in EMU: left, top, width, height; `None`: turned or mirrored, the box around its
    /// shapes counts.
    pub frame: Option<[i64; 4]>,
}

/// A shape of a slide, in slide coordinates (EMU).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PptShape {
    /// Its number in the drawing ([MS-ODRAW] §2.2.40 OfficeArtFSP.spid).
    pub id: u32,
    /// Its name (wzName, [MS-ODRAW] §2.3.4.1); empty: none.
    pub name: String,
    /// What it shows in words (wzDescription, §2.3.4.2).
    pub alt: String,
    /// MSOSPT shape type ([MS-ODRAW] §2.4.24).
    pub shape_type: u16,
    /// DrawingML preset geometry for the shape type (ECMA-376 §20.1.10.56).
    pub geometry: &'static str,
    /// Left edge in EMU.
    pub x: i64,
    /// Top edge in EMU.
    pub y: i64,
    /// Width in EMU.
    pub cx: i64,
    /// Height in EMU.
    pub cy: i64,
    /// Clockwise rotation in 60 000ths of a degree.
    pub rotation: i32,
    /// Flipped horizontally.
    pub flip_h: bool,
    /// Flipped vertically.
    pub flip_v: bool,
    /// Adjust values of the geometry (ECMA-376 Part 1, §20.1.9.5).
    pub adjust: Vec<(&'static str, i64)>,
    /// Outline by its points, over `geometry`.
    pub path: Option<Vec<PptPath>>,
    /// The preset and its adjust values that `path` was made from, by the shape's `metroBlob`.
    pub preset: Option<(String, Vec<(String, i64)>)>,
    /// Fill; `None` = not filled.
    pub fill: Option<PptFill>,
    /// Outline; `None` = no line.
    pub line: Option<PptLine>,
    /// Shadow.
    pub shadow: Option<PptShadow>,
    /// Index into [`crate::PptDeck::pictures`].
    pub picture: Option<usize>,
    /// What the picture stands for in newer terms: a package with a shape, a diagram or ink.
    pub stands_for: Option<Vec<u8>>,
    /// What it holds: a chart, a recorded sound, an object of another application.
    pub object: Option<crate::PptObject>,
    /// Its clip starts by itself after what plays before it.
    pub plays: bool,
    /// Crop of the picture left, top, right, bottom in 1/1000 %.
    pub crop: [i32; 4],
    /// A picture whose format is not kept (EMF, WMF, …).
    pub missing_picture: bool,
    /// Placeholder role, when the shape is a placeholder.
    pub placeholder: Option<PptPlaceholder>,
    /// Text of the shape, if any.
    pub text: Option<PptRichText>,
    /// `t`, `ctr`, `b` (anchorText §2.3.21.6, simplified).
    pub anchor: Option<&'static str>,
    /// Insets of the text left, top, right, bottom in EMU (dxTextLeft §2.3.21.2 …), when they
    /// are not the usual ones.
    pub insets: Option<[i64; 4]>,
    /// The lines are not broken (WrapText §2.3.21.6 `mswrapNone`).
    pub no_wrap: bool,
    /// The shape is as high as its text (fFitShapeToText §2.3.21.16).
    pub fit_text: bool,
    /// Direction of the text (ECMA-376 Part 1, §20.1.10.82); `None`: horizontal.
    pub vertical: Option<&'static str>,
    /// Warp of a text that is the outline of its shape (ECMA-376 Part 1, §20.1.9.19).
    pub warp: Option<&'static str>,
    /// Where a click leads: an address, `#` and a slide number from 1, or as `ppaction` names it
    /// (ECMA-376 Part 1, §21.1.2.3.5) a jump of the show (`ppaction://hlinkshowjump?jump=…`), a
    /// macro (`ppaction://macro?name=…`) or a program (`ppaction://program?` and its command
    /// line). Macros and programs are kept, never run.
    pub link: Option<String>,
    /// Where the pointer over it leads.
    pub hover: Option<String>,
    /// The groups around the shape, outermost first, by their numbers in the drawing. The shapes
    /// of a group follow each other.
    pub group: Vec<u32>,
    /// What the groups that start with this shape are themselves, inner ones first.
    pub group_looks: Vec<PptGroup>,
    /// The table whose cell or border the shape is, by its number in the drawing: its cells
    /// are rectangles, its borders lines ([MS-ODRAW] §2.3.4.37 `fIsTable`).
    pub table: Option<u32>,
}

/// A text block of the slide list (`OutlineTextRefAtom` targets).
#[derive(Debug, Clone)]
pub(crate) struct ListText<'a> {
    pub kind: TextKind,
    pub hdr: Hdr,
    pub chars: &'a [u8],
    pub style: Option<&'a [u8]>,
    /// The InteractiveInfo containers after the text with the characters they cover.
    pub links: Vec<TextLink<'a>>,
    /// TextRulerAtom of the text.
    pub ruler: Option<Ruler>,
    /// Characters that stand for something of the slide.
    pub fields: Vec<(usize, PptField)>,
    /// Automatic numbers of its runs.
    pub numbers: Vec<Option<Number>>,
}

impl<'a> ListText<'a> {
    /// The text of a TextCharsAtom or TextBytesAtom.
    pub fn new(kind: TextKind, hdr: Hdr, chars: &'a [u8]) -> Self {
        ListText {
            kind,
            hdr,
            chars,
            style: None,
            links: Vec::new(),
            ruler: None,
            fields: Vec::new(),
            numbers: Vec::new(),
        }
    }

    /// Takes a record that follows the text; `reader` holds the open link.
    pub fn record(&mut self, h: &Hdr, data: &'a [u8], reader: &mut TextLinks<'a>) {
        match h.typ {
            RT_STYLE_TEXT_PROP_ATOM => self.style = Some(data),
            RT_TEXT_RULER_ATOM => self.ruler = ruler(data),
            RT_INTERACTIVE_INFO | RT_TEXT_INTERACTIVE_INFO_ATOM => {
                reader.record(h, data, &mut self.links);
            }
            t => {
                if self.fields.len() < MAX_SHAPES {
                    self.fields.extend(field(t, data));
                }
            }
        }
    }
}

/// A MouseClickTextInfo ([MS-PPT] §2.9): an InteractiveInfo container (§2.8) and the range of
/// the TextInteractiveInfoAtom that follows it; whether it is for the pointer over the text
/// (a MouseOverTextInfo).
pub(crate) type TextLink<'a> = (&'a [u8], usize, usize, bool);

/// Takes the records of text links as they come: the container waits for its range.
#[derive(Default)]
pub(crate) struct TextLinks<'a> {
    pending: Option<&'a [u8]>,
}

impl<'a> TextLinks<'a> {
    pub fn record(&mut self, h: &Hdr, data: &'a [u8], out: &mut Vec<TextLink<'a>>) {
        if h.typ == RT_INTERACTIVE_INFO {
            self.pending = Some(data);
        } else if h.typ == RT_TEXT_INTERACTIVE_INFO_ATOM && out.len() < MAX_SHAPES {
            if let (Some(info), Ok(a), Ok(b)) =
                (self.pending.take(), u32_at(data, 0), u32_at(data, 4))
            {
                // Instance 0: a click; 1: the pointer over the text.
                out.push((info, a as usize, b as usize, h.instance == 1));
            }
        }
    }
}

/// Document-wide drawing data.
#[derive(Debug, Clone, Default)]
pub(crate) struct DrawCtx {
    pub fonts: Vec<String>,
    /// Default shape properties (`drawingPrimaryOptions` of the DggContainer).
    pub defaults: Props,
    /// Properties of the shapes of the masters by their ids: what a shape with one of these as
    /// its hspMaster (§2.3.2.1) has unless it says otherwise.
    pub master_shapes: HashMap<u32, Props>,
    /// BLIP store: index → picture (`None` when the format is not kept).
    pub blips: Vec<Option<usize>>,
    /// Hyperlinks of the document by id ([`hyperlinks`]).
    pub links: HashMap<u32, String>,
    /// Its sounds and custom shows.
    pub show: crate::ppt_show::ShowCtx,
    /// Its charts, clips and other objects.
    pub objects: crate::ppt_objects::ObjectCtx,
}

impl DrawCtx {
    fn font(&self, i: u16) -> Option<String> {
        self.fonts
            .get(usize::from(i))
            .filter(|f| !f.is_empty())
            .cloned()
    }
}

/// The jumps of a show by InteractiveInfoAtom.jump ([MS-PPT] InteractiveInfoJumpEnum), as
/// `ppaction` names them.
const JUMPS: [&str; 6] = [
    "nextslide",
    "previousslide",
    "firstslide",
    "lastslide",
    "lastslideviewed",
    "endshow",
];

fn show_jump(n: usize) -> Option<String> {
    JUMPS
        .get(n)
        .map(|j| format!("ppaction://hlinkshowjump?jump={j}"))
}

/// The hyperlinks of an ExObjListContainer ([MS-PPT] ExHyperlinkContainer): an id, a target and
/// a place in it. A slide is named `slideId,slideNumber,title`; `slides` are the ids in order.
pub(crate) fn hyperlinks(ex_obj_list: &[u8], slides: &[u32]) -> HashMap<u32, String> {
    let slide = |s: &str| {
        let id: u32 = s.split(',').next()?.trim().parse().ok()?;
        s.split(',').nth(1)?.trim().parse::<u32>().ok()?;
        let at = slides.iter().position(|x| *x == id)?;
        Some(format!("#{}", at + 1))
    };
    let mut out = HashMap::new();
    for (h, link) in children(ex_obj_list) {
        if h.typ != RT_EXTERNAL_HYPERLINK || out.len() >= MAX_SHAPES {
            continue;
        }
        let mut id = None;
        let (mut target, mut place) = (String::new(), String::new());
        for (ch, cd) in children(link) {
            match (ch.typ, ch.instance) {
                (RT_EXTERNAL_HYPERLINK_ATOM, _) => id = u32_at(cd, 0).ok(),
                (RT_CSTRING, 1) => target = utf16(cd),
                (RT_CSTRING, 3) => place = utf16(cd),
                _ => {}
            }
        }
        let to = slide(&place).or_else(|| slide(&target)).or_else(|| {
            // A place alone is one in this file that no slide list has.
            (!target.trim().is_empty()).then(|| {
                if place.is_empty() {
                    target
                } else {
                    format!("{target}#{place}")
                }
            })
        });
        if let (Some(id), Some(to)) = (id, to) {
            out.insert(id, to);
        }
    }
    out
}

/// Where the InteractiveInfoAtom ([MS-PPT] §2.8) in the container body `info` leads.
fn click(info: &[u8], ctx: &DrawCtx) -> Option<String> {
    let (_, atom) = children(info)
        .into_iter()
        .find(|(h, _)| h.typ == RT_INTERACTIVE_INFO_ATOM)?;
    ctx.show.with_sound(target(info, atom, ctx), atom)
}

fn target(info: &[u8], atom: &[u8], ctx: &DrawCtx) -> Option<String> {
    // The MacroNameAtom: a macro, a program or a custom show.
    let name = || {
        let (_, name) = children(info)
            .into_iter()
            .find(|(h, _)| h.typ == RT_CSTRING)?;
        Some(utf16(name).trim_matches(['\0', ' ']).to_owned()).filter(|n| !n.is_empty())
    };
    let link = u32_at(atom, 4).ok()?;
    let (action, jump, kind) = (*atom.get(8)?, *atom.get(10)?, *atom.get(12)?);
    match action {
        // II_JumpAction
        3 => show_jump(usize::from(jump).checked_sub(1)?),
        // II_HyperlinkAction; the first kinds (LT_NextSlide…LT_LastSlide) are jumps too.
        4 => ctx
            .links
            .get(&link)
            .cloned()
            .or_else(|| (kind < 4).then(|| show_jump(usize::from(kind)))?),
        // II_MacroAction, II_RunProgramAction.
        1 | 2 => {
            let start = ["ppaction://macro?name=", "ppaction://program?"][usize::from(action) - 1];
            Some(format!("{start}{}", name()?))
        }
        // II_CustomShowAction; fCustomShowReturn is bit 2 of the flags.
        7 => ctx.show.show(&name()?, *atom.get(11)? & 4 != 0),
        // Embedded objects and clips are left out.
        _ => None,
    }
}

/// §2.3.2.12 metroBlob.
pub(crate) const METRO_BLOB: u16 = 0x03A9;

/// The properties of a shape (OfficeArtRGFOPTE §2.2.7).
#[derive(Debug, Clone, Default)]
pub(crate) struct Props {
    simple: HashMap<u16, u32>,
    complex: HashMap<u16, Vec<u8>>,
}

/// Properties that are an IMsoArray (§2.2.49): vertices, segments, adjust handles, guides,
/// connection sites and their angles, text boxes, colour stops, dashes, the wrap outline.
const ARRAYS: &[u16] = &[
    0x0145, 0x0146, 0x0151, 0x0152, 0x0155, 0x0156, 0x0157, 0x0197, 0x01CF, 0x0383,
];

impl Props {
    pub fn get(&self, id: u16) -> Option<u32> {
        self.simple.get(&id).copied()
    }

    pub fn complex(&self, id: u16) -> Option<&[u8]> {
        self.complex.get(&id).map(Vec::as_slice)
    }

    /// A boolean of the property `id` that holds a set of them: its use bit is 16 higher.
    pub fn flag(&self, id: u16, bit: u32) -> Option<bool> {
        let v = self.get(id)?;
        (v & (1 << (bit + 16)) != 0).then_some(v & (1 << bit) != 0)
    }

    /// Sets a property; of a set of booleans only those it uses.
    pub fn set(&mut self, id: u16, v: u32) {
        if id & 0x3F != 0x3F {
            self.simple.insert(id, v);
            return;
        }
        let old = self.simple.entry(id).or_default();
        let used = v & 0xFFFF_0000;
        *old = (*old & !(used >> 16)) | used | (v & (used >> 16));
    }

    pub fn set_complex(&mut self, id: u16, v: Vec<u8>) {
        self.complex.insert(id, v);
    }

    /// Reads the property table of an OfficeArtFOPT (§2.2.9): the values, then the data of the
    /// complex ones in the same order.
    pub fn read(&mut self, h: &Hdr, body: &[u8]) {
        let count = usize::from(h.instance);
        let mut at = count * 6;
        for k in 0..count {
            let (Ok(id), Ok(v)) = (u16_at(body, k * 6), u32_at(body, k * 6 + 2)) else {
                break;
            };
            if id & 0x8000 == 0 {
                self.set(id & 0x3FFF, v);
                continue;
            }
            let mut len = v as usize;
            if let Some(b) = body.get(at..).filter(|_| ARRAYS.contains(&(id & 0x3FFF))) {
                // Office writes some arrays with a length that leaves out their six byte head:
                // the properties after them would begin inside the array.
                if crate::ppt_geom::array_len(b) == Some(len.saturating_add(6)) {
                    len += 6;
                }
            }
            let end = at.saturating_add(len);
            let Some(data) = body.get(at..end) else {
                break;
            };
            self.set_complex(id & 0x3FFF, data.to_vec());
            at = end;
        }
    }

    /// The words of a property that is text.
    pub fn words(&self, id: u16) -> Option<String> {
        let s = utf16(self.complex(id)?);
        let s = s.trim_end_matches('\0');
        (!s.is_empty()).then(|| s.to_owned())
    }

    /// Angle or share in 16.16 fixed point.
    pub fn fixed(&self, id: u16) -> Option<f64> {
        self.get(id).map(|v| f64::from(v.cast_signed()) / 65_536.0)
    }

    /// Opacity in 1/1000 %.
    #[allow(clippy::cast_possible_truncation)]
    pub fn opacity(&self, id: u16) -> i32 {
        self.fixed(id)
            .map_or(100_000, |v| (v.clamp(0.0, 1.0) * 100_000.0).round() as i32)
    }

    /// A length in EMU.
    pub fn emu(&self, id: u16) -> Option<i64> {
        self.get(id).map(|v| i64::from(v.cast_signed()))
    }
}

/// Font names of the FontCollection (Environment §2.4.10, FontEntityAtom §2.9.16).
pub(crate) fn fonts(environment: &[u8], depth: usize) -> Vec<String> {
    let mut out = Vec::new();
    if depth > 4 {
        return out;
    }
    for (h, data) in children(environment) {
        if h.typ == RT_FONT_ENTITY_ATOM {
            let name = utf16(data.get(..64).unwrap_or(data));
            out.push(name.split('\0').next().unwrap_or("").to_owned());
        } else if h.ver == 0x0F {
            out.extend(fonts(data, depth + 1));
        }
    }
    out
}

/// First SlideSchemeColorSchemeAtom inside `body`.
pub(crate) fn color_scheme(body: &[u8]) -> Option<[u32; 8]> {
    for (h, data) in children(body) {
        if h.typ == RT_COLOR_SCHEME {
            let mut s = [0u32; 8];
            for (i, c) in s.iter_mut().enumerate() {
                let r = u32::from(*data.get(i * 4)?);
                let g = u32::from(*data.get(i * 4 + 1)?);
                let b = u32::from(*data.get(i * 4 + 2)?);
                *c = (r << 16) | (g << 8) | b;
            }
            return Some(s);
        }
    }
    None
}

/// OfficeArtCOLORREF (§2.2.2) → `0xRRGGBB`.
fn colorref(v: u32, scheme: &[u32; 8]) -> u32 {
    let (r, g, b, flags) = (v & 0xFF, (v >> 8) & 0xFF, (v >> 16) & 0xFF, v >> 24);
    if flags & 0x08 != 0 {
        return scheme.get(r as usize).copied().unwrap_or(0);
    }
    if flags & 0x10 != 0 {
        // System colour index: not resolvable here.
        return 0;
    }
    (r << 16) | (g << 8) | b
}

/// The BLIP store and default properties of the PPDrawingGroup.
pub(crate) fn drawing_group(
    body: &[u8],
    pictures_stream: Option<&[u8]>,
    pictures: &mut Vec<PptPicture>,
    ctx: &mut DrawCtx,
) {
    for (h, dgg) in children(body) {
        if h.typ != OA_DGG {
            continue;
        }
        for (ch, cd) in children(dgg) {
            match ch.typ {
                OA_FOPT => ctx.defaults.read(&ch, cd),
                OA_BSTORE => {
                    for (fh, fbse) in children(cd) {
                        if fh.typ != OA_FBSE || ctx.blips.len() >= MAX_SHAPES {
                            continue;
                        }
                        let pic = fbse_picture(fbse, pictures_stream);
                        ctx.blips.push(pic.map(|p| {
                            pictures.push(p);
                            pictures.len() - 1
                        }));
                    }
                }
                _ => {}
            }
        }
    }
}

/// The picture of an OfficeArtFBSE: embedded BLIP or `Pictures` stream at `foDelay`.
pub(crate) fn fbse_picture(fbse: &[u8], pictures_stream: Option<&[u8]>) -> Option<PptPicture> {
    let size = u32_at(fbse, 20).ok()? as usize;
    let fo_delay = u32_at(fbse, 28).ok()? as usize;
    let cb_name = usize::from(*fbse.get(33)?);
    let embedded = fbse.get(36 + cb_name..).filter(|b| b.len() >= 8);
    let blip = match (embedded, pictures_stream) {
        (Some(b), _) => b,
        (None, Some(p)) => p.get(fo_delay..fo_delay.checked_add(size)?)?,
        (None, None) => return None,
    };
    blip_picture(blip)
}

/// OfficeArtBlip (§2.2.23): PNG, JPEG, TIFF, DIB and metafiles.
pub(crate) fn blip_picture(rec: &[u8]) -> Option<PptPicture> {
    let h = crate::ppt::header(rec, 0).ok()?;
    let body = rec.get(8..8usize.checked_add(h.len)?)?;
    // One UID, or two for the odd instances.
    let start = if h.instance & 1 == 1 { 32 } else { 16 };
    let bitmap = |ext: &'static str| {
        Some(PptPicture {
            data: body.get(start + 1..)?.to_vec(),
            ext,
        })
    };
    match h.typ {
        // OfficeArtBlipJPEG §2.2.27 (RGB / CMYK), OfficeArtBlipPNG §2.2.28.
        0xF01D | 0xF02A => bitmap("jpeg").filter(|p| p.data.starts_with(&[0xFF, 0xD8])),
        0xF01E => bitmap("png").filter(|p| p.data.starts_with(&[0x89, b'P', b'N', b'G'])),
        // OfficeArtBlipTIFF §2.2.30.
        0xF029 => bitmap("tiff").filter(|p| p.data.starts_with(b"II") || p.data.starts_with(b"MM")),
        // OfficeArtBlipDIB §2.2.29: a bitmap without its file header.
        0xF01F => bitmap("bmp").and_then(|p| {
            Some(PptPicture {
                data: with_bitmap_header(&p.data)?,
                ..p
            })
        }),
        // OfficeArtBlipEMF §2.2.24, OfficeArtBlipWMF §2.2.25.
        0xF01A | 0xF01B => metafile(h.typ == 0xF01A, body.get(start..)?),
        _ => None,
    }
}

/// The BITMAPFILEHEADER in front of a device-independent bitmap.
fn with_bitmap_header(dib: &[u8]) -> Option<Vec<u8>> {
    let head = u32_at(dib, 0).ok()?;
    let colors = if head == 12 {
        let bits = u16_at(dib, 10).ok()?;
        if bits <= 8 {
            3u32 << bits
        } else {
            0
        }
    } else {
        let bits = u16_at(dib, 14).ok()?;
        let used = u32_at(dib, 32).ok()?.min(256);
        let masks = if head == 40 && u32_at(dib, 16).ok()? == 3 {
            12
        } else {
            0
        };
        masks
            + 4 * if used == 0 && bits <= 8 {
                1u32 << bits
            } else {
                used
            }
    };
    let size = u32::try_from(dib.len()).ok()?.checked_add(14)?;
    let mut out = b"BM".to_vec();
    out.extend(size.to_le_bytes());
    out.extend([0; 4]);
    out.extend(head.checked_add(colors)?.checked_add(14)?.to_le_bytes());
    out.extend_from_slice(dib);
    Some(out)
}

/// The metafile after an OfficeArtMetafileHeader (§2.2.31).
fn metafile(enhanced: bool, b: &[u8]) -> Option<PptPicture> {
    /// Size of an unpacked metafile.
    const MAX: usize = 64 << 20;
    let packed = b.get(34..)?;
    let data = if *b.get(32)? == 0 {
        miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(packed, MAX).ok()?
    } else {
        packed.to_vec()
    };
    if data.len() < 18 {
        return None;
    }
    if enhanced {
        return Some(PptPicture { data, ext: "emf" });
    }
    // META_PLACEABLE ([MS-WMF] §2.3.2.3): the box and its units per inch, which the metafile
    // itself does not say.
    let side = |o: usize| i32_at(b, o).ok();
    let bounds = [side(4)?, side(8)?, side(12)?, side(16)?].map(|v| {
        i16::try_from(v.clamp(i32::from(i16::MIN), i32::from(i16::MAX))).unwrap_or_default()
    });
    let width = i64::from(bounds[2]) - i64::from(bounds[0]);
    let emu = i64::from(side(20)?).max(1);
    let inch = u16::try_from((width * 914_400 / emu).clamp(1, 32_767)).unwrap_or(96);
    let mut head = vec![0x9AC6_CDD7u32 as u16, (0x9AC6_CDD7u32 >> 16) as u16, 0];
    head.extend(bounds.map(i16::cast_unsigned));
    head.extend([inch, 0, 0]);
    head.push(head.iter().fold(0, |a, v| a ^ v));
    let mut out: Vec<u8> = head.into_iter().flat_map(u16::to_le_bytes).collect();
    out.extend(data);
    Some(PptPicture {
        data: out,
        ext: "wmf",
    })
}

/// Coordinate mapping of a group: slide = origin + (child − from) × scale.
#[derive(Debug, Clone, Copy)]
struct Map {
    from: (f64, f64),
    origin: (f64, f64),
    scale: (f64, f64),
}

impl Map {
    const IDENTITY: Map = Map {
        from: (0.0, 0.0),
        origin: (0.0, 0.0),
        scale: (1.0, 1.0),
    };

    fn apply(&self, r: [f64; 4]) -> [f64; 4] {
        let x = self.origin.0 + (r[0] - self.from.0) * self.scale.0;
        let y = self.origin.1 + (r[1] - self.from.1) * self.scale.1;
        [x, y, r[2] * self.scale.0, r[3] * self.scale.1]
    }
}

/// Anchor rectangle `[x, y, w, h]` in the parent coordinate space.
fn anchor_rect(h: &Hdr, data: &[u8]) -> Option<[f64; 4]> {
    let (l, t, r, b) = if h.typ == OA_CHILD_ANCHOR {
        // OfficeArtChildAnchor: xLeft, yTop, xRight, yBottom.
        (
            i32_at(data, 0).ok()?,
            i32_at(data, 4).ok()?,
            i32_at(data, 8).ok()?,
            i32_at(data, 12).ok()?,
        )
    } else if data.len() >= 16 {
        // RectStruct ([MS-PPT] §2.12.8). Its first two numbers are the left and the top, unlike
        // those of the small one: measured in a file of the reference application, where all four
        // sides are known from the package beside the shape.
        (
            i32_at(data, 0).ok()?,
            i32_at(data, 4).ok()?,
            i32_at(data, 8).ok()?,
            i32_at(data, 12).ok()?,
        )
    } else {
        // SmallRectStruct: top, left, right, bottom (i16).
        let s = |o: usize| u16_at(data, o).map(|v| i32::from(v.cast_signed()));
        (s(2).ok()?, s(0).ok()?, s(4).ok()?, s(6).ok()?)
    };
    Some([
        f64::from(l),
        f64::from(t),
        f64::from(r) - f64::from(l),
        f64::from(b) - f64::from(t),
    ])
}

/// What text and shapes of one drawing are read with.
#[derive(Clone, Copy)]
pub(crate) struct Env<'a> {
    pub ctx: &'a DrawCtx,
    pub scheme: &'a [u32; 8],
    pub styles: &'a Styles,
    /// Texts the shapes name by number.
    pub list: &'a [ListText<'a>],
}

/// Text of a client textbox (own atoms, or the slide list via OutlineTextRefAtom); `numbers`
/// are the automatic numbers beside the shape.
fn textbox(body: &[u8], numbers: Vec<Option<Number>>, env: &Env<'_>) -> Option<PptRichText> {
    let mut kind = TextKind::Other;
    let mut text: Option<ListText<'_>> = None;
    let mut before: Vec<(Hdr, &[u8])> = Vec::new();
    let mut reader = TextLinks::default();
    for (h, data) in children(body) {
        match h.typ {
            RT_TEXT_HEADER_ATOM => {
                kind = crate::ppt::text_kind(u32_at(data, 0).unwrap_or(4));
            }
            RT_TEXT_CHARS_ATOM | RT_TEXT_BYTES_ATOM => text = Some(ListText::new(kind, h, data)),
            RT_OUTLINE_TEXT_REF_ATOM => {
                let i = usize::try_from(i32_at(data, 0).unwrap_or(-1)).ok()?;
                text = Some(env.list.get(i)?.clone());
            }
            _ => match &mut text {
                Some(t) => t.record(&h, data, &mut reader),
                None => before.push((h, data)),
            },
        }
    }
    let mut t = text?;
    for (h, data) in before {
        t.record(&h, data, &mut reader);
    }
    if !numbers.is_empty() {
        t.numbers = numbers;
    }
    Some(rich_text(&t, env))
}

/// The StyleTextProp9Atom (§2.9.67) in the tags `___PPT9` of a shape.
fn tag_numbers(client_data: &[u8]) -> Vec<Option<Number>> {
    children(client_data)
        .into_iter()
        .filter(|(h, _)| h.typ == RT_PROG_TAGS)
        .flat_map(|(_, d)| children(d))
        .filter(|(h, _)| h.typ == RT_PROG_BINARY_TAG)
        .flat_map(|(_, d)| children(d))
        .filter(|(h, _)| h.typ == RT_BINARY_TAG_DATA)
        .flat_map(|(_, d)| children(d))
        .find(|(h, _)| h.typ == RT_STYLE_TEXT_PROP_9_ATOM)
        .map(|(_, d)| numbers(d))
        .unwrap_or_default()
}

/// The automatic numbers of the texts in the list of slides: slide id, kind of text, numbers
/// (OutlineTextProps9Container in the `___PPT9` tags of the document, [MS-PPT] §2.4.23).
pub(crate) fn outline_numbers(doc_info: &[u8]) -> Vec<OutlineNumbers> {
    const RT_OUTLINE_TEXT_PROPS_9: u16 = 0x0FAE;
    const RT_OUTLINE_TEXT_PROPS_HEADER_9: u16 = 0x0FAF;
    children(doc_info)
        .into_iter()
        .filter(|(h, _)| h.typ == RT_PROG_TAGS)
        .flat_map(|(_, d)| children(d))
        .filter(|(h, _)| h.typ == RT_PROG_BINARY_TAG)
        .flat_map(|(_, d)| children(d))
        .filter(|(h, _)| h.typ == RT_BINARY_TAG_DATA)
        .flat_map(|(_, d)| children(d))
        .filter(|(h, _)| h.typ == RT_OUTLINE_TEXT_PROPS_9)
        .take(MAX_SHAPES)
        .filter_map(|(_, d)| {
            let kids = children(d);
            let get = |t: u16| kids.iter().find(|(h, _)| h.typ == t).map(|(_, d)| *d);
            let head = get(RT_OUTLINE_TEXT_PROPS_HEADER_9)?;
            let kind = crate::ppt::text_kind(u32_at(head, 4).ok()?);
            Some((
                u32_at(head, 0).ok()?,
                kind,
                numbers(get(RT_STYLE_TEXT_PROP_9_ATOM)?),
            ))
        })
        .collect()
}

/// Slide id, kind of text and its automatic numbers.
pub(crate) type OutlineNumbers = (u32, TextKind, Vec<Option<Number>>);

/// 576 master units per inch → EMU.
fn units(v: i16) -> i64 {
    i64::from(v) * 914_400 / 576
}

/// The formatting of a paragraph with all it inherits.
fn paragraph(p: &Para, number: Option<Number>, env: &Env<'_>) -> PptParagraph {
    let left = p.left.map(units);
    PptParagraph {
        level: p.level,
        align: p.align,
        bullet: p.bullet,
        bullet_char: p
            .bullet_char
            .and_then(|c| char::from_u32(u32::from(c)))
            .filter(|c| !c.is_control()),
        bullet_font: p
            .bullet_font
            .filter(|_| p.own_font == Some(true))
            .and_then(|f| env.ctx.font(f)),
        bullet_color: p
            .bullet_color
            .filter(|_| p.own_color == Some(true))
            .and_then(|c| color(c, env.scheme)),
        // Negative: a size of its own.
        bullet_size: p
            .bullet_size
            .filter(|v| p.own_size == Some(true) && (25..=400).contains(v)),
        number: number.map(|(s, start)| (number_scheme(s), start.max(1))),
        margin_left: left,
        indent: p.first.map(|f| units(f) - left.unwrap_or(0)),
        line_spacing: p.line.map(PptSpacing::of),
        space_before: p.before.map(PptSpacing::of),
        space_after: p.after.map(PptSpacing::of),
        runs: Vec::new(),
    }
}

/// The formatting of a run with all it inherits.
fn run(c: &Char, env: &Env<'_>) -> PptRun {
    PptRun {
        text: String::new(),
        bold: c.bold == Some(true),
        italic: c.italic == Some(true),
        underline: c.underline == Some(true),
        size: c.size,
        color: c.color.and_then(|v| color(v, env.scheme)),
        font: c.font.and_then(|f| env.ctx.font(f)),
        link: None,
        hover: None,
        position: c.position.unwrap_or(0),
        field: None,
    }
}

/// The levels of text of `kind`; empty when the master says nothing about it.
pub(crate) fn levels(kind: TextKind, env: &Env<'_>) -> Vec<PptLevel> {
    if !env.styles.has(kind) {
        return Vec::new();
    }
    (0..LEVELS)
        .map(|l| {
            let (p, c) = env.styles.at(kind, u8::try_from(l).unwrap_or(0));
            PptLevel {
                para: paragraph(&p, None, env),
                run: run(&c, env),
            }
        })
        .collect()
}

/// Builds paragraphs and runs from the characters and their style runs.
fn rich_text(t: &ListText<'_>, env: &Env<'_>) -> PptRichText {
    let text: Vec<char> = if t.hdr.typ == RT_TEXT_CHARS_ATOM {
        utf16(t.chars).chars().collect()
    } else {
        crate::bytes::latin1(t.chars).chars().collect()
    };
    let (pruns, cruns) = t.style.map(|b| runs(b, text.len() + 1)).unwrap_or_default();
    let links: Vec<(usize, usize, bool, String)> = t
        .links
        .iter()
        .filter_map(|(info, a, b, over)| Some((*a, *b, *over, click(info, env.ctx)?)))
        .collect();
    let link_at = |i: usize| {
        [false, true].map(|over| {
            let mut all = links.iter().filter(|l| l.2 == over);
            all.find(|(a, b, ..)| (*a..*b).contains(&i)).map(|l| &l.3)
        })
    };
    let field_at = |i: usize| t.fields.iter().find(|(p, _)| *p == i).map(|(_, f)| *f);
    let mut paragraphs = Vec::new();
    let mut start = 0usize;
    for (i, ch) in text.iter().chain(std::iter::once(&'\r')).enumerate() {
        if *ch != '\r' {
            continue;
        }
        let ps = run_at(&pruns, start);
        let (base_para, base_char) = env.styles.at(t.kind, ps.level);
        let ruled = t.ruler.map_or_else(Para::default, |r| {
            let (left, first) = r[usize::from(ps.level).min(LEVELS - 1)];
            Para {
                left,
                first,
                ..Para::default()
            }
        });
        let ps = ps.over(&ruled).over(&base_para);
        let number = t
            .numbers
            .get(usize::from(run_at(&cruns, start).run9))
            .copied()
            .flatten();
        let mut para = paragraph(&ps, number, env);
        let mut k = start;
        while k < i {
            let cs = Char {
                run9: 0,
                ..run_at(&cruns, k)
            };
            let link = link_at(k);
            let field = field_at(k);
            let mut e = k + 1;
            while field.is_none()
                && e < i
                && field_at(e).is_none()
                && link_at(e) == link
                && (Char {
                    run9: 0,
                    ..run_at(&cruns, e)
                }) == cs
            {
                e += 1;
            }
            let s: String = text[k..e]
                .iter()
                .map(|c| if *c == '\u{b}' { '\u{2028}' } else { *c })
                .collect();
            para.runs.push(PptRun {
                text: s,
                link: link[0].cloned(),
                hover: link[1].cloned(),
                field,
                ..run(&cs.over(&base_char), env)
            });
            k = e;
        }
        paragraphs.push(para);
        start = i + 1;
    }
    PptRichText {
        kind: t.kind,
        paragraphs,
    }
}

/// The OfficeArtDgContainers of a SlideContainer or MainMasterContainer body.
fn drawings(slide: &[u8]) -> impl Iterator<Item = &[u8]> {
    children(slide)
        .into_iter()
        .filter(|(h, _)| h.typ == RT_PP_DRAWING)
        .flat_map(|(_, d)| children(d))
        .filter(|(h, _)| h.typ == OA_DG)
        .map(|(_, d)| d)
}

/// Shapes of a SlideContainer or MainMasterContainer body.
pub(crate) fn slide_shapes(slide: &[u8], env: &Env<'_>) -> Vec<PptShape> {
    let mut out = Vec::new();
    for dg in drawings(slide) {
        for (gh, spgr) in children(dg) {
            if gh.typ == OA_SPGR {
                group(spgr, Map::IDENTITY, true, 0, env, &mut out);
            }
        }
    }
    out
}

/// The background of a slide or master: the fill of the shape with the flag fBackground
/// (§2.2.40) beside the shapes.
pub(crate) fn background(slide: &[u8], env: &Env<'_>) -> Option<PptFill> {
    let sp = drawings(slide)
        .flat_map(children)
        .find(|(h, _)| h.typ == OA_SP)?
        .1;
    let mut props = env.ctx.defaults.clone();
    for (h, d) in children(sp) {
        if matches!(h.typ, OA_FOPT | OA_FOPT_2 | OA_FOPT_3) {
            props.read(&h, d);
        }
    }
    if props.flag(0x01BF, 4) == Some(false) {
        return None;
    }
    fill(&props, env)
}

/// The properties of the shapes of a master by their ids, for the shapes that take them.
pub(crate) fn shape_props(master: &[u8], ctx: &mut DrawCtx) {
    fn walk(body: &[u8], depth: usize, ctx: &mut DrawCtx) {
        if depth > MAX_GROUP_DEPTH {
            return;
        }
        for (h, d) in children(body) {
            if h.typ == OA_SPGR {
                walk(d, depth + 1, ctx);
            } else if h.typ == OA_SP && ctx.master_shapes.len() < MAX_SHAPES * 16 {
                let kids = children(d);
                let Some(id) = kids
                    .iter()
                    .find(|(h, _)| h.typ == OA_FSP)
                    .and_then(|(_, d)| u32_at(d, 0).ok())
                else {
                    continue;
                };
                let props = own_props(&kids, ctx);
                ctx.master_shapes.insert(id, props);
            }
        }
    }
    for dg in drawings(master) {
        walk(dg, 0, ctx);
    }
}

/// The properties of a shape with what it takes from its master shape (hspMaster §2.3.2.1) or,
/// without one, from the defaults of the file.
fn own_props(records: &[(Hdr, &[u8])], ctx: &DrawCtx) -> Props {
    let mut own = Props::default();
    let mut kind = 0;
    let mut placeholder = false;
    for (h, d) in records {
        match h.typ {
            OA_FSP => kind = h.instance,
            OA_FOPT | OA_FOPT_2 | OA_FOPT_3 => own.read(h, d),
            OA_CLIENT_DATA => {
                placeholder = children(d)
                    .iter()
                    .any(|(h, _)| h.typ == RT_PLACEHOLDER_ATOM);
            }
            _ => {}
        }
    }
    let master = own.get(0x0301).and_then(|id| ctx.master_shapes.get(&id));
    let mut out = match master {
        Some(m) => m.clone(),
        // The defaults are those of drawn shapes: a picture or placeholder has no line and
        // fill unless it says so.
        None if kind == PICTURE_FRAME || placeholder => Props::default(),
        None => {
            let mut d = ctx.defaults.clone();
            // A shape that says itself whether it is filled or outlined leaves a colour out when it
            // is the one of the format, white (§2.3.7.2 fillColor) or black (§2.3.8.1 lineColor),
            // not the one of the file: measured in files of the reference application.
            if own.flag(0x01BF, 4).is_some() {
                d.simple.remove(&0x0181);
            }
            if own.flag(0x01FF, 3).is_some() {
                d.simple.remove(&0x01C0);
            }
            d
        }
    };
    for (id, v) in own.simple {
        out.set(id, v);
    }
    out.complex.extend(own.complex);
    out
}

/// msosptPictureFrame.
const PICTURE_FRAME: u16 = 75;

/// The fill (§2.3.7) the properties give.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn fill(props: &Props, env: &Env<'_>) -> Option<PptFill> {
    let own = |id: u16, or: u32| colorref(props.get(id).unwrap_or(or), env.scheme);
    let (fore, back) = (own(0x0181, 0x00FF_FFFF), own(0x0183, 0x00FF_FFFF));
    let picture = || {
        let i = (props.get(0x0186)? as usize).checked_sub(1)?;
        env.ctx.blips.get(i).copied().flatten()
    };
    let solid = PptFill::Solid(fore, props.opacity(0x0182));
    Some(match props.get(0x0180).unwrap_or(0) {
        // msofillPattern, msofillTexture, msofillPicture.
        1 => picture().map_or(solid, |i| PptFill::Pattern(i, fore, back)),
        2 => picture().map_or(solid, |i| PptFill::Picture(i, true)),
        3 => picture().map_or(solid, |i| PptFill::Picture(i, false)),
        // msofillShade … msofillShadeTitle.
        kind @ 4..=8 => {
            let focus = props
                .get(0x018C)
                .map_or(0, |v| v.cast_signed().clamp(-100, 100));
            let stops = shade_stops(props, env).unwrap_or_else(|| {
                // The other colour stands at the focus, for a negative one the first.
                let (a, b) = if focus < 0 {
                    (back, fore)
                } else {
                    (fore, back)
                };
                match focus.abs() * 1000 {
                    0 => vec![(0, b), (100_000, a)],
                    100_000 => vec![(0, a), (100_000, b)],
                    f => vec![(0, a), (f, b), (100_000, a)],
                }
            });
            let share = |id: u16| {
                (props.fixed(id).unwrap_or(0.0).clamp(0.0, 1.0) * 100_000.0).round() as i32
            };
            if matches!(kind, 5 | 6) {
                let (l, t) = (share(0x018D), share(0x018E));
                let (r, b) = (100_000 - share(0x018F), 100_000 - share(0x0190));
                PptFill::Gradient {
                    stops,
                    angle: None,
                    focus: [l, t, r, b],
                }
            } else {
                // Angle 0 runs from top to bottom, a positive one turns counter-clockwise.
                let deg = 90.0 - props.fixed(0x018B).unwrap_or(0.0);
                PptFill::Gradient {
                    stops,
                    angle: Some((deg.rem_euclid(360.0) * 60_000.0).round() as i32),
                    focus: [0; 4],
                }
            }
        }
        // msofillBackground: what is behind the slide's shapes.
        9 => return None,
        _ => solid,
    })
}

/// fillShadeColors (§2.3.7.22): colours and their places.
#[allow(clippy::cast_possible_truncation)]
fn shade_stops(props: &Props, env: &Env<'_>) -> Option<Vec<(i32, u32)>> {
    let b = props.complex(0x0197)?;
    let count = usize::from(u16_at(b, 0).ok()?).min(64);
    let mut out: Vec<(i32, u32)> = (0..count)
        .map_while(|i| {
            let c = u32_at(b, 6 + i * 8).ok()?;
            let at = f64::from(i32_at(b, 10 + i * 8).ok()?) / 65_536.0;
            Some((
                (at.clamp(0.0, 1.0) * 100_000.0).round() as i32,
                colorref(c, env.scheme),
            ))
        })
        .collect();
    out.sort_by_key(|s| s.0);
    (out.len() > 1).then_some(out)
}

/// The outline (§2.3.8) the properties give.
pub(crate) fn line(props: &Props, scheme: &[u32; 8]) -> PptLine {
    // MSOLINEDASHING (§2.4.15) → ECMA-376 Part 1, §20.1.10.49 ST_PresetLineDashVal.
    const DASHES: [&str; 10] = [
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
    // MSOLINEEND (§2.4.16) → §20.1.10.33 ST_LineEndType.
    const ENDS: [&str; 5] = ["triangle", "stealth", "diamond", "oval", "arrow"];
    const SIZES: [&str; 3] = ["sm", "med", "lg"];
    let nth =
        |v: Option<u32>, names: &[&'static str]| names.get((v? as usize).checked_sub(1)?).copied();
    let size = |id: u16| {
        let i = props.get(id).unwrap_or(1) as usize;
        SIZES.get(i).copied().unwrap_or("med")
    };
    let arrow = |id: u16, w: u16, l: u16| nth(props.get(id), &ENDS).map(|k| (k, size(w), size(l)));
    PptLine {
        color: colorref(props.get(0x01C0).unwrap_or(0), scheme),
        width: props.emu(0x01CB).unwrap_or(9525),
        dash: nth(props.get(0x01CE), &DASHES),
        start: arrow(0x01D0, 0x01D2, 0x01D3),
        end: arrow(0x01D1, 0x01D4, 0x01D5),
    }
}

/// The shadow (§2.3.13) the properties give.
fn shadow(props: &Props, scheme: &[u32; 8]) -> Option<PptShadow> {
    (props.flag(0x023F, 1) == Some(true)).then(|| PptShadow {
        color: colorref(props.get(0x0201).unwrap_or(0x0080_8080), scheme),
        opacity: props.opacity(0x0204),
        dx: props.emu(0x0205).unwrap_or(25_400),
        dy: props.emu(0x0206).unwrap_or(25_400),
        blur: props.emu(0x021C).unwrap_or(0).max(0),
    })
}

/// The date, footer and number of the master a slide shows (§2.4.15): its placeholders with
/// what stands in them on this slide.
pub(crate) fn feet(master: &[PptShape], show: &Feet) -> Vec<PptShape> {
    master
        .iter()
        .filter(|s| match s.placeholder {
            Some(PptPlaceholder::Date) => show.date,
            Some(PptPlaceholder::Footer) => show.footer,
            Some(PptPlaceholder::Number) => show.number,
            _ => false,
        })
        .cloned()
        .map(|mut s| {
            fill_feet(&mut s, show);
            s
        })
        .collect()
}

/// Puts the footer and a fixed date where the text of `s` stands for them.
pub(crate) fn fill_feet(s: &mut PptShape, show: &Feet) {
    let runs = s
        .text
        .iter_mut()
        .flat_map(|t| &mut t.paragraphs)
        .flat_map(|p| &mut p.runs);
    for r in runs {
        let own = match r.field {
            Some(PptField::Footer) => Some(show.footer_text.clone().unwrap_or_default()),
            Some(PptField::Date) => show.date_text.clone(),
            _ => None,
        };
        if let Some(t) = own {
            r.text = t;
            r.field = None;
        }
    }
}

fn group(body: &[u8], map: Map, top: bool, depth: usize, env: &Env<'_>, out: &mut Vec<PptShape>) {
    if depth > MAX_GROUP_DEPTH {
        return;
    }
    let mut inner = map;
    let first = out.len();
    let mut link = [None, None];
    let mut turn = None;
    let mut number = 0;
    let mut table = false;
    let mut own: Option<(Props, [i64; 4])> = None;
    let mut look = PptGroup::default();
    for (i, (h, data)) in children(body).into_iter().enumerate() {
        if out.len() >= MAX_SHAPES {
            break;
        }
        match h.typ {
            OA_SP if i == 0 => {
                // The group's own shape: its child coordinate space (FSPGR)
                // mapped onto its anchor in the parent.
                if top {
                    continue;
                }
                let mut child: Option<[f64; 4]> = None;
                let mut anchor: Option<[f64; 4]> = None;
                let mut props = Props::default();
                let mut flags = 0;
                for (ch, cd) in children(data) {
                    match ch.typ {
                        OA_FSPGR => {
                            child = anchor_rect(
                                &Hdr {
                                    typ: OA_CHILD_ANCHOR,
                                    ..ch
                                },
                                cd,
                            );
                        }
                        OA_CLIENT_ANCHOR | OA_CHILD_ANCHOR => anchor = anchor_rect(&ch, cd),
                        OA_CLIENT_DATA => link = shape_links(cd, env.ctx),
                        OA_FSP => {
                            number = u32_at(cd, 0).unwrap_or(0);
                            flags = u32_at(cd, 4).unwrap_or(0);
                        }
                        OA_FOPT | OA_FOPT_2 | OA_FOPT_3 => props.read(&ch, cd),
                        _ => {}
                    }
                }
                // §2.3.4.37 tableProperties: fIsTable.
                table = props.get(0x039F).is_some_and(|v| v & 1 != 0);
                if let (Some(c), Some(a)) = (child, anchor) {
                    let t = crate::turn::turn(&props, flags);
                    let (rot, a) = (t.shown, upright(map.apply(a), t.on_side));
                    turn = Some((
                        (a[0] + a[2] / 2.0, a[1] + a[3] / 2.0),
                        rot,
                        flags & 0x40 != 0,
                        flags & 0x80 != 0,
                    ));
                    look.name = props.words(0x0380).unwrap_or_default();
                    look.alt = props.words(0x0381).unwrap_or_default();
                    if rot == 0.0 && !table && flags & 0xC0 == 0 {
                        #[allow(clippy::cast_possible_truncation)]
                        let emu = a.map(|v| (v * 914_400.0 / 576.0).round() as i64);
                        look.frame = Some(emu).filter(|b| b[2] > 0 && b[3] > 0);
                        own = Some((props, emu));
                    }
                    let sx = if c[2].abs() > f64::EPSILON {
                        a[2] / c[2]
                    } else {
                        1.0
                    };
                    let sy = if c[3].abs() > f64::EPSILON {
                        a[3] / c[3]
                    } else {
                        1.0
                    };
                    inner = Map {
                        from: (c[0], c[1]),
                        origin: (a[0], a[1]),
                        scale: (sx, sy),
                    };
                }
            }
            OA_SP => {
                if let Some(s) = shape(data, &inner, env) {
                    out.push(s);
                }
            }
            OA_SPGR => group(data, inner, false, depth + 1, env, out),
            _ => {}
        }
    }
    if top {
        return;
    }
    // Without a number: two groups of one level never start at the same shape.
    let id = match number {
        0 => u32::try_from(first).map_or(u32::MAX, |n| u32::MAX - 1 - n),
        n => n,
    };
    let one = own.and_then(|(props, at)| {
        let mut s = crate::ppt_own::whole(&props, at, out.get(first..)?)?;
        s.id = id;
        s.name.clone_from(&look.name);
        s.alt.clone_from(&look.alt);
        s.link = link[0].clone().or(s.link);
        s.hover = link[1].clone().or(s.hover);
        Some(s)
    });
    if let Some(s) = one {
        out.truncate(first);
        out.push(s);
        return;
    }
    for s in &mut out[first..] {
        if let Some((middle, rot, flip_h, flip_v)) = turn {
            turned(s, middle, rot, flip_h, flip_v);
            if rot != 0.0 || flip_h || flip_v {
                s.group_looks.iter_mut().for_each(|g| g.frame = None);
            }
        }
        if table {
            s.table = Some(id);
        } else {
            s.group.insert(0, id);
        }
        // A click on the group is one on each of its shapes without a link of its own.
        s.link = s.link.take().or_else(|| link[0].clone());
        s.hover = s.hover.take().or_else(|| link[1].clone());
    }
    if let Some(s) = out.get_mut(first).filter(|_| !table) {
        look.id = id;
        s.group_looks.push(look);
    }
}

/// The box of a shape: when it is `on_side` the file has it with width and height exchanged
/// about the centre.
fn upright(r: [f64; 4], on_side: bool) -> [f64; 4] {
    if on_side {
        let (cx, cy) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        return [cx - r[3] / 2.0, cy - r[2] / 2.0, r[3], r[2]];
    }
    r
}

/// Moves a shape as its group is mirrored and then turned by `rot` degrees about `middle`
/// (master units).
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn turned(s: &mut PptShape, middle: (f64, f64), rot: f64, flip_h: bool, flip_v: bool) {
    if rot == 0.0 && !flip_h && !flip_v {
        return;
    }
    let emu = 914_400.0 / 576.0;
    let (gx, gy) = (middle.0 * emu, middle.1 * emu);
    let (hw, hh) = (s.cx as f64 / 2.0, s.cy as f64 / 2.0);
    let (mut dx, mut dy) = (s.x as f64 + hw - gx, s.y as f64 + hh - gy);
    let mut own = f64::from(s.rotation) / 60_000.0;
    if flip_h {
        dx = -dx;
        s.flip_h = !s.flip_h;
        own = -own;
    }
    if flip_v {
        dy = -dy;
        s.flip_v = !s.flip_v;
        own = -own;
    }
    let (sn, cs) = rot.to_radians().sin_cos();
    s.x = (gx + dx * cs - dy * sn - hw).round() as i64;
    s.y = (gy + dx * sn + dy * cs - hh).round() as i64;
    s.rotation = ((own + rot).rem_euclid(360.0) * 60_000.0).round() as i32;
}

/// Where a click on the shape with the OfficeArtClientData `data` leads and where the pointer
/// over it does (instances 0 and 1 of its InteractiveInfo).
fn shape_links(data: &[u8], ctx: &DrawCtx) -> [Option<String>; 2] {
    let records = children(data);
    [0, 1].map(|n| {
        let mut all = records.iter();
        let (_, info) = all.find(|(h, _)| h.typ == RT_INTERACTIVE_INFO && h.instance == n)?;
        click(info, ctx)
    })
}

/// One OfficeArtSpContainer.
#[allow(clippy::too_many_lines, clippy::cast_possible_truncation)]
fn shape(body: &[u8], map: &Map, env: &Env<'_>) -> Option<PptShape> {
    let mut spt = 1u16;
    let mut id = 0;
    let mut flags = 0u32;
    let mut rect: Option<[f64; 4]> = None;
    let mut placeholder = None;
    let mut text = None;
    let mut link = [None, None];
    let mut object = None;
    let mut plays = false;
    let mut numbers = Vec::new();
    let records = children(body);
    let props = own_props(&records, env.ctx);
    for (h, data) in &records {
        match h.typ {
            OA_FSP => {
                spt = h.instance;
                id = u32_at(data, 0).unwrap_or(0);
                flags = u32_at(data, 4).unwrap_or(0);
            }
            OA_CLIENT_ANCHOR | OA_CHILD_ANCHOR => rect = anchor_rect(h, data),
            OA_CLIENT_DATA => {
                link = shape_links(data, env.ctx);
                object = env.ctx.objects.of(data);
                plays = object.is_some() && crate::ppt_objects::plays(data);
                numbers = tag_numbers(data);
                for (ch, cd) in children(data) {
                    if ch.typ == RT_PLACEHOLDER_ATOM {
                        // PlaceholderEnum (§2.13.21): of a master, then of a slide.
                        placeholder = cd.get(4).map(|p| match p {
                            0x01 | 0x0D | 0x11 => PptPlaceholder::Title,
                            0x03 | 0x0F => PptPlaceholder::CenterTitle,
                            0x04 | 0x10 => PptPlaceholder::SubTitle,
                            0x02 | 0x0E | 0x12 | 0x13 => PptPlaceholder::Body,
                            0x07 => PptPlaceholder::Date,
                            0x08 => PptPlaceholder::Number,
                            0x09 => PptPlaceholder::Footer,
                            0x0A => PptPlaceholder::Header,
                            _ => PptPlaceholder::Other,
                        });
                    }
                }
            }
            OA_CLIENT_TEXTBOX => text = Some(data),
            _ => {}
        }
    }
    let mut text = text.and_then(|t| textbox(t, numbers, env));
    if let (Some(t), Some(blob)) = (&mut text, props.complex(METRO_BLOB)) {
        crate::ppt_own::indents(blob, t);
    }
    // fDeleted and fBackground shapes, and the header of a notes page.
    if flags & (0x0008 | 0x0400) != 0 || placeholder == Some(PptPlaceholder::Header) {
        return None;
    }
    let turn = crate::turn::turn(&props, flags);
    let (rot, b) = (turn.shown, upright(map.apply(rect?), turn.on_side));
    // 576 master units per inch → EMU.
    let emu = |v: f64| (v * 914_400.0 / 576.0).round() as i64;
    let (cx, cy) = (emu(b[2]).max(0), emu(b[3]).max(0));
    let drawn = placeholder.is_none() && spt != PICTURE_FRAME;
    let filled = props.flag(0x01BF, 4).unwrap_or(drawn);
    let lined = props.flag(0x01FF, 3).unwrap_or(drawn);
    // Text boxes (msosptTextBox) without explicit fill / line properties.
    let textbox_shape = spt == 202;
    let blip = props
        .get(0x0104)
        .and_then(|i| env.ctx.blips.get((i as usize).checked_sub(1)?).copied());
    let inside = (filled && blip.is_none() && (!textbox_shape || props.get(0x0181).is_some()))
        .then(|| fill(&props, env))
        .flatten();
    let edge = (lined && (!textbox_shape || props.get(0x01C0).is_some()))
        .then(|| line(&props, env.scheme));
    let [link, hover] = link;
    let words = |id: u16| {
        let text = props.complex(id).map(utf16).unwrap_or_default();
        text.trim_end_matches('\0').to_owned()
    };
    let mut out = PptShape {
        id,
        name: words(0x0380),
        alt: words(0x0381),
        shape_type: spt,
        geometry: preset_for(spt),
        adjust: adjust(spt, &props, b[2], b[3]),
        preset: crate::ppt_own::shape_preset(&props),
        path: outline(&props, cx, cy),
        x: emu(b[0]),
        y: emu(b[1]),
        cx,
        cy,
        rotation: (rot * 60_000.0).round() as i32,
        flip_h: flags & 0x40 != 0,
        flip_v: flags & 0x80 != 0,
        fill: inside,
        line: edge,
        shadow: shadow(&props, env.scheme),
        picture: blip.flatten(),
        stands_for: None,
        object,
        plays,
        crop: [0x0102, 0x0100, 0x0103, 0x0101].map(|id| {
            let v = props.fixed(id).unwrap_or(0.0).clamp(-1.0, 1.0);
            (v * 100_000.0).round() as i32
        }),
        missing_picture: blip.is_some_and(|b| b.is_none()),
        placeholder,
        text,
        link,
        hover,
        group: Vec::new(),
        group_looks: Vec::new(),
        table: None,
        anchor: props.get(0x0087).map(|a| match a {
            1 | 4 | 6 | 8 => "ctr",
            2 | 5 | 7 | 9 => "b",
            _ => "t",
        }),
        insets: insets(&props),
        no_wrap: props.get(0x0085) == Some(2),
        fit_text: props.flag(0x00BF, 1) == Some(true),
        // MSOTXFL (§2.4.5).
        vertical: match props.get(0x0088) {
            Some(1 | 3) => Some("vert"),
            Some(2) => Some("vert270"),
            Some(5) => Some("wordArtVert"),
            _ => None,
        },
        warp: None,
    };
    if spt == PICTURE_FRAME && blip.is_some() {
        let exact = props
            .complex(METRO_BLOB)
            .and_then(|b| crate::ppt_own::exact(b, [out.x, out.y, cx, cy]));
        out.stands_for = crate::ppt_own::stands_for(&props, exact.is_some_and(|e| e.larger));
        if let Some(e) = exact.filter(|_| out.stands_for.is_some()) {
            [out.x, out.y, out.cx, out.cy] = e.frame;
        }
    }
    if let Some(warp) = text_warp(spt) {
        word_art(&mut out, warp, &props);
    }
    Some(out)
}

/// The insets of the text (§2.3.21.2–§2.3.21.5) when one is not as usual.
fn insets(props: &Props) -> Option<[i64; 4]> {
    const USUAL: [i64; 4] = [91_440, 45_720, 91_440, 45_720];
    let own: [i64; 4] =
        std::array::from_fn(|i| props.emu(0x0081 + i as u16).unwrap_or(USUAL[i]).max(0));
    (own != USUAL).then_some(own)
}

/// A shape that is a text (§2.3.22 Geometry Text properties): fill and font are the text's.
fn word_art(s: &mut PptShape, warp: &'static str, props: &Props) {
    let string = |id: u16| {
        props
            .complex(id)
            .map(|b| utf16(b).trim_end_matches('\0').to_owned())
            .filter(|t| !t.is_empty())
    };
    let Some(text) = string(0x00C0) else {
        return;
    };
    let color = match &s.fill {
        Some(PptFill::Solid(c, _) | PptFill::Pattern(_, c, _)) => Some(*c),
        Some(PptFill::Gradient { stops, .. }) => stops.first().map(|s| s.1),
        _ => None,
    };
    let run = |t: &str| PptRun {
        text: t.to_owned(),
        color,
        font: string(0x00C5),
        bold: props.flag(0x00FF, 5) == Some(true),
        italic: props.flag(0x00FF, 4) == Some(true),
        size: Some(36),
        ..PptRun::default()
    };
    s.text = Some(PptRichText {
        kind: TextKind::Other,
        paragraphs: text
            .split(['\r', '\n'])
            .filter(|l| !l.is_empty())
            .map(|l| PptParagraph {
                align: Some("ctr"),
                runs: vec![run(l)],
                ..PptParagraph::default()
            })
            .collect(),
    });
    s.warp = Some(warp);
    s.no_wrap = true;
    s.insets = Some([0; 4]);
    (s.fill, s.line, s.path) = (None, None, None);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ppt::tests::rec;

    fn atom(typ: u16, inst: u16, body: &[u8]) -> Vec<u8> {
        rec(0, inst, typ, body)
    }

    fn shapes_of(slide: &[u8], ctx: &DrawCtx) -> Vec<PptShape> {
        slide_shapes(
            slide,
            &Env {
                ctx,
                scheme: &DEFAULT_SCHEME,
                styles: &Styles::default(),
                list: &[],
            },
        )
    }

    /// Office gives some arrays a length without their head of six bytes; the name after one is
    /// the name all the same.
    #[test]
    fn the_property_after_an_array_begins_where_the_array_ends() {
        let array = [2, 0, 2, 0, 2, 0, 0x00, 0x40, 0x00, 0x80];
        let name: Vec<u8> = "Hình\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
        for len in [array.len(), array.len() - 6] {
            let mut body = Vec::new();
            for (id, n) in [(0x8146_u16, len), (0x8380, name.len())] {
                body.extend(id.to_le_bytes());
                body.extend(u32::try_from(n).unwrap().to_le_bytes());
            }
            body.extend(array);
            body.extend(&name);
            let mut p = Props::default();
            let h = Hdr {
                ver: 3,
                instance: 2,
                typ: 0xF00B,
                len: body.len(),
            };
            p.read(&h, &body);
            assert_eq!(p.complex(0x0380), Some(name.as_slice()), "{len}");
        }
    }

    #[test]
    fn anchors_in_two_sizes() {
        let h = Hdr {
            ver: 0,
            instance: 0,
            typ: OA_CLIENT_ANCHOR,
            len: 16,
        };
        let far = [2281_i32, -109_808, 3478, 111_504].map(i32::to_le_bytes);
        assert_eq!(
            anchor_rect(&h, &far.concat()),
            Some([2281.0, -109_808.0, 1197.0, 221_312.0])
        );
        let near = [864_i16, 576, 2304, 2592].map(i16::to_le_bytes);
        assert_eq!(
            anchor_rect(&h, &near.concat()),
            Some([576.0, 864.0, 1728.0, 1728.0])
        );
    }

    #[test]
    fn a_shape_takes_what_its_master_says() {
        let mut ctx = DrawCtx::default();
        // The file fills and outlines what is drawn; the master's placeholder has neither.
        ctx.defaults.set(0x0181, 0x0800_0004);
        ctx.defaults.set(0x01BF, 0x0010_0010);
        ctx.defaults.set(0x01FF, 0x0008_0008);
        let none = [(0x01BF, 0x0011_0001), (0x01FF, 0x0009_0001), (0x0087, 1)];
        let title = |id: u8| {
            let ph = atom(RT_PLACEHOLDER_ATOM, 0, &[0, 0, 0, 0, id, 0, 0, 0]);
            cont(OA_CLIENT_DATA, &ph)
        };
        let master = drawing(&[sp(1, 0x402, [0, 0, 576, 576], &none, &title(1))]);
        shape_props(&master, &mut ctx);
        let slide = drawing(&[
            sp(1, 1, [0, 0, 576, 576], &[(0x0301, 0x402)], &title(13)),
            sp(1, 2, [0, 0, 576, 576], &[], &[]),
            sp(PICTURE_FRAME, 3, [0, 0, 576, 576], &[], &[]),
            sp(
                1,
                4,
                [0, 0, 576, 576],
                &[(0x01BF, 0x0010_0010), (0x01FF, 0x0008_0008)],
                &[],
            ),
        ]);
        let out = shapes_of(&slide, &ctx);
        assert_eq!((&out[0].fill, &out[0].line), (&None, &None));
        assert_eq!(out[0].anchor, Some("ctr"));
        assert_eq!(out[1].fill, Some(PptFill::Solid(0xBB_E0E3, 100_000)));
        assert!(out[1].line.is_some());
        assert_eq!((&out[2].fill, &out[2].line), (&None, &None));
        // Filled and outlined by its own words without a colour: white and black.
        assert_eq!(out[3].fill, Some(PptFill::Solid(0xFF_FFFF, 100_000)));
        assert_eq!(out[3].line.as_ref().map(|l| l.color), Some(0));
    }

    #[test]
    fn fills_lines_and_shadows() {
        let shapes = [sp(
            1,
            1,
            [0, 0, 576, 576],
            &[
                (0x0180, 7),
                (0x0181, 0x00_00FF),
                (0x0183, 0x00_FFFF),
                (0x018C, 100),
                (0x01CE, 6),
                (0x01D1, 5),
                (0x0205, 12_700),
                (0x023F, 0x0003_0002),
            ],
            &[],
        )];
        let s = shapes_of(&drawing(&shapes), &DrawCtx::default()).remove(0);
        // Red above, yellow below.
        assert_eq!(
            s.fill,
            Some(PptFill::Gradient {
                stops: vec![(0, 0xFF_0000), (100_000, 0xFF_FF00)],
                angle: Some(5_400_000),
                focus: [0; 4],
            })
        );
        let l = s.line.unwrap();
        assert_eq!(
            (l.dash, l.end),
            (Some("dash"), Some(("arrow", "med", "med")))
        );
        assert_eq!(s.shadow.map(|s| (s.dx, s.blur)), Some((12_700, 0)));
    }

    fn cont(typ: u16, body: &[u8]) -> Vec<u8> {
        rec(0x0F, 0, typ, body)
    }

    /// OfficeArtFOPT with simple properties.
    pub fn opt(props: &[(u16, u32)]) -> Vec<u8> {
        let mut b = Vec::new();
        for (id, v) in props {
            b.extend(id.to_le_bytes());
            b.extend(v.to_le_bytes());
        }
        rec(3, u16::try_from(props.len()).unwrap_or(0), OA_FOPT, &b)
    }

    /// A shape container: type, anchor (master units l, t, r, b), properties, extra records.
    pub fn sp(spt: u16, id: u32, rect: [i32; 4], props: &[(u16, u32)], extra: &[u8]) -> Vec<u8> {
        let mut fsp = id.to_le_bytes().to_vec();
        fsp.extend(0x0A00u32.to_le_bytes()); // fHaveAnchor | fHaveSpt
        let mut b = rec(2, spt, OA_FSP, &fsp);
        b.extend(opt(props));
        let mut a = Vec::new();
        for v in [rect[1], rect[0], rect[2], rect[3]] {
            a.extend(v.to_le_bytes());
        }
        b.extend(atom(OA_CLIENT_ANCHOR, 0, &a));
        b.extend_from_slice(extra);
        cont(OA_SP, &b)
    }

    /// PPDrawing with the given shape containers (patriarch first).
    pub fn drawing(shapes: &[Vec<u8>]) -> Vec<u8> {
        let mut fsp = 1024u32.to_le_bytes().to_vec();
        fsp.extend(0x0005u32.to_le_bytes()); // fGroup | fPatriarch
        let mut spgr = cont(OA_SP, &rec(2, 0, OA_FSP, &fsp));
        for s in shapes {
            spgr.extend_from_slice(s);
        }
        cont(RT_PP_DRAWING, &cont(OA_DG, &cont(OA_SPGR, &spgr)))
    }

    /// A text box with one style run of `n` characters (bold, 24 pt, RGB colour).
    pub fn styled_text(text: &str, color: u32) -> Vec<u8> {
        let chars: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let n = u32::try_from(text.encode_utf16().count() + 1).unwrap_or(0);
        let mut st = Vec::new();
        // One paragraph run: centred.
        st.extend(n.to_le_bytes());
        st.extend(0u16.to_le_bytes());
        st.extend((1u32 << 11).to_le_bytes());
        st.extend(1u16.to_le_bytes());
        // One character run: bold + size + colour.
        st.extend(n.to_le_bytes());
        st.extend((1u32 | (1 << 17) | (1 << 18)).to_le_bytes());
        st.extend(1u16.to_le_bytes());
        st.extend(24u16.to_le_bytes());
        st.extend([(color >> 16) as u8, (color >> 8) as u8, color as u8, 0xFE]);
        let mut tb = atom(RT_TEXT_HEADER_ATOM, 0, &4u32.to_le_bytes());
        tb.extend(atom(RT_TEXT_CHARS_ATOM, 0, &chars));
        tb.extend(atom(RT_STYLE_TEXT_PROP_ATOM, 0, &st));
        cont(OA_CLIENT_TEXTBOX, &tb)
    }

    /// A PNG BLIP record (OfficeArtBlipPNG, one UID).
    pub fn png_blip(png: &[u8]) -> Vec<u8> {
        let mut b = vec![0u8; 16];
        b.push(0xFF);
        b.extend_from_slice(png);
        rec(0, 0x6E0, 0xF01E, &b)
    }

    /// PPDrawingGroup with an embedded BLIP store.
    pub fn drawing_group_rec(blips: &[Vec<u8>]) -> Vec<u8> {
        let mut store = Vec::new();
        for b in blips {
            let mut f = vec![6u8, 6];
            f.extend([0u8; 16]);
            f.extend(0u16.to_le_bytes());
            f.extend(u32::try_from(b.len()).unwrap_or(0).to_le_bytes());
            f.extend(1u32.to_le_bytes());
            f.extend(0u32.to_le_bytes());
            f.extend([0u8, 0, 0, 0]);
            f.extend_from_slice(b);
            store.extend(rec(2, 6, OA_FBSE, &f));
        }
        let n = u16::try_from(blips.len()).unwrap_or(0);
        cont(0x040B, &cont(OA_DGG, &rec(0x0F, n, OA_BSTORE, &store)))
    }

    /// An InteractiveInfo container: hyperlink id, action, jump and hyperlink type.
    fn info(instance: u16, link: u32, action: u8, jump: u8, kind: u8) -> Vec<u8> {
        let mut b = 0u32.to_le_bytes().to_vec();
        b.extend(link.to_le_bytes());
        b.extend([action, 0, jump, 0, kind, 0, 0, 0]);
        rec(
            0x0F,
            instance,
            RT_INTERACTIVE_INFO,
            &atom(RT_INTERACTIVE_INFO_ATOM, 0, &b),
        )
    }

    #[test]
    fn links_of_shapes_groups_and_text() {
        let utf = |s: &str| -> Vec<u8> { s.encode_utf16().flat_map(u16::to_le_bytes).collect() };
        let link = |id: u32, strings: &[(u16, &str)]| {
            let mut b = atom(RT_EXTERNAL_HYPERLINK_ATOM, 0, &id.to_le_bytes());
            for (instance, s) in strings {
                b.extend(atom(RT_CSTRING, *instance, &utf(s)));
            }
            cont(RT_EXTERNAL_HYPERLINK, &b)
        };
        let list = [
            link(1, &[(0, "Site"), (1, "https://example.com/"), (3, "top")]),
            link(2, &[(0, "Two"), (3, "257,2,Slide 2")]),
            link(3, &[(3, "999,9,Gone")]),
        ]
        .concat();
        let ctx = DrawCtx {
            links: hyperlinks(&list, &[256, 257]),
            ..DrawCtx::default()
        };
        assert_eq!(ctx.links.len(), 2);

        // An action of a macro or a program and its name, laid out as the reference app does.
        let named = |instance: u16, action: u8, name: &str| {
            let mut b = [0u8; 8].to_vec();
            b.extend([action, 0, 0, 0, 0xFF, 0, 0, 0]);
            let mut kids = atom(RT_INTERACTIVE_INFO_ATOM, 0, &b);
            kids.extend(atom(RT_CSTRING, 2, &utf(name)));
            rec(0x0F, instance, RT_INTERACTIVE_INFO, &kids)
        };

        // "go two": the word "two" jumps to the second slide.
        let mut text = atom(RT_TEXT_HEADER_ATOM, 0, &4u32.to_le_bytes());
        text.extend(atom(RT_TEXT_CHARS_ATOM, 0, &utf("go two")));
        text.extend(info(0, 2, 4, 0, 7));
        let range = [3u32.to_le_bytes(), 6u32.to_le_bytes()].concat();
        text.extend(atom(RT_TEXT_INTERACTIVE_INFO_ATOM, 0, &range));
        // The pointer over "go" ends the show.
        text.extend(info(1, 0, 3, 6, 0xFF));
        let range = [0u32.to_le_bytes(), 2u32.to_le_bytes()].concat();
        text.extend(atom(RT_TEXT_INTERACTIVE_INFO_ATOM, 1, &range));
        let data = |i: Vec<u8>| cont(OA_CLIENT_DATA, &i);
        let child = |id: u32, extra: &[u8]| sp(1, id, [0, 0, 288, 288], &[], extra);
        // A group with a link of its own around a shape without one and one that ends the show.
        let mut head = rec(2, 0, OA_FSP, &[0; 8]);
        head.extend(data(info(0, 1, 4, 0, 8)));
        let mut group = cont(OA_SP, &head);
        group.extend(child(3, &[]));
        group.extend(child(4, &data(info(0, 0, 3, 6, 0xFF))));
        let shapes = [
            child(2, &cont(OA_CLIENT_TEXTBOX, &text)),
            cont(OA_SPGR, &group),
            // The pointer over it; a program and a macro; one without a name.
            child(5, &data(info(1, 1, 4, 0, 8))),
            child(
                6,
                &data([named(0, 2, "notepad.exe a.txt"), named(1, 1, "Do%20It")].concat()),
            ),
            child(7, &data(info(0, 0, 2, 0, 0xFF))),
        ];
        let out = shapes_of(&drawing(&shapes), &ctx);
        let runs: Vec<_> = out[0].text.as_ref().unwrap().paragraphs[0]
            .runs
            .iter()
            .map(|r| (r.text.as_str(), r.link.as_deref(), r.hover.as_deref()))
            .collect();
        let end = Some("ppaction://hlinkshowjump?jump=endshow");
        let expected = [
            ("go", None, end),
            (" ", None, None),
            ("two", Some("#2"), None),
        ];
        assert_eq!(runs, expected);
        let clicks: Vec<_> = out
            .iter()
            .map(|s| (s.group.len(), s.link.as_deref()))
            .collect();
        assert_eq!(
            clicks,
            [
                (0, None),
                (1, Some("https://example.com/#top")),
                (1, Some("ppaction://hlinkshowjump?jump=endshow")),
                (0, None),
                (0, Some("ppaction://program?notepad.exe a.txt")),
                (0, None),
            ]
        );
        let hovers: Vec<_> = out.iter().filter_map(|s| s.hover.as_deref()).collect();
        assert_eq!(
            hovers,
            ["https://example.com/#top", "ppaction://macro?name=Do%20It"]
        );
    }

    #[test]
    fn shapes_with_fill_line_rotation_and_text() {
        let red = 0x0000_00C0u32; // OfficeArtCOLORREF r=0xC0
        let shapes = [
            sp(
                3,
                1025,
                [576, 576, 1152, 864],
                &[
                    (0x0181, red),
                    (0x01C0, 0x0800_0001), // scheme index 1 (text colour)
                    (0x01CB, 25_400),
                    (0x0004, 30 << 16),
                ],
                &styled_text("Xin chào", 0x00_70C0),
            ),
            // Not filled, no line.
            sp(
                1,
                1026,
                [0, 0, 288, 288],
                &[(0x01BF, 0x0010_0000), (0x01FF, 0x0008_0000)],
                &[],
            ),
        ];
        let d = drawing(&shapes);
        let ctx = DrawCtx::default();
        let out = shapes_of(&d, &ctx);
        assert_eq!(out.len(), 2);
        let e = &out[0];
        assert_eq!(e.geometry, "ellipse");
        assert_eq!((e.x, e.y, e.cx, e.cy), (914_400, 914_400, 914_400, 457_200));
        assert_eq!(e.rotation, 30 * 60_000);
        assert_eq!(e.fill, Some(PptFill::Solid(0xC0_0000, 100_000)));
        let l = e.line.as_ref().unwrap();
        assert_eq!((l.color, l.width), (0, 25_400));
        let t = e.text.as_ref().unwrap();
        assert_eq!(t.paragraphs[0].align, Some("ctr"));
        let r = &t.paragraphs[0].runs[0];
        assert_eq!(r.text, "Xin chào");
        assert!(r.bold);
        assert_eq!(r.size, Some(24));
        assert_eq!(r.color, Some(0x00_70C0));
        assert_eq!(out[1].fill, None);
        assert_eq!(out[1].line, None);
    }

    #[test]
    fn rotated_bounds_and_groups_are_mapped() {
        // 90° rotation: stored bounds are those of the rotated shape.
        let s = sp(1, 1025, [0, 0, 100, 200], &[(0x0004, 90 << 16)], &[]);
        // A group whose child space 0..1000 maps onto slide 576..1152.
        let mut fspgr = Vec::new();
        for v in [0i32, 0, 1000, 1000] {
            fspgr.extend(v.to_le_bytes());
        }
        let mut gfsp = 2000u32.to_le_bytes().to_vec();
        gfsp.extend(0x0201u32.to_le_bytes());
        let mut gsp = rec(1, 0, OA_FSPGR, &fspgr);
        gsp.extend(rec(2, 0, OA_FSP, &gfsp));
        let mut a = Vec::new();
        for v in [576i32, 576, 1152, 1152] {
            a.extend(v.to_le_bytes());
        }
        gsp.extend(atom(OA_CLIENT_ANCHOR, 0, &a));
        // wzName and wzDescription.
        let words = |s: &str| -> Vec<u8> {
            s.encode_utf16()
                .chain([0])
                .flat_map(u16::to_le_bytes)
                .collect()
        };
        let (name, alt) = (words("Nhóm"), words("Hai khối"));
        let mut fopt = Vec::new();
        for (id, v) in [(0x0380_u16, &name), (0x0381, &alt)] {
            fopt.extend((id | 0x8000).to_le_bytes());
            fopt.extend(u32::try_from(v.len()).unwrap().to_le_bytes());
        }
        fopt.extend([name, alt].concat());
        gsp.extend(rec(3, 2, OA_FOPT, &fopt));
        let mut child_fsp = 2001u32.to_le_bytes().to_vec();
        child_fsp.extend(0x0A02u32.to_le_bytes());
        let mut child = rec(2, 1, OA_FSP, &child_fsp);
        let mut ca = Vec::new();
        for v in [500i32, 500, 1000, 1000] {
            ca.extend(v.to_le_bytes());
        }
        child.extend(atom(OA_CHILD_ANCHOR, 0, &ca));
        let mut grp = cont(OA_SP, &gsp);
        grp.extend(cont(OA_SP, &child));
        let group = cont(OA_SPGR, &grp);
        let out = shapes_of(&drawing(&[s, group]), &DrawCtx::default());
        assert_eq!(out.len(), 2);
        // 100 × 200 bounds rotated 90°: 200 × 100 shape about the same centre.
        let emu = |v: i64| v * 914_400 / 576;
        assert_eq!((out[0].cx, out[0].cy), (emu(200), emu(100)));
        assert_eq!(out[0].x, emu(-50));
        // Child at 500..1000 of 0..1000 → 864..1152 master units.
        assert_eq!((out[1].x, out[1].cx), (emu(864), emu(288)));
        // The group is as large as it says, not as its shapes are.
        let look = PptGroup {
            id: 2000,
            name: "Nhóm".into(),
            alt: "Hai khối".into(),
            frame: Some([emu(576), emu(576), emu(576), emu(576)]),
        };
        assert_eq!(
            (&out[1].group, &out[1].group_looks),
            (&vec![2000], &vec![look])
        );
        assert_eq!(out[0].group_looks, Vec::new());
    }

    #[test]
    fn blip_store_pictures() {
        let png = crate::ppt::tests::tiny_png();
        let dg = drawing_group_rec(&[png_blip(&png), rec(0, 0x3D4, 0xF01A, &[0; 60])]);
        let mut pics = Vec::new();
        let mut ctx = DrawCtx::default();
        drawing_group(&dg[8..], None, &mut pics, &mut ctx);
        assert_eq!(pics.len(), 1);
        assert_eq!(pics[0].ext, "png");
        assert_eq!(pics[0].data, png);
        assert_eq!(ctx.blips, vec![Some(0), None]);
        let shapes = [
            sp(75, 1025, [0, 0, 576, 576], &[(0x0104, 1)], &[]),
            sp(75, 1026, [0, 0, 576, 576], &[(0x0104, 2)], &[]),
        ];
        let out = shapes_of(&drawing(&shapes), &ctx);
        assert_eq!(out[0].picture, Some(0));
        assert!(out[1].missing_picture);
    }
}
