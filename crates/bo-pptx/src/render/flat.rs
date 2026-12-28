//! A slide flattened to what it shows, for writers of formats without PresentationML's
//! inheritance (an `.odp` deck): every visible shape with its position on the slide, its
//! effective geometry, fill and outline (placeholder chain, shape style references and theme
//! colours resolved as the renderer does, ECMA-376 Part 1, §19.3.1.36 ph, §20.1.4.2.10
//! fillRef, §20.1.4.2.19 lnRef), its text with the effective paragraph and run formatting
//! (§21.1.2.4.12 lstStyle, §19.3.1.52 txStyles) and pictures with their bytes. The master's
//! and layout's own shapes come first when the slide shows them (§19.3.1.38 showMasterSp).
//!
//! Tables (§21.1.3.13 tbl) come with their cells' effective fill, borders and text (the table
//! style resolved, §20.1.4.2.27 tableStyleId).
//!
//! SmartArt comes as the shapes of its drawing (§21.4.2.6 dgm:relIds, [MS-ODRAWXML] dsp:drawing).
//!
//! Charts come as their drawing when flattened with fonts ([`flatten_with`]).
//!
//! Equations come as Office Math with their linear form, and drawn as charts are.
//!
//! What a flat shape cannot carry is left out: other graphic frames, effects and 3-D
//! (gradients and patterns come with their stops and preset).

use super::{
    chain, clr_map_of, dash_name, effective_body, effective_line, effective_props, level_data,
    make_ctx, show_master_shapes, style_fill, theme_of, Ctx, Frame, Level, RenderOptions,
    TextStyleStack, EMU_PT,
};
use bo_model::slide::{
    Bullet, Fill, ParaProps, Paragraph, Presentation, RunProps, ShapeNode, Spacing, TextBody,
    TextRun,
};

/// A paint of a flat shape.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FlatPaint {
    /// Not painted.
    #[default]
    None,
    /// Solid sRGB colour.
    Solid([u8; 3]),
}

/// A run of text with its effective formatting.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlatRun {
    /// Text; U+2028 for a line break, tab characters kept.
    pub text: String,
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// Underlined.
    pub underline: bool,
    /// Size in hundredths of a point.
    pub size: u32,
    /// Colour.
    pub color: Option<[u8; 3]>,
    /// Latin typeface (theme fonts resolved).
    pub font: Option<String>,
    /// Where a click on the text leads ([`crate::build::ShapeSpec::link`]).
    pub link: Option<String>,
    /// Raised (positive) or lowered in 1/1000 % (§21.1.2.3.9 rPr@baseline).
    pub baseline: i32,
    /// The text is the number of the slide (§21.1.2.2.4 fld@type `slidenum`).
    pub slide_number: bool,
    /// `sngStrike` or `dblStrike` (§21.1.2.3.9 rPr@strike).
    pub strike: Option<String>,
    /// Colour behind the text (§21.1.2.3.4 highlight).
    pub highlight: Option<[u8; 3]>,
    /// `small` or `all` (rPr@cap).
    pub caps: Option<String>,
    /// Space between the characters in hundredths of a point (rPr@spc).
    pub spacing: i32,
    /// The run is an equation, `text` its linear form: the content of the `a14:m`
    /// ([MS-ODRAWXML] 2.6) as XML.
    pub omml: Option<String>,
}

/// The bullet of a paragraph.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlatBullet {
    /// Character (§21.1.2.4.3 buChar).
    pub char: String,
    /// Typeface (§21.1.2.4.6 buFont).
    pub font: Option<String>,
    /// Colour when it is not that of the text (§21.1.2.4.4 buClr).
    pub color: Option<[u8; 3]>,
    /// Size in 1/1000 % of the text (§21.1.2.4.9 buSzPct).
    pub size: Option<i32>,
}

/// A paragraph.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlatParagraph {
    /// Runs.
    pub runs: Vec<FlatRun>,
    /// `l`, `ctr`, `r`, `just`.
    pub align: Option<String>,
    /// Indent level (0–8).
    pub level: u8,
    /// Shows a bullet or number.
    pub bullet: bool,
    /// The mark is a number (§21.1.2.4.1 buAutoNum).
    pub numbered: bool,
    /// Numbering scheme of a numbered paragraph (§20.1.10.61 ST_TextAutonumberScheme).
    pub number_scheme: Option<String>,
    /// First number of its sequence (`startAt`) when it is not 1.
    pub number_start: Option<i32>,
    /// Left margin of the text in EMU (§21.1.2.2.7 pPr@marL).
    pub margin_left: Option<i64>,
    /// First-line indent in EMU from the margin (`indent`), negative for hanging.
    pub indent: Option<i64>,
    /// How a bullet that is a character looks.
    pub bullet_look: Option<FlatBullet>,
    /// Height of the lines (§21.1.2.2.5 lnSpc).
    pub line_spacing: Option<Spacing>,
    /// Space before it (§21.1.2.2.10 spcBef).
    pub space_before: Option<Spacing>,
    /// Space after it (§21.1.2.2.9 spcAft).
    pub space_after: Option<Spacing>,
}

/// A shape as the slide shows it, in EMU of the slide.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlatShape {
    /// Name (§20.1.2.2.8 cNvPr@name).
    pub name: String,
    /// Title and description for people who do not see it (cNvPr@title, @descr).
    pub alt: [String; 2],
    /// The groups around the shape (§19.3.1.22 grpSp), outermost first, by a number of their own
    /// on the slide. The shapes of a group follow each other.
    pub group: Vec<u32>,
    /// What the groups that start with this shape are themselves; their boxes are left out.
    pub group_looks: Vec<crate::build::GroupSpec>,
    /// Where a click leads ([`crate::build::ShapeSpec::link`]).
    pub link: Option<String>,
    /// Preset geometry (§20.1.10.56); `line` for a connector or line.
    pub geometry: String,
    /// Placeholder type of a slide placeholder (`title`, `ctrTitle`, `subTitle`, `body`,
    /// `obj`, …).
    pub placeholder: Option<String>,
    /// Left.
    pub x: i64,
    /// Top.
    pub y: i64,
    /// Width.
    pub cx: i64,
    /// Height.
    pub cy: i64,
    /// Clockwise rotation in 60 000ths of a degree.
    pub rotation: i32,
    /// Mirrored left to right inside its box before the rotation (§20.1.7.6 `flipH`).
    pub flip_h: bool,
    /// Mirrored top to bottom inside its box before the rotation (`flipV`).
    pub flip_v: bool,
    /// Fill.
    pub fill: FlatPaint,
    /// Opacity of a solid, gradient (when all of it has the same) or picture fill in 1/1000 %
    /// (§20.1.2.3.1 alpha, §20.1.8.4 alphaModFix); `None`: opaque.
    pub fill_alpha: Option<i32>,
    /// Picture that fills the shape: bytes and extension, repeated or stretched
    /// (§20.1.8.14 blipFill).
    pub fill_picture: Option<(Vec<u8>, String, bool)>,
    /// Columns of the text and the space between them in EMU (bodyPr@numCol, @spcCol).
    pub columns: Option<(u32, i64)>,
    /// Outline.
    pub line: FlatPaint,
    /// Outline width in EMU.
    pub line_width: i64,
    /// Preset dash of the outline (§20.1.8.48 prstDash); `None`: solid.
    pub dash: Option<String>,
    /// Line end at the start (§20.1.8.38 headEnd).
    pub head: Option<bo_model::slide::LineEnd>,
    /// Line end at the end (§20.1.8.57 tailEnd).
    pub tail: Option<bo_model::slide::LineEnd>,
    /// Outer shadow (§20.1.8.49 outerShdw, the shape's or its style's effect).
    pub shadow: Option<FlatShadow>,
    /// The video or audio clip a picture plays (`picture` is its poster frame).
    pub media: Option<crate::build::MediaSpec>,
    /// `cNvPr@id` of the slide's top-level shape this one comes from (a group's parts share
    /// the group's); `None` for master and layout shapes.
    pub source_id: Option<u32>,
    /// Picture bytes and the part's extension.
    pub picture: Option<(Vec<u8>, String)>,
    /// Text.
    pub paragraphs: Vec<FlatParagraph>,
    /// Text anchor (`t`, `ctr`, `b`).
    pub anchor: Option<String>,
    /// Space around the text left, top, right, bottom in EMU (§21.1.2.1.1 bodyPr@lIns …);
    /// `None` without text.
    pub insets: Option<[i64; 4]>,
    /// The lines are not broken (bodyPr@wrap `none`).
    pub no_wrap: bool,
    /// Parts of the picture cut off left, top, right, bottom in 1/1000 % (§20.1.8.55 srcRect).
    pub crop: [i32; 4],
    /// How text and shape fit each other (§21.1.2.1.1–§21.1.2.1.3); `None`: not said.
    pub autofit: Option<bo_model::slide::Autofit>,
    /// Table content (geometry `table`).
    pub table: Option<FlatTable>,
    /// Gradient fill (`fill` holds its first stop for writers without gradients).
    pub gradient: Option<FlatGradient>,
    /// Pattern fill (`fill` holds its foreground for writers without patterns).
    pub pattern: Option<FlatPattern>,
    /// The outline evaluated at the shape's size, in EMU from its top-left corner: a custom
    /// geometry (§20.1.9.8 custGeom; `geometry` is then `rect`) or a preset with its adjust
    /// values (for writers that do not know the preset).
    pub path: Option<Vec<crate::build::PathSpec>>,
    /// Where the text stands in `path` (§20.1.9.22 rect): left, top, right, bottom in EMU.
    pub text_rect: Option<[i64; 4]>,
    /// Adjust values the shape gives its preset (§20.1.9.5 avLst).
    pub adjust: Vec<(String, i64)>,
    /// A placeholder of the slide with nothing in it: the show leaves it out.
    pub vacant: bool,
    /// What a flat shape cannot describe (a chart), drawn as the slide shows it: commands in
    /// points with the shape's box at the origin (only when flattened with fonts).
    pub drawing: Option<bo_render::PageList>,
    /// The chart in `drawing`, with the colours of the theme its series take in turn.
    pub chart: Option<Box<(bo_model::sheet::Chart, [u32; 6])>>,
}

