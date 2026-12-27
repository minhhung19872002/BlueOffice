//! Draw tab of BlueDoc (CORE-INK-001): hand drawing on the pages. Every stroke is a floating
//! object of its own whose media is an InkML part ([`bo_model::ink`], [MS-ODRAWXML] §2.1.4), so
//! that selecting, moving, turning, hiding and undoing it work as for any drawing object; the
//! InkML, the erasers and the shape recogniser are those of BlueSlide.
//!
//! Commands (`cmd`, one undo step each): `inkInfo` (the ink of the document in page points),
//! `addInk`, `eraseInk`, `moveInk`, `deleteInk`, `inkToShapes`, and `hideInk` (Review › Hide Ink:
//! a view setting, not saved), `insertCanvas` (Draw › Drawing Canvas, `crate::doc_canvas`). Their
//! answer is [`DocInkOut`] in `ink`.

use crate::doc_canvas::{Canvas, DocCanvas};
use crate::edit::EditResult;
use crate::slide_edit::ink::{tip_parts, InkStrokeIn, InkStrokeOut};
use crate::slide_edit::ink_recognize::{self as rec, Fit, Pt, Recognized, ShapeKind};
use crate::{EngineError, Result};
use bo_drawingml::geom::Seg;
use bo_drawingml::ink::{
    paint, reach, tips, EraseMode, InkDoc, NewStroke, Placement, Tip, TipAt, Trace,
};
use bo_edit::ink::DrawingChange;
use bo_layout::LineSource;
use bo_model::shape_style::{LineArrow, LineFormat, ShapeStyle};
use bo_model::{Anchor, Block, Color, Document, Emu, Image, RunContent, Shape, ShapeLine};
use bo_render::{PageList, PathSeg};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// EMU per point.
const EMU_PT: f64 = 12_700.0;
/// Stacking order of the first object drawn in a document (§20.4.2.3 `relativeHeight`), and the
/// step between two objects, as the writer numbers the others.
const LAYER_BASE: u32 = 251_658_240;
const LAYER_STEP: u32 = 1_024;

/// Body paragraph and index-text offset of a drawing object.
pub type At = (usize, usize);
/// An ink object as the commands name it: its [`At`], and for ink on a canvas its number there.
pub type InkRef = Vec<usize>;
type R<T> = std::result::Result<T, String>;

/// Ink commands of a document.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DocInkCommand {
    /// The ink of the document → `ink`.
    InkInfo {
        /// Also this page drawn without its ink (for the replay).
        #[serde(default)]
        backdrop: Option<usize>,
    },
    /// Draw one stroke on a page (page points), in front of everything there.
    AddInk {
        /// The page, from 0.
        page: usize,
        /// The stroke.
        stroke: InkStrokeIn,
        /// A recognised stroke becomes the matching shape instead of ink.
        #[serde(default)]
        auto_shape: bool,
        /// With `autoShape`: a line made just before that the stroke may be an arrowhead of.
        #[serde(default)]
        attach_to: Option<At>,
    },
    /// Erase along a path of a page.
    EraseInk {
        /// The page, from 0.
        page: usize,
        /// Path of the eraser (page points).
        points: Vec<[f64; 2]>,
        /// Radius of the eraser (points).
        radius: f64,
        /// Whole strokes or only the points under the eraser.
        #[serde(default)]
        mode: EraseMode,
    },
    /// Move ink by (`dx`, `dy`) points.
    MoveInk {
        /// The ink objects.
        objects: Vec<InkRef>,
        /// Their [`DocInkObject::part`]s, in the same order: when one is not there any more,
        /// nothing is done.
        #[serde(default)]
        parts: Vec<String>,
        /// To the right.
        dx: f64,
        /// Down.
        dy: f64,
    },
    /// Delete ink objects.
    DeleteInk {
        /// The ink objects; empty: all ink of the document.
        #[serde(default)]
        objects: Vec<InkRef>,
        /// As in `moveInk`.
        #[serde(default)]
        parts: Vec<String>,
    },
    /// Turn recognised strokes into shapes.
    InkToShapes {
        /// The ink objects; empty: all ink of the document.
        #[serde(default)]
        objects: Vec<InkRef>,
        /// As in `moveInk`.
        #[serde(default)]
        parts: Vec<String>,
    },
    /// Put a drawing canvas into the text at the caret.
    InsertCanvas,
    /// Hide the ink of the document or show it again (view only).
    HideInk {
        /// Hidden.
        hidden: bool,
    },
}

const COMMANDS: [&str; 8] = [
    "inkInfo",
    "addInk",
    "eraseInk",
    "moveInk",
    "deleteInk",
    "inkToShapes",
    "insertCanvas",
    "hideInk",
];

/// Ink of the document.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DocInkOut {
    /// The ink objects from the bottom up (absent after `addInk`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub objects: Option<Vec<DocInkObject>>,
    /// The drawing canvases, with `objects`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canvases: Option<Vec<DocCanvas>>,
    /// Ink is hidden.
    pub hidden: bool,
    /// The page drawn without its ink.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<PageList>,
    /// The shapes strokes were turned into.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub converted: Option<DocInkConverted>,
}

/// One ink object of the main text.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocInkObject {
    /// Number in this list.
    pub id: usize,
    /// The place it stands at in the text, and its number on the canvas there.
    pub at: InkRef,
    /// The part its strokes are in: another object standing at `at` later has another one.
    pub part: String,
    /// Page, from 0.
    pub page: usize,
    /// Its name, if it was given one.
    pub name: String,
    /// Frame `[x, y, w, h]` (page points).
    pub rect: [f64; 4],
    /// Strokes in page points.
    pub strokes: Vec<InkStrokeOut>,
}

/// What `inkToShapes` / `addInk` with `autoShape` made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DocInkConverted {
    /// The shapes.
    pub shapes: Vec<DocInkShape>,
    /// Strokes that stayed ink.
    pub kept: usize,
}

