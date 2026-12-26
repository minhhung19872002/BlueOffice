//! Slide → display list (prompt §5.5). Coordinates in points, y down.

use crate::inherit::{
    chain, clr_map_of, effective_body, effective_props, show_master_shapes, theme_of, Level,
    TextStyleStack,
};
use crate::text_layout::{draw_text, draw_text_fx, TextEnv};
use crate::{PptxError, Result};
use bo_drawingml::color::{resolve, ColorContext};
use bo_drawingml::geom::{evaluate, rect_geometry, Evaluated, FillMode, Seg};
use bo_drawingml::props::parse_effects;
use bo_layout::{ArrowDeco, LineDeco, PathPaint, ARROW_MIN_LINE};
use bo_model::slide::{
    Background, BlipFill, Color, CommonSlideData, Effect, Fill, GradientFill, GraphicContent,
    GraphicFrame, Line, OuterShadow, Presentation, Rel, ShapeNode, ShapeStyle, Table, TextBody,
    Theme, Xfrm,
};
use bo_render::{Command, GradientStop, PageList, Paint, PathSeg, Rgba, Stroke};
use bo_text::FontManager;
use std::collections::BTreeMap;

const EMU_PT: f64 = 12_700.0;

pub mod flat;
mod picture;

/// Options for [`render_slide`].
#[derive(Debug, Clone, Default)]
pub struct RenderOptions {
    /// Skip text (thumbnail fast path).
    pub skip_text: bool,
    /// Draw only these top-level shapes of the slide (`cNvPr@id`), without
    /// background, master and layout shapes (clipboard pictures).
    pub only: Option<Vec<u32>>,
    /// Draw one layer of the slide show: the slide's top-level shapes
    /// `start..end` and, with `backdrop`, the background and the master and
    /// layout shapes under them (animated shapes get a layer of their own).
    pub layer: Option<ShapeRange>,
    /// Leave out ink content parts (ink replay draws them itself).
    pub hide_ink: bool,
    /// Hyperlinks followed in the running show ([`crate::link_key`]): their text is
    /// drawn in the theme's followed-hyperlink colour (§20.1.6.2 folHlink).
    pub followed: Vec<String>,
    /// Draw only some elements of one chart or SmartArt frame (`cNvPr@id`): a slide show building
    /// it element by element (ECMA-376 Part 1, §19.5 bldGraphic).
    pub element_mask: Option<(u32, ElementMask)>,
    /// Leave the background out (§19.3.1.1 bg): the page stays transparent
    /// under the shapes (zoom previews with `showBg="0"`, [MS-PPTX] §2.3.x zmPr).
    pub no_background: bool,
    /// Where charts stand: a chart of a document is drawn through a slide of its own.
    pub charts: bo_sheet::chart::Place,
}

/// The elements of a chart or SmartArt frame drawn (see [`RenderOptions::element_mask`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElementMask {
    /// Data points `(series, point)` of a chart (series counted across its plot groups).
    ChartPoints(Vec<(usize, usize)>),
    /// Top-level shapes of a SmartArt drawing, by index.
    DiagramShapes(Vec<usize>),
}

/// Top-level shapes `start..end` of a slide, optionally over its backdrop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShapeRange {
    /// Index of the first top-level shape drawn.
    pub start: usize,
    /// Index one past the last top-level shape drawn.
    pub end: usize,
    /// Also draw the backdrop (background, master and layout shapes).
    pub backdrop: bool,
}

/// 2D affine transform `[a, b, c, d, e, f]`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Aff([f64; 6]);

impl Aff {
    const ID: Aff = Aff([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    fn translate(x: f64, y: f64) -> Aff {
        Aff([1.0, 0.0, 0.0, 1.0, x, y])
    }
    /// `self ∘ o` (apply `o` first).
    fn then(self, o: Aff) -> Aff {
        let [a, b, c, d, e, f] = self.0;
        let [a2, b2, c2, d2, e2, f2] = o.0;
        Aff([
            a * a2 + c * b2,
            b * a2 + d * b2,
            a * c2 + c * d2,
            b * c2 + d * d2,
            a * e2 + c * f2 + e,
            b * e2 + d * f2 + f,
        ])
    }
    fn apply(self, x: f64, y: f64) -> (f64, f64) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }
    fn is_translation(self) -> bool {
        let [a, b, c, d, _, _] = self.0;
        (a - 1.0).abs() < 1e-9 && b.abs() < 1e-9 && c.abs() < 1e-9 && (d - 1.0).abs() < 1e-9
    }
    /// Rotation (clockwise, 60000ths °) and flips about the centre of a w × h box.
    fn rot_flip(w: f64, h: f64, rot: i32, flip_h: bool, flip_v: bool) -> Aff {
        let ang = f64::from(rot) / 60_000.0 * std::f64::consts::PI / 180.0;
        let (s, c) = ang.sin_cos();
        let sx = if flip_h { -1.0 } else { 1.0 };
        let sy = if flip_v { -1.0 } else { 1.0 };
        // translate(center) · rotate · scale(flip) · translate(−center)
        Aff::translate(w / 2.0, h / 2.0)
            .then(Aff([c, s, -s, c, 0.0, 0.0]))
            .then(Aff([sx, 0.0, 0.0, sy, 0.0, 0.0]))
            .then(Aff::translate(-w / 2.0, -h / 2.0))
    }
    fn to_f32(self) -> [f32; 6] {
        self.0.map(|v| v as f32)
    }
}

/// Coordinate context for nested groups (§20.1.7.5 chOff/chExt).
#[derive(Clone, Copy)]
struct Frame {
    aff: Aff,
    /// child (x, y) → (off_x + (x − ch_x)·sx, off_y + (y − ch_y)·sy), in points.
    off: (f64, f64),
    ch: (f64, f64),
    scale: (f64, f64),
}

impl Frame {
    fn root() -> Frame {
        Frame {
            aff: Aff::ID,
            off: (0.0, 0.0),
            ch: (0.0, 0.0),
            scale: (1.0, 1.0),
        }
    }
    /// Map an xfrm to (x, y, w, h) in the frame's affine input space.
    fn rect(&self, x: &Xfrm) -> Option<(f64, f64, f64, f64)> {
        let (ox, oy) = x.off?;
        let (cx, cy) = x.ext?;
        let px = self.off.0 + (ox as f64 / EMU_PT - self.ch.0) * self.scale.0;
        let py = self.off.1 + (oy as f64 / EMU_PT - self.ch.1) * self.scale.1;
        Some((
            px,
            py,
            cx as f64 / EMU_PT * self.scale.0,
            cy as f64 / EMU_PT * self.scale.1,
        ))
    }
    /// Full transform of a shape box (local 0..w × 0..h) given its xfrm.
    fn shape_aff(&self, x: &Xfrm, r: (f64, f64, f64, f64)) -> Aff {
        self.aff.then(Aff::translate(r.0, r.1)).then(Aff::rot_flip(
            r.2,
            r.3,
            x.rot.unwrap_or(0),
            x.flip_h.unwrap_or(false),
            x.flip_v.unwrap_or(false),
        ))
    }
}

struct Ctx<'a> {
    pres: &'a Presentation,
    level: Level,
    theme: Option<&'a Theme>,
    clr_map: Vec<(String, String)>,
    rels: &'a [Rel],
    part: &'a str,
    slide_number: usize,
    opts: &'a RenderOptions,
}

impl Ctx<'_> {
    fn colors(&self, ph: Option<bo_drawingml::Rgba>) -> ColorContext<'_> {
        ColorContext {
            theme: self.theme,
            clr_map: &self.clr_map,
            ph_clr: ph,
        }
    }
    fn color(&self, c: &Color, ph: Option<bo_drawingml::Rgba>) -> Rgba {
        let [r, g, b, a] = resolve(c, &self.colors(ph)).to_u8();
        Rgba(r, g, b, a)
    }
    fn image_part(&self, rid: &str) -> Option<String> {
        // A picture of a diagram part is named by its part (`crate::diagram::drawing_shapes_with`).
        if rid.starts_with('/') {
            return Some(rid.to_owned());
        }
        self.rels
            .iter()
            .find(|r| r.id == rid && !r.external)
            .map(|r| bo_opc::resolve_target(self.part, &r.target))
    }
}

fn level_data(pres: &Presentation, level: Level) -> Option<(&CommonSlideData, &[Rel], &str)> {
    match level {
        Level::Slide(i) => pres
            .slides
            .get(i)
            .map(|s| (&s.data, s.info.rels.as_slice(), s.info.part_name.as_str())),
        Level::Layout(i) => pres
            .layouts
            .get(i)
            .map(|s| (&s.data, s.info.rels.as_slice(), s.info.part_name.as_str())),
        Level::Master(i) => pres
            .masters
            .get(i)
            .map(|s| (&s.data, s.info.rels.as_slice(), s.info.part_name.as_str())),
    }
}

/// Render slide `index` to a display list. Images referenced by the slide are
/// added to `images` (key = part name, used as the `image` id of `Image` commands).
pub fn render_slide(
    pres: &Presentation,
    index: usize,
    fonts: &mut FontManager,
    images: &mut BTreeMap<String, Vec<u8>>,
) -> Result<PageList> {
    render_with(pres, index, fonts, images, &RenderOptions::default())
}

/// Render with options.
pub fn render_with(
    pres: &Presentation,
    index: usize,
    fonts: &mut FontManager,
    images: &mut BTreeMap<String, Vec<u8>>,
    opts: &RenderOptions,
) -> Result<PageList> {
    let slide = pres
        .slides
        .get(index)
        .ok_or(PptxError::NoSuchSlide(index))?;
    let width = pres.slide_size.cx as f64 / EMU_PT;
    let height = pres.slide_size.cy as f64 / EMU_PT;
    let mut out = Vec::new();
    let layout = pres.layouts.get(slide.layout);
    let master_idx = layout.map(|l| l.master);
    let (show_layout, show_master) = show_master_shapes(pres, slide);

    let mut levels = Vec::new();
    if show_master {
        if let Some(m) = master_idx {
            levels.push(Level::Master(m));
        }
    }
    if show_layout && layout.is_some() {
        levels.push(Level::Layout(slide.layout));
    }
    levels.push(Level::Slide(index));

    // Background: nearest level that defines one (§19.3.1.1 bg).
    let mut bg_levels = vec![Level::Slide(index), Level::Layout(slide.layout)];
    if let Some(m) = master_idx {
        bg_levels.push(Level::Master(m));
    }
    let only = opts.only.as_deref();
    if only.is_some() || opts.layer.is_some_and(|l| !l.backdrop) {
        bg_levels.clear();
        levels.retain(|l| matches!(l, Level::Slide(_)));
    }
    if opts.no_background {
        bg_levels.clear();
    }
    for lv in bg_levels {
        let Some((data, rels, part)) = level_data(pres, lv) else {
            continue;
        };
        if let Some(bg) = &data.background {
            let cx = make_ctx(pres, Level::Slide(index), rels, part, index, opts);
            draw_background(&cx, bg, width, height, images, &mut out);
            break;
        }
    }

    for lv in levels {
        let Some((data, rels, part)) = level_data(pres, lv) else {
            continue;
        };
        let mut cx = make_ctx(pres, lv, rels, part, index, opts);
        // Master/layout shapes are drawn with the slide's colour mapping.
        cx.clr_map = clr_map_of(pres, Level::Slide(index));
        let is_slide = matches!(lv, Level::Slide(_));
        for (i, n) in data.shapes.iter().enumerate() {
            if !is_slide && is_placeholder(n) {
                continue;
            }
            if let (true, Some(l)) = (is_slide, opts.layer) {
                if !(l.start..l.end).contains(&i) {
                    continue;
                }
            }
            if let Some(ids) = only {
                if !n.nv().is_some_and(|nv| ids.contains(&nv.id)) {
                    continue;
                }
            }
            draw_node(&cx, n, Frame::root(), fonts, images, &mut out);
        }
    }
    Ok(PageList {
        width: width as f32,
        height: height as f32,
        commands: out,
    })
}

/// Render a slide master or layout itself (master editing view): the
/// background of the nearest level that defines one (§19.3.1.1 bg), the
/// master's non-placeholder shapes behind a layout unless the layout hides
/// them (§19.3.1.39 `showMasterSp`), then every shape of the level, its
/// placeholders included (§19.3.1.36 ph). Placeholders are outlined with a thin
/// dashed line so empty ones stay visible in thumbnails.
pub fn render_level(
    pres: &Presentation,
    level: Level,
    fonts: &mut FontManager,
    images: &mut BTreeMap<String, Vec<u8>>,
) -> Result<PageList> {
    let width = pres.slide_size.cx as f64 / EMU_PT;
    let height = pres.slide_size.cy as f64 / EMU_PT;
    let opts = RenderOptions::default();
    let mut out = Vec::new();
    let (master, show_master) = match level {
        Level::Master(m) => {
            if m >= pres.masters.len() {
                return Err(PptxError::NoSuchSlide(m));
            }
            (m, false)
        }
        Level::Layout(l) => {
            let lay = pres.layouts.get(l).ok_or(PptxError::NoSuchSlide(l))?;
            (lay.master, lay.show_master_sp != Some(false))
        }
        Level::Slide(i) => return render_slide(pres, i, fonts, images),
    };
    let mut bg_levels = vec![level];
    if matches!(level, Level::Layout(_)) {
        bg_levels.push(Level::Master(master));
    }
    for lv in bg_levels {
        let Some((data, rels, part)) = level_data(pres, lv) else {
            continue;
        };
        if let Some(bg) = &data.background {
            let cx = make_ctx(pres, level, rels, part, 0, &opts);
            draw_background(&cx, bg, width, height, images, &mut out);
            break;
        }
    }
    let mut levels = Vec::new();
    if show_master {
        levels.push(Level::Master(master));
    }
    levels.push(level);
    for lv in levels {
        let Some((data, rels, part)) = level_data(pres, lv) else {
            continue;
        };
        let mut cx = make_ctx(pres, lv, rels, part, 0, &opts);
        cx.clr_map = clr_map_of(pres, level);
        let own = lv == level;
        for n in &data.shapes {
            if !own && is_placeholder(n) {
                continue;
            }
            draw_node(&cx, n, Frame::root(), fonts, images, &mut out);
            if own && is_placeholder(n) {
                outline_placeholder(pres, lv, n, &mut out);
            }
        }
    }
    Ok(PageList {
        width: width as f32,
        height: height as f32,
        commands: out,
    })
}