/// A gradient fill (§20.1.8.33 gradFill) with its colours resolved.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlatGradient {
    /// Stops: position in 1/1000 % and colour, in order.
    pub stops: Vec<(i32, [u8; 3])>,
    /// Linear: angle of the colour change, clockwise in 60 000ths of a degree (§20.1.8.41
    /// lin); `None` for a path gradient (§20.1.8.46 path).
    pub angle: Option<i32>,
    /// Path gradient focus (`fillToRect` left, top in 1/1000 %).
    pub focus: (i32, i32),
}

/// A custom geometry evaluated at `w × h` EMU (§20.1.9.8 custGeom, guides §20.1.9.11),
/// `None` when it cannot be evaluated or draws nothing.
fn custom_path(
    def: &bo_model::slide::CustomGeometry,
    av: &[bo_model::slide::Guide],
    w: i64,
    h: i64,
) -> Option<(Vec<crate::build::PathSpec>, [i64; 4])> {
    use crate::build::{PathSeg, PathSpec};
    use bo_drawingml::geom::{FillMode, Seg};
    #[allow(clippy::cast_precision_loss)]
    let ev = bo_drawingml::geom::eval_custom(def, av, w.max(1) as f64, h.max(1) as f64).ok()?;
    #[allow(clippy::cast_possible_truncation)]
    let r = |v: f64| v.round() as i64;
    let paths: Vec<PathSpec> = ev
        .paths
        .iter()
        .filter(|p| !p.segs.is_empty())
        .map(|p| PathSpec {
            fill: p.fill != FillMode::None,
            stroke: p.stroke,
            segs: p
                .segs
                .iter()
                .map(|s| match *s {
                    Seg::Move(x, y) => PathSeg::Move(r(x), r(y)),
                    Seg::Line(x, y) => PathSeg::Line(r(x), r(y)),
                    Seg::Quad(a, b, x, y) => PathSeg::Quad(r(a), r(b), r(x), r(y)),
                    Seg::Cubic(a, b, c, d, x, y) => {
                        PathSeg::Cubic(r(a), r(b), r(c), r(d), r(x), r(y))
                    }
                    Seg::Close => PathSeg::Close,
                })
                .collect(),
        })
        .collect();
    (!paths.is_empty()).then(|| (paths, ev.text_rect.map(r)))
}

/// The numbers of an `avLst` (§20.1.9.11 gd, `val n`).
fn adjusts(av: &[bo_model::slide::Guide]) -> Vec<(String, i64)> {
    av.iter()
        .filter_map(|g| {
            let n = g.fmla.trim().strip_prefix("val")?.trim().parse().ok()?;
            Some((g.name.clone(), n))
        })
        .collect()
}

/// The clip of a picture: §20.1.3.6 videoFile / §20.1.3.1 audioFile in `nvPr`, its bytes
/// from the [MS-PPTX] §2.3.2 `p14:media` embedding or an internal link. Linked files outside
/// the package are left out.
fn clip(cx: &Ctx<'_>, p: &bo_model::slide::Picture) -> Option<crate::build::MediaSpec> {
    fn walk<'a>(
        e: &'a bo_model::slide::XmlElement,
        out: &mut Vec<&'a bo_model::slide::XmlElement>,
    ) {
        out.push(e);
        for c in e.elements() {
            walk(c, out);
        }
    }
    let mut all = Vec::new();
    for x in &p.nv.nv_extra {
        walk(&x.xml, &mut all);
    }
    let file = all
        .iter()
        .find(|e| matches!(e.name.as_str(), "a:videoFile" | "a:audioFile"))?;
    let rid = |e: &bo_model::slide::XmlElement, local: &str| {
        e.attrs
            .iter()
            .find(|(k, _)| k.rsplit(':').next() == Some(local) && k.contains(':'))
            .map(|(_, v)| v.clone())
    };
    let part = all
        .iter()
        .find(|e| e.local() == "media" && e.name != "a:media")
        .and_then(|e| rid(e, "embed"))
        .and_then(|r| cx.image_part(&r))
        .or_else(|| rid(file, "link").and_then(|r| cx.image_part(&r)))?;
    let data = cx.pres.part_data(&part)?;
    let ext = part.rsplit('.').next()?.to_ascii_lowercase();
    Some(crate::build::MediaSpec {
        data: data.to_vec(),
        ext,
        video: file.name == "a:videoFile",
    })
}

/// An outer shadow (§20.1.8.49 outerShdw) with its colour resolved.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlatShadow {
    /// Offset right in EMU (`dist` along `dir`).
    pub dx: i64,
    /// Offset down in EMU.
    pub dy: i64,
    /// Blur radius in EMU (`blurRad`).
    pub blur: i64,
    /// Colour.
    pub color: [u8; 3],
    /// Opacity, 0–255.
    pub alpha: u8,
}