/// A shape made from ink.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocInkShape {
    /// Its place in the text (`addInk` only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<At>,
    /// What it was recognised as.
    pub kind: ShapeKind,
}

pub(crate) fn emu(pt: f64) -> i64 {
    (pt * EMU_PT).round() as i64
}

/// The ink of `bytes` drawn on a page of the frame's size (EMU).
pub(crate) fn page_of(bytes: &[u8], (w, h): (i64, i64)) -> Option<PageList> {
    let traces = InkDoc::parse(bytes)?.traces();
    let (w, h) = ((w as f64 / EMU_PT).max(0.01), (h as f64 / EMU_PT).max(0.01));
    let place = Placement::fit(&traces, w, h)?;
    let mut commands = Vec::new();
    for p in paint(&traces, &place) {
        let segs = p.segs.iter().map(path_seg).collect();
        bo_render::push_ink(&mut commands, segs, p.color, p.opacity, p.multiply);
    }
    Some(PageList {
        width: w as f32,
        height: h as f32,
        commands,
    })
}

fn path_seg(s: &Seg) -> PathSeg {
    match *s {
        Seg::Move(x, y) => PathSeg::M(x as f32, y as f32),
        Seg::Line(x, y) => PathSeg::L(x as f32, y as f32),
        Seg::Quad(a, b, x, y) => PathSeg::Q(a as f32, b as f32, x as f32, y as f32),
        Seg::Cubic(a, b, c, d, x, y) => {
            PathSeg::C(a as f32, b as f32, c as f32, d as f32, x as f32, y as f32)
        }
        Seg::Close => PathSeg::Z,
    }
}

/// PNG of ink for the formats that have no vector drawing (HTML, EPUB, ODF).
/// The picture is larger than the frame on each side by the points it returns, as the pen is drawn
/// around the frame.
fn png_of(bytes: &[u8], size: (i64, i64), fonts: &bo_text::FontManager) -> Option<(Vec<u8>, f64)> {
    let mut page = page_of(bytes, size)?;
    let edge = reach(&InkDoc::parse(bytes)?.traces());
    let frame = [edge as f32, edge as f32, page.width, page.height];
    let place = crate::smartart::placed(&page, frame, 0.0);
    page.commands.insert(0, place);
    page.commands.push(bo_render::Command::PopTransform);
    page.width += 2.0 * edge as f32;
    page.height += 2.0 * edge as f32;
    let none = std::collections::BTreeMap::<String, Vec<u8>>::new();
    let png = bo_raster::render_page_png_with(&page, fonts, 3.0, &none).ok()?;
    Some((png, edge))
}

/// [`retain_images`] over the body, the headers and footers and the notes of `doc`.
pub(crate) fn retain_all_images(doc: &mut Document, f: &mut dyn FnMut(&mut Image) -> bool) {
    for s in &mut doc.sections {
        retain_images(&mut s.blocks, f);
        for set in [&mut s.headers, &mut s.footers] {
            for b in [&mut set.default, &mut set.first, &mut set.even]
                .into_iter()
                .flatten()
            {
                retain_images(b, f);
            }
        }
    }
    for b in doc.footnotes.values_mut().chain(doc.endnotes.values_mut()) {
        retain_images(b, f);
    }
}

/// Call `f` for every drawing object of `blocks`; the object goes when it says no.
fn retain_images(blocks: &mut [Block], f: &mut dyn FnMut(&mut Image) -> bool) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                for r in &mut p.runs {
                    r.content.retain_mut(|c| match c {
                        RunContent::Image(i) => {
                            if let Some(t) = i.shape.as_mut().and_then(|s| s.text.as_mut()) {
                                retain_images(t, f);
                            }
                            f(i)
                        }
                        _ => true,
                    });
                }
            }
            Block::Table(t) => {
                for c in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
                    retain_images(&mut c.blocks, f);
                }
            }
            Block::Opaque(_) => {}
        }
    }
}

/// A turn about a point (degrees clockwise).
#[derive(Debug, Clone, Copy)]
struct Turn {
    center: (f64, f64),
    sin: f64,
    cos: f64,
}

impl Turn {
    fn new(rotation: i32, center: (f64, f64)) -> Turn {
        // 60 000ths of a degree (§20.1.10.3 ST_Angle).
        let (sin, cos) = (f64::from(rotation) / 60_000.0).to_radians().sin_cos();
        Turn { center, sin, cos }
    }

    fn map(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let (dx, dy) = (x - self.center.0, y - self.center.1);
        (
            self.center.0 + dx * self.cos - dy * self.sin,
            self.center.1 + dx * self.sin + dy * self.cos,
        )
    }
}

/// An ink object found in the document.
struct Obj {
    at: At,
    img: Image,
    page: usize,
    /// Stacking order.
    layer: u32,
    /// Where the unturned frame is (page points).
    rect: [f64; 4],
    doc: InkDoc,
    traces: Vec<Trace>,
    place: Placement,
    /// The canvas it is on, with its number there.
    on: Option<(Canvas, usize)>,
}

impl Obj {
    fn new(at: At, img: Image, page: usize, rect: [f64; 4], doc: InkDoc) -> Option<Obj> {
        let traces = doc.traces();
        let place = Placement::fit(&traces, rect[2], rect[3])?;
        Some(Obj {
            layer: img.anchor.as_ref().map_or(0, |a| a.relative_height),
            at,
            img,
            page,
            rect,
            doc,
            traces,
            place,
            on: None,
        })
    }

    /// What the commands call it.
    fn name(&self) -> InkRef {
        let (para, at) = self.at;
        match &self.on {
            Some((_, n)) => vec![para, at, *n],
            None => vec![para, at],
        }
    }

    fn turn(&self) -> Turn {
        let [x, y, w, h] = self.rect;
        Turn::new(self.img.rotation, (x + w / 2.0, y + h / 2.0))
    }