/// Thin dashed outline of a placeholder box (master editing view only).
fn outline_placeholder(pres: &Presentation, level: Level, n: &ShapeNode, out: &mut Vec<Command>) {
    let ShapeNode::Shape(s) = n else { return };
    let ch = chain(pres, level, s);
    let Some(x) = effective_props(&ch).xfrm else {
        return;
    };
    let Some(r) = Frame::root().rect(&x) else {
        return;
    };
    let aff = Frame::root().shape_aff(&x, r);
    out.push(Command::Path {
        segs: rect_segs(aff, r.2, r.3),
        fill: None,
        stroke: Some(Stroke {
            width: 0.75,
            color: Rgba(128, 128, 128, 255),
            dash: vec![3.0, 2.0],
            cap: "butt".into(),
            join: "miter".into(),
        }),
    });
}

/// Render a slide scaled to `width` points (thumbnail).
pub fn render_thumbnail(
    pres: &Presentation,
    index: usize,
    fonts: &mut FontManager,
    images: &mut BTreeMap<String, Vec<u8>>,
    width: f32,
) -> Result<PageList> {
    let page = render_slide(pres, index, fonts, images)?;
    let k = if page.width > 0.0 {
        width / page.width
    } else {
        1.0
    };
    let mut commands = Vec::with_capacity(page.commands.len() + 4);
    commands.push(Command::PushClip {
        x: 0.0,
        y: 0.0,
        w: width,
        h: page.height * k,
    });
    commands.push(Command::PushTransform {
        m: [k, 0.0, 0.0, k, 0.0, 0.0],
    });
    commands.extend(page.commands);
    commands.push(Command::PopTransform);
    commands.push(Command::PopClip);
    Ok(PageList {
        width,
        height: page.height * k,
        commands,
    })
}

fn make_ctx<'a>(
    pres: &'a Presentation,
    level: Level,
    rels: &'a [Rel],
    part: &'a str,
    index: usize,
    opts: &'a RenderOptions,
) -> Ctx<'a> {
    Ctx {
        pres,
        level,
        theme: theme_of(pres, level),
        clr_map: clr_map_of(pres, level),
        rels,
        part,
        // A handout / notes master edited as a page shows `‹#›` in its number field.
        slide_number: if is_page_master_part(part) {
            0
        } else {
            index + 1
        },
        opts,
    }
}

/// Fill `idx` of the theme's style matrix: 1001+ → §20.1.4.1.7 bgFillStyleLst, 1..999 →
/// §20.1.4.1.13 fillStyleLst. A picture is a relationship of the theme part, not of the
/// slide using the fill, so it is named by its part here.
fn theme_fill(theme: &Theme, idx: usize) -> Option<Fill> {
    let mut fill = if idx >= 1001 {
        theme.formats.bg_fill_styles.get(idx - 1001)
    } else {
        theme.formats.fill_styles.get(idx.checked_sub(1)?)
    }
    .cloned()?;
    if let Fill::Picture(b) = &mut fill {
        b.embed = b.embed.take().and_then(|id| {
            theme
                .info
                .rels
                .iter()
                .find(|r| r.id == id && !r.external)
                .map(|r| bo_opc::resolve_target(&theme.info.part_name, &r.target))
        });
    }
    Some(fill)
}

/// A handout master (§19.3.1.24) or notes master (§19.3.1.27) part.
fn is_page_master_part(part: &str) -> bool {
    let p = part.to_ascii_lowercase();
    p.contains("/handoutmasters/") || p.contains("/notesmasters/")
}

fn is_placeholder(n: &ShapeNode) -> bool {
    n.nv().is_some_and(|nv| nv.placeholder.is_some())
}

fn draw_background(
    cx: &Ctx<'_>,
    bg: &Background,
    w: f64,
    h: f64,
    images: &mut BTreeMap<String, Vec<u8>>,
    out: &mut Vec<Command>,
) {
    let (fill, ph) = match bg {
        Background::Props { fill, .. } => (Some(fill.clone()), None),
        // §19.3.1.4 bgRef: idx 1001+ → bgFillStyleLst, 1..999 → fillStyleLst.
        Background::Ref { idx, color } => {
            let ph = color.as_ref().map(|c| resolve(c, &cx.colors(None)));
            let f = cx.theme.and_then(|t| theme_fill(t, *idx as usize));
            (f, ph)
        }
    };
    let Some(fill) = fill else {
        return;
    };
    let segs = rect_segs(Aff::ID, w, h);
    paint_fill(
        cx,
        &fill,
        ph,
        &segs,
        Aff::ID,
        (w, h),
        FillMode::Norm,
        images,
        out,
    );
}

fn rect_segs(aff: Aff, w: f64, h: f64) -> Vec<PathSeg> {
    let g = rect_geometry(w, h);
    to_segs(&g.paths[0].segs, aff)
}

fn to_segs(segs: &[Seg], aff: Aff) -> Vec<PathSeg> {
    segs.iter()
        .map(|s| match *s {
            Seg::Move(x, y) => {
                let (x, y) = aff.apply(x, y);
                PathSeg::M(x as f32, y as f32)
            }
            Seg::Line(x, y) => {
                let (x, y) = aff.apply(x, y);
                PathSeg::L(x as f32, y as f32)
            }
            Seg::Quad(a, b, x, y) => {
                let (a, b) = aff.apply(a, b);
                let (x, y) = aff.apply(x, y);
                PathSeg::Q(a as f32, b as f32, x as f32, y as f32)
            }
            Seg::Cubic(a, b, c, d, x, y) => {
                let (a, b) = aff.apply(a, b);
                let (c, d) = aff.apply(c, d);
                let (x, y) = aff.apply(x, y);
                PathSeg::C(a as f32, b as f32, c as f32, d as f32, x as f32, y as f32)
            }
            Seg::Close => PathSeg::Z,
        })
        .collect()
}

fn shade(c: Rgba, mode: FillMode) -> Rgba {
    // §20.1.10.37 ST_PathFillMode: lighten/darken the shape fill.
    let (k, toward): (f32, f32) = match mode {
        FillMode::Lighten => (0.4, 255.0),
        FillMode::LightenLess => (0.2, 255.0),
        FillMode::Darken => (0.4, 0.0),
        FillMode::DarkenLess => (0.2, 0.0),
        _ => return c,
    };
    let m = |v: u8| (f32::from(v) + (toward - f32::from(v)) * k).round() as u8;
    Rgba(m(c.0), m(c.1), m(c.2), c.3)
}