fn flat_shadow(
    cx: &Ctx<'_>,
    s: &bo_model::slide::OuterShadow,
    ph: Option<bo_drawingml::Rgba>,
) -> FlatShadow {
    #[allow(clippy::cast_precision_loss)]
    let dist = s.dist.unwrap_or(0) as f64;
    let dir = f64::from(s.dir.unwrap_or(0)) / 60_000.0 * std::f64::consts::PI / 180.0;
    let c = s.color.as_ref().map_or([0, 0, 0, 255], |c| {
        let c = cx.color(c, ph);
        [c.0, c.1, c.2, c.3]
    });
    #[allow(clippy::cast_possible_truncation)]
    FlatShadow {
        dx: (dist * dir.cos()).round() as i64,
        dy: (dist * dir.sin()).round() as i64,
        blur: s.blur_rad.unwrap_or(0).max(0),
        color: [c[0], c[1], c[2]],
        alpha: c[3],
    }
}

/// A pattern fill (§20.1.8.47 pattFill) with its colours resolved.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlatPattern {
    /// Preset (§20.1.10.51 ST_PresetPatternVal, e.g. `dkDnDiag`); `pct5` when absent.
    pub preset: String,
    /// Foreground (`fgClr`), black when absent.
    pub fg: [u8; 3],
    /// Background (`bgClr`), white when absent.
    pub bg: [u8; 3],
}

/// A pattern fill resolved, or `None` for any other fill.
fn pattern(cx: &Ctx<'_>, f: Option<&Fill>, ph: Option<bo_drawingml::Rgba>) -> Option<FlatPattern> {
    let Some(Fill::Pattern(p)) = f else {
        return None;
    };
    let rgb = |c: Option<&bo_model::slide::Color>, d: [u8; 3]| {
        c.map_or(d, |c| {
            let c = cx.color(c, ph);
            [c.0, c.1, c.2]
        })
    };
    Some(FlatPattern {
        preset: p.preset.clone().unwrap_or_else(|| "pct5".into()),
        fg: rgb(p.fg.as_ref(), [0; 3]),
        bg: rgb(p.bg.as_ref(), [255; 3]),
    })
}

/// A gradient fill resolved, or `None` for any other fill.
fn gradient(
    cx: &Ctx<'_>,
    f: Option<&Fill>,
    ph: Option<bo_drawingml::Rgba>,
) -> Option<FlatGradient> {
    let Some(Fill::Gradient(g)) = f else {
        return None;
    };
    let mut stops: Vec<(i32, [u8; 3])> = g
        .stops
        .iter()
        .map(|s| {
            let c = cx.color(&s.color, ph);
            (s.pos, [c.0, c.1, c.2])
        })
        .collect();
    stops.sort_by_key(|s| s.0);
    if stops.len() < 2 {
        return None;
    }
    let (angle, focus) = match &g.shade {
        Some(bo_model::slide::GradientShade::Path { fill_to, .. }) => {
            (None, fill_to.map_or((50_000, 50_000), |r| (r[0], r[1])))
        }
        Some(bo_model::slide::GradientShade::Linear { ang, .. }) => (Some(*ang), (0, 0)),
        _ => (Some(5_400_000), (0, 0)),
    };
    Some(FlatGradient {
        stops,
        angle,
        focus,
    })
}

/// A table as it shows (§21.1.3.13 tbl).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlatTable {
    /// Column widths in EMU.
    pub columns: Vec<i64>,
    /// Rows.
    pub rows: Vec<FlatRow>,
}

/// A table row.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlatRow {
    /// Height in EMU.
    pub height: i64,
    /// One cell per grid column.
    pub cells: Vec<FlatCell>,
}

/// A table cell with its effective formatting.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlatCell {
    /// Columns spanned (1 when not merged).
    pub col_span: u32,
    /// Rows spanned.
    pub row_span: u32,
    /// Merged into the cell on the left (`hMerge`).
    pub h_merge: bool,
    /// Merged into the cell above (`vMerge`).
    pub v_merge: bool,
    /// Fill.
    pub fill: FlatPaint,
    /// Borders left, right, top, bottom: colour and width in EMU.
    pub borders: [(FlatPaint, i64); 4],
    /// Margins left, right, top, bottom in EMU.
    pub margins: [i64; 4],
    /// `t`, `ctr`, `b`.
    pub anchor: Option<String>,
    /// Text.
    pub paragraphs: Vec<FlatParagraph>,
}

/// A slide.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlatSlide {
    /// Left out of the show (§19.3.1.38 sld@show).
    pub hidden: bool,
    /// Shapes back to front.
    pub shapes: Vec<FlatShape>,
    /// How many of them, from the back, are the master's and the layout's.
    pub behind: usize,
    /// Its layout ([`FlatDeck::layouts`]).
    pub layout: usize,
    /// The background is the slide's own, not that of its layout or master.
    pub own_background: bool,
    /// Solid background colour (the first stop of a gradient).
    pub background: Option<[u8; 3]>,
    /// Gradient background.
    pub background_gradient: Option<FlatGradient>,
    /// Picture background ([`FlatShape::fill_picture`]).
    pub background_picture: Option<(Vec<u8>, String, bool)>,
    /// Speaker notes, one entry per paragraph.
    pub notes: Vec<String>,
    /// Slide transition (§19.3.1.50), as the slide has it.
    pub transition: Option<bo_model::slide::Transition>,
    /// Main-sequence effects (§19.5 timing), targeting [`FlatShape::source_id`].
    pub animations: Vec<bo_model::slide::Animation>,
}

/// A presentation.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlatDeck {
    /// Slide width in EMU.
    pub width: i64,
    /// Slide height in EMU.
    pub height: i64,
    /// Slides in order.
    pub slides: Vec<FlatSlide>,
    /// The title, subtitle and text placeholders of each layout in use, with a line of every
    /// level: where they are and how they write. None for a layout no slide has.
    pub layouts: Vec<Vec<FlatShape>>,
}

fn rgb(cx: &Ctx<'_>, f: Option<&Fill>, ph: Option<bo_drawingml::Rgba>) -> FlatPaint {
    let c = match f {
        Some(Fill::Solid(c)) => c,
        Some(Fill::Gradient(g)) => match g.stops.first() {
            Some(s) => &s.color,
            None => return FlatPaint::None,
        },
        // A pattern shows mostly its foreground colour.
        Some(Fill::Pattern(p)) => match &p.fg {
            Some(c) => c,
            None => return FlatPaint::None,
        },
        _ => return FlatPaint::None,
    };
    let c = cx.color(c, ph);
    FlatPaint::Solid([c.0, c.1, c.2])
}

/// How much of a fill can be seen in 1/1000 %, when all of it is as transparent.
fn alpha(cx: &Ctx<'_>, f: Option<&Fill>, ph: Option<bo_drawingml::Rgba>) -> Option<i32> {
    let of = |c: &bo_model::slide::Color| {
        let a = f64::from(cx.color(c, ph).3) / 255.0;
        #[allow(clippy::cast_possible_truncation)]
        let v = (a * 100.0).round() as i32 * 1000;
        v
    };
    let v = match f? {
        Fill::Solid(c) => of(c),
        Fill::Gradient(g) => {
            let v = of(&g.stops.first()?.color);
            g.stops.iter().all(|s| of(&s.color) == v).then_some(v)?
        }
        // §20.1.8.4 alphaModFix@amt.
        Fill::Picture(b) => b
            .blip_children
            .iter()
            .find(|e| e.local() == "alphaModFix")?
            .attr("amt")?
            .trim()
            .parse()
            .ok()?,
        _ => return None,
    };
    (0..100_000).contains(&v).then_some(v)
}

/// The picture of a fill.
fn fill_picture(cx: &Ctx<'_>, f: Option<&Fill>) -> Option<(Vec<u8>, String, bool)> {
    let Some(Fill::Picture(b)) = f else {
        return None;
    };
    let part = cx.image_part(b.embed.as_deref()?)?;
    let data = cx.pres.part_data(&part)?.to_vec();
    let ext = part.rsplit('.').next()?.to_ascii_lowercase();
    Some((data, ext, b.tile.is_some()))
}