    /// The samples of a trace on the page.
    fn page_tips(&self, t: &Trace) -> Vec<TipAt> {
        let turn = self.turn();
        tips(t, &self.place)
            .into_iter()
            .map(|mut p| {
                (p.x, p.y) = turn.map((p.x + self.rect[0], p.y + self.rect[1]));
                p
            })
            .collect()
    }

    /// The object showing `doc` instead, what is left of its ink staying where it is; `None`
    /// when nothing is left. The media name is the caller's. With its frame on the page.
    fn with(&self, doc: &InkDoc) -> Option<(Image, [f64; 4])> {
        let traces = doc.traces();
        let (np, size) = Placement::natural(&traces)?;
        if traces.iter().all(|t| t.samples.is_empty()) {
            return None;
        }
        let s = self.place.scale;
        let [x, y, ..] = self.rect;
        // The new frame inside the old one, unturned.
        let (left, top) = (
            x + (np.min.0 - self.place.min.0) * s.0,
            y + (np.min.1 - self.place.min.1) * s.1,
        );
        let (w, h) = (size.0 * s.0, size.1 * s.1);
        // It turns about its own centre.
        let c = self.turn().map((left + w / 2.0, top + h / 2.0));
        let mut img = self.img.clone();
        img.width = Emu(emu(w).max(1));
        img.height = Emu(emu(h).max(1));
        let rect = [c.0 - w / 2.0, c.1 - h / 2.0, w, h];
        self.shift(&mut img, rect[0] - x, rect[1] - y);
        img.src = None;
        Some((img, rect))
    }

    /// Move the anchor of `img` (a copy of this object's, or what takes its place).
    fn shift(&self, img: &mut Image, dx: f64, dy: f64) {
        let Some(a) = img.anchor.as_mut() else { return };
        // §20.4.2.12 posOffset replaces an alignment.
        if a.h_align.take().is_some() {
            a.h_relative = "page".into();
            a.x = Emu(emu(self.rect[0]));
        }
        if a.v_align.take().is_some() {
            a.v_relative = "page".into();
            a.y = Emu(emu(self.rect[1]));
        }
        a.x = Emu(a.x.0 + emu(dx));
        a.y = Emu(a.y.0 + emu(dy));
    }
}

/// An object with its unturned frame on the page.
type Placed = (Image, [f64; 4]);

/// Colour, width (points) and opacity a converted shape is drawn with.
struct Pen {
    color: String,
    width: f64,
    opacity: f64,
}

fn color(hex: &str) -> Color {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    let [_, r, g, b] = v.to_be_bytes();
    Color { r, g, b }
}

fn arrow() -> LineArrow {
    LineArrow {
        kind: "triangle".into(),
        ..LineArrow::default()
    }
}

/// The shape a stroke was recognised as (§20.1.9.18 prstGeom without fill, the outline in the
/// pen's colour and width) and its frame on the page, without an anchor.
fn shape_of(r: &Recognized, pen: &Pen) -> (Image, [f64; 4]) {
    let mut format = LineFormat {
        cap: "rnd".into(),
        join: "round".into(),
        ..LineFormat::default()
    };
    let mut shape = Shape {
        preset: r.kind.preset().into(),
        line: Some(ShapeLine {
            // Hundredths of a point: InkML stores widths in its own units.
            width: Emu(emu((pen.width.clamp(0.25, 200.0) * 100.0).round() / 100.0)),
            color: color(&pen.color),
            dash: None,
        }),
        insets: Shape::INSETS,
        anchor: bo_model::TextAnchor::Center,
        ..Shape::default()
    };
    let (rect, rotation) = match r.fit {
        Fit::Line {
            from,
            to,
            head_from,
            head_to,
        } => {
            // §20.1.7.6 xfrm: from the top left to the bottom right, flipped to run otherwise.
            shape.flip_h = to.0 < from.0;
            shape.flip_v = to.1 < from.1;
            format.head = head_from.then(arrow);
            format.tail = head_to.then(arrow);
            (
                [
                    from.0.min(to.0),
                    from.1.min(to.1),
                    (to.0 - from.0).abs(),
                    (to.1 - from.1).abs(),
                ],
                0,
            )
        }
        Fit::Frame {
            center,
            w,
            h,
            rot,
            adj,
        } => {
            if let Some(a) = adj {
                shape.adjust = vec![("adj".into(), (a.clamp(0.0, 1.0) * 100_000.0).round() as i64)];
            }
            (
                [
                    center.0 - w / 2.0,
                    center.1 - h / 2.0,
                    w.max(1.0),
                    h.max(1.0),
                ],
                (rot.rem_euclid(360.0) * 60_000.0).round() as i32 % 21_600_000,
            )
        }
    };
    shape.style = Some(Box::new(ShapeStyle {
        line_format: Some(format),
        line_alpha: (pen.opacity < 1.0).then(|| (pen.opacity * 100_000.0).round() as i32),
        ..ShapeStyle::default()
    }));
    let img = Image {
        rotation,
        shape: Some(Box::new(shape)),
        ..frame(String::new(), rect)
    };
    (img, rect)
}

/// An object of the size of `rect` showing `media`.
pub(crate) fn frame(media: String, rect: [f64; 4]) -> Image {
    Image {
        media,
        width: Emu(emu(rect[2]).max(0)),
        height: Emu(emu(rect[3]).max(0)),
        anchor: None,
        crop: None,
        rotation: 0,
        description: String::new(),
        shape: None,
        format: None,
        ole: None,
        label: None,
        src: None,
    }
}

/// A path given by a host: finite points of a sensible size and number.
fn sane(points: &[[f64; 2]]) -> bool {
    !points.is_empty()
        && points.len() <= 100_000
        && points
            .iter()
            .flatten()
            .all(|v| v.is_finite() && v.abs() < 1e6)
}