/// §20.1.8.33 gradFill over the `w × h` box of a shape.
fn gradient_paint(
    cx: &Ctx<'_>,
    g: &GradientFill,
    ph: Option<bo_drawingml::Rgba>,
    aff: Aff,
    (w, h): (f64, f64),
    mode: FillMode,
) -> Paint {
    let stops: Vec<GradientStop> = g
        .stops
        .iter()
        .map(|s| GradientStop {
            offset: (f64::from(s.pos) / 100_000.0).clamp(0.0, 1.0) as f32,
            color: shade(cx.color(&s.color, ph), mode),
        })
        .collect();
    let mut stops = stops;
    stops.sort_by(|a, b| a.offset.total_cmp(&b.offset));
    match &g.shade {
        // §20.1.8.46 path gradient: approximated by a radial gradient.
        Some(bo_model::slide::GradientShade::Path { fill_to, .. }) => {
            let [l, t, r, b] = fill_to.unwrap_or([50_000, 50_000, 50_000, 50_000]);
            let fx = (f64::from(l) + (100_000.0 - f64::from(r))) / 200_000.0;
            let fy = (f64::from(t) + (100_000.0 - f64::from(b))) / 200_000.0;
            let (cxp, cyp) = aff.apply(w * fx, h * fy);
            let rad = (w.max(h) / 2.0) * std::f64::consts::SQRT_2;
            Paint::Radial {
                cx: cxp as f32,
                cy: cyp as f32,
                r: rad as f32,
                stops,
            }
        }
        // §20.1.8.41 lin: angle clockwise from the x axis.
        other => {
            let ang = match other {
                Some(bo_model::slide::GradientShade::Linear { ang, .. }) => *ang,
                _ => 5_400_000,
            };
            let a = f64::from(ang) / 60_000.0 * std::f64::consts::PI / 180.0;
            let (s, c) = a.sin_cos();
            let half = f64::midpoint(w * c.abs(), h * s.abs());
            let (x1, y1) = aff.apply(w / 2.0 - c * half, h / 2.0 - s * half);
            let (x2, y2) = aff.apply(w / 2.0 + c * half, h / 2.0 + s * half);
            Paint::Linear {
                x1: x1 as f32,
                y1: y1 as f32,
                x2: x2 as f32,
                y2: y2 as f32,
                stops,
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_fill(
    cx: &Ctx<'_>,
    fill: &Fill,
    ph: Option<bo_drawingml::Rgba>,
    segs: &[PathSeg],
    aff: Aff,
    (w, h): (f64, f64),
    mode: FillMode,
    images: &mut BTreeMap<String, Vec<u8>>,
    out: &mut Vec<Command>,
) {
    let paint = match fill {
        Fill::None | Fill::Group => None,
        Fill::Solid(c) => Some(Paint::Solid {
            color: shade(cx.color(c, ph), mode),
        }),
        Fill::Gradient(g) => Some(gradient_paint(cx, g, ph, aff, (w, h), mode)),
        // §20.1.8.47 pattFill: drawn as the blend of foreground and background.
        // §20.1.8.47 pattFill / §20.1.10.51 ST_PresetPatternVal: hatch presets are
        // drawn as clipped lines over the background; dot/percent presets as a blend.
        Fill::Pattern(p) => {
            let fg =
                p.fg.as_ref()
                    .map_or(Rgba(0, 0, 0, 255), |c| cx.color(c, ph));
            let bg =
                p.bg.as_ref()
                    .map_or(Rgba(255, 255, 255, 255), |c| cx.color(c, ph));
            pattern_fill(p.preset.as_deref().unwrap_or("pct50"), fg, bg, segs, out);
            None
        }
        Fill::Picture(b) => {
            out.push(Command::PushClipPath {
                segs: segs.to_vec(),
            });
            draw_image(cx, b, aff, (w, h), None, images, out);
            out.push(Command::PopClip);
            None
        }
    };
    if let Some(p) = paint {
        out.push(Command::Path {
            segs: segs.to_vec(),
            fill: Some(p),
            stroke: None,
        });
    }
}

/// Blend `fg` over `bg` with coverage `k` (0..1).
fn blend(fg: Rgba, bg: Rgba, k: f64) -> Rgba {
    let m = |a: u8, b: u8| (f64::from(b) + (f64::from(a) - f64::from(b)) * k).round() as u8;
    Rgba(m(fg.0, bg.0), m(fg.1, bg.1), m(fg.2, bg.2), fg.3.max(bg.3))
}

/// Left, top, right and bottom of a path (its control points included).
fn seg_bounds(segs: &[PathSeg]) -> Option<[f32; 4]> {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for s in segs {
        let pts: &[(f32, f32)] = &match *s {
            PathSeg::M(x, y) | PathSeg::L(x, y) => [(x, y), (x, y), (x, y)],
            PathSeg::Q(a, c, x, y) => [(a, c), (x, y), (x, y)],
            PathSeg::C(a, c, d, e, x, y) => [(a, c), (d, e), (x, y)],
            PathSeg::Z => continue,
        };
        for (x, y) in pts {
            b = [b[0].min(*x), b[1].min(*y), b[2].max(*x), b[3].max(*y)];
        }
    }
    (b[0] <= b[2]).then_some(b)
}

fn pattern_fill(preset: &str, fg: Rgba, bg: Rgba, segs: &[PathSeg], out: &mut Vec<Command>) {
    // (horizontal, vertical, down-diagonal, up-diagonal, spacing pt, width pt)
    let hatch = match preset {
        "horz" => Some((true, false, false, false, 4.0, 0.75)),
        "ltHorz" | "narHorz" => Some((true, false, false, false, 3.0, 0.5)),
        "dkHorz" => Some((true, false, false, false, 4.0, 1.5)),
        "wdHorz" | "dashHorz" => Some((true, false, false, false, 6.0, 0.75)),
        "vert" => Some((false, true, false, false, 4.0, 0.75)),
        "ltVert" | "narVert" => Some((false, true, false, false, 3.0, 0.5)),
        "dkVert" => Some((false, true, false, false, 4.0, 1.5)),
        "wdVert" | "dashVert" => Some((false, true, false, false, 6.0, 0.75)),
        "dnDiag" | "ltDnDiag" | "dashDnDiag" => Some((false, false, true, false, 4.0, 0.6)),
        "dkDnDiag" | "wdDnDiag" => Some((false, false, true, false, 4.0, 1.5)),
        "upDiag" | "ltUpDiag" | "dashUpDiag" => Some((false, false, false, true, 4.0, 0.6)),
        "dkUpDiag" | "wdUpDiag" => Some((false, false, false, true, 4.0, 1.5)),
        "cross" | "smGrid" | "lgGrid" => Some((true, true, false, false, 4.0, 0.6)),
        "diagCross" | "openDmnd" => Some((false, false, true, true, 4.0, 0.6)),
        _ => None,
    };
    let Some((h, v, dn, up, gap, width)) = hatch else {
        // The other presets: their average colour, and over it the pixels (which replace it: a
        // transparent pattern has the pixels only).
        let tile = crate::pattern::tile(preset);
        let k = tile.map_or(0.5, crate::pattern::coverage);
        if tile.is_none() || (fg.3 == 255 && bg.3 == 255) {
            out.push(Command::Path {
                segs: segs.to_vec(),
                fill: Some(Paint::Solid {
                    color: blend(fg, bg, k),
                }),
                stroke: None,
            });
        }
        if let (Some(tile), Some([x0, y0, x1, y1])) = (tile, seg_bounds(segs)) {
            out.push(Command::PushClipPath {
                segs: segs.to_vec(),
            });
            out.push(Command::FillPattern {
                x: x0,
                y: y0,
                w: x1 - x0,
                h: y1 - y0,
                tile,
                fg,
                bg,
                paper: true,
            });
            out.push(Command::PopClip);
        }
        return;
    };
    out.push(Command::Path {
        segs: segs.to_vec(),
        fill: Some(Paint::Solid { color: bg }),
        stroke: None,
    });
    let Some(b) = seg_bounds(segs) else {
        return;
    };
    let (x0, y0, x1, y1) = (
        f64::from(b[0]),
        f64::from(b[1]),
        f64::from(b[2]),
        f64::from(b[3]),
    );
    let mut lines: Vec<PathSeg> = Vec::new();
    let mut seg = |ax: f64, ay: f64, bx: f64, by: f64| {
        lines.push(PathSeg::M(ax as f32, ay as f32));
        lines.push(PathSeg::L(bx as f32, by as f32));
    };
    let span = (x1 - x0) + (y1 - y0);
    let n = ((span / gap).ceil() as usize).min(2000);
    for i in 0..=n {
        let d = i as f64 * gap;
        if h && y0 + d <= y1 {
            seg(x0, y0 + d, x1, y0 + d);
        }
        if v && x0 + d <= x1 {
            seg(x0 + d, y0, x0 + d, y1);
        }
        if dn {
            seg(x0 + d - (y1 - y0), y0, x0 + d, y1);
        }
        if up {
            seg(x0 + d - (y1 - y0), y1, x0 + d, y0);
        }
    }
    out.push(Command::PushClipPath {
        segs: segs.to_vec(),
    });
    out.push(Command::Path {
        segs: lines,
        fill: None,
        stroke: Some(Stroke {
            width: width as f32,
            color: fg,
            dash: vec![],
            cap: "butt".into(),
            join: "miter".into(),
        }),
    });
    out.push(Command::PopClip);
}

fn draw_image(
    cx: &Ctx<'_>,
    b: &BlipFill,
    aff: Aff,
    (w, h): (f64, f64),
    // A picture style's changes of the pixels.
    look: Option<&picture::ImageLook>,
    images: &mut BTreeMap<String, Vec<u8>>,
    out: &mut Vec<Command>,
) {
    let Some(part) = b.embed.as_deref().and_then(|r| cx.image_part(r)) else {
        return;
    };
    if !images.contains_key(&part) {
        if let Some(data) = cx.pres.part_data(&part) {
            images.insert(part.clone(), data.to_vec());
        }
    }
    // §20.1.8.55 srcRect: fractions of the image cropped from each edge.
    let crop = b
        .src_rect
        .map(|r| r.map(|v| (f64::from(v) / 100_000.0) as f32))
        .filter(|r| r.iter().any(|v| *v != 0.0));
    // §20.1.8.4 alphaModFix@amt: constant opacity of the picture.
    let alpha = b
        .blip_children
        .iter()
        .find(|e| e.local() == "alphaModFix")
        .map(|e| {
            e.attr("amt")
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(100_000.0)
        })
        .map(|amt| (amt / 100_000.0).clamp(0.0, 1.0) as f32)
        .filter(|a| *a < 1.0);
    if let Some(alpha) = alpha {
        out.push(Command::PushOpacity { alpha });
    }
    let push = !aff.is_translation();
    let (x, y) = if push {
        out.push(Command::PushTransform { m: aff.to_f32() });
        (0.0, 0.0)
    } else {
        aff.apply(0.0, 0.0)
    };
    // Colour transforms and picture effects of the blip (§20.1.8, CORE-PIC-001):
    // drawn through a derived image id; the opacity stays a group opacity above.
    let colors = cx.colors(None);
    let fx = bo_drawingml::picture::read_fx_with(&b.blip_children, &|c| {
        Some(resolve(c, &colors).to_hex())
    });
    let image = fx.without_alpha().derived_id(&part);
    let px = images.get(&part).and_then(|d| image_pixels(d));
    if let (Some(tile), Some((iw, ih))) = (b.tile.as_ref(), px) {
        tile_image(tile, (iw, ih), (x, y, w, h), &image, out);
    } else {
        // §20.1.8.30 fillRect: the stretched picture inset by fractions of the box.
        let [l, t, r, bb] = b
            .fill_rect
            .as_deref()
            .map_or([0.0; 4], |r| r.map(|v| f64::from(v) / 100_000.0));
        let look = look.filter(|l| !l.is_plain());
        let (image, crop) = match look {
            Some(k) => (k.image_id(&image, crop, (w, h)), None),
            None => (image, crop),
        };
        let [bx, by, bw, bh] = look
            .and_then(|k| k.warp)
            .map_or([0.0, 0.0, w, h], |q| q.bounds);
        out.push(Command::Image {
            x: (x + bx + bw * l) as f32,
            y: (y + by + bh * t) as f32,
            w: (bw * (1.0 - l - r)).max(0.0) as f32,
            h: (bh * (1.0 - t - bb)).max(0.0) as f32,
            image,
            crop,
            rotation: 0.0,
        });
    }
    if push {
        out.push(Command::PopTransform);
    }
    if alpha.is_some() {
        out.push(Command::PopOpacity);
    }
}

/// Pixel size of a PNG or JPEG picture.
fn image_pixels(data: &[u8]) -> Option<(f64, f64)> {
    if data.starts_with(b"\x89PNG") && data.len() >= 24 {
        let be = |i: usize| u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
        return Some((f64::from(be(16)), f64::from(be(20))));
    }
    bo_render::image::jpeg_info(data).map(|(w, h, _)| (f64::from(w), f64::from(h)))
}

/// §20.1.8.58 tile: the picture at its own size (96 dpi) scaled by `sx` / `sy`, placed by
/// `algn` plus the `tx` / `ty` offsets and repeated over the box, mirrored every other
/// tile by `flip`. The caller clips to the filled shape.
fn tile_image(
    tile: &bo_model::slide::XmlElement,
    (iw, ih): (f64, f64),
    (x, y, w, h): (f64, f64, f64, f64),
    image: &str,
    out: &mut Vec<Command>,
) {
    let num = |k: &str, d: f64| {
        tile.attr(k)
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(d)
    };
    let tw = iw * 0.75 * num("sx", 100_000.0) / 100_000.0;
    let th = ih * 0.75 * num("sy", 100_000.0) / 100_000.0;
    if tw < 0.5 || th < 0.5 || !tw.is_finite() || !th.is_finite() {
        return;
    }
    let algn = tile.attr("algn").unwrap_or("tl");
    let fx = match algn {
        "t" | "ctr" | "b" => (w - tw) / 2.0,
        "tr" | "r" | "br" => w - tw,
        _ => 0.0,
    };
    let fy = match algn {
        "l" | "ctr" | "r" => (h - th) / 2.0,
        "bl" | "b" | "br" => h - th,
        _ => 0.0,
    };
    let ox = x + fx + num("tx", 0.0) / 12_700.0;
    let oy = y + fy + num("ty", 0.0) / 12_700.0;
    let flip = tile.attr("flip").unwrap_or("none");
    let (c0, c1) = (
        ((x - ox) / tw).floor() as i64,
        ((x + w - ox) / tw).ceil() as i64,
    );
    let (r0, r1) = (
        ((y - oy) / th).floor() as i64,
        ((y + h - oy) / th).ceil() as i64,
    );
    // Very small tiles: at most 64 k pictures.
    if (c1 - c0).saturating_mul(r1 - r0) > 65_536 {
        return;
    }
    for r in r0..r1 {
        for c in c0..c1 {
            let tx = ox + c as f64 * tw;
            let ty = oy + r as f64 * th;
            let mx = flip.contains('x') && c.rem_euclid(2) == 1;
            let my = flip.contains('y') && r.rem_euclid(2) == 1;
            if mx || my {
                let (a, d) = (if mx { -1.0 } else { 1.0 }, if my { -1.0 } else { 1.0 });
                let e = if mx { 2.0 * tx + tw } else { 0.0 };
                let f = if my { 2.0 * ty + th } else { 0.0 };
                out.push(Command::PushTransform {
                    m: [a, 0.0, 0.0, d, e as f32, f as f32],
                });
            }
            out.push(Command::Image {
                x: tx as f32,
                y: ty as f32,
                // A hair wider than the step: no hairline seams from edge sampling.
                w: (tw + 0.4) as f32,
                h: (th + 0.4) as f32,
                image: image.to_owned(),
                crop: None,
                rotation: 0.0,
            });
            if mx || my {
                out.push(Command::PopTransform);
            }
        }
    }
}
/// Theme style matrix lookups (§20.1.4.2 style references).
fn style_fill(cx: &Ctx<'_>, st: Option<&ShapeStyle>) -> (Option<Fill>, Option<bo_drawingml::Rgba>) {
    let Some(st) = st else {
        return (None, None);
    };
    let ph = st
        .fill_ref
        .color
        .as_ref()
        .map(|c| resolve(c, &cx.colors(None)));
    let idx = st.fill_ref.idx as usize;
    let f = cx.theme.and_then(|t| theme_fill(t, idx));
    (f, ph)
}

fn effective_line(
    cx: &Ctx<'_>,
    own: Option<&Line>,
    st: Option<&ShapeStyle>,
) -> (Option<Line>, Option<bo_drawingml::Rgba>) {
    let mut base: Option<Line> = None;
    let mut ph = None;
    if let Some(st) = st {
        if st.ln_ref.idx >= 1 {
            base = cx.theme.and_then(|t| {
                t.formats
                    .line_styles
                    .get(st.ln_ref.idx as usize - 1)
                    .cloned()
            });
            ph = st
                .ln_ref
                .color
                .as_ref()
                .map(|c| resolve(c, &cx.colors(None)));
        }
    }
    match (base, own) {
        (None, None) => (None, ph),
        (Some(b), None) => (Some(b), ph),
        (None, Some(o)) => (Some(o.clone()), ph),
        (Some(mut b), Some(o)) => {
            if o.w.is_some() {
                b.w = o.w;
            }
            if o.fill.is_some() {
                b.fill.clone_from(&o.fill);
            }
            if o.cmpd.is_some() {
                b.cmpd.clone_from(&o.cmpd);
            }
            if o.dash.is_some() {
                b.dash.clone_from(&o.dash);
            }
            if o.cap.is_some() {
                b.cap.clone_from(&o.cap);
            }
            if o.join.is_some() {
                b.join.clone_from(&o.join);
            }
            if o.head.is_some() {
                b.head.clone_from(&o.head);
            }
            if o.tail.is_some() {
                b.tail.clone_from(&o.tail);
            }
            (Some(b), ph)
        }
    }
}

fn make_stroke(
    cx: &Ctx<'_>,
    l: &Line,
    ph: Option<bo_drawingml::Rgba>,
    scale: f64,
) -> Option<Stroke> {
    let color = match &l.fill {
        Some(Fill::Solid(c)) => cx.color(c, ph),
        Some(Fill::Gradient(g)) => g.stops.first().map(|s| cx.color(&s.color, ph))?,
        Some(Fill::Pattern(p)) => p.fg.as_ref().map(|c| cx.color(c, ph))?,
        _ => return None,
    };
    let width = (l.w.unwrap_or(9_525) as f64 / EMU_PT * scale).max(0.25);
    // §20.1.10.48 ST_PresetLineDashVal, lengths in multiples of the line width.
    let pattern: &[f64] = match l.dash.as_deref() {
        Some("dot") => &[1.0, 3.0],
        Some("dash") => &[4.0, 3.0],
        Some("lgDash") => &[8.0, 3.0],
        Some("dashDot") => &[4.0, 3.0, 1.0, 3.0],
        Some("lgDashDot") => &[8.0, 3.0, 1.0, 3.0],
        Some("lgDashDotDot") => &[8.0, 3.0, 1.0, 3.0, 1.0, 3.0],
        Some("sysDash") => &[3.0, 1.0],
        Some("sysDot") => &[1.0, 1.0],
        Some("sysDashDot") => &[3.0, 1.0, 1.0, 1.0],
        Some("sysDashDotDot") => &[3.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        _ => &[],
    };
    Some(Stroke {
        width: width as f32,
        color,
        dash: pattern.iter().map(|v| (v * width) as f32).collect(),
        cap: match l.cap.as_deref() {
            Some("rnd") => "round",
            Some("sq") => "square",
            _ => "butt",
        }
        .into(),
        join: l.join.clone().unwrap_or_else(|| "round".into()),
    })
}

fn shadow_of(
    cx: &Ctx<'_>,
    effects: Option<&Vec<Effect>>,
    st: Option<&ShapeStyle>,
) -> Option<OuterShadow> {
    let from_list = |v: &[Effect]| {
        v.iter().find_map(|e| match e {
            Effect::OuterShadow(s) => Some(s.clone()),
            // §20.1.8.49 prstShdw: as the outer shadow it stands for.
            Effect::Other(x) => crate::preset_shadow::outer(x),
            Effect::Glow(_) => None,
        })
    };
    if let Some(e) = effects {
        return from_list(e);
    }
    let st = st?;
    if st.effect_ref.idx == 0 {
        return None;
    }
    let es = cx
        .theme?
        .formats
        .effect_styles
        .get(st.effect_ref.idx as usize - 1)?;
    let lst = es.child("a:effectLst")?;
    from_list(&parse_effects(lst))
}

/// §20.1.8.32 glow of a shape (its effect list, else its style's effect).
fn glow_of(
    cx: &Ctx<'_>,
    effects: Option<&Vec<Effect>>,
    st: Option<&ShapeStyle>,
) -> Option<bo_model::slide::Glow> {
    let from_list = |v: &[Effect]| {
        v.iter().find_map(|e| match e {
            Effect::Glow(g) => Some(g.clone()),
            _ => None,
        })
    };
    if let Some(e) = effects {
        return from_list(e);
    }
    let st = st?;
    if st.effect_ref.idx == 0 {
        return None;
    }
    let es = cx
        .theme?
        .formats
        .effect_styles
        .get(st.effect_ref.idx as usize - 1)?;
    from_list(&parse_effects(es.child("a:effectLst")?))
}

/// The effect list of a shape: its own `effectLst`, else its style's effect (§20.1.4.2.8).
fn effects_of(cx: &Ctx<'_>, effects: Option<&Vec<Effect>>, st: Option<&ShapeStyle>) -> Vec<Effect> {
    if let Some(e) = effects {
        return e.clone();
    }
    let Some(st) = st.filter(|s| s.effect_ref.idx > 0) else {
        return Vec::new();
    };
    cx.theme
        .and_then(|t| t.formats.effect_styles.get(st.effect_ref.idx as usize - 1))
        .and_then(|es| es.child("a:effectLst"))
        .map(parse_effects)
        .unwrap_or_default()
}

/// §20.1.8.53 softEdge: the flat drawing `content` of a `w × h` shape (fill and outline)
/// drawn in steps clipped to its outline inset towards the centre (see
/// [`bo_drawingml::effects::soft_edge_blur_steps`]).
fn soft_edged(
    rad: f64,
    geom: &Evaluated,
    aff: Aff,
    (w, h): (f64, f64),
    content: Vec<Command>,
    out: &mut Vec<Command>,
) {
    let outline: Vec<Seg> = geom
        .paths
        .iter()
        .filter(|p| p.fill != FillMode::None)
        .flat_map(|p| p.segs.iter().copied())
        .collect();
    let steps = bo_drawingml::effects::soft_edge_blur_steps(rad, w, h);
    if outline.is_empty() || content.is_empty() || steps.is_empty() {
        out.extend(content);
        return;
    }
    for (_, m, alpha) in steps {
        out.push(Command::PushClipPath {
            segs: to_segs(&outline, aff.then(Aff(m))),
        });
        out.push(Command::PushOpacity {
            alpha: alpha as f32,
        });
        out.extend(content.iter().cloned());
        out.push(Command::PopOpacity);
        out.push(Command::PopClip);
    }
}

/// §20.1.8.32 glow: a soft band of the glow colour `rad` wide around the shape's
/// outline, behind the shape (the outline grown by half the radius, blurred by it).
fn draw_glow(
    cx: &Ctx<'_>,
    glow: Option<&bo_model::slide::Glow>,
    geom: &Evaluated,
    aff: Aff,
    out: &mut Vec<Command>,
) {
    let Some(g) = glow else { return };
    let rad = g.rad.unwrap_or(0) as f64 / EMU_PT;
    if rad <= 0.0 {
        return;
    }
    let color = g
        .color
        .as_ref()
        .map_or(Rgba(255, 192, 0, 160), |c| cx.color(c, None));
    for p in geom
        .paths
        .iter()
        .filter(|p| p.fill != FillMode::None || p.stroke)
    {
        out.push(Command::BlurPath {
            segs: to_segs(&p.segs, aff),
            color,
            radius: rad as f32,
            spread: (rad / 2.0) as f32,
        });
    }
}

/// §20.1.8.45 outerShdw: the shape scaled and leaning about its `algn` point, moved by `dist`
/// along `dir` and blurred by `blurRad`. `rotWithShape` (on by default) says whether the shadow
/// turns and flips with the shape or falls the same way on the page.
fn draw_shadow(cx: &Ctx<'_>, s: &OuterShadow, geom: &Evaluated, aff: Aff, out: &mut Vec<Command>) {
    let dist = s.dist.unwrap_or(0) as f64 / EMU_PT;
    let (dy, dx) = (f64::from(s.dir.unwrap_or(0)) / 60_000.0)
        .to_radians()
        .sin_cos();
    let attr = |k: &str| {
        s.attrs
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.as_str())
    };
    let num = |k: &str| attr(k).and_then(|v| v.parse::<f64>().ok());
    // sx / sy: scaled about the point of the shape `algn` names (`b` by default).
    let (sx, sy) = (
        num("sx").map_or(1.0, |v| v / 100_000.0),
        num("sy").map_or(1.0, |v| v / 100_000.0),
    );
    // kx / ky: skew of the unscaled shape about the same point.
    let skew = |k: &str| num(k).map_or(0.0, |v| libm::tan((v / 60_000.0).to_radians()));
    let (kx, ky) = (skew("kx"), skew("ky"));
    let turns = !matches!(attr("rotWithShape"), Some("0" | "false"));
    let corners =
        geom.bounds().map(|[x0, y0, x1, y1]| {
            [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| {
                if turns {
                    (x, y)
                } else {
                    aff.apply(x, y)
                }
            })
        });
    // The shadow of the shape (of its box on the page when it does not turn), `far` times away.
    let place = |far: f64| {
        let mut m = Aff::translate(dist * dx * far, dist * dy * far);
        let box_ = corners.and_then(crate::shape_fx::box_of);
        if let Some(b) = box_ {
            let (px, py) = bo_drawingml::effects::align_point(attr("algn").unwrap_or("b"), b);
            m = m
                .then(Aff::translate(px, py))
                .then(Aff([sx, ky, kx, sy, 0.0, 0.0]))
                .then(Aff::translate(-px, -py));
        }
        if turns {
            aff.then(m)
        } else {
            m.then(aff)
        }
    };
    let color = s
        .color
        .as_ref()
        .map_or(Rgba(0, 0, 0, 96), |c| cx.color(c, None));
    let blur = s.blur_rad.unwrap_or(0) as f64 / EMU_PT;
    // §20.1.8.49 prstShdw: some have a second copy under the first, 40 % lighter (measured).
    let second = num(crate::preset_shadow::SECOND).map(|far| {
        let up = |v: u8| v.saturating_add(0x66);
        (far, Rgba(up(color.0), up(color.1), up(color.2), color.3))
    });
    for (far, color) in second.into_iter().chain([(1.0, color)]) {
        let off = place(far);
        for p in geom.paths.iter().filter(|p| p.fill != FillMode::None) {
            let segs = to_segs(&p.segs, off);
            out.push(if blur > 0.0 {
                Command::BlurPath {
                    segs,
                    color,
                    radius: blur as f32,
                    spread: 0.0,
                }
            } else {
                Command::Path {
                    segs,
                    fill: Some(Paint::Solid { color }),
                    stroke: None,
                }
            });
        }
    }
}

/// §20.1.8.40 innerShdw: the shape moved by `dist` away from `dir` is a hole in the shadow, and
/// what remains of the shadow inside the shape is seen, on the side of `dir` (measured on the
/// reference app), blurred by `blurRad`.
fn draw_inner_shadow(
    cx: &Ctx<'_>,
    effects: &[Effect],
    shape: &[Seg],
    aff: Aff,
    out: &mut Vec<Command>,
) {
    let Some(x) = effects.iter().find_map(|e| match e {
        Effect::Other(x) if x.local() == "innerShdw" => Some(x),
        _ => None,
    }) else {
        return;
    };
    let num = |k: &str| {
        x.attr(k)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    };
    let (blur, dist) = (num("blurRad") / EMU_PT, num("dist") / EMU_PT);
    let dir = (num("dir") / 60_000.0).to_radians();
    let color = x
        .elements()
        .next()
        .and_then(bo_drawingml::color::parse_color)
        .map_or(Rgba(0, 0, 0, 128), |c| cx.color(&c, None));
    let hole = Aff::translate(-dist * dir.cos(), -dist * dir.sin()).then(aff);
    let clip = to_segs(shape, aff);
    let mut segs = to_segs(shape, hole);
    let Some([x0, y0, x1, y1]) = seg_bounds(&clip) else {
        return;
    };
    // Around the shape, against its direction: the shape is left out (nonzero rule).
    let room = (dist + 2.0 * blur + 2.0) as f32;
    let (x0, y0, x1, y1) = (x0 - room, y0 - room, x1 + room, y1 + room);
    let mut corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    if area(&segs) > 0.0 {
        corners.reverse();
    }
    let mut frame = vec![PathSeg::M(corners[0].0, corners[0].1)];
    frame.extend(corners[1..].iter().map(|c| PathSeg::L(c.0, c.1)));
    frame.push(PathSeg::Z);
    frame.append(&mut segs);
    out.push(Command::PushClipPath { segs: clip });
    out.push(if blur > 0.0 {
        Command::BlurPath {
            segs: frame,
            color,
            radius: blur as f32,
            spread: 0.0,
        }
    } else {
        Command::Path {
            segs: frame,
            fill: Some(Paint::Solid { color }),
            stroke: None,
        }
    });
    out.push(Command::PopClip);
}

/// Twice the area inside a path, positive when it goes round like the clock hand (y down).
fn area(segs: &[PathSeg]) -> f32 {
    let (mut sum, mut from, mut start) = (0.0, (0.0, 0.0), (0.0, 0.0));
    let mut to = |from: &mut (f32, f32), p: (f32, f32)| {
        sum += from.0 * p.1 - p.0 * from.1;
        *from = p;
    };
    for s in segs {
        match *s {
            PathSeg::M(x, y) => {
                from = (x, y);
                start = from;
            }
            PathSeg::L(x, y) => to(&mut from, (x, y)),
            PathSeg::Q(a, b, x, y) => {
                to(&mut from, (a, b));
                to(&mut from, (x, y));
            }
            PathSeg::C(a, b, c, d, x, y) => {
                to(&mut from, (a, b));
                to(&mut from, (c, d));
                to(&mut from, (x, y));
            }
            PathSeg::Z => to(&mut from, start),
        }
    }
    sum
}

/// What the plain stroke of a path cannot show: compound lines (§20.1.10.15), gradient lines
/// (§20.1.8.33) and ends other than triangles (§20.1.10.33). `None`: the plain stroke does.
fn line_deco(
    cx: &Ctx<'_>,
    l: &Line,
    ph: Option<bo_drawingml::Rgba>,
    s: &Stroke,
    aff: Aff,
    size: (f64, f64),
) -> Option<LineDeco> {
    let compound = l.cmpd.as_deref().filter(|c| *c != "sng");
    let end = |e: Option<&bo_model::slide::LineEnd>| {
        let e = e?;
        let kind = e.kind.as_deref().filter(|k| *k != "none")?;
        let factor = |v: Option<&str>| match v {
            Some("sm") => 2.0,
            Some("lg") => 5.0,
            _ => 3.0,
        };
        let base = s.width.max(ARROW_MIN_LINE);
        Some(ArrowDeco {
            kind: kind.to_owned(),
            width: base * factor(e.w.as_deref()),
            length: base * factor(e.len.as_deref()),
        })
    };
    let (head, tail) = (end(l.head.as_ref()), end(l.tail.as_ref()));
    let shaped = |a: &Option<ArrowDeco>| a.as_ref().is_some_and(|a| a.kind != "triangle");
    let gradient = match &l.fill {
        Some(Fill::Gradient(g)) if g.stops.len() > 1 => Some(g),
        _ => None,
    };
    if compound.is_none() && gradient.is_none() && !shaped(&head) && !shaped(&tail) {
        return None;
    }
    let stops = |v: Vec<GradientStop>| {
        v.into_iter()
            .map(|s| {
                let Rgba(r, g, b, a) = s.color;
                (s.offset, bo_model::Color { r, g, b }, f32::from(a) / 255.0)
            })
            .collect()
    };
    let paint = gradient.and_then(
        |g| match gradient_paint(cx, g, ph, aff, size, FillMode::Norm) {
            Paint::Linear {
                x1,
                y1,
                x2,
                y2,
                stops: v,
            } => Some(PathPaint::Linear {
                x1,
                y1,
                x2,
                y2,
                stops: stops(v),
            }),
            Paint::Radial {
                cx,
                cy,
                r,
                stops: v,
            } => Some(PathPaint::Radial {
                cx,
                cy,
                r,
                stops: stops(v),
            }),
            Paint::Solid { .. } => None,
        },
    );
    Some(LineDeco {
        cap: s.cap.clone(),
        join: s.join.clone(),
        compound: compound.unwrap_or("sng").to_owned(),
        head,
        tail,
        paint,
    })
}

/// A 3-D shape (ECMA-376 Part 1, §20.1.5) as a real solid ([`crate::mesh3d`]): the outline polygons
/// extruded by `extrusionH`, bevelled by `bevelT`, turned and projected by the camera and shaded by the
/// light rig and material. Returns the layer under the face and the layer over it, and the transform
/// of the (turned) front face. A solid fill is drawn by the mesh itself (the shaded front face); other
/// fills are painted by the caller on the front face between the two layers.
fn draw_solid(
    cx: &Ctx<'_>,
    solid: &crate::three_d::Solid,
    geom: &Evaluated,
    aff: Aff,
    size: (f64, f64),
    fill: Option<(&Fill, Option<bo_drawingml::Rgba>)>,
    outline: Option<Rgba>,
) -> (Vec<Command>, Vec<Command>, Aff) {
    let (w, h) = size;
    let [a, b, c, d] = solid.face();
    let face = aff
        .then(Aff::translate(w / 2.0, h / 2.0))
        .then(Aff([a, b, c, d, 0.0, 0.0]))
        .then(Aff::translate(-w / 2.0, -h / 2.0));
    let base = match fill {
        Some((Fill::Solid(c), ph)) => Some(cx.color(c, ph)),
        Some((Fill::Gradient(g), ph)) => g.stops.first().map(|s| cx.color(&s.color, ph)),
        _ => None,
    };
    let solid_fill = matches!(fill, Some((Fill::Solid(_), _)));
    let side = solid
        .extrusion_color
        .as_ref()
        .map(|c| cx.color(c, None))
        .or(outline)
        .or(base)
        .unwrap_or(Rgba(96, 96, 96, 255));
    let polys: Vec<Vec<(f64, f64)>> = geom
        .paths
        .iter()
        .filter(|p| p.fill != FillMode::None)
        .flat_map(|p| crate::mesh3d::polygons(&p.segs))
        .collect();
    let model = crate::mesh3d::Model {
        depth: solid.depth,
        bevel: solid.bevel.clone(),
        bevel_bottom: solid.bevel_bottom.clone(),
        face: base.unwrap_or(side),
        side,
        contour: (solid.contour > 0.0).then(|| {
            (
                solid.contour,
                solid
                    .contour_color
                    .as_ref()
                    .map_or(Rgba(255, 255, 255, 255), |c| cx.color(c, None)),
            )
        }),
        light: solid.light,
        specular: solid.specular,
        lit: crate::three_d::Lit {
            shine: solid.lit.shine + if solid.powder { 0.25 } else { 0.0 },
            ..solid.lit
        },
        front: solid_fill,
    };
    let (behind, over) =
        crate::mesh3d::render(&polys, size, &solid.view(), &model, &|x, y| aff.apply(x, y));
    (behind, over, face)
}

#[allow(clippy::too_many_arguments)]
fn draw_geometry(
    cx: &Ctx<'_>,
    geom: &Evaluated,
    aff: Aff,
    size: (f64, f64),
    fill: Option<(&Fill, Option<bo_drawingml::Rgba>)>,
    line: Option<(&Line, Option<bo_drawingml::Rgba>)>,
    // The outer shadow, and the effects to take the inner one from.
    (shadow, inner): (Option<&OuterShadow>, &[Effect]),
    images: &mut BTreeMap<String, Vec<u8>>,
    out: &mut Vec<Command>,
) {
    let has_fill = fill.is_some_and(|(f, _)| !matches!(f, Fill::None | Fill::Group));
    if let (Some(s), true) = (shadow, has_fill) {
        draw_shadow(cx, s, geom, aff, out);
    }
    let stroke = line.and_then(|(l, ph)| make_stroke(cx, l, ph, 1.0));
    let mut deco = line
        .zip(stroke.as_ref())
        .and_then(|((l, ph), s)| line_deco(cx, l, ph, s, aff, size));
    let plain_ends = deco.is_none();
    for p in &geom.paths {
        let segs = to_segs(&p.segs, aff);
        if let (Some((f, ph)), true) = (fill, p.fill != FillMode::None) {
            paint_fill(cx, f, ph, &segs, aff, size, p.fill, images, out);
        }
        if p.fill != FillMode::None {
            draw_inner_shadow(cx, inner, &p.segs, aff, out);
        }
        if p.stroke {
            match (&stroke, &mut deco) {
                (Some(s), Some(d)) => {
                    bo_render::linefmt::commands(&segs, s, d, 1.0, (0.0, 0.0), out);
                    // Only the first line has ends.
                    (d.head, d.tail) = (None, None);
                }
                (Some(s), None) => out.push(Command::Path {
                    segs: segs.clone(),
                    fill: None,
                    stroke: Some(s.clone()),
                }),
                (None, _) => {}
            }
        }
    }
    if let (Some((l, _)), Some(s), true) = (line, &stroke, plain_ends) {
        if let Some(first) = geom.paths.iter().find(|p| p.stroke) {
            arrowheads(l, s, &first.segs, aff, out);
        }
    }
}

/// §20.1.8.38 headEnd / §20.1.8.57 tailEnd as filled triangles.
fn arrowheads(l: &Line, s: &Stroke, segs: &[Seg], aff: Aff, out: &mut Vec<Command>) {
    let pts: Vec<(f64, f64)> = segs
        .iter()
        .filter_map(|s| match *s {
            Seg::Move(x, y)
            | Seg::Line(x, y)
            | Seg::Quad(_, _, x, y)
            | Seg::Cubic(_, _, _, _, x, y) => Some(aff.apply(x, y)),
            Seg::Close => None,
        })
        .collect();
    if pts.len() < 2 {
        return;
    }
    let size = |e: &bo_model::slide::LineEnd| {
        let f = |v: Option<&str>| match v {
            Some("sm") => 2.0,
            Some("lg") => 5.0,
            _ => 3.0,
        };
        (
            f(e.w.as_deref()) * f64::from(s.width.max(ARROW_MIN_LINE)),
            f(e.len.as_deref()) * f64::from(s.width.max(ARROW_MIN_LINE)),
        )
    };
    let mut draw = |e: &bo_model::slide::LineEnd, tip: (f64, f64), from: (f64, f64)| {
        if matches!(e.kind.as_deref(), None | Some("none")) {
            return;
        }
        let (w, len) = size(e);
        let (dx, dy) = (tip.0 - from.0, tip.1 - from.1);
        let d = (dx * dx + dy * dy).sqrt();
        if d < 1e-6 {
            return;
        }
        let (ux, uy) = (dx / d, dy / d);
        let base = (tip.0 - ux * len, tip.1 - uy * len);
        let (nx, ny) = (-uy * w / 2.0, ux * w / 2.0);
        out.push(Command::Path {
            segs: vec![
                PathSeg::M(tip.0 as f32, tip.1 as f32),
                PathSeg::L((base.0 + nx) as f32, (base.1 + ny) as f32),
                PathSeg::L((base.0 - nx) as f32, (base.1 - ny) as f32),
                PathSeg::Z,
            ],
            fill: Some(Paint::Solid { color: s.color }),
            stroke: None,
        });
    };
    if let Some(t) = &l.tail {
        draw(t, pts[pts.len() - 1], pts[pts.len() - 2]);
    }
    if let Some(h) = &l.head {
        draw(h, pts[0], pts[1]);
    }
}

fn draw_node(
    cx: &Ctx<'_>,
    node: &ShapeNode,
    frame: Frame,
    fonts: &mut FontManager,
    images: &mut BTreeMap<String, Vec<u8>>,
    out: &mut Vec<Command>,
) {
    let mut warnings = Vec::new();
    match node {
        ShapeNode::Shape(s) => {
            if s.nv.hidden == Some(true) {
                return;
            }
            let ch = chain(cx.pres, cx.level, s);
            let props = effective_props(&ch);
            let Some(x) = props.xfrm.clone() else {
                return;
            };
            let Some(r) = frame.rect(&x) else {
                return;
            };
            let aff = frame.shape_aff(&x, r);
            let geom = evaluate(props.geometry.as_ref(), r.2, r.3, &mut warnings);
            let style = ch.iter().find_map(|s| s.style.as_ref());
            let fx_list = effects_of(cx, props.effects.as_ref(), style);
            // §20.1.8.50 reflection: everything the shape draws, mirrored below it.
            let reflection = crate::shape_fx::reflection_in(&fx_list);
            let page = out;
            let mut buf = Vec::new();
            let out = &mut buf;
            let (sfill, fph) = style_fill(cx, style);
            let fill = props.fill.clone().or(sfill);
            let (line, lph) = effective_line(cx, props.line.as_ref(), style);
            let filled = fill
                .as_ref()
                .is_some_and(|f| !matches!(f, Fill::None | Fill::Group));
            let inner: &[Effect] = if filled { &fx_list } else { &[] };
            let shadow = shadow_of(cx, props.effects.as_ref(), style);
            let glow = glow_of(cx, props.effects.as_ref(), style);
            draw_glow(cx, glow.as_ref(), &geom, aff, out);
            // §20.1.5 3-D: shadow, then the solid (sides, face, bevel, contour).
            let solid = crate::three_d::solid_of(&props.extra);
            let light = crate::three_d::light_of(&props.extra);
            match &solid {
                Some(sd) => {
                    let has_fill = fill
                        .as_ref()
                        .is_some_and(|f| !matches!(f, Fill::None | Fill::Group));
                    if let (Some(sh), true) = (shadow.as_ref(), has_fill) {
                        draw_shadow(cx, sh, &geom, aff, out);
                    }
                    let fill = fill.as_ref().map(|f| (f, fph));
                    let edge = line
                        .as_ref()
                        .and_then(|l| make_stroke(cx, l, lph, 1.0))
                        .map(|s| s.color);
                    let (behind, over, face) =
                        draw_solid(cx, sd, &geom, aff, (r.2, r.3), fill, edge);
                    out.extend(behind);
                    let solid_fill = matches!(fill, Some((Fill::Solid(_), _)));
                    if !solid_fill {
                        draw_geometry(
                            cx,
                            &geom,
                            face,
                            (r.2, r.3),
                            fill,
                            None,
                            (None, &[]),
                            images,
                            out,
                        );
                    }
                    out.extend(over);
                    draw_geometry(
                        cx,
                        &geom,
                        face,
                        (r.2, r.3),
                        None,
                        line.as_ref().map(|l| (l, lph)),
                        (None, &[]),
                        images,
                        out,
                    );
                }
                None => {
                    if let Some(rad) = crate::shape_fx::soft_edge_in(&fx_list) {
                        // §20.1.8.53 softEdge: the shadow stays behind the faded shape.
                        let has_fill = fill
                            .as_ref()
                            .is_some_and(|f| !matches!(f, Fill::None | Fill::Group));
                        if let (Some(sh), true) = (shadow.as_ref(), has_fill) {
                            draw_shadow(cx, sh, &geom, aff, out);
                        }
                        let mut flat = Vec::new();
                        draw_geometry(
                            cx,
                            &geom,
                            aff,
                            (r.2, r.3),
                            fill.as_ref().map(|f| (f, fph)),
                            line.as_ref().map(|l| (l, lph)),
                            (None, inner),
                            images,
                            &mut flat,
                        );
                        light.apply(&mut flat);
                        soft_edged(rad, &geom, aff, (r.2, r.3), flat, out);
                    } else {
                        if let (Some(sh), true) = (shadow.as_ref(), filled) {
                            draw_shadow(cx, sh, &geom, aff, out);
                        }
                        let first = out.len();
                        draw_geometry(
                            cx,
                            &geom,
                            aff,
                            (r.2, r.3),
                            fill.as_ref().map(|f| (f, fph)),
                            line.as_ref().map(|l| (l, lph)),
                            (None, inner),
                            images,
                            out,
                        );
                        light.apply(&mut out[first..]);
                    }
                }
            }
            if !cx.opts.skip_text {
                if let Some(tb) = &s.text {
                    // Text follows the shape rotation but is never mirrored: a vertical
                    // flip turns it upside down, a horizontal flip leaves it as is.
                    let text_rot = x.rot.unwrap_or(0)
                        + if x.flip_v == Some(true) {
                            10_800_000
                        } else {
                            0
                        };
                    let text_aff = frame
                        .aff
                        .then(Aff::translate(r.0, r.1))
                        .then(Aff::rot_flip(r.2, r.3, text_rot, false, false));
                    // The text lies on the (turned) front face of a 3-D shape.
                    let text_aff = match &solid {
                        Some(sd) => {
                            let [a, b, c, d] = sd.face();
                            text_aff
                                .then(Aff::translate(r.2 / 2.0, r.3 / 2.0))
                                .then(Aff([a, b, c, d, 0.0, 0.0]))
                                .then(Aff::translate(-r.2 / 2.0, -r.3 / 2.0))
                        }
                        None => text_aff,
                    };
                    draw_shape_text(cx, &ch, tb, &geom, text_aff, fonts, images, out);
                }
            }
            if let Some(rf) = &reflection {
                let corners = [(0.0, 0.0), (r.2, 0.0), (r.2, r.3), (0.0, r.3)];
                if let Some(bx) =
                    crate::shape_fx::box_of(corners.iter().map(|&(px, py)| aff.apply(px, py)))
                {
                    crate::shape_fx::draw_reflection(rf, bx, &buf, page);
                }
            }
            page.extend(buf);
        }
        ShapeNode::Connector(c) => {
            let Some(x) = c.props.xfrm.clone() else {
                return;
            };
            let Some(r) = frame.rect(&x) else {
                return;
            };
            let aff = frame.shape_aff(&x, r);
            let geom = evaluate(c.props.geometry.as_ref(), r.2, r.3, &mut warnings);
            let (line, lph) = effective_line(cx, c.props.line.as_ref(), c.style.as_ref());
            draw_geometry(
                cx,
                &geom,
                aff,
                (r.2, r.3),
                None,
                line.as_ref().map(|l| (l, lph)),
                (None, &[]),
                images,
                out,
            );
        }
        ShapeNode::Picture(p) => picture::draw_picture(cx, p, frame, images, out),
        ShapeNode::Group(g) => {
            let Some(x) = g.props.xfrm.as_ref() else {
                for c in &g.children {
                    draw_node(cx, c, frame, fonts, images, out);
                }
                return;
            };
            let Some(r) = frame.rect(x) else {
                return;
            };
            let (chx, chy) = x.ch_off.unwrap_or(x.off.unwrap_or((0, 0)));
            let (chw, chh) = x.ch_ext.unwrap_or(x.ext.unwrap_or((0, 0)));
            let sx = if chw > 0 {
                r.2 / (chw as f64 / EMU_PT)
            } else {
                1.0
            };
            let sy = if chh > 0 {
                r.3 / (chh as f64 / EMU_PT)
            } else {
                1.0
            };
            let inner = Frame {
                aff: frame.aff.then(Aff::translate(r.0, r.1)).then(Aff::rot_flip(
                    r.2,
                    r.3,
                    x.rot.unwrap_or(0),
                    x.flip_h.unwrap_or(false),
                    x.flip_v.unwrap_or(false),
                )),
                off: (0.0, 0.0),
                ch: (chx as f64 / EMU_PT, chy as f64 / EMU_PT),
                scale: (sx, sy),
            };
            for c in &g.children {
                draw_node(cx, c, inner, fonts, images, out);
            }
        }
        ShapeNode::Frame(f) => draw_frame(cx, f, frame, fonts, images, out),
        // Ink content part ([MS-ODRAWXML] §1.3.2): drawn from its InkML part; the
        // fallback is used only when the part cannot be read.
        ShapeNode::Other(el)
            if crate::ink::content_part(el).is_some_and(|cp| draw_ink(cx, cp, frame, out)) => {}
        // mc:AlternateContent (ECMA-376 Part 3, §10.2.1): a chartex choice is drawn
        // ([MS-ODRAWXML] 2.24), otherwise the fallback content.
        ShapeNode::Other(el) if el.local() == "AlternateContent" => {
            let chartex = |e: &bo_model::slide::XmlElement| {
                e.local() == "graphicFrame"
                    && e.elements()
                        .find(|g| g.local() == "graphic")
                        .and_then(|g| g.elements().find(|d| d.local() == "graphicData"))
                        .and_then(|d| d.attr("uri"))
                        == Some(bo_xlsx::chartex::CX_NS)
            };
            let choice = el
                .elements()
                .filter(|c| c.local() == "Choice")
                .find_map(|c| c.elements().find(|e| chartex(e)));
            // A shape whose text holds equations (a14:m): drawn with the math layout.
            let math_choice: Option<Vec<&bo_model::slide::XmlElement>> = el
                .elements()
                .filter(|c| c.local() == "Choice")
                .find(|c| c.elements().any(has_math))
                .map(|c| c.elements().collect());
            let nodes: Vec<&bo_model::slide::XmlElement> = match (choice, math_choice) {
                (Some(frame), _) => vec![frame],
                (None, Some(nodes)) => nodes,
                (None, None) => el
                    .elements()
                    .find(|c| c.local() == "Fallback")
                    .map(|f| f.elements().collect())
                    .unwrap_or_default(),
            };
            for e in nodes {
                draw_node(cx, &crate::parse_node(e), frame, fonts, images, out);
            }
        }
        ShapeNode::Other(_) => {}
    }
}

/// Draw an ink content part; false when its InkML part is missing or unreadable.
fn draw_ink(
    cx: &Ctx<'_>,
    cp: &bo_model::slide::XmlElement,
    frame: Frame,
    out: &mut Vec<Command>,
) -> bool {
    use bo_drawingml::ink::{paint, InkDoc, Placement};
    let Some(doc) = crate::ink::content_part_rid(cp)
        .and_then(|rid| cx.image_part(rid))
        .and_then(|part| cx.pres.part_data(&part))
        .and_then(InkDoc::parse)
    else {
        return false;
    };
    if cx.opts.hide_ink {
        return true;
    }
    let traces = doc.traces();
    // The content part's frame is the ink's box ([MS-PPTX] p14:xfrm); without one
    // the ink is placed at its own coordinates.
    let placed = crate::ink::content_part_xfrm(cp)
        .and_then(|x| frame.rect(&x).map(|r| (x, r)))
        .and_then(|(x, r)| Some((frame.shape_aff(&x, r), Placement::fit(&traces, r.2, r.3)?)));
    let (aff, place) = placed.unwrap_or((
        frame.aff.then(Aff::translate(frame.off.0, frame.off.1)),
        Placement {
            min: frame.ch,
            margin: (0.0, 0.0),
            scale: frame.scale,
        },
    ));
    for p in paint(&traces, &place) {
        let a = (p.opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        out.push(Command::Path {
            segs: to_segs(&p.segs, aff),
            fill: Some(Paint::Solid {
                color: Rgba(p.color[0], p.color[1], p.color[2], a),
            }),
            stroke: None,
        });
    }
    true
}

/// An element holding a paragraph with an equation (`a:p/a14:m`, [MS-ODRAWXML]).
fn has_math(e: &bo_model::slide::XmlElement) -> bool {
    (e.local() == "p" && e.elements().any(|c| c.local() == "m")) || e.elements().any(has_math)
}

#[allow(clippy::too_many_arguments)]
fn draw_shape_text(
    cx: &Ctx<'_>,
    ch: &[&bo_model::slide::Shape],
    tb: &TextBody,
    geom: &Evaluated,
    aff: Aff,
    fonts: &mut FontManager,
    images: &mut BTreeMap<String, Vec<u8>>,
    out: &mut Vec<Command>,
) {
    let bp = effective_body(ch);
    let stack = TextStyleStack::new(cx.pres, cx.level, ch);
    let env = TextEnv {
        theme: cx.theme,
        colors: cx.colors(None),
        slide_number: cx.slide_number,
        part: cx.part,
        rels: cx.rels,
        followed: &cx.opts.followed,
    };
    let mut cmds = Vec::new();
    // Text rotation follows the shape unless bodyPr@upright is set.
    let fx = draw_text_fx(tb, &bp, &stack, geom.text_rect, &env, fonts, &mut cmds);
    // §20.1.9.19 prstTxWarp: WordArt transform over the text box.
    // (bodyPr children are not merged by `effective_body`: the nearest one wins.)
    let warp = ch.iter().find_map(|s| {
        s.text
            .as_ref()
            .and_then(|t| crate::wordart::warp_of(&t.body_pr))
    });
    if let Some(w) = warp {
        let bx = crate::wordart::inner_box(geom.text_rect, &bp);
        crate::wordart::apply_warp(&mut cmds, fonts, bx, &w);
    }
    // §21.1.2.3.9 rPr ln / gradFill / pattFill / blipFill of WordArt runs.
    let cmds = crate::wordart::finish(
        cmds,
        &fx,
        |f, segs, ink, o| {
            if let Some(fill) = &f.fill {
                paint_fill(
                    cx,
                    fill,
                    None,
                    segs,
                    Aff::translate(ink[0], ink[1]),
                    (ink[2] - ink[0], ink[3] - ink[1]),
                    FillMode::Norm,
                    images,
                    o,
                );
            }
        },
        |l, segs, ink, o| {
            let Some(s) = make_stroke(cx, l, None, 1.0) else {
                return;
            };
            // §20.1.8.33 gradFill of a:ln runs across the text, as the gradient of the fill does.
            let (at, size) = (
                Aff::translate(ink[0], ink[1]),
                (ink[2] - ink[0], ink[3] - ink[1]),
            );
            match line_deco(cx, l, None, &s, at, size) {
                Some(d) => bo_render::linefmt::commands(segs, &s, &d, 1.0, (0.0, 0.0), o),
                None => o.push(Command::Path {
                    segs: segs.to_vec(),
                    fill: None,
                    stroke: Some(s),
                }),
            }
        },
    );
    wrap_transform(aff, cmds, out);
}

/// Caret geometry of a slide shape's text laid out in a `w × h` box (local
/// points, origin at the box's top-left corner, before rotation) — exactly as
/// [`render_slide`] draws it (§21.1.2 text body, inherited styles and body properties).
pub fn shape_text_geometry(
    pres: &Presentation,
    slide: usize,
    shape: &bo_model::slide::Shape,
    w: f64,
    h: f64,
    fonts: &mut FontManager,
) -> Option<crate::text_layout::TextGeometry> {
    let level = Level::Slide(slide);
    let empty = TextBody::default();
    let tb = shape.text.as_ref().unwrap_or(&empty);
    let ch = chain(pres, level, shape);
    let props = effective_props(&ch);
    let mut warnings = Vec::new();
    let geom = evaluate(props.geometry.as_ref(), w, h, &mut warnings);
    let bp = effective_body(&ch);
    let stack = TextStyleStack::new(pres, level, &ch);
    let clr_map = clr_map_of(pres, level);
    let env = TextEnv {
        theme: theme_of(pres, level),
        colors: ColorContext {
            theme: theme_of(pres, level),
            clr_map: &clr_map,
            ph_clr: None,
        },
        slide_number: slide + 1,
        // Geometry only: link colours do not move the text.
        part: "",
        rels: &[],
        followed: &[],
    };
    Some(crate::text_layout::text_geometry(
        tb,
        &bp,
        &stack,
        geom.text_rect,
        &env,
        fonts,
    ))
}

/// Text style layers of table cells: presentation defaults and the master's
/// `p:otherStyle` (§19.3.1.35), as drawn by [`draw_table`].
fn table_text_stack(pres: &Presentation, level: Level) -> TextStyleStack {
    TextStyleStack {
        layers: pres
            .default_text_style
            .iter()
            .cloned()
            .chain(
                crate::inherit::master_of(pres, level)
                    .and_then(|m| pres.masters.get(m))
                    .and_then(|m| m.text_styles.other.clone()),
            )
            .collect(),
        font_ref: None,
        master_layers: 0,
    }
}

/// Cell text with the table style's text colour/bold/italic and its body properties
/// with the cell margins and anchor (§21.1.3.17 tcPr), as drawn by [`draw_table`].
fn cell_text_body(
    pres: &Presentation,
    t: &Table,
    ri: usize,
    ci: usize,
) -> Option<(TextBody, bo_model::slide::BodyProps)> {
    let rows = t.rows.len();
    let cols = t.grid.len();
    let cell = t.rows.get(ri)?.cells.get(ci)?;
    let mut props = cell.props.clone().unwrap_or_default();
    let (flags, style_id) = crate::table_style::table_props(t.props.as_ref());
    let style = style_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .map(|id| crate::table_style::resolve(pres, id));
    let mut text_style = (None, None, None);
    if let Some(st) = &style {
        let (fill, color, bold, italic, _) =
            crate::table_style::cell_style(st, flags, ri, ci, rows, cols);
        if props.fill.is_none() {
            props.fill = fill;
        }
        text_style = (color, bold, italic);
    }
    let empty = TextBody::default();
    let tb = cell.text.as_ref().unwrap_or(&empty);
    let tb = if text_style == (None, None, None) {
        tb.clone()
    } else {
        styled_text(tb, &text_style)
    };
    let mut bp = tb.body_pr.clone();
    bp.l_ins = Some(props.mar_l.unwrap_or(91_440));
    bp.r_ins = Some(props.mar_r.unwrap_or(91_440));
    bp.t_ins = Some(props.mar_t.unwrap_or(45_720));
    bp.b_ins = Some(props.mar_b.unwrap_or(45_720));
    bp.anchor.clone_from(&props.anchor);
    Some((tb, bp))
}

/// Caret geometry of the text of table cell (`row`, `col`) (its merge anchor) and
/// the cell's box `[x, y, w, h]` in points from the table's top-left corner; the
/// geometry is relative to that box (same layout as the rendered cell).
pub fn table_cell_text_geometry(
    pres: &Presentation,
    slide: usize,
    t: &Table,
    row: usize,
    col: usize,
    fonts: &mut FontManager,
) -> Option<(crate::text_layout::TextGeometry, [f64; 4])> {
    let level = Level::Slide(slide);
    let cols: Vec<f64> = t.grid.iter().map(|c| c.w as f64 / EMU_PT).collect();
    let mut col_x = vec![0.0];
    for w in &cols {
        col_x.push(col_x.last().copied().unwrap_or(0.0) + w);
    }
    let rows: Vec<f64> = t.rows.iter().map(|r| r.h as f64 / EMU_PT).collect();
    let mut row_y = vec![0.0];
    for h in &rows {
        row_y.push(row_y.last().copied().unwrap_or(0.0) + h);
    }
    let cell = t.rows.get(row)?.cells.get(col)?;
    if col >= cols.len() {
        return None;
    }
    let span = cell.grid_span.unwrap_or(1).max(1) as usize;
    let rspan = cell.row_span.unwrap_or(1).max(1) as usize;
    let (x0, x1) = (col_x[col], col_x[(col + span).min(cols.len())]);
    let (y0, y1) = (row_y[row], row_y[(row + rspan).min(rows.len())]);
    let (w, h) = (x1 - x0, y1 - y0);
    let (tb, bp) = cell_text_body(pres, t, row, col)?;
    let stack = table_text_stack(pres, level);
    let clr_map = clr_map_of(pres, level);
    let env = TextEnv {
        theme: theme_of(pres, level),
        colors: ColorContext {
            theme: theme_of(pres, level),
            clr_map: &clr_map,
            ph_clr: None,
        },
        slide_number: slide + 1,
        // Geometry only: link colours do not move the text.
        part: "",
        rels: &[],
        followed: &[],
    };
    let g = crate::text_layout::text_geometry(&tb, &bp, &stack, [0.0, 0.0, w, h], &env, fonts);
    Some((g, [x0, y0, w, h]))
}

fn wrap_transform(aff: Aff, cmds: Vec<Command>, out: &mut Vec<Command>) {
    if cmds.is_empty() {
        return;
    }
    out.push(Command::PushTransform { m: aff.to_f32() });
    out.extend(cmds);
    out.push(Command::PopTransform);
}

fn draw_frame(
    cx: &Ctx<'_>,
    f: &GraphicFrame,
    frame: Frame,
    fonts: &mut FontManager,
    images: &mut BTreeMap<String, Vec<u8>>,
    out: &mut Vec<Command>,
) {
    let Some(r) = frame.rect(&f.xfrm) else {
        return;
    };
    let aff = frame.shape_aff(&f.xfrm, r);
    let mut cmds = Vec::new();
    match &f.content {
        GraphicContent::Table(t) => draw_table(cx, t, fonts, &mut cmds),
        // §21.2.2.27 chart reference → chart part (cached values).
        GraphicContent::Other(gd)
            if f.uri == bo_drawingml::chart::URI_CHART || f.uri == bo_xlsx::chartex::CX_NS =>
        {
            let chart = bo_drawingml::chart::chart_rel_id(gd)
                .and_then(|rid| cx.image_part(rid))
                .and_then(|part| {
                    let data = cx.pres.part_data(&part)?;
                    bo_xlsx::chart_write::parse_chart_part(data, &part)
                });
            if let Some(chart) = chart {
                let mask = match &cx.opts.element_mask {
                    Some((id, ElementMask::ChartPoints(pts))) if *id == f.nv.id => Some(pts),
                    _ => None,
                };
                draw_chart_frame(cx, &chart, r.2, r.3, mask, fonts, &mut cmds);
            }
        }
        // SmartArt (§21.4.2.6 dgm:relIds): the pre-rendered drawing part
        // ([MS-ODRAWXML] dsp:drawing), shapes positioned inside the frame.
        GraphicContent::Other(gd) if f.uri == crate::diagram::URI_DIAGRAM => {
            let ext = f.xfrm.ext.unwrap_or((0, 0));
            let shapes = diagram_fallback(cx, gd).or_else(|| diagram_from_data(cx, gd, ext));
            let mask = match &cx.opts.element_mask {
                Some((id, ElementMask::DiagramShapes(k))) if *id == f.nv.id => Some(k),
                _ => None,
            };
            for (k, node) in shapes.unwrap_or_default().iter().enumerate() {
                if mask.is_some_and(|m| !m.contains(&k)) {
                    continue;
                }
                draw_node(cx, node, Frame::root(), fonts, images, &mut cmds);
            }
        }
        // §19.3.2.4 oleObj: its preview picture (`p:pic`) fills the frame; the object
        // itself is never run (CORE-EMBED-001).
        GraphicContent::Other(gd) if f.uri == crate::ole::URI_OLE => {
            if let Some(pic) = crate::ole::ole_picture(gd) {
                let mut node = crate::parse_node(pic);
                if let ShapeNode::Picture(p) = &mut node {
                    let mut x = p.props.xfrm.clone().unwrap_or_default();
                    x.off = Some((0, 0));
                    x.ext = f.xfrm.ext;
                    x.rot = None;
                    p.props.xfrm = Some(x);
                }
                draw_node(cx, &node, Frame::root(), fonts, images, &mut cmds);
            }
        }
        // Zoom ([MS-PPTX] §2.8.3.1 CT_ZoomObjectProperties): each object's image
        // (`p166:blipFill`) with its outline (`p166:spPr`). A slide or section zoom fills the
        // frame; a summary zoom's objects sit at their boxes, relative to the frame.
        GraphicContent::Other(_) if crate::zoom::is_zoom(f) => {
            for node in crate::zoom::object_pictures(f) {
                draw_node(cx, &node, Frame::root(), fonts, images, &mut cmds);
            }
        }
        // 3D model ([MS-ODRAWXML] am3d:model3d): the rendered view — the fallback picture
        // of its mc:AlternateContent, else `raster/blip` — fills the frame. BlueOffice
        // renders both again whenever the view changes (bo_model3d::raster).
        GraphicContent::Other(_) if crate::model3d::is_model3d(f) => {
            let rid = crate::model3d::fallback_rid(f).or_else(|| crate::model3d::raster_rid(f));
            if let Some(rid) = rid {
                let pic = bo_model::slide::Picture {
                    blip: bo_model::slide::BlipFill {
                        embed: Some(rid),
                        stretch: true,
                        ..Default::default()
                    },
                    props: bo_model::slide::ShapeProps {
                        xfrm: Some(bo_model::slide::Xfrm {
                            off: Some((0, 0)),
                            ext: f.xfrm.ext,
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    ..Default::default()
                };
                draw_node(
                    cx,
                    &ShapeNode::Picture(Box::new(pic)),
                    Frame::root(),
                    fonts,
                    images,
                    &mut cmds,
                );
            }
        }
        GraphicContent::Other(_) => {}
    }
    wrap_transform(aff, cmds, out);
}

/// Shapes of the drawing fallback of a SmartArt frame: data part (`r:dm`) →
/// `dsp:dataModelExt@relId`, or else the part's only diagramDrawing relationship.
fn diagram_fallback(cx: &Ctx<'_>, gd: &bo_model::slide::XmlElement) -> Option<Vec<ShapeNode>> {
    let data_part = crate::diagram::data_rel_id(gd).and_then(|rid| cx.image_part(rid));
    let by_ext = data_part.as_deref().and_then(|p| {
        let rid = crate::diagram::drawing_rel_id(cx.pres.part_data(p)?, p)?;
        cx.image_part(&rid)
    });
    let part = by_ext.or_else(|| {
        let mut it = cx
            .rels
            .iter()
            .filter(|r| r.rel_type == crate::diagram::REL_DIAGRAM_DRAWING && !r.external);
        match (it.next(), it.next()) {
            (Some(r), None) => Some(bo_opc::resolve_target(cx.part, &r.target)),
            _ => None,
        }
    })?;
    let rels = part_image_rels(cx.pres, &part);
    crate::diagram::drawing_shapes_with(
        cx.pres.part_data(&part)?,
        &part,
        Some(&|rid: &str| resolve_in(&rels, rid)),
    )
}

/// Image relationships (id, part name) of a diagram part of the presentation.
fn part_image_rels(pres: &Presentation, part: &str) -> Vec<(String, String)> {
    pres.part_data(&bo_opc::rels_part_name(part))
        .map(|x| crate::diagram::image_rels(x, part))
        .unwrap_or_default()
}

fn resolve_in(rels: &[(String, String)], rid: &str) -> Option<String> {
    rels.iter()
        .find(|(id, _)| id == rid)
        .map(|(_, n)| n.clone())
}

/// A SmartArt without a drawing part laid out from its data model (`crate::diagram_layout`), in the
/// frame's `ext` (EMU).
fn diagram_from_data(
    cx: &Ctx<'_>,
    gd: &bo_model::slide::XmlElement,
    ext: (i64, i64),
) -> Option<Vec<ShapeNode>> {
    let data_part = crate::diagram::data_rel_id(gd).and_then(|rid| cx.image_part(rid))?;
    let layout = crate::diagram::layout_rel_id(gd)
        .and_then(|rid| cx.image_part(rid))
        .and_then(|p| cx.pres.part_data(&p));
    // `dgm:relIds@r:qs` / `@r:cs` (§21.4.2.6): the diagram's own quick style and colours.
    let rel_ids = gd.elements().find(|c| c.local() == "relIds");
    let def = |a: &str| {
        rel_ids
            .and_then(|c| c.attr(a))
            .and_then(|rid| cx.image_part(rid))
            .and_then(|p| cx.pres.part_data(&p))
    };
    let defs = crate::diagram_layout::Defs::parse(def("r:qs"), def("r:cs"));
    let rels = part_image_rels(cx.pres, &data_part);
    crate::diagram_layout::synth_with(
        cx.pres.part_data(&data_part)?,
        &data_part,
        layout,
        Some(&defs),
        Some(&|rid: &str| resolve_in(&rels, rid)),
        ext.0,
        ext.1,
    )
}

/// A chart part drawn by the shared chart renderer (`bo_sheet::chart`, the same as BlueSheet's) from
/// its cached values (an empty workbook: no reference resolves), series colours from the theme
/// (accent1…accent6 by default, ECMA-376 Part 1, §21.2.2.150 ser spPr).
fn draw_chart_frame(
    cx: &Ctx<'_>,
    chart: &bo_model::sheet::Chart,
    w: f64,
    h: f64,
    mask: Option<&Vec<(usize, usize)>>,
    fonts: &mut FontManager,
    out: &mut Vec<Command>,
) {
    use bo_model::sheet::ChartColor;
    use bo_model::slide::{ParaProps, Paragraph, RunProps, TextRun};
    let env = TextEnv {
        theme: cx.theme,
        colors: cx.colors(None),
        slide_number: cx.slide_number,
        part: cx.part,
        rels: cx.rels,
        followed: &cx.opts.followed,
    };
    let stack = TextStyleStack::default();
    let color = |c: Option<&ChartColor>, i: usize| -> Rgba {
        match c {
            Some(ChartColor::Rgb(v)) => cx.color(&Color::srgb(*v), None),
            Some(ChartColor::Scheme(name)) => cx.color(&Color::scheme(name), None),
            // A theme colour with its transforms (§20.1.2.3), resolved through the theme.
            Some(ChartColor::SchemeMod(name, mods)) => cx.color(
                &Color {
                    kind: bo_model::slide::ColorKind::Scheme(name.clone()),
                    mods: mods
                        .iter()
                        .map(|(n, v)| bo_model::slide::ColorMod {
                            name: n.clone(),
                            val: Some(*v),
                        })
                        .collect(),
                },
                None,
            ),
            // Default series colours cycle through accent1..accent6 (§20.1.6.2 clrScheme).
            None => cx.color(&Color::scheme(&format!("accent{}", i % 6 + 1)), None),
        }
    };
    // §21.2.2.216 txPr: the chart's typeface (`a:latin`, else the theme's body font) and a
    // bold title (§21.2.2.210 title text runs `b="1"`).
    let latin = chart
        .format
        .font_face
        .as_ref()
        .map(|f| bo_model::slide::TextFont {
            typeface: f.clone(),
            ..Default::default()
        });
    let title = chart
        .title
        .as_deref()
        .filter(|_| chart.format.title_bold)
        .unwrap_or_default();
    // Outline and shadow of the letters (`a:defRPr/a:ln` 0.75 pt, `a:effectLst`).
    let line = chart.format.text_line.as_ref().map(|c| {
        let Rgba(r, g, b, _) = color(Some(c), 0);
        bo_model::slide::Line {
            w: Some(9_525),
            fill: Some(Fill::Solid(Color::srgb(
                (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b),
            ))),
            ..Default::default()
        }
    });
    let shadow = chart.format.text_shadow.then(text_shadow);
    let mut label = |text: &str,
                     rect: [f64; 4],
                     align: bo_sheet::chart::Align,
                     size: f64,
                     ink: Rgba,
                     out: &mut Vec<Command>| {
        let algn = match align {
            bo_sheet::chart::Align::Left => "l",
            bo_sheet::chart::Align::Right => "r",
            bo_sheet::chart::Align::Center => "ctr",
        };
        let Rgba(r, g, b, _) = ink;
        let tb = TextBody {
            body_pr: bo_model::slide::BodyProps {
                l_ins: Some(0),
                t_ins: Some(0),
                r_ins: Some(0),
                b_ins: Some(0),
                anchor: Some("ctr".into()),
                wrap: Some("none".into()),
                ..Default::default()
            },
            list_style: None,
            paragraphs: vec![Paragraph {
                props: Some(ParaProps {
                    algn: Some(algn.into()),
                    ..ParaProps::default()
                }),
                runs: vec![TextRun::Run {
                    props: RunProps {
                        sz: Some((size * 100.0) as i32),
                        b: (!title.is_empty() && text == title).then_some(true),
                        latin: latin.clone(),
                        fill: Some(Fill::Solid(Color::srgb(
                            (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b),
                        ))),
                        line: line.clone(),
                        extra: shadow.iter().cloned().collect(),
                        ..RunProps::default()
                    },
                    text: text.to_owned(),
                }],
                end_props: None,
            }],
        };
        let bp = tb.body_pr.clone();
        draw_text(&tb, &bp, &stack, rect, &env, fonts, out);
    };
    // No sheets: references never resolve, the cached values are drawn.
    let wb = bo_model::sheet::Workbook::default();
    let shown = |s: usize, i: usize| mask.is_none_or(|m| m.contains(&(s, i)));
    bo_sheet::chart::draw_chart_masked(
        &wb,
        0,
        chart,
        w,
        h,
        &bo_sheet::numfmt::Locale::default(),
        &color,
        cx.opts.charts,
        mask.map(|_| &shown as &bo_sheet::chart::PointMask<'_>),
        &mut label,
        out,
    );
}

/// The shadow behind the letters of a chart (§20.1.8.49 outerShdw in a §20.1.8.26 effectLst): 4 pt
/// soft, 3 pt down and to the right, 40 % black.
fn text_shadow() -> bo_model::slide::Extra {
    use bo_model::slide::{XmlElement, XmlNode};
    let el = |name: &str, attrs: &[(&str, &str)], children: Vec<XmlElement>| XmlElement {
        name: name.into(),
        attrs: attrs
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect(),
        children: children.into_iter().map(XmlNode::Element).collect(),
    };
    let alpha = el("a:alpha", &[("val", "40000")], vec![]);
    let black = el("a:srgbClr", &[("val", "000000")], vec![alpha]);
    let shape = [("blurRad", "50800"), ("dist", "38100"), ("dir", "2700000")];
    let shadow = el("a:outerShdw", &shape, vec![black]);
    bo_model::slide::Extra {
        key: 0,
        xml: el("a:effectLst", &[], vec![shadow]),
    }
}

/// §21.1.3 table: cell fills, borders and text, with the table style (§20.1.4.2.26).
fn draw_table(cx: &Ctx<'_>, t: &Table, fonts: &mut FontManager, out: &mut Vec<Command>) {
    let cols: Vec<f64> = t.grid.iter().map(|c| c.w as f64 / EMU_PT).collect();
    let mut col_x = vec![0.0];
    for w in &cols {
        col_x.push(col_x.last().copied().unwrap_or(0.0) + w);
    }
    let rows: Vec<f64> = t.rows.iter().map(|r| r.h as f64 / EMU_PT).collect();
    let mut row_y = vec![0.0];
    for h in &rows {
        row_y.push(row_y.last().copied().unwrap_or(0.0) + h);
    }
    let env = TextEnv {
        theme: cx.theme,
        colors: cx.colors(None),
        slide_number: cx.slide_number,
        part: cx.part,
        rels: cx.rels,
        followed: &cx.opts.followed,
    };
    let stack = TextStyleStack {
        layers: cx
            .pres
            .default_text_style
            .iter()
            .cloned()
            .chain(
                crate::inherit::master_of(cx.pres, cx.level)
                    .and_then(|m| cx.pres.masters.get(m))
                    .and_then(|m| m.text_styles.other.clone()),
            )
            .collect(),
        font_ref: None,
        master_layers: 0,
    };
    let mut images = BTreeMap::new();
    // §21.1.3.15 tblPr: table style (tableStyleId) and banding flags.
    let (flags, style_id) = crate::table_style::table_props(t.props.as_ref());
    let style = style_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .map(|id| crate::table_style::resolve(cx.pres, id));
    for (ri, row) in t.rows.iter().enumerate() {
        for (this, cell) in row.cells.iter().enumerate() {
            let span = cell.grid_span.unwrap_or(1).max(1) as usize;
            let rspan = cell.row_span.unwrap_or(1).max(1) as usize;
            if cell.h_merge == Some(true) || cell.v_merge == Some(true) || this >= cols.len() {
                continue;
            }
            let x0 = col_x[this];
            let x1 = col_x[(this + span).min(cols.len())];
            let y0 = row_y[ri];
            let y1 = row_y[(ri + rspan).min(rows.len())];
            let (w, h) = (x1 - x0, y1 - y0);
            let aff = Aff::translate(x0, y0);
            let mut props = cell.props.clone().unwrap_or_default();
            // Style values fill in what the cell does not set itself.
            let mut text_style = (None, None, None);
            if let Some(st) = &style {
                let (fill, color, bold, italic, b) =
                    crate::table_style::cell_style(st, flags, ri, this, rows.len(), cols.len());
                if props.fill.is_none() {
                    props.fill = fill;
                }
                let [l, r, tp, bt] = b;
                props.ln_l = props.ln_l.or(l);
                props.ln_r = props.ln_r.or(r);
                props.ln_t = props.ln_t.or(tp);
                props.ln_b = props.ln_b.or(bt);
                text_style = (color, bold, italic);
            }
            if let Some(fill) = &props.fill {
                let segs = rect_segs(aff, w, h);
                paint_fill(
                    cx,
                    fill,
                    None,
                    &segs,
                    aff,
                    (w, h),
                    FillMode::Norm,
                    &mut images,
                    out,
                );
            }
            let edges = [
                (&props.ln_l, (0.0, 0.0), (0.0, h)),
                (&props.ln_r, (w, 0.0), (w, h)),
                (&props.ln_t, (0.0, 0.0), (w, 0.0)),
                (&props.ln_b, (0.0, h), (w, h)),
            ];
            for (ln, a, b) in edges {
                if let Some(s) = ln.as_ref().and_then(|l| make_stroke(cx, l, None, 1.0)) {
                    let (ax, ay) = aff.apply(a.0, a.1);
                    let (bx, by) = aff.apply(b.0, b.1);
                    out.push(Command::Path {
                        segs: vec![
                            PathSeg::M(ax as f32, ay as f32),
                            PathSeg::L(bx as f32, by as f32),
                        ],
                        fill: None,
                        stroke: Some(s),
                    });
                }
            }
            if let Some(tb) = &cell.text {
                let styled;
                let tb = if text_style == (None, None, None) {
                    tb
                } else {
                    styled = styled_text(tb, &text_style);
                    &styled
                };
                // §21.1.3.17 tcPr margins (defaults 0.1" / 0.05").
                let mut bp = tb.body_pr.clone();
                bp.l_ins = Some(props.mar_l.unwrap_or(91_440));
                bp.r_ins = Some(props.mar_r.unwrap_or(91_440));
                bp.t_ins = Some(props.mar_t.unwrap_or(45_720));
                bp.b_ins = Some(props.mar_b.unwrap_or(45_720));
                bp.anchor.clone_from(&props.anchor);
                let mut cmds = Vec::new();
                draw_text(tb, &bp, &stack, [0.0, 0.0, w, h], &env, fonts, &mut cmds);
                wrap_transform(aff, cmds, out);
            }
        }
    }
}

/// Apply a table style's text colour / bold / italic (tcTxStyle) to runs that
/// do not set them.
fn styled_text(
    tb: &TextBody,
    (color, bold, italic): &(Option<Color>, Option<bool>, Option<bool>),
) -> TextBody {
    use bo_model::slide::{RunProps, TextRun};
    let apply = |p: &mut RunProps| {
        if p.fill.is_none() {
            if let Some(c) = color {
                p.fill = Some(Fill::Solid(c.clone()));
            }
        }
        if p.b.is_none() {
            p.b = *bold;
        }
        if p.i.is_none() {
            p.i = *italic;
        }
    };
    let mut out = tb.clone();
    for para in &mut out.paragraphs {
        for r in &mut para.runs {
            match r {
                TextRun::Run { props, .. }
                | TextRun::Break { props }
                | TextRun::Field { props, .. } => apply(props),
                TextRun::Other(_) => {}
            }
        }
        if let Some(p) = &mut para.end_props {
            apply(p);
        }
    }
    out
}

/// Speaker notes laid out for a notes page (ECMA-376 Part 1, §19.3.1.26 notes:
/// the text of its `body` placeholder, §19.7.10 ST_PlaceholderType), with the
/// run formatting kept (§21.1.2.3.9 rPr: size, bold, italic, colour, font…).
#[derive(Debug, Clone, Default)]
pub struct NotesText {
    /// Drawing commands, origin at the top-left corner of the notes box.
    pub commands: Vec<Command>,
    /// Top and bottom of every laid-out line, in order (same coordinates):
    /// a caller splits long notes between pages at these boundaries.
    pub lines: Vec<(f64, f64)>,
}

fn notes_body(nodes: &[ShapeNode]) -> Option<&bo_model::slide::Shape> {
    nodes.iter().find_map(|n| match n {
        ShapeNode::Shape(s)
            if s.nv
                .placeholder
                .as_ref()
                .is_some_and(|p| p.kind.as_deref() == Some("body")) =>
        {
            Some(&**s)
        }
        ShapeNode::Group(g) => notes_body(&g.children),
        _ => None,
    })
}

/// Lay out the speaker notes of slide `slide` `width` points wide, from the top
/// of an unbounded box: the notes master's text style (§19.3.1.28 notesStyle,
/// `notes_style`; 12 pt when absent) under the body's own list style
/// (§21.1.2.4.12 lstStyle), colours through `clr_map` (§19.3.1.6 clrMap of the
/// notes master). Autofit (§21.1.2.1.3 normAutofit) is ignored: a printed notes
/// page flows onto further pages instead of shrinking the text.
pub fn notes_text(
    pres: &Presentation,
    slide: usize,
    notes_style: Option<&bo_model::slide::ListStyle>,
    clr_map: &[(String, String)],
    width: f64,
    fonts: &mut FontManager,
) -> Option<NotesText> {
    let notes = pres.slides.get(slide)?.notes.as_ref()?;
    let body = notes_body(&notes.data.shapes)?;
    let tb = body.text.as_ref()?;
    if tb.paragraphs.iter().all(|p| p.text().trim().is_empty()) {
        return None;
    }
    let mut bp = tb.body_pr.clone();
    bp.autofit = None;
    bp.anchor = Some("t".into());
    bp.num_col = None;
    let base = notes_style.cloned().unwrap_or_else(|| {
        // §21.1.2.4.13 lvl1pPr defRPr@sz 1200: the usual notes text size.
        let mut ls = bo_model::slide::ListStyle::default();
        ls.levels[0] = Some(bo_model::slide::ParaProps {
            def_rpr: Some(bo_model::slide::RunProps {
                sz: Some(1200),
                ..Default::default()
            }),
            ..Default::default()
        });
        ls
    });
    let mut layers = vec![base];
    if let Some(ls) = &tb.list_style {
        layers.push(ls.clone());
    }
    let stack = TextStyleStack {
        layers,
        font_ref: None,
        master_layers: 1,
    };
    let theme = theme_of(pres, Level::Slide(slide));
    let env = TextEnv {
        theme,
        colors: ColorContext {
            theme,
            clr_map,
            ph_clr: None,
        },
        slide_number: slide + 1,
        part: &notes.info.part_name,
        rels: &notes.info.rels,
        followed: &[],
    };
    let rect = [0.0, 0.0, width.max(1.0), 1.0e7];
    let geom = crate::text_layout::text_geometry(tb, &bp, &stack, rect, &env, fonts);
    let mut commands = Vec::new();
    draw_text(tb, &bp, &stack, rect, &env, fonts, &mut commands);
    Some(NotesText {
        commands,
        lines: geom
            .lines
            .iter()
            .map(|l| (l.top, l.top + l.height))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::Aff;

    #[test]
    fn rotation_about_centre() {
        // 90° clockwise about the centre of a 100 × 50 box.
        let a = Aff::rot_flip(100.0, 50.0, 5_400_000, false, false);
        let (x, y) = a.apply(50.0, 25.0);
        assert!((x - 50.0).abs() < 1e-9 && (y - 25.0).abs() < 1e-9);
        // The top-left corner maps to (75, −25) (clockwise in y-down space).
        let (x, y) = a.apply(0.0, 0.0);
        assert!(
            (x - 75.0).abs() < 1e-9 && (y + 25.0).abs() < 1e-9,
            "{x} {y}"
        );
        let f = Aff::rot_flip(100.0, 50.0, 0, true, false);
        let (x, _) = f.apply(10.0, 0.0);
        assert!((x - 90.0).abs() < 1e-9);
    }
}