fn alt_of(nv: &bo_model::slide::NonVisual) -> [String; 2] {
    let title = nv.cnv_attrs.iter().find(|(k, _)| k == "title");
    [
        title.map(|(_, v)| v.clone()).unwrap_or_default(),
        nv.descr.clone().unwrap_or_default(),
    ]
}

/// The box holds one equation and nothing else that shows.
fn only_equation(s: &FlatShape) -> bool {
    let mut runs = s.paragraphs.iter().flat_map(|p| &p.runs);
    runs.next().is_some_and(|r| r.omml.is_some())
        && runs.next().is_none()
        && s.placeholder.is_none()
        && s.fill == FlatPaint::None
        && s.fill_picture.is_none()
        && s.line == FlatPaint::None
}

#[allow(clippy::cast_possible_truncation)]
fn emu(pt: f64) -> i64 {
    (pt * EMU_PT).round() as i64
}

/// Where the click hyperlink among `extra` leads, as [`crate::build::ShapeSpec::link`] says it;
/// other actions (macros, programs, custom shows) have none.
fn link_of(cx: &Ctx<'_>, extra: &[bo_model::slide::Extra]) -> Option<String> {
    let h = &extra.iter().find(|e| e.xml.name == "a:hlinkClick")?.xml;
    let action = h.attr("action").unwrap_or_default();
    if action.starts_with(crate::build::SHOW_JUMP) {
        return Some(action.to_owned());
    }
    let rid = h.attr("r:id").filter(|r| !r.is_empty())?;
    let r = cx.rels.iter().find(|r| r.id == rid)?;
    if r.external {
        return Some(r.target.clone());
    }
    let part = bo_opc::resolve_target(cx.part, &r.target);
    let at = cx
        .pres
        .slides
        .iter()
        .position(|s| s.info.part_name == part)?;
    Some(format!("#{}", at + 1))
}

/// The paragraphs of a text body with their effective formatting.
fn paragraphs(cx: &Ctx<'_>, tb: &TextBody, stack: &TextStyleStack) -> Vec<FlatParagraph> {
    let mut out = Vec::new();
    for p in &tb.paragraphs {
        let ppr = stack.paragraph(p);
        let mut runs: Vec<FlatRun> = Vec::new();
        for r in &p.runs {
            let (props, text) = match r {
                TextRun::Run { props, text } | TextRun::Field { props, text, .. } => {
                    (props, text.clone())
                }
                TextRun::Break { props } => (props, "\u{2028}".to_owned()),
                TextRun::Other(el) if el.local() == "m" => {
                    let mut xml = String::new();
                    for zone in el.elements() {
                        bo_drawingml::dom::write_element(zone, &mut xml);
                    }
                    let Some(nodes) = bo_math::from_omml(&xml) else {
                        continue;
                    };
                    runs.push(FlatRun {
                        text: bo_math::to_linear(&nodes),
                        size: TextStyleStack::run(&ppr, &RunProps::default())
                            .sz
                            .and_then(|s| u32::try_from(s).ok())
                            .unwrap_or(1800),
                        omml: Some(xml),
                        ..FlatRun::default()
                    });
                    continue;
                }
                TextRun::Other(_) => continue,
            };
            let rp = TextStyleStack::run(&ppr, props);
            let color = match rgb(cx, rp.fill.as_ref(), None) {
                FlatPaint::Solid(c) => Some(c),
                FlatPaint::None => None,
            };
            let run = FlatRun {
                text,
                bold: rp.b == Some(true),
                italic: rp.i == Some(true),
                underline: rp.u.as_deref().is_some_and(|u| u != "none"),
                size: rp.sz.and_then(|s| u32::try_from(s).ok()).unwrap_or(1800),
                color,
                font: rp.latin.as_ref().map(|f| {
                    bo_drawingml::theme::resolve_typeface(cx.theme, &f.typeface).to_owned()
                }),
                link: link_of(cx, &props.extra),
                baseline: rp.baseline.unwrap_or(0),
                slide_number: matches!(
                    r,
                    TextRun::Field { kind: Some(k), .. } if k == "slidenum"
                ),
                strike: rp.strike.clone().filter(|s| s != "noStrike"),
                highlight: rp.highlight.as_ref().map(|c| {
                    let c = cx.color(c, None);
                    [c.0, c.1, c.2]
                }),
                caps: rp.cap.clone().filter(|c| c != "none"),
                spacing: rp.spc.unwrap_or(0),
                omml: None,
            };
            match runs.last_mut() {
                Some(last)
                    if FlatRun {
                        text: String::new(),
                        ..last.clone()
                    } == FlatRun {
                        text: String::new(),
                        ..run.clone()
                    } =>
                {
                    last.text.push_str(&run.text);
                }
                _ => runs.push(run),
            }
        }
        out.push(FlatParagraph {
            runs,
            align: ppr.algn.clone(),
            level: ppr.lvl.unwrap_or(0),
            bullet: matches!(
                ppr.bullet,
                Some(Bullet::Char(_) | Bullet::AutoNum { .. } | Bullet::Blip(_))
            ),
            numbered: matches!(ppr.bullet, Some(Bullet::AutoNum { .. })),
            number_scheme: match &ppr.bullet {
                Some(Bullet::AutoNum { scheme, .. }) => Some(scheme.clone()),
                _ => None,
            },
            number_start: match &ppr.bullet {
                Some(Bullet::AutoNum { start_at, .. }) => start_at.filter(|n| *n != 1),
                _ => None,
            },
            margin_left: ppr.mar_l,
            indent: ppr.indent,
            bullet_look: match &ppr.bullet {
                Some(Bullet::Char(c)) => Some(FlatBullet {
                    char: c.clone(),
                    font: ppr.bu_font.as_ref().and_then(Option::as_ref).map(|f| {
                        bo_drawingml::theme::resolve_typeface(cx.theme, &f.typeface).to_owned()
                    }),
                    color: ppr.bu_clr.as_ref().and_then(Option::as_ref).map(|c| {
                        let c = cx.color(c, None);
                        [c.0, c.1, c.2]
                    }),
                    size: match ppr.bu_sz {
                        Some(Some(Spacing::Percent(p))) => Some(p),
                        _ => None,
                    },
                }),
                _ => None,
            },
            line_spacing: ppr.ln_spc,
            space_before: ppr.spc_bef,
            space_after: ppr.spc_aft,
        });
    }
    out
}

/// The box `(x, y, w, h)` (points, frame space) of a shape on the slide: its centre mapped
/// through the frame (groups), its size scaled by the groups.
/// A shape's rotation and flips on the slide (§20.1.7.6 xfrm `rot`, `flipH`, `flipV`, flips
/// applied first): its own, turned and mirrored by the frames around it (a rotated or
/// flipped group, a rotated SmartArt frame). Inside a turned or mirrored frame the result is
/// a rotation with at most a horizontal flip.
fn orient(frame: &Frame, x: &bo_model::slide::Xfrm) -> (i32, bool, bool) {
    let (fh, fv) = (x.flip_h.unwrap_or(false), x.flip_v.unwrap_or(false));
    let rot = x.rot.unwrap_or(0);
    let [a, b, c, d, ..] = frame.aff.0;
    let (sx, sy) = ((a * a + b * b).sqrt(), (c * c + d * d).sqrt());
    if sx <= 0.0 || sy <= 0.0 {
        return (rot.rem_euclid(21_600_000), fh, fv);
    }
    // The frame's linear part without its scale.
    let (a, b, c, d) = (a / sx, b / sx, c / sy, d / sy);
    if (a - 1.0).abs() < 1e-9 && b.abs() < 1e-9 && c.abs() < 1e-9 && (d - 1.0).abs() < 1e-9 {
        return (rot.rem_euclid(21_600_000), fh, fv);
    }
    // M = frame · R(rot) · S(fh, fv), as columns (m0, m1) / (m2, m3).
    let t = f64::from(rot) / 60_000.0 * std::f64::consts::PI / 180.0;
    let (sn, cs) = t.sin_cos();
    let (fx, fy) = (if fh { -1.0 } else { 1.0 }, if fv { -1.0 } else { 1.0 });
    let (r0, r1, r2, r3) = (cs * fx, sn * fx, -sn * fy, cs * fy);
    let (m0, m1) = (a * r0 + c * r1, b * r0 + d * r1);
    let (m2, m3) = (a * r2 + c * r3, b * r2 + d * r3);
    // det < 0: M = R(θ) · S(−1, 1), whose first column is −(cos θ, sin θ).
    let flipped = m0 * m3 - m1 * m2 < 0.0;
    let theta = if flipped {
        (-m1).atan2(-m0)
    } else {
        m1.atan2(m0)
    };
    #[allow(clippy::cast_possible_truncation)]
    let deg = (theta.to_degrees() * 60_000.0).round() as i32;
    (deg.rem_euclid(21_600_000), flipped, false)
}