impl crate::Engine {
    /// The ink objects of the main text, from the bottom up.
    fn ink_objects(&self) -> Vec<Obj> {
        let Some(s) = self.session.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for para in 0..s.paragraph_count() {
            let Some(p) = bo_model::index::para_by_id(s.doc(), para) else {
                continue;
            };
            if !p.runs.iter().flat_map(|r| &r.content).any(|c| {
                matches!(c, bo_model::RunContent::Image(i) if bo_model::ink::is_ink_name(&i.media))
            }) {
                continue;
            }
            let text = bo_model::index::para_index_text(p);
            for (at, _) in text
                .char_indices()
                .filter(|(_, ch)| *ch == bo_model::index::OBJECT)
            {
                let Some(img) = s
                    .drawing(para, at)
                    .filter(|i| bo_model::ink::is_ink_name(&i.media) && !i.is_hidden())
                else {
                    continue;
                };
                let (Some(doc), Some((page, f))) = (
                    s.doc().media.get(&img.media).and_then(|b| InkDoc::parse(b)),
                    self.object_frame(para, at),
                ) else {
                    continue;
                };
                out.extend(Obj::new(
                    (para, at),
                    img.clone(),
                    page,
                    f.map(f64::from),
                    doc,
                ));
            }
        }
        for c in self.canvases() {
            for i in c.ink() {
                let rect = c.on_page(i.rect);
                let Some(doc) = s.doc().media.get(&i.part).and_then(|b| InkDoc::parse(b)) else {
                    continue;
                };
                let mut img = frame(i.part, rect);
                img.rotation = i.rotation;
                if let Some(mut o) = Obj::new(c.place.at, img, c.place.page, rect, doc) {
                    // Stacked as its canvas is.
                    o.layer = c.img.anchor.as_ref().map_or(0, |a| a.relative_height);
                    o.on = Some((c.clone(), i.index));
                    out.push(o);
                }
            }
        }
        out.sort_by_key(|o| o.layer);
        out
    }

    fn ink_list(&self) -> Vec<DocInkObject> {
        self.ink_objects()
            .iter()
            .enumerate()
            .map(|(id, o)| DocInkObject {
                id,
                at: o.name(),
                part: o.img.media.clone(),
                page: o.page,
                name: o
                    .img
                    .label
                    .as_ref()
                    .map(|l| l.name.clone())
                    .unwrap_or_default(),
                rect: o.rect,
                strokes: o
                    .traces
                    .iter()
                    .map(|t| InkStrokeOut {
                        points: o
                            .page_tips(t)
                            .iter()
                            .map(|p| [p.x, p.y, 2.0 * p.rx.max(p.ry)])
                            .collect(),
                        times: t.samples.iter().map(|s| s.t).collect(),
                        color: t.brush.hex(),
                        opacity: t.brush.opacity(),
                        highlighter: t.brush.is_highlighter(),
                        rect_tip: t.brush.tip == Tip::Rectangle,
                        tip: tip_parts(&t.brush, o.page_tips(t).first().map(|p| (p.rx, p.ry))),
                    })
                    .collect(),
            })
            .collect()
    }

    fn canvas_list(&self) -> Vec<DocCanvas> {
        self.canvases().into_iter().map(|c| c.place).collect()
    }

    /// Names for `n` new ink parts.
    fn ink_names(&self, n: usize) -> Vec<String> {
        let Some(s) = self.session.as_ref() else {
            return Vec::new();
        };
        (s.part_number_start(1)..)
            .map(|k| bo_model::ink::ink_name("/word", k))
            .filter(|c| !s.doc().media.contains_key(c))
            .take(n)
            .collect()
    }

    /// The stacking order above every object of the document.
    fn top_layer(&self) -> u32 {
        self.session
            .as_ref()
            .and_then(|s| {
                crate::media::all_images(s.doc())
                    .iter()
                    .filter_map(|i| i.anchor.as_ref())
                    .map(|a| a.relative_height)
                    .max()
            })
            .map_or(LAYER_BASE, |h| h.saturating_add(LAYER_STEP).max(LAYER_BASE))
    }

    /// The body paragraph a drawing at height `y` of `page` hangs on: the last one that starts
    /// above it, else the first of the page; paragraphs of table cells only when there is no
    /// other. With the top of its first line.
    fn ink_anchor(&self, page: usize, y: f64) -> Option<(usize, f64)> {
        let s = self.session.as_ref()?;
        let layout = self.layout()?;
        let page = layout.pages.get(page)?;
        // Where the first line of each paragraph starts: after the drawings that stand before
        // its text.
        let mut first: HashMap<u32, u32> = HashMap::new();
        for l in layout.pages.iter().flat_map(|p| &p.lines) {
            if let LineSource::Body(p) = l.source {
                let at = first.entry(p).or_insert(l.start);
                *at = l.start.min(*at);
            }
        }
        let starts: Vec<(usize, f64, bool)> = page
            .lines
            .iter()
            .filter(|l| matches!(l.source, LineSource::Body(p) if first.get(&p) == Some(&l.start)))
            .filter_map(|l| match l.source {
                LineSource::Body(p) => {
                    let para = p as usize;
                    let path = bo_model::index::para_path(s.doc(), para)?;
                    Some((para, f64::from(l.top), path.len() > 2))
                }
                _ => None,
            })
            .collect();
        let pick = |cells: bool| {
            let of = || starts.iter().filter(move |s| s.2 == cells);
            of().filter(|s| s.1 <= y)
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .or_else(|| of().min_by(|a, b| a.1.total_cmp(&b.1)))
        };
        pick(false).or_else(|| pick(true)).map(|s| (s.0, s.1))
    }

    /// Put `img` (with its media `part`) on `page` at the place of `rect`, in front of all other
    /// objects (§20.4.2.3 anchor, no wrapping), as one undo step. Returns its place in the text
    /// and the pages that changed.
    pub(crate) fn place_drawing(
        &mut self,
        page: usize,
        rect: [f64; 4],
        mut img: Image,
        part: Option<(String, Arc<Vec<u8>>)>,
    ) -> R<(At, Vec<usize>)> {
        let (para, top) = self.ink_anchor(page, rect[1]).ok_or("inkPlace")?;
        let left = self
            .session
            .as_ref()
            .and_then(|s| {
                let path = bo_model::index::para_path(s.doc(), para)?;
                let section = s.doc().sections.get(*path.first()?)?;
                Some(f64::from(section.page.margin_left.to_pt()))
            })
            .unwrap_or(72.0);
        img.anchor = Some(Anchor {
            h_relative: "column".into(),
            v_relative: "paragraph".into(),
            x: Emu(emu(rect[0] - left)),
            y: Emu(emu(rect[1] - top)),
            dist: [Emu(0), Emu(0), Emu(114_300), Emu(114_300)],
            relative_height: self.top_layer(),
            ..Anchor::default()
        });
        let s = self.session.as_mut().ok_or("inkPlace")?;
        let since = s.history_len();
        s.insert_drawing(para, img, part)
            .map_err(|e| e.to_string())?;
        let mut dirty = self.relayout().map_err(|e| e.to_string())?;
        // Columns, cells and indents move the reference: put it where it was drawn.
        let at = (para, 0);
        let (on, f) = self.object_frame(para, 0).ok_or("inkPlace")?;
        let (dx, dy) = (rect[0] - f64::from(f[0]), rect[1] - f64::from(f[1]));
        if on == page && (dx.abs() > 0.02 || dy.abs() > 0.02) {
            let s = self.session.as_mut().ok_or("inkPlace")?;
            s.edit_drawing(para, 0, |i| {
                if let Some(a) = i.anchor.as_mut() {
                    a.x = Emu(a.x.0 + emu(dx));
                    a.y = Emu(a.y.0 + emu(dy));
                }
            })
            .map_err(|e| e.to_string())?;
            s.merge_history_since(since);
            for p in self.relayout().map_err(|e| e.to_string())? {
                if !dirty.contains(&p) {
                    dirty.push(p);
                }
            }
        }
        Ok((at, dirty))
    }

    fn add_ink(&mut self, page: usize, s: &InkStrokeIn) -> R<Vec<usize>> {
        let stroke = NewStroke {
            points: s.points.clone(),
            pressure: s.pressure.clone(),
            times: s.times.clone(),
            color: s.color.clone(),
            width: s.width.clamp(0.1, 200.0),
            highlighter: s.highlighter,
        };
        let doc = InkDoc::from_strokes(&[stroke]);
        let (place, size) = Placement::natural(&doc.traces()).ok_or("badInk")?;
        let rect = [place.min.0, place.min.1, size.0, size.1];
        let name = self.ink_names(1).pop().ok_or("badInk")?;
        let part = (name.clone(), Arc::new(doc.to_bytes()));
        if let Some(c) = self.canvas_under(page, rect) {
            let item = c.ink_item(name, rect, 0);
            return self.draw_on_canvas(&c, item, Some(part));
        }
        self.place_drawing(page, rect, frame(name, rect), Some(part))
            .map(|(_, d)| d)
    }

    /// A stroke as an arrowhead of the line at `attach`, or as the shape it looks like; `None`
    /// when it is neither.
    fn add_auto(
        &mut self,
        page: usize,
        s: &InkStrokeIn,
        attach: Option<At>,
    ) -> R<Option<(DocInkShape, Vec<usize>)>> {
        if s.highlighter {
            return Ok(None);
        }
        let pts: Vec<Pt> = s.points.iter().map(|p| (p[0], p[1])).collect();
        if let Some((at, to_end)) = attach.and_then(|at| {
            let (from, to) = self.line_ends(at, page)?;
            Some((at, rec::head_end(from, to, &pts)?))
        }) {
            let session = self.session.as_mut().ok_or("inkPlace")?;
            session
                .edit_drawing(at.0, at.1, |i| {
                    let Some(sh) = i.shape.as_deref_mut() else {
                        return;
                    };
                    let f = sh
                        .style
                        .get_or_insert_with(Box::default)
                        .line_format
                        .get_or_insert_with(LineFormat::default);
                    // The second stroke of a head is taken in by the first.
                    let end = if to_end { &mut f.tail } else { &mut f.head };
                    end.get_or_insert_with(arrow);
                })
                .map_err(|e| e.to_string())?;
            let dirty = self.relayout().map_err(|e| e.to_string())?;
            let made = DocInkShape {
                at: Some(at),
                kind: ShapeKind::Arrow,
            };
            return Ok(Some((made, dirty)));
        }
        let Some(r) = rec::recognize_stroke(&pts) else {
            return Ok(None);
        };
        let pen = Pen {
            color: s.color.clone(),
            width: s.width,
            opacity: 1.0,
        };
        let (img, rect) = shape_of(&r, &pen);
        let (at, dirty) = if let Some(c) = self.canvas_under(page, rect) {
            let item = c.object_item(img, rect);
            (None, self.draw_on_canvas(&c, item, None)?)
        } else {
            let (at, dirty) = self.place_drawing(page, rect, img, None)?;
            (Some(at), dirty)
        };
        let made = DocInkShape { at, kind: r.kind };
        Ok(Some((made, dirty)))
    }

    /// The ends of the line shape at `at`, when it is on `page`.
    fn line_ends(&self, at: At, page: usize) -> Option<(Pt, Pt)> {
        let img = self.session.as_ref()?.drawing(at.0, at.1)?;
        let sh = img.shape.as_deref().filter(|s| s.preset == "line")?;
        let (on, f) = self.object_frame(at.0, at.1)?;
        if on != page || img.rotation != 0 {
            return None;
        }
        let [x, y, w, h] = f.map(f64::from);
        let (x0, x1) = if sh.flip_h { (x + w, x) } else { (x, x + w) };
        let (y0, y1) = if sh.flip_v { (y + h, y) } else { (y, y + h) };
        Some(((x0, y0), (x1, y1)))
    }