fn place(frame: &Frame, r: (f64, f64, f64, f64)) -> (i64, i64, i64, i64) {
    let (mx, my) = frame.aff.apply(r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
    (
        emu(mx - r.2 / 2.0),
        emu(my - r.3 / 2.0),
        emu(r.2).max(0),
        emu(r.3).max(0),
    )
}

/// Whether a choice of an `mc:AlternateContent` is a chart of [MS-ODRAWXML] (`cx`).
fn newer_chart(el: &bo_model::slide::XmlElement) -> bool {
    el.elements().filter(|c| c.local() == "Choice").any(|c| {
        c.elements().any(|e| {
            e.elements()
                .find(|g| g.local() == "graphic")
                .and_then(|g| g.elements().find(|d| d.local() == "graphicData"))
                .and_then(|d| d.attr("uri"))
                == Some(bo_xlsx::chartex::CX_NS)
        })
    })
}

fn node(
    cx: &Ctx<'_>,
    n: &ShapeNode,
    frame: Frame,
    depth: usize,
    fonts: &mut Option<&mut bo_text::FontManager>,
    out: &mut Vec<FlatShape>,
) {
    if depth > 32 {
        return;
    }
    match n {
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
            let style = ch.iter().find_map(|s| s.style.as_ref());
            let (sfill, fph) = style_fill(cx, style);
            let fill = props.fill.clone().or(sfill);
            let (line, lph) = effective_line(cx, props.line.as_ref(), style);
            let stack = TextStyleStack::new(cx.pres, cx.level, &ch);
            let paras = s
                .text
                .as_ref()
                .map(|tb| paragraphs(cx, tb, &stack))
                .unwrap_or_default();
            let placeholder =
                s.nv.placeholder
                    .as_ref()
                    .map(|p| p.kind.clone().unwrap_or_else(|| "obj".to_owned()));
            let empty = paras
                .iter()
                .all(|p| p.runs.iter().all(|r| r.text.trim().is_empty()));
            let grad = gradient(cx, fill.as_ref(), fph);
            let patt = pattern(cx, fill.as_ref(), fph);
            let picture = fill_picture(cx, fill.as_ref());
            let see = alpha(cx, fill.as_ref(), fph);
            let fill = rgb(cx, fill.as_ref(), fph);
            let stroke = line
                .as_ref()
                .map_or(FlatPaint::None, |l| rgb(cx, l.fill.as_ref(), lph));
            // An empty placeholder shows nothing in a slide show.
            if placeholder.is_some()
                && empty
                && fill == FlatPaint::None
                && picture.is_none()
                && stroke == FlatPaint::None
            {
                let feet = matches!(
                    placeholder.as_deref(),
                    Some("dt" | "ftr" | "sldNum" | "hdr")
                );
                if matches!(cx.level, Level::Slide(_)) && !feet {
                    let (x0, y0, w, h) = place(&frame, r);
                    out.push(FlatShape {
                        name: s.nv.name.clone(),
                        geometry: "rect".into(),
                        placeholder,
                        vacant: true,
                        x: x0,
                        y: y0,
                        cx: w,
                        cy: h,
                        rotation: orient(&frame, &x).0,
                        ..FlatShape::default()
                    });
                }
                return;
            }
            let geometry = match &props.geometry {
                Some(bo_model::slide::Geometry::Preset { name, .. }) => name.clone(),
                _ => "rect".to_owned(),
            };
            let (px, py, pw, ph) = place(&frame, r);
            let body = effective_body(&ch);
            let outline = match &props.geometry {
                Some(bo_model::slide::Geometry::Custom(def)) => custom_path(def, &[], pw, ph),
                Some(bo_model::slide::Geometry::Preset { name, av }) if name != "rect" => {
                    bo_drawingml::presets::preset(name)
                        .and_then(|def| custom_path(&def, av, pw, ph))
                }
                _ => None,
            };
            let (path, text_rect) = outline.unzip();
            let adjust = match &props.geometry {
                Some(bo_model::slide::Geometry::Preset { av, .. }) => adjusts(av),
                _ => Vec::new(),
            };
            let mut shape = FlatShape {
                name: s.nv.name.clone(),
                alt: alt_of(&s.nv),
                fill_alpha: see,
                fill_picture: picture,
                columns: body
                    .num_col
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|n| *n > 1 && !empty)
                    .map(|n| (n, body.spc_col.unwrap_or(0))),
                media: None,
                source_id: None,
                group: Vec::new(),
                group_looks: Vec::new(),
                link: link_of(cx, &s.nv.cnv_extra),
                shadow: super::shadow_of(cx, props.effects.as_ref(), style)
                    .map(|sh| flat_shadow(cx, &sh, fph)),
                geometry,
                placeholder,
                x: px,
                y: py,
                cx: pw,
                cy: ph,
                rotation: orient(&frame, &x).0,
                flip_h: orient(&frame, &x).1,
                flip_v: orient(&frame, &x).2,
                fill,
                line: stroke,
                line_width: line.as_ref().and_then(|l| l.w).unwrap_or(9525),
                dash: line.as_ref().and_then(dash_name),
                head: line
                    .as_ref()
                    .and_then(|l| l.head.clone())
                    .filter(|e| e.kind.as_deref().is_some_and(|k| k != "none")),
                tail: line
                    .as_ref()
                    .and_then(|l| l.tail.clone())
                    .filter(|e| e.kind.as_deref().is_some_and(|k| k != "none")),
                picture: None,
                paragraphs: if empty { Vec::new() } else { paras },
                insets: (!empty).then(|| {
                    let of = |v: Option<i64>, d: i64| v.unwrap_or(d);
                    [
                        of(body.l_ins, 91_440),
                        of(body.t_ins, 45_720),
                        of(body.r_ins, 91_440),
                        of(body.b_ins, 45_720),
                    ]
                }),
                no_wrap: !empty && body.wrap.as_deref() == Some("none"),
                crop: [0; 4],
                autofit: body.autofit,
                anchor: body.anchor,
                table: None,
                gradient: grad,
                pattern: patt,
                path,
                text_rect,
                adjust,
                vacant: false,
                drawing: None,
                chart: None,
            };
            if let Some(fonts) = fonts.as_deref_mut().filter(|_| only_equation(&shape)) {
                // Drawn as a chart is, for programs that do not show equations.
                let mut alone = s.clone();
                #[allow(clippy::cast_possible_truncation)]
                let of = |v: f64| (v * EMU_PT).round() as i64;
                alone.props.xfrm = Some(bo_model::slide::Xfrm {
                    off: Some((0, 0)),
                    ext: Some((of(r.2), of(r.3))),
                    ..bo_model::slide::Xfrm::default()
                });
                let mut commands = Vec::new();
                super::draw_node(
                    cx,
                    &ShapeNode::Shape(alone),
                    Frame::root(),
                    fonts,
                    &mut std::collections::BTreeMap::new(),
                    &mut commands,
                );
                #[allow(clippy::cast_possible_truncation)]
                let (width, height) = (r.2 as f32, r.3 as f32);
                shape.drawing = Some(bo_render::PageList {
                    width,
                    height,
                    commands,
                });
            }
            out.push(shape);
        }
        ShapeNode::Connector(c) => {
            let Some(x) = c.props.xfrm.clone() else {
                return;
            };
            let Some(r) = frame.rect(&x) else {
                return;
            };
            let (line, lph) = effective_line(cx, c.props.line.as_ref(), c.style.as_ref());
            let stroke = line
                .as_ref()
                .map_or(FlatPaint::None, |l| rgb(cx, l.fill.as_ref(), lph));
            let (px, py, pw, ph) = place(&frame, r);
            // A bent or curved connector (§20.1.10.56 bentConnector2–5, curvedConnector2–5)
            // keeps its route as a path; a straight one is a line.
            let outline = match &c.props.geometry {
                Some(bo_model::slide::Geometry::Preset { name, av })
                    if name != "line" && name != "straightConnector1" =>
                {
                    bo_drawingml::presets::preset(name)
                        .and_then(|def| custom_path(&def, av, pw, ph))
                }
                Some(bo_model::slide::Geometry::Custom(def)) => custom_path(def, &[], pw, ph),
                _ => None,
            };
            let path = outline.map(|o| o.0);
            let (preset, adjust) = match &c.props.geometry {
                Some(bo_model::slide::Geometry::Preset { name, av }) if path.is_some() => {
                    (name.as_str(), adjusts(av))
                }
                _ => ("rect", Vec::new()),
            };
            out.push(FlatShape {
                name: c.nv.name.clone(),
                alt: alt_of(&c.nv),
                link: link_of(cx, &c.nv.cnv_extra),
                geometry: if path.is_some() { preset } else { "line" }.into(),
                path,
                adjust,
                x: px,
                y: py,
                cx: pw,
                cy: ph,
                rotation: orient(&frame, &x).0,
                flip_h: orient(&frame, &x).1,
                flip_v: orient(&frame, &x).2,
                line: stroke,
                line_width: line.as_ref().and_then(|l| l.w).unwrap_or(9525),
                dash: line.as_ref().and_then(dash_name),
                head: line
                    .as_ref()
                    .and_then(|l| l.head.clone())
                    .filter(|e| e.kind.as_deref().is_some_and(|k| k != "none")),
                tail: line
                    .as_ref()
                    .and_then(|l| l.tail.clone())
                    .filter(|e| e.kind.as_deref().is_some_and(|k| k != "none")),
                ..FlatShape::default()
            });
        }
        ShapeNode::Picture(p) => {
            let Some(x) = p.props.xfrm.clone() else {
                return;
            };
            let Some(r) = frame.rect(&x) else {
                return;
            };
            let Some(part) = p.blip.embed.as_deref().and_then(|id| cx.image_part(id)) else {
                return;
            };
            let Some(data) = cx.pres.part_data(&part) else {
                return;
            };
            let ext = part
                .rsplit('.')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let (line, lph) = effective_line(cx, p.props.line.as_ref(), p.style.as_ref());
            let (px, py, pw, ph) = place(&frame, r);
            out.push(FlatShape {
                name: p.nv.name.clone(),
                alt: alt_of(&p.nv),
                link: link_of(cx, &p.nv.cnv_extra),
                geometry: "rect".into(),
                x: px,
                y: py,
                cx: pw,
                cy: ph,
                rotation: orient(&frame, &x).0,
                flip_h: orient(&frame, &x).1,
                flip_v: orient(&frame, &x).2,
                line: line
                    .as_ref()
                    .map_or(FlatPaint::None, |l| rgb(cx, l.fill.as_ref(), lph)),
                line_width: line.as_ref().and_then(|l| l.w).unwrap_or(9525),
                dash: line.as_ref().and_then(dash_name),
                head: line
                    .as_ref()
                    .and_then(|l| l.head.clone())
                    .filter(|e| e.kind.as_deref().is_some_and(|k| k != "none")),
                tail: line
                    .as_ref()
                    .and_then(|l| l.tail.clone())
                    .filter(|e| e.kind.as_deref().is_some_and(|k| k != "none")),
                picture: Some((data.to_vec(), ext)),
                crop: p.blip.src_rect.unwrap_or_default(),
                media: clip(cx, p),
                ..FlatShape::default()
            });
        }
        // Content older readers cannot draw (ink §19.3.1.14, 3-D models, slide zooms, equations):
        // the shapes that stand for it (ECMA-376 Part 3 §10.2.3 Fallback). A newer chart's
        // stand-in only says that it cannot be shown.
        ShapeNode::Other(el) if el.local() == "AlternateContent" && !newer_chart(el) => {
            let fallback = el.elements().find(|c| c.local() == "Fallback");
            for e in fallback
                .into_iter()
                .flat_map(bo_model::slide::XmlElement::elements)
            {
                node(cx, &crate::parse_node(e), frame, depth + 1, fonts, out);
            }
        }
        ShapeNode::Group(g) => {
            let Some(x) = g.props.xfrm.as_ref() else {
                for c in &g.children {
                    node(cx, c, frame, depth + 1, fonts, out);
                }
                return;
            };
            let Some(r) = frame.rect(x) else {
                return;
            };
            let (chx, chy) = x.ch_off.unwrap_or(x.off.unwrap_or((0, 0)));
            let (chw, chh) = x.ch_ext.unwrap_or(x.ext.unwrap_or((0, 0)));
            #[allow(clippy::cast_precision_loss)]
            let sx = if chw > 0 {
                r.2 / (chw as f64 / EMU_PT)
            } else {
                1.0
            };
            #[allow(clippy::cast_precision_loss)]
            let sy = if chh > 0 {
                r.3 / (chh as f64 / EMU_PT)
            } else {
                1.0
            };
            #[allow(clippy::cast_precision_loss)]
            let inner = Frame {
                aff: frame
                    .aff
                    .then(super::Aff::translate(r.0, r.1))
                    .then(super::Aff::rot_flip(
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
            let first = out.len();
            for c in &g.children {
                node(cx, c, inner, depth + 1, fonts, out);
            }
            // Two groups of one level never start at the same shape.
            let id = u32::try_from(first).unwrap_or(u32::MAX);
            // A click on the group is one on each of its shapes without a link of its own.
            let link = link_of(cx, &g.nv.cnv_extra);
            for s in &mut out[first..] {
                s.group.insert(0, id);
                s.link = s.link.take().or_else(|| link.clone());
            }
            if let Some(s) = out.get_mut(first) {
                s.group_looks.push(crate::build::GroupSpec {
                    number: id,
                    name: g.nv.name.clone(),
                    alt: alt_of(&g.nv),
                    frame: None,
                });
            }
        }
        ShapeNode::Frame(f) => {
            let Some(r) = frame.rect(&f.xfrm) else {
                return;
            };
            let t = match &f.content {
                bo_model::slide::GraphicContent::Table(t) => t,
                // SmartArt (§21.4.2.6 dgm:relIds): the shapes of its drawing part ([MS-ODRAWXML]
                // dsp:drawing) or of its laid-out data, placed inside the frame as drawn.
                bo_model::slide::GraphicContent::Other(gd)
                    if f.uri == crate::diagram::URI_DIAGRAM =>
                {
                    let ext = f.xfrm.ext.unwrap_or((0, 0));
                    let shapes = super::diagram_fallback(cx, gd)
                        .or_else(|| super::diagram_from_data(cx, gd, ext))
                        .unwrap_or_default();
                    // The drawing turns with the frame (§20.1.7.6 xfrm rot).
                    let inner = Frame {
                        aff: frame.shape_aff(&f.xfrm, r),
                        off: (0.0, 0.0),
                        ch: (0.0, 0.0),
                        scale: (1.0, 1.0),
                    };
                    for n in &shapes {
                        node(cx, n, inner, depth + 1, fonts, out);
                    }
                    return;
                }
                // A chart (§21.2.2.27 chart reference, cached values) as the slide draws it.
                bo_model::slide::GraphicContent::Other(gd)
                    if f.uri == bo_drawingml::chart::URI_CHART
                        || f.uri == bo_xlsx::chartex::CX_NS =>
                {
                    let Some(fonts) = fonts.as_deref_mut() else {
                        return;
                    };
                    let Some(chart) = bo_drawingml::chart::chart_rel_id(gd)
                        .and_then(|rid| cx.image_part(rid))
                        .and_then(|part| super::chart_of(cx.pres, &part))
                    else {
                        return;
                    };
                    let mut commands = Vec::new();
                    super::draw_chart_frame(cx, &chart, r.2, r.3, None, fonts, &mut commands);
                    let (px, py, pw, ph) = place(&frame, r);
                    let accents = std::array::from_fn(|i| {
                        let accent = bo_model::slide::Color::scheme(&format!("accent{}", i + 1));
                        let c = cx.color(&accent, None);
                        u32::from_be_bytes([0, c.0, c.1, c.2])
                    });
                    #[allow(clippy::cast_possible_truncation)]
                    out.push(FlatShape {
                        name: f.nv.name.clone(),
                        alt: alt_of(&f.nv),
                        link: link_of(cx, &f.nv.cnv_extra),
                        chart: Some(Box::new((chart, accents))),
                        geometry: "rect".into(),
                        x: px,
                        y: py,
                        cx: pw,
                        cy: ph,
                        rotation: orient(&frame, &f.xfrm).0,
                        flip_h: orient(&frame, &f.xfrm).1,
                        flip_v: orient(&frame, &f.xfrm).2,
                        drawing: Some(bo_render::PageList {
                            width: r.2 as f32,
                            height: r.3 as f32,
                            commands,
                        }),
                        ..FlatShape::default()
                    });
                    return;
                }
                bo_model::slide::GraphicContent::Other(gd) => {
                    let first = out.len();
                    for n in stand_ins(f, gd) {
                        node(cx, &n, frame, depth + 1, fonts, out);
                    }
                    // Its texts and link are those of the frame when the picture has none.
                    if let [s] = &mut out[first..] {
                        s.name.clone_from(&f.nv.name);
                        if s.alt.iter().all(String::is_empty) {
                            s.alt = alt_of(&f.nv);
                        }
                        s.link = s.link.take().or_else(|| link_of(cx, &f.nv.cnv_extra));
                    }
                    return;
                }
            };
            let (px, py, pw, ph) = place(&frame, r);
            out.push(FlatShape {
                name: f.nv.name.clone(),
                alt: alt_of(&f.nv),
                link: link_of(cx, &f.nv.cnv_extra),
                geometry: "table".into(),
                x: px,
                y: py,
                cx: pw,
                cy: ph,
                table: Some(table(cx, t)),
                ..FlatShape::default()
            });
        }
        ShapeNode::Other(_) => {}
    }
}

/// What stands for a frame other readers cannot draw, where the frame is: the picture of an
/// embedded object (§19.3.2.4 oleObj), the fallback of a zoom or a 3D model (ECMA-376 Part 3,
/// §10.2.3) with its jump, or else the images of the zoom ([MS-PPTX] §2.8.3.1).
fn stand_ins(
    f: &bo_model::slide::GraphicFrame,
    gd: &bo_model::slide::XmlElement,
) -> Vec<ShapeNode> {
    if f.uri == crate::ole::URI_OLE {
        let pic = crate::ole::ole_picture(gd).map(crate::parse_node);
        return pic
            .into_iter()
            .map(|mut n| {
                if let ShapeNode::Picture(p) = &mut n {
                    p.props.xfrm = Some(f.xfrm.clone());
                }
                n
            })
            .collect();
    }
    let zoom = crate::zoom::is_zoom(f);
    if !zoom && !crate::model3d::is_model3d(f) {
        return Vec::new();
    }
    let fallback: Vec<ShapeNode> = f
        .alt
        .as_deref()
        .map(|alt| crate::zoom::write_alternate(f, alt, alt))
        .iter()
        .flat_map(|a| a.elements().filter(|c| c.local() == "Fallback"))
        .flat_map(bo_model::slide::XmlElement::elements)
        .map(crate::parse_node)
        .collect();
    if !fallback.is_empty() || !zoom {
        return fallback;
    }
    let (dx, dy) = f.xfrm.off.unwrap_or((0, 0));
    let mut images = crate::zoom::object_pictures(f);
    for n in &mut images {
        if let ShapeNode::Picture(p) = n {
            if let Some(x) = &mut p.props.xfrm {
                let (px, py) = x.off.unwrap_or((0, 0));
                x.off = Some((px + dx, py + dy));
            }
        }
    }
    images
}

/// A table's cells with the table style applied as [`super::draw_table`] does.
fn table(cx: &Ctx<'_>, t: &bo_model::slide::Table) -> FlatTable {
    let (flags, style_id) = crate::table_style::table_props(t.props.as_ref());
    let style = style_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .map(|id| crate::table_style::resolve(cx.pres, cx.theme, id));
    let stack = super::table_text_stack(cx.pres, cx.level);
    let (nr, nc) = (t.rows.len(), t.grid.len());
    let border = |l: Option<&bo_model::slide::Line>| match l {
        Some(l) => (rgb(cx, l.fill.as_ref(), None), l.w.unwrap_or(12_700)),
        None => (FlatPaint::None, 0),
    };
    FlatTable {
        columns: t.grid.iter().map(|c| c.w).collect(),
        rows: t
            .rows
            .iter()
            .enumerate()
            .map(|(ri, row)| FlatRow {
                height: row.h,
                cells: row
                    .cells
                    .iter()
                    .enumerate()
                    .take(nc)
                    .map(|(ci, cell)| {
                        let mut props = cell.props.clone().unwrap_or_default();
                        let mut text_style = (None, None, None);
                        if let Some(st) = &style {
                            let (fill, color, bold, italic, [l, r, tp, b]) =
                                crate::table_style::cell_style(st, flags, ri, ci, nr, nc);
                            if props.fill.is_none() {
                                props.fill = fill;
                            }
                            props.ln_l = props.ln_l.or(l);
                            props.ln_r = props.ln_r.or(r);
                            props.ln_t = props.ln_t.or(tp);
                            props.ln_b = props.ln_b.or(b);
                            text_style = (color, bold, italic);
                        }
                        let paragraphs = cell
                            .text
                            .as_ref()
                            .map(|tb| {
                                let tb = if text_style == (None, None, None) {
                                    tb.clone()
                                } else {
                                    super::styled_text(tb, &text_style)
                                };
                                paragraphs(cx, &tb, &stack)
                            })
                            .unwrap_or_default();
                        let empty = paragraphs
                            .iter()
                            .all(|p| p.runs.iter().all(|r| r.text.is_empty()));
                        FlatCell {
                            col_span: cell.grid_span.unwrap_or(1).max(1),
                            row_span: cell.row_span.unwrap_or(1).max(1),
                            h_merge: cell.h_merge == Some(true),
                            v_merge: cell.v_merge == Some(true),
                            fill: rgb(cx, props.fill.as_ref(), None),
                            borders: [
                                border(props.ln_l.as_ref()),
                                border(props.ln_r.as_ref()),
                                border(props.ln_t.as_ref()),
                                border(props.ln_b.as_ref()),
                            ],
                            // §21.1.3.17 tcPr margin defaults 0.1" / 0.05".
                            margins: [
                                props.mar_l.unwrap_or(91_440),
                                props.mar_r.unwrap_or(91_440),
                                props.mar_t.unwrap_or(45_720),
                                props.mar_b.unwrap_or(45_720),
                            ],
                            anchor: props.anchor.clone(),
                            paragraphs: if empty { Vec::new() } else { paragraphs },
                        }
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// Slide `index` flattened (see the module documentation).
#[must_use]
pub fn flatten_slide(pres: &Presentation, index: usize) -> Option<FlatSlide> {
    flatten_slide_with(pres, index, None)
}

/// Slide `index` flattened, its charts drawn with `fonts` ([`FlatShape::drawing`]).
#[must_use]
pub fn flatten_slide_with(
    pres: &Presentation,
    index: usize,
    mut fonts: Option<&mut bo_text::FontManager>,
) -> Option<FlatSlide> {
    let slide = pres.slides.get(index)?;
    let opts = RenderOptions::default();
    let layout = pres.layouts.get(slide.layout);
    let master = layout.map(|l| l.master);
    let (show_layout, show_master) = show_master_shapes(pres, slide);
    let mut levels = Vec::new();
    if let (true, Some(m)) = (show_master, master) {
        levels.push(Level::Master(m));
    }
    if show_layout && layout.is_some() {
        levels.push(Level::Layout(slide.layout));
    }
    levels.push(Level::Slide(index));
    let mut out = FlatSlide {
        layout: slide.layout,
        hidden: slide.show == Some(false),
        transition: slide.transition.clone(),
        animations: slide
            .timing
            .as_ref()
            .map(|t| t.animations.clone())
            .unwrap_or_default(),
        ..FlatSlide::default()
    };
    // Background: the nearest level that defines one (§19.3.1.1 bg).
    let mut bg_levels = vec![Level::Slide(index), Level::Layout(slide.layout)];
    if let Some(m) = master {
        bg_levels.push(Level::Master(m));
    }
    for lv in bg_levels {
        let Some((data, rels, part)) = level_data(pres, lv) else {
            continue;
        };
        let Some(bg) = &data.background else {
            continue;
        };
        let cx = make_ctx(pres, Level::Slide(index), rels, part, index, &opts);
        let (fill, ph) = match bg {
            bo_model::slide::Background::Props { fill, .. } => (Some(fill.clone()), None),
            bo_model::slide::Background::Ref { idx, color } => {
                let ph = color
                    .as_ref()
                    .map(|c| bo_drawingml::color::resolve(c, &cx.colors(None)));
                let i = *idx as usize;
                let f = theme_of(pres, Level::Slide(index)).and_then(|t| {
                    if i >= 1001 {
                        t.formats.bg_fill_styles.get(i - 1001).cloned()
                    } else if i >= 1 {
                        t.formats.fill_styles.get(i - 1).cloned()
                    } else {
                        None
                    }
                });
                (f, ph)
            }
        };
        if let FlatPaint::Solid(c) = rgb(&cx, fill.as_ref(), ph) {
            out.background = Some(c);
        }
        out.background_gradient = gradient(&cx, fill.as_ref(), ph);
        out.background_picture = fill_picture(&cx, fill.as_ref());
        out.own_background = matches!(lv, Level::Slide(_));
        break;
    }
    for lv in levels {
        let Some((data, rels, part)) = level_data(pres, lv) else {
            continue;
        };
        let mut cx = make_ctx(pres, lv, rels, part, index, &opts);
        // Master and layout shapes take the slide's colour mapping.
        cx.clr_map = clr_map_of(pres, Level::Slide(index));
        let is_slide = matches!(lv, Level::Slide(_));
        if is_slide {
            out.behind = out.shapes.len();
        }
        for n in &data.shapes {
            if !is_slide && super::is_placeholder(n) {
                continue;
            }
            let first = out.shapes.len();
            node(&cx, n, Frame::root(), 0, &mut fonts, &mut out.shapes);
            if is_slide {
                let id = n.nv().map(|v| v.id).or_else(|| {
                    crate::ink::node_content_part(n)
                        .and_then(crate::ink::content_part_nv)
                        .map(|(id, _)| id)
                });
                for s in &mut out.shapes[first..] {
                    s.source_id = id;
                }
            }
        }
    }
    if let Some(notes) = &slide.notes {
        out.notes = notes
            .text()
            .lines()
            .map(str::to_owned)
            .filter(|l| !l.trim().is_empty())
            .collect();
    }
    Some(out)
}

/// The placeholders of every layout in use ([`FlatDeck::layouts`]).
fn layouts(pres: &Presentation) -> Vec<Vec<FlatShape>> {
    let opts = RenderOptions::default();
    let mut out = vec![Vec::new(); pres.layouts.len()];
    for (i, list) in out.iter_mut().enumerate() {
        let Some(user) = pres.slides.iter().position(|s| s.layout == i) else {
            continue;
        };
        let Some((data, rels, part)) = level_data(pres, Level::Layout(i)) else {
            continue;
        };
        let mut cx = make_ctx(pres, Level::Layout(i), rels, part, user, &opts);
        cx.clr_map = clr_map_of(pres, Level::Slide(user));
        for n in &data.shapes {
            let ShapeNode::Shape(s) = n else { continue };
            let Some(ph) = &s.nv.placeholder else {
                continue;
            };
            let levels: u8 = match ph.kind.as_deref().unwrap_or("obj") {
                "title" | "ctrTitle" => 1,
                "subTitle" | "body" | "obj" => 5,
                _ => continue,
            };
            let mut s = s.clone();
            let old = s.text.take();
            let sample = |lvl: u8| {
                (old.iter().flat_map(|t| &t.paragraphs))
                    .find(|p| p.props.as_ref().and_then(|p| p.lvl).unwrap_or(0) == lvl)
                    .map(Paragraph::text)
                    .filter(|t| !t.trim().is_empty())
                    .unwrap_or_else(|| (lvl + 1).to_string())
            };
            let paragraphs = (0..levels)
                .map(|lvl| Paragraph {
                    props: Some(ParaProps {
                        lvl: Some(lvl),
                        ..ParaProps::default()
                    }),
                    runs: vec![TextRun::Run {
                        props: RunProps::default(),
                        text: sample(lvl),
                    }],
                    end_props: None,
                })
                .collect();
            s.text = Some(TextBody {
                body_pr: old.as_ref().map(|t| t.body_pr.clone()).unwrap_or_default(),
                list_style: old.as_ref().and_then(|t| t.list_style.clone()),
                paragraphs,
            });
            node(&cx, &ShapeNode::Shape(s), Frame::root(), 0, &mut None, list);
        }
    }
    out
}

/// Every slide flattened.
#[must_use]
pub fn flatten(pres: &Presentation) -> FlatDeck {
    FlatDeck {
        width: pres.slide_size.cx,
        height: pres.slide_size.cy,
        slides: (0..pres.slides.len())
            .filter_map(|i| flatten_slide(pres, i))
            .collect(),
        layouts: layouts(pres),
    }
}

/// The deck flattened with its charts drawn ([`FlatShape::drawing`]).
#[must_use]
pub fn flatten_with(pres: &Presentation, fonts: &mut bo_text::FontManager) -> FlatDeck {
    FlatDeck {
        width: pres.slide_size.cx,
        height: pres.slide_size.cy,
        slides: (0..pres.slides.len())
            .filter_map(|i| flatten_slide_with(pres, i, Some(&mut *fonts)))
            .collect(),
        layouts: layouts(pres),
    }
}