    /// Put `changed` ink (with what else comes in the place of the object, and where on the page)
    /// into the document.
    fn put_ink(&mut self, changed: Vec<(&Obj, Option<InkDoc>, Vec<Placed>)>) -> R<()> {
        let mut names = self.ink_names(changed.len()).into_iter();
        let mut parts = Vec::new();
        let mut changes = Vec::new();
        // What is on a canvas changes with it, all of one canvas at once.
        let mut on: BTreeMap<At, (&Canvas, BTreeMap<usize, Vec<_>>)> = BTreeMap::new();
        for (o, doc, extra) in changed {
            let mut to = Vec::new();
            if let Some((doc, (mut img, rect))) = doc.and_then(|d| o.with(&d).map(|i| (d, i))) {
                let name = names.next().ok_or("badInk")?;
                img.media.clone_from(&name);
                parts.push((name, Arc::new(doc.to_bytes())));
                to.push((img, rect));
            }
            to.extend(extra);
            if let Some((canvas, n)) = &o.on {
                let items = to
                    .into_iter()
                    .map(|(img, rect)| {
                        if img.shape.is_some() {
                            canvas.object_item(img, rect)
                        } else {
                            canvas.ink_item(img.media, rect, img.rotation)
                        }
                    })
                    .collect();
                let of = on.entry(o.at).or_insert((canvas, BTreeMap::new()));
                of.1.insert(*n, items);
            } else {
                let to = to.into_iter().map(|t| t.0).collect();
                changes.push(DrawingChange { at: o.at, to });
            }
        }
        for (canvas, replace) in on.into_values() {
            let (change, tree) = self
                .canvas_change(canvas, &replace, &[], &parts)
                .ok_or("inkPlace")?;
            changes.push(change);
            parts.push(tree);
        }
        if changes.is_empty() {
            return Ok(());
        }
        let s = self.session.as_mut().ok_or("inkPlace")?;
        s.change_drawings(changes, parts)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn erase_ink(
        &mut self,
        page: usize,
        points: &[[f64; 2]],
        radius: f64,
        mode: EraseMode,
    ) -> R<()> {
        let path: Vec<Pt> = points.iter().map(|p| (p[0], p[1])).collect();
        let radius = if radius.is_finite() {
            radius.clamp(0.0, 500.0)
        } else {
            0.0
        };
        let objects = self.ink_objects();
        let changed = objects
            .iter()
            .filter(|o| o.page == page)
            .filter_map(|o| {
                let tips: Vec<Vec<TipAt>> = o.traces.iter().map(|t| o.page_tips(t)).collect();
                let doc = o.doc.erased(&tips, &path, radius, mode)?;
                Some((o, Some(doc), Vec::new()))
            })
            .collect();
        self.put_ink(changed)
    }

    fn move_ink(&mut self, at: &[InkRef], dx: f64, dy: f64) -> R<()> {
        if !dx.is_finite() || !dy.is_finite() || dx.abs() > 1e5 || dy.abs() > 1e5 {
            return Err("badInk".into());
        }
        let mut changes = Vec::new();
        let mut parts = Vec::new();
        let mut on: BTreeMap<At, (Canvas, BTreeMap<usize, Vec<_>>)> = BTreeMap::new();
        for o in self.ink_objects() {
            if !at.contains(&o.name()) {
                continue;
            }
            if let Some((canvas, n)) = &o.on {
                // It stays on its canvas.
                let [x, y, w, h] = o.rect;
                let (dx, dy) = canvas.keep(o.rect, dx, dy);
                let item =
                    canvas.ink_item(o.img.media.clone(), [x + dx, y + dy, w, h], o.img.rotation);
                on.entry(o.at)
                    .or_insert_with(|| (canvas.clone(), BTreeMap::new()))
                    .1
                    .insert(*n, vec![item]);
            } else if o.img.anchor.is_some() {
                let mut img = o.img.clone();
                o.shift(&mut img, dx, dy);
                changes.push(DrawingChange {
                    at: o.at,
                    to: vec![img],
                });
            }
        }
        for (canvas, replace) in on.into_values() {
            let (change, tree) = self
                .canvas_change(&canvas, &replace, &[], &parts)
                .ok_or("noInk")?;
            changes.push(change);
            parts.push(tree);
        }
        if changes.is_empty() {
            return Err("noInk".into());
        }
        let s = self.session.as_mut().ok_or("noInk")?;
        s.change_drawings(changes, parts)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn ink_to_shapes(&mut self, at: &[InkRef]) -> R<DocInkConverted> {
        let objects: Vec<Obj> = self
            .ink_objects()
            .into_iter()
            .filter(|o| at.is_empty() || at.contains(&o.name()))
            .collect();
        let mut gone: Vec<Vec<usize>> = vec![Vec::new(); objects.len()];
        let mut extra: Vec<Vec<Placed>> = vec![Vec::new(); objects.len()];
        let mut out = DocInkConverted::default();
        let mut pages: Vec<usize> = objects.iter().map(|o| o.page).collect();
        pages.sort_unstable();
        pages.dedup();
        for page in pages {
            // The strokes of the page: (object, trace).
            let mut refs = Vec::new();
            for (oi, o) in objects.iter().enumerate().filter(|(_, o)| o.page == page) {
                for (ti, t) in o.traces.iter().enumerate() {
                    if t.brush.is_highlighter() {
                        out.kept += 1;
                    } else {
                        refs.push((oi, ti));
                    }
                }
            }
            let pts: Vec<Vec<Pt>> = refs
                .iter()
                .map(|&(o, t)| {
                    let o = &objects[o];
                    o.page_tips(&o.traces[t])
                        .iter()
                        .map(|p| (p.x, p.y))
                        .collect()
                })
                .collect();
            let units = rec::recognize_strokes(&pts);
            out.kept += refs.len() - units.iter().map(|u| u.strokes.len()).sum::<usize>();
            for u in units {
                // The first stroke (the shaft of an arrow) gives the pen and the place.
                let Some(&(oi, ti)) = u.strokes.first().and_then(|&i| refs.get(i)) else {
                    continue;
                };
                let o = &objects[oi];
                let brush = &o.traces[ti].brush;
                let pen = Pen {
                    color: brush.hex(),
                    width: brush.width * o.place.scale.0.midpoint(o.place.scale.1),
                    opacity: brush.opacity(),
                };
                let (mut img, rect) = shape_of(&u.rec, &pen);
                img.anchor.clone_from(&o.img.anchor);
                o.shift(&mut img, rect[0] - o.rect[0], rect[1] - o.rect[1]);
                extra[oi].push((img, rect));
                for &(o, t) in u.strokes.iter().filter_map(|&i| refs.get(i)) {
                    gone[o].push(t);
                }
                out.shapes.push(DocInkShape {
                    at: None,
                    kind: u.rec.kind,
                });
            }
        }
        let changed = objects
            .iter()
            .zip(gone)
            .zip(extra)
            .filter(|((_, g), _)| !g.is_empty())
            .map(|((o, mut g), e)| {
                g.sort_unstable();
                g.dedup();
                let mut doc = o.doc.clone();
                doc.remove_traces(&g);
                (o, Some(doc), e)
            })
            .collect();
        self.put_ink(changed)?;
        Ok(out)
    }

    /// Review › Hide Ink: whether the ink of the document is left out of its pages.
    #[must_use]
    pub fn doc_hide_ink(&self) -> bool {
        self.hide_ink
    }

    /// Hide the ink of the document or show it again: a view setting that is not saved; hidden
    /// ink is not printed or exported either, what is seen being what comes out. Returns
    /// whether it changed (the host draws the pages again).
    pub fn set_doc_hide_ink(&mut self, hide: bool) -> bool {
        if self.hide_ink == hide {
            return false;
        }
        self.hide_ink = hide;
        for c in &mut self.doc_display {
            c.take();
        }
        true
    }

    /// Why ink cannot be changed now, if so.
    fn ink_refusal(&self) -> Option<String> {
        let s = self.session.as_ref()?;
        (self.sec.read_only
            || self.sec.regions_enforced()
            || self.doc_restricted().is_some()
            || s.forms_locked())
        .then(|| self.sec.refusal().to_owned())
    }

    /// The objects a command names are those its host saw: a command sent before the answer to
    /// the one before may name places other ink has moved to.
    fn ink_is(&self, at: &[InkRef], parts: &[String]) -> R<()> {
        if parts.is_empty() {
            return Ok(());
        }
        let all = self.ink_objects();
        let known = at.len() == parts.len()
            && at
                .iter()
                .zip(parts)
                .all(|(a, p)| all.iter().any(|o| o.name() == *a && o.img.media == *p));
        known.then_some(()).ok_or_else(|| "noInk".to_owned())
    }

    /// Run an ink command; `None` when `v` is not one.
    pub(crate) fn doc_ink_command(&mut self, v: &serde_json::Value) -> Result<Option<EditResult>> {
        let name = v.get("cmd").and_then(serde_json::Value::as_str);
        if self.session.is_none() || !name.is_some_and(|n| COMMANDS.contains(&n)) {
            return Ok(None);
        }
        let cmd: DocInkCommand = serde_json::from_value(v.clone())
            .map_err(|e| EngineError::BadCommand(e.to_string()))?;
        match cmd {
            DocInkCommand::InkInfo { backdrop } => {
                let mut r = self.query_result()?;
                r.ink = Some(Box::new(DocInkOut {
                    objects: Some(self.ink_list()),
                    canvases: Some(self.canvas_list()),
                    hidden: self.hide_ink,
                    backdrop: backdrop.and_then(|p| self.page_without_ink(p)),
                    converted: None,
                }));
                return Ok(Some(r));
            }
            DocInkCommand::HideInk { hidden } => {
                let changed = self.set_doc_hide_ink(hidden);
                let mut r = self.query_result()?;
                if changed {
                    r.dirty = (0..self.doc_display.len()).collect();
                }
                r.ink = Some(Box::new(DocInkOut {
                    hidden: self.hide_ink,
                    ..DocInkOut::default()
                }));
                return Ok(Some(r));
            }
            _ => {}
        }
        if let Some(e) = self.ink_refusal() {
            let mut r = self.query_result()?;
            r.error = Some(e);
            return Ok(Some(r));
        }
        // Drawing goes on the pages of the document, whatever was being edited.
        self.close_text_box()?;
        self.close_header_footer()?;
        self.close_note()?;
        // New ink is seen.
        let shown = matches!(cmd, DocInkCommand::AddInk { .. }) && self.set_doc_hide_ink(false);
        let mut dirty = Vec::new();
        let mut out = DocInkOut::default();
        let mut list = true;
        let error = match cmd {
            DocInkCommand::AddInk {
                page,
                stroke,
                auto_shape,
                attach_to,
            } => {
                list = false;
                if !sane(&stroke.points) || !stroke.width.is_finite() {
                    Err("badInk".to_owned())
                } else {
                    let made = if auto_shape {
                        self.add_auto(page, &stroke, attach_to)
                    } else {
                        Ok(None)
                    };
                    match made {
                        Ok(Some((shape, d))) => {
                            dirty = d;
                            out.converted = Some(DocInkConverted {
                                shapes: vec![shape],
                                kept: 0,
                            });
                            Ok(())
                        }
                        Ok(None) => self.add_ink(page, &stroke).map(|d| dirty = d),
                        Err(e) => Err(e),
                    }
                }
            }
            DocInkCommand::EraseInk {
                page,
                points,
                radius,
                mode,
            } => {
                if sane(&points) {
                    self.erase_ink(page, &points, radius, mode)
                } else {
                    Err("badInk".to_owned())
                }
            }
            DocInkCommand::MoveInk {
                objects,
                parts,
                dx,
                dy,
            } => self
                .ink_is(&objects, &parts)
                .and_then(|()| self.move_ink(&objects, dx, dy)),
            DocInkCommand::DeleteInk { objects, parts } => {
                self.ink_is(&objects, &parts).and_then(|()| {
                    let all = self.ink_objects();
                    let changed = all
                        .iter()
                        .filter(|o| objects.is_empty() || objects.contains(&o.name()))
                        .map(|o| (o, None, Vec::new()))
                        .collect();
                    self.put_ink(changed)
                })
            }
            DocInkCommand::InkToShapes { objects, parts } => self
                .ink_is(&objects, &parts)
                .and_then(|()| self.ink_to_shapes(&objects))
                .map(|c| out.converted = Some(c)),
            DocInkCommand::InsertCanvas => self.insert_canvas(),
            DocInkCommand::InkInfo { .. } | DocInkCommand::HideInk { .. } => Ok(()),
        }
        .err();
        for p in self.relayout()? {
            if !dirty.contains(&p) {
                dirty.push(p);
            }
        }
        if shown {
            dirty = (0..self.doc_display.len()).collect();
        }
        if list {
            out.objects = Some(self.ink_list());
            out.canvases = Some(self.canvas_list());
        }
        out.hidden = self.hide_ink;
        let mut r = self.edit_result(dirty, (None, None, None), error)?;
        r.ink = Some(Box::new(out));
        r.collab = self.collab_after_edit();
        Ok(Some(r))
    }

    /// The document with its ink, drawing canvases, charts and SmartArt as pictures, for the
    /// formats that know none of them; hidden ink is left out.
    pub fn document_with_pictures(&self) -> Result<Cow<'_, Document>> {
        Ok(self.document_with_charts()?.0)
    }

    /// [`Self::document_with_pictures`] and the charts behind its pictures, by media part.
    pub(crate) fn document_with_charts(
        &self,
    ) -> Result<(
        Cow<'_, Document>,
        std::collections::BTreeMap<String, bo_odf::OdpChart>,
    )> {
        let mut charts = std::collections::BTreeMap::new();
        let doc = self.document().ok_or(EngineError::NoDocument)?;
        if !doc.media.iter().any(|(k, b)| {
            bo_model::ink::is_ink_name(k)
                || (bo_model::diagram::is_group_name(k) && bo_docx::is_canvas(b))
                || self.smartart_png.get(k).is_some()
        }) {
            return Ok((Cow::Borrowed(doc), charts));
        }
        let accents = self.doc_accents();
        let mut out = doc.clone();
        let mut pictures = std::collections::BTreeMap::new();
        let mut f = |i: &mut Image| {
            let group = doc
                .media
                .get(&i.media)
                .filter(|_| bo_model::diagram::is_group_name(&i.media));
            if group.is_some_and(|t| bo_docx::is_canvas(t)) {
                let png = self
                    .smartart_png
                    .canvas_png(&i.media, !self.hide_ink, &self.fonts);
                let Some(png) = png else { return true };
                i.media = i
                    .media
                    .replace("/shapegroups/drawing", "/media/canvas")
                    .replace(".xml", ".png");
                i.src = None;
                pictures.insert(i.media.clone(), Arc::new(png));
                return true;
            }
            if !bo_model::ink::is_ink_name(&i.media) {
                // A chart or a diagram, drawn as it shows on the page; groups of shapes stay.
                let png = (group.is_none() && i.shape.is_none())
                    .then(|| self.smartart_png.get(&i.media))
                    .flatten();
                if let Some(png) = png {
                    let name = i.media.trim_start_matches("/word/").replace('/', "-");
                    let name = format!("/word/media/{}.png", name.trim_end_matches(".xml"));
                    let pt = |v: bo_model::Emu| v.0 as f64 / 12_700.0;
                    let size = (pt(i.width), pt(i.height));
                    let chart = doc
                        .media
                        .get(&i.media)
                        .filter(|_| bo_model::chart_part::is_chart_name(&i.media))
                        .and_then(|b| crate::odf_chart::of_part(b, &i.media, size, &accents));
                    if let Some(c) = chart {
                        charts.insert(name.clone(), c);
                    }
                    i.media = name;
                    i.src = None;
                    pictures.insert(i.media.clone(), Arc::new(png.to_vec()));
                }
                return true;
            }
            if self.hide_ink {
                return false;
            }
            let Some((png, edge)) = doc
                .media
                .get(&i.media)
                .and_then(|b| png_of(b, (i.width.0, i.height.0), &self.fonts))
            else {
                return false;
            };
            let edge = emu(edge);
            i.width = Emu(i.width.0 + 2 * edge);
            i.height = Emu(i.height.0 + 2 * edge);
            if let Some(a) = i.anchor.as_mut() {
                a.x = Emu(a.x.0 - edge);
                a.y = Emu(a.y.0 - edge);
            }
            i.media = i.media.replace("/ink/", "/media/").replace(".xml", ".png");
            i.src = None;
            pictures.insert(i.media.clone(), Arc::new(png));
            true
        };
        retain_all_images(&mut out, &mut f);
        out.media.extend(pictures);
        Ok((Cow::Owned(out), charts))
    }

    /// The display list of a page without its ink.
    fn page_without_ink(&self, index: usize) -> Option<PageList> {
        let page = self.layout.document().pages.get(index)?;
        let mut list = bo_render::build_page_list(page, &self.fonts);
        self.smartart_png.vectorize(&mut list, true);
        Some(list)
    }
}
