//! Text body layout for slides: line breaking, bullets, spacing, columns,
//! vertical anchoring and autofit (ECMA-376 Part 1, §21.1.2).
//!
//! Output commands are in the text box's local coordinate system (points,
//! origin at the shape's top-left corner); the caller applies the shape transform.

use crate::inherit::TextStyleStack;
use bo_drawingml::color::{resolve, ColorContext};
use bo_drawingml::theme::resolve_typeface;
use bo_model::slide::{
    Autofit, BodyProps, Bullet, Fill, Line as LineProps, ParaProps, RunProps, Spacing, TextBody,
    TextRun, Theme,
};
use bo_render::{Command, Glyph, PathSeg, Rgba};
use bo_text::{FaceId, FontManager};
use std::sync::Arc;

mod effects;

const EMU_PT: f64 = 12_700.0;

/// Inputs shared by every text body of a slide.
#[derive(Clone)]
pub(crate) struct TextEnv<'a> {
    pub theme: Option<&'a Theme>,
    pub colors: ColorContext<'a>,
    /// 1-based slide number for `slidenum` fields; 0 on a master page, where the field
    /// shows its placeholder `‹#›`.
    pub slide_number: usize,
    /// Name of the part holding the text (hyperlink targets are relative to it).
    pub part: &'a str,
    /// Relationships of that part.
    pub rels: &'a [bo_model::slide::Rel],
    /// Keys ([`link_key`]) of the hyperlinks followed in the running show.
    pub followed: &'a [String],
    /// The letters stand upright below each other ([`stacks`]); set by [`arrange`].
    pub stacked: bool,
    /// Letters of East Asia stand upright in lines running down ([`east`]); set by [`arrange`].
    pub east: bool,
    /// The text is bent or turned as a whole, and so is its reflection: none for each line.
    pub whole: bool,
    /// Text of a drawing in a document ([`bo_model::slide::Presentation::document`]).
    pub document: bool,
}

/// What a hyperlink element points at, as one string: the relationship target (a
/// URL, or the name of the linked part) when it has one, else its `action` URI.
/// Links with the same key become "followed" together (§20.1.6.2 folHlink).
pub fn link_key(
    part: &str,
    rels: &[bo_model::slide::Rel],
    h: &bo_model::slide::XmlElement,
) -> String {
    let rid = h.attr("r:id").unwrap_or_default();
    if let Some(r) = rels.iter().find(|r| !rid.is_empty() && r.id == rid) {
        return if r.external {
            r.target.clone()
        } else {
            bo_opc::resolve_target(part, &r.target)
        };
    }
    h.attr("action").unwrap_or_default().to_owned()
}

/// How the text of a hyperlink is painted.
enum LinkPaint {
    /// In the text colour ([MS-ODRAWXML] `a14:hlinkClr val="tx"`), underlined.
    Text,
    /// In this colour, underlined.
    Color(Rgba),
}

/// Colour of a run that is a hyperlink (ECMA-376 Part 1, §21.1.2.3.5 hlinkClick in rPr, or
/// §21.1.2.3.7 hlinkMouseOver alone, which looks the same: measured): the theme's `hlink` colour, `folHlink` once the link was
/// followed in the show (§20.1.6.2 clrScheme). `None`: the run is not a link.
fn link_color(props: &RunProps, env: &TextEnv<'_>) -> Option<LinkPaint> {
    let leads = |h: &bo_model::slide::XmlElement| {
        let action = h.attr("action").unwrap_or_default();
        let none = action.is_empty() || action.eq_ignore_ascii_case("ppaction://noaction");
        !none || h.attr("r:id").is_some_and(|r| !r.is_empty())
    };
    let link = |name: &str| {
        let x = props.extra.iter().find(|e| e.xml.name == name)?;
        leads(&x.xml).then_some(&x.xml)
    };
    let h = link("a:hlinkClick").or_else(|| link("a:hlinkMouseOver"))?;
    let keep_text = h
        .elements()
        .filter(|e| e.local() == "extLst")
        .flat_map(bo_model::slide::XmlElement::elements)
        .flat_map(bo_model::slide::XmlElement::elements)
        .any(|e| e.local() == "hlinkClr" && e.attr("val") == Some("tx"));
    if keep_text {
        return Some(LinkPaint::Text);
    }
    let key = link_key(env.part, env.rels, h);
    let name = if env.followed.contains(&key) {
        "folHlink"
    } else {
        "hlink"
    };
    Some(LinkPaint::Color(to_rgba(resolve(
        &bo_model::slide::Color::scheme(name),
        &env.colors,
    ))))
}

/// [`style_for`] of a run, with the hyperlink colour and underline of a link.
fn run_style(
    own: &RunProps,
    rp: &RunProps,
    scale: f64,
    env: &TextEnv<'_>,
    fonts: &mut FontManager,
) -> Option<Style> {
    let mut st = style_for(rp, scale, env, fonts)?;
    if let Some(color) = link_color(own, env) {
        st.underline = true;
        if let LinkPaint::Color(c) = color {
            st.color = c;
            // The link colour replaces gradient / pattern fills of the run too.
            st.fx = None;
        }
    }
    Some(st)
}

#[derive(Clone)]
struct Style {
    face: FaceId,
    size: f64,
    color: Rgba,
    underline: bool,
    strike: bool,
    baseline: f64,
    /// §21.1.2.3.4 highlight.
    highlight: Option<Rgba>,
    /// Gradient / pattern / picture fill or outline of the glyphs (WordArt, CORE-SHAPE-002).
    fx: Option<Arc<RunFx>>,
    /// Shadow, glow and reflection (§20.1.8.26 effectLst of the run).
    effects: Option<Arc<effects::RunEffects>>,
    /// Bold asked of a family without a bold face (`rPr@b` on Calibri Light, Gabriola…):
    /// drawn emboldened on narrower advances, see [`SYNTH_BOLD_ADVANCE`].
    synth_bold: bool,
    /// Factor for the advances of `face` where it stands in for a font of another width
    /// ([`FontManager::stand_in_width`]).
    stand_in: f64,
    /// Space after each character, points (§21.1.2.3.9 rPr@spc, distributed lines).
    track: f64,
    /// Pair kerning: from the size of §21.1.2.3.9 rPr@kern up.
    kern: bool,
    /// Upright letters below each other ([`Cell`]).
    stacked: bool,
    /// Upright letters of East Asia in lines running down.
    east: bool,
    /// Text of a drawing in a document.
    document: bool,
}

/// Advance factor of simulated bold. Black-box measurement of the reference presentation
/// app (2026-11-16, ten-glyph runs at 20 and 60 pt): Calibri Light `n` 31.125 → 30.625 pt,
/// `W` 52.875 → 51.875, `a` 28.25 → 27.75; Gabriola `n` 25.75 → 25.25, `W` 42.625 → 41.75
/// (0.980–0.984 of the regular advance; families with a bold face use its own widths).
const SYNTH_BOLD_ADVANCE: f64 = 0.982;

/// Horizontal smear of simulated bold, in ems (stems measured 4.4 → 7 px at 75 px per em).
const SYNTH_BOLD_SMEAR: f64 = 0.032;

impl Style {
    /// Advance factor of this style's glyphs drawn with `face`.
    fn adv(&self, face: FaceId) -> f64 {
        if self.synth_bold {
            SYNTH_BOLD_ADVANCE
        } else if face == self.face {
            self.stand_in
        } else {
            1.0
        }
    }
}

/// Text fill and outline beyond a plain colour (§21.1.2.3.9 rPr: `a:ln`, `a:gradFill`,
/// `a:pattFill`, `a:blipFill`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RunFx {
    /// Non-solid fill of the glyphs (`None`: the run colour, already on the path).
    pub fill: Option<Fill>,
    /// Glyph outline (`a:ln` with a visible fill).
    pub line: Option<LineProps>,
}

/// A run drawn as glyph outlines (a `Command::Path` at `index` of the output) whose fill
/// or outline the caller paints ([`RunFx`]).
#[derive(Debug, Clone)]
pub(crate) struct TextFx {
    /// Index of the placeholder path in the output commands.
    pub index: usize,
    /// What to paint.
    pub fx: Arc<RunFx>,
    /// A copy that does not count for the box a gradient runs across.
    pub copy: bool,
}

/// The [`RunFx`] of run properties, if the run needs more than a glyph colour.
fn run_fx(rp: &RunProps) -> Option<Arc<RunFx>> {
    let fill = match &rp.fill {
        Some(f @ (Fill::Gradient(_) | Fill::Pattern(_) | Fill::Picture(_))) => Some(f.clone()),
        _ => None,
    };
    let line = rp
        .line
        .as_ref()
        .filter(|l| l.fill.as_ref().is_some_and(|f| !matches!(f, Fill::None)))
        .cloned();
    (fill.is_some() || line.is_some()).then(|| Arc::new(RunFx { fill, line }))
}

/// Outline of positioned glyphs as one path (points, y down): run origin (`x`, `y`),
/// glyph offsets as in [`Command::Glyphs`].
pub(crate) fn glyph_path(
    fonts: &FontManager,
    face: FaceId,
    size: f64,
    (x, y): (f64, f64),
    glyphs: &[Glyph],
) -> Vec<PathSeg> {
    use bo_text::PathCmd;
    let upem = f64::from(fonts.info(face).units_per_em.max(1));
    let k = size / upem;
    let mut segs = Vec::new();
    for g in glyphs {
        let (ox, oy) = (x + f64::from(g.1), y + f64::from(g.2));
        let p = |px: f32, py: f32| {
            (
                (ox + f64::from(px) * k) as f32,
                (oy - f64::from(py) * k) as f32,
            )
        };
        for c in fonts.outline(face, g.0) {
            segs.push(match c {
                PathCmd::MoveTo(a, b) => {
                    let (a, b) = p(a, b);
                    PathSeg::M(a, b)
                }
                PathCmd::LineTo(a, b) => {
                    let (a, b) = p(a, b);
                    PathSeg::L(a, b)
                }
                PathCmd::QuadTo(a, b, c2, d) => {
                    let (a, b) = p(a, b);
                    let (c2, d) = p(c2, d);
                    PathSeg::Q(a, b, c2, d)
                }
                PathCmd::CubicTo(a, b, c2, d, e, f) => {
                    let (a, b) = p(a, b);
                    let (c2, d) = p(c2, d);
                    let (e, f) = p(e, f);
                    PathSeg::C(a, b, c2, d, e, f)
                }
                PathCmd::Close => PathSeg::Z,
            });
        }
    }
    segs
}

#[derive(Clone)]
struct Piece {
    text: String,
    style: Style,
    width: f64,
    /// Trailing whitespace width (not counted at line end).
    trailing: f64,
    /// Source range in the paragraph's editing text (characters; breaks count 1).
    src: (usize, usize),
    /// An equation (`a14:m`, [MS-ODRAWXML]) laid out by `bo-layout` instead of text.
    math: Option<std::sync::Arc<bo_layout::EquationGlyphs>>,
    /// Picture part of a picture bullet (§21.1.2.4.2 buBlip) drawn instead of text.
    blip: Option<String>,
}

struct Line {
    pieces: Vec<Piece>,
    width: f64,
    descent: f64,
    /// What the text takes below the baseline when this is its last line.
    foot: f64,
    height: f64,
    indent: f64,
    bullet: Option<Piece>,
    bullet_x: f64,
    align: String,
    avail: f64,
    space_before: f64,
    /// Largest text size: what a percentage of paragraph spacing is of (measured).
    size: f64,
    /// Ended by a line break (§21.1.2.2.1 br).
    forced: bool,
}

fn to_rgba(c: bo_drawingml::Rgba) -> Rgba {
    let [r, g, b, a] = c.to_u8();
    Rgba(r, g, b, a)
}

fn run_color(rp: &RunProps, env: &TextEnv<'_>) -> Rgba {
    match &rp.fill {
        Some(Fill::Solid(c)) => to_rgba(resolve(c, &env.colors)),
        Some(Fill::Gradient(g)) => g.stops.first().map_or(Rgba(0, 0, 0, 255), |s| {
            to_rgba(resolve(&s.color, &env.colors))
        }),
        Some(Fill::None) => Rgba(0, 0, 0, 0),
        _ => to_rgba(resolve(&bo_model::slide::Color::scheme("tx1"), &env.colors)),
    }
}

/// The DrawingML run properties of the first run of an Office Math zone that has some, without
/// its typeface: the letters come from the math font whatever it names.
fn zone_props(e: &bo_model::slide::XmlElement) -> Option<RunProps> {
    e.elements().find_map(|c| {
        if e.local() == "r" && c.name == "a:rPr" {
            let mut p = bo_drawingml::text::parse_rpr(c);
            p.latin = None;
            // Italics are the math style of each run (§22.1.2.111 sty).
            p.i = None;
            Some(p)
        } else {
            zone_props(c)
        }
    })
}

fn style_for(
    rp: &RunProps,
    scale: f64,
    env: &TextEnv<'_>,
    fonts: &mut FontManager,
) -> Option<Style> {
    let typeface = rp.latin.as_ref().map_or("+mn-lt", |f| f.typeface.as_str());
    let family = resolve_typeface(env.theme, typeface);
    let family = match family {
        // A document without a theme (measured: its diagrams are in this font).
        f if env.document && (f.is_empty() || f.starts_with('+')) => "Arial",
        "" => "Calibri",
        f => f,
    };
    let bold = rp.b.unwrap_or(false);
    let italic = rp.i.unwrap_or(false);
    let face = fonts.resolve(family, bold, italic)?;
    let synth_bold = bold && !fonts.info(face).bold;
    let base = f64::from(rp.sz.unwrap_or(1800)) / 100.0;
    // Autofit text (§21.1.2.1.3 fontScale) takes whole points, halves up: 18 pt at 92.5,
    // 90 and 85 % is 17, 16 and 15 pt (measured, 33 sizes).
    let base = if scale < 1.0 {
        (base * scale + 0.5 + 1e-6).floor()
    } else {
        base * scale
    };
    let baseline = f64::from(rp.baseline.unwrap_or(0)) / 100_000.0;
    // §21.1.2.3.9: super/subscript text is drawn smaller.
    let size = if baseline == 0.0 {
        base
    } else {
        base * 2.0 / 3.0
    };
    // Kerned from this size up; without the attribute, and at 0, not at all. Raised and
    // lowered text counts at its full size, autofit text at the size it is drawn in
    // (measured, layout round 18: 11 limits at 9 sizes, 99 raised, 208 shrunk words).
    let kern = rp
        .attrs
        .iter()
        .find(|(k, _)| k == "kern")
        .and_then(|(_, v)| v.parse::<f64>().ok())
        .is_some_and(|k| k > 0.0 && base * 100.0 + 1e-6 >= k);
    Some(Style {
        face,
        size: size.max(1.0),
        color: run_color(rp, env),
        underline: rp.u.as_deref().is_some_and(|u| u != "none"),
        strike: rp.strike.as_deref().is_some_and(|s| s != "noStrike"),
        baseline: baseline * base,
        fx: run_fx(rp),
        highlight: rp
            .highlight
            .as_ref()
            .map(|c| to_rgba(resolve(c, &env.colors))),
        effects: effects::of(rp, scale, env).map(Arc::new),
        synth_bold,
        stand_in: f64::from(fonts.stand_in_width(family, face, bold)),
        track: f64::from(rp.spc.unwrap_or(0)) / 100.0 * scale,
        kern,
        stacked: env.stacked,
        east: env.east,
        document: env.document,
    })
}

fn apply_caps(rp: &RunProps, s: &str) -> String {
    match rp.cap.as_deref() {
        Some("all" | "small") => s.to_uppercase(),
        _ => s.to_owned(),
    }
}

/// Ascent and descent of the font of `st` (points): the Windows metrics
/// (`OS/2.usWinAscent` / `usWinDescent`, as GDI does), measured with Calibri 24 / 54 pt; the
/// `hhea` values of the same font (0.75 / 0.25 em) put the baseline 0.2 em too high. Fonts
/// that set USE_TYPO_METRICS keep their typographic values.
fn metrics(fonts: &FontManager, st: &Style) -> (f64, f64) {
    face_metrics(fonts, st.face, st.size)
}

fn face_metrics(fonts: &FontManager, face: FaceId, size: f64) -> (f64, f64) {
    let info = fonts.info(face);
    let upem = f64::from(info.units_per_em.max(1));
    let (asc, desc) = if info.use_typo_metrics || info.win_ascent == 0 {
        (f64::from(info.ascender), -f64::from(info.descender))
    } else {
        (f64::from(info.win_ascent), f64::from(info.win_descent))
    };
    (asc / upem * size, (desc / upem * size).max(0.0))
}

/// Height above and below the baseline of a line of `st` text in single spacing, together
/// 1.2 × the size in every font, shared in the proportion of its [`metrics`].
///
/// Measured on the reference app's own pages (layout round 18): 181 boxes in 26 fonts, 50 to
/// 300 % and exact spacing, mixed sizes and fonts, reduced spacing; all but four (Gabriola,
/// Cambria Math) within 0.13 pt. Drawings of a document have the line of the font itself
/// (measured, layout round 20).
fn single_line(fonts: &FontManager, st: &Style) -> (f64, f64) {
    let (asc, desc) = metrics(fonts, st);
    if st.stacked {
        // A column as wide as a letter is high ([`STACK_PITCH`]), the letters in its middle.
        let extra = (asc + desc) * (STACK_PITCH - 1.0) / 2.0;
        return (asc + extra, desc + extra);
    }
    if st.document {
        // The external leading stands above the text, on the first line too (measured: Times New
        // Roman and Arial have one, Calibri has none).
        let info = fonts.info(st.face);
        let k = st.size / f64::from(info.units_per_em.max(1));
        let (asc, desc, leading) = info.line_metrics();
        return (f64::from(asc + leading) * k, f64::from(desc) * k);
    }
    let k = st.size * 1.2 / (asc + desc).max(1e-6);
    (asc * k, desc * k)
}

fn measure(fonts: &mut FontManager, st: &Style, text: &str) -> f64 {
    let mut w = 0.0;
    for (range, face) in fonts.itemize(st.face, text) {
        w += shaped(fonts, st, face, &text[range])
            .iter()
            .map(|(_, a)| a)
            .sum::<f64>();
    }
    if st.track != 0.0 {
        w += st.track * clusters(fonts, st, text) as f64;
    }
    w
}

/// `text` in glyphs. Slides have no ligatures: the reference app draws the "ti" of a title as two
/// letters where the font would join them (measured), and there is no setting for it.
///
/// Each glyph comes with its advance in points and the kerning after it. The reference app
/// rounds the width of every character to 1/576 inch (1/8 pt) and adds kerning to that; all
/// 762 line ends of 168 boxes in six fonts from 10.5 to 24 pt follow from it (measured, layout
/// round 18), 13 of them do not from the exact widths. A font with the older `kern` table is
/// kerned by it alone (measured in 13 fonts, layout round 19): that of Calibri Light has "kê"
/// but not "kế", which its `GPOS` table kerns.
fn glyph_advances(
    fonts: &mut FontManager,
    st: &Style,
    face: FaceId,
    text: &str,
) -> Vec<(bo_text::ShapedGlyph, f64, f64)> {
    const NO_LIGATURES: [([u8; 4], u32); 2] = [(*b"liga", 0), (*b"clig", 0)];
    let k = st.size / f64::from(fonts.info(face).units_per_em.max(1)) * st.adv(face);
    let step = |units: i32| {
        let width = f64::from(units) * k;
        if st.document {
            width
        } else {
            (width * 8.0 + 0.5).floor() / 8.0
        }
    };
    let plain = fonts.shape_features(face, text, false, &NO_LIGATURES);
    let table = (st.kern && bo_text::is_simple_script(text))
        .then(|| fonts.table_kerning(face, &plain))
        .flatten();
    if let Some(kerning) = table {
        return plain
            .iter()
            .zip(kerning)
            .map(|(g, kern)| (*g, step(g.x_advance), f64::from(kern) * k))
            .collect();
    }
    if st.kern {
        let kerned = fonts.shape_features(face, text, true, &NO_LIGATURES);
        if kerned.len() == plain.len() {
            return kerned
                .iter()
                .zip(plain.iter())
                .map(|(g, p)| {
                    let kern = f64::from(g.x_advance - p.x_advance) * k;
                    (*g, step(p.x_advance), kern)
                })
                .collect();
        }
    }
    plain.iter().map(|g| (*g, step(g.x_advance), 0.0)).collect()
}

/// The glyphs of `text` with their advances along the line ([`glyph_advances`], [`Cell`]).
fn shaped(
    fonts: &mut FontManager,
    st: &Style,
    face: FaceId,
    text: &str,
) -> Vec<(bo_text::ShapedGlyph, f64)> {
    if !st.stacked {
        let mut last = None;
        return glyph_advances(fonts, st, face, text)
            .into_iter()
            .map(|(g, advance, kern)| {
                let first = last.replace(g.cluster) != Some(g.cluster);
                let c = text
                    .get(g.cluster as usize..)
                    .and_then(|t| t.chars().next());
                if st.east && c.is_some_and(stands) {
                    // An upright letter takes its height down the line, not its width.
                    let length = upright(fonts, face, g.glyph_id, st.size).0;
                    return (g, if first { length } else { 0.0 });
                }
                (g, advance + kern)
            })
            .collect();
    }
    let mut out = Vec::new();
    for cell in cells(fonts, st, face, text) {
        let mut length = cell.length;
        for (g, _) in cell.glyphs {
            out.push((g, std::mem::take(&mut length)));
        }
    }
    out
}

/// Height of the cell of a stacked letter, and width of its column, against the ascent and
/// descent of the font together. §20.1.10.83 ST_TextVerticalType wordArtVert, measured on the
/// reference app's own pages (layout round 18, 1,096 letters in 65 boxes, six fonts, 10 to
/// 28 pt): the letter stands on its descent at the foot of the cell.
const STACK_PITCH: f64 = 7.0 / 6.0;

/// A letter (with its marks) of stacked text (`wordArtVert`).
struct Cell {
    /// Glyphs with their places from the left edge of the letter.
    glyphs: Vec<(bo_text::ShapedGlyph, f64)>,
    /// Its own width.
    width: f64,
    /// Space it takes along the line.
    length: f64,
    /// Byte offset of its first character.
    at: usize,
    /// Drawn upright; otherwise it lies on its side as in turned text.
    upright: bool,
}

/// Characters lying on their side in stacked text (measured): brackets, the ellipsis, arrows,
/// the long vowel mark; Arabic letters join along the line.
fn lies(c: char) -> bool {
    matches!(
        c,
        '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '…' | 'ー'
            | '\u{0600}'..='\u{06FF}'
            | '\u{2190}'..='\u{21FF}'
            | '\u{3008}'..='\u{3011}'
            | '\u{3014}'..='\u{301B}'
            | '（' | '）' | '［' | '］' | '｛' | '｝'
    )
}

fn cells(fonts: &mut FontManager, st: &Style, face: FaceId, text: &str) -> Vec<Cell> {
    let (asc, desc) = face_metrics(fonts, face, st.size);
    let pitch = (asc + desc) * STACK_PITCH;
    let mut out: Vec<Cell> = Vec::new();
    let mut last = None;
    for (g, advance, kern) in glyph_advances(fonts, st, face, text) {
        let at = g.cluster as usize;
        if last != Some(at) {
            last = Some(at);
            let c = text.get(at..).and_then(|t| t.chars().next());
            let upright = !c.is_some_and(lies);
            out.push(Cell {
                glyphs: Vec::new(),
                width: 0.0,
                length: if upright { pitch } else { 0.0 },
                at,
                upright,
            });
        }
        if let Some(cell) = out.last_mut() {
            cell.glyphs.push((g, cell.width));
            cell.width += advance;
            cell.length += kern + if cell.upright { 0.0 } else { advance };
        }
    }
    // Right-to-left letters run down in reading order, too (measured).
    out.sort_by_key(|c| c.at);
    out
}

/// Characters of `text` as shaped (a letter and its marks count once): what
/// [`Style::track`] is added to.
fn clusters(fonts: &mut FontManager, st: &Style, text: &str) -> usize {
    let mut n = 0;
    for (range, face) in fonts.itemize(st.face, text) {
        let mut last = None;
        for (g, _) in shaped(fonts, st, face, &text[range]) {
            if last != Some(g.cluster) {
                n += 1;
                last = Some(g.cluster);
            }
        }
    }
    n
}

/// Tab stops of a paragraph (§21.1.2.2.14 tabLst, §21.1.2.2.7 pPr@defTabSz), points from
/// the left edge of the text.
struct TabStops {
    /// Position and alignment, by position.
    own: Vec<(f64, TabAlign)>,
    /// Distance of the default stops.
    every: f64,
}

/// §21.1.10.61 ST_TextTabAlignType.
#[derive(Clone, Copy, PartialEq)]
enum TabAlign {
    Left,
    Center,
    Right,
    Decimal,
}

impl TabStops {
    fn of(ppr: &ParaProps) -> TabStops {
        let mut own: Vec<(f64, TabAlign)> = ppr
            .tabs
            .iter()
            .flatten()
            .filter_map(|t| {
                let align = match t.algn.as_deref() {
                    Some("ctr") => TabAlign::Center,
                    Some("r") => TabAlign::Right,
                    Some("dec") => TabAlign::Decimal,
                    _ => TabAlign::Left,
                };
                Some((t.pos? as f64 / EMU_PT, align))
            })
            .collect();
        // A hanging first line reaches the text of the paragraph with a tab.
        let mar_l = ppr.mar_l.unwrap_or(0) as f64 / EMU_PT;
        if ppr.indent.unwrap_or(0) < 0 && !own.iter().any(|(p, _)| (p - mar_l).abs() < 0.01) {
            own.push((mar_l, TabAlign::Left));
        }
        own.sort_by(|a, b| a.0.total_cmp(&b.0));
        TabStops {
            own,
            every: (ppr.def_tab_sz.unwrap_or(914_400) as f64 / EMU_PT).max(1.0),
        }
    }

    /// The first stop right of `x`.
    fn after(&self, x: f64) -> (f64, TabAlign) {
        let own = self.own.iter().find(|(p, _)| *p > x + 0.01);
        own.copied().unwrap_or_else(|| {
            let n = ((x + 0.01) / self.every).floor() + 1.0;
            (n * self.every, TabAlign::Left)
        })
    }
}

/// The line being filled: its pieces, and the last tab, whose width follows the text
/// after it until the next one.
#[derive(Default)]
struct Filling {
    pieces: Vec<Piece>,
    width: f64,
    tab: Option<OpenTab>,
}

struct OpenTab {
    piece: usize,
    /// Free space up to the stop.
    room: f64,
    align: TabAlign,
    /// Width of the text after the tab.
    text: f64,
    /// Width up to the decimal sign, once met.
    whole: Option<f64>,
}

impl Filling {
    fn push(&mut self, mut p: Piece, start: f64, stops: &TabStops, fonts: &mut FontManager) {
        if p.text == "\t" {
            let x = start + self.width;
            let (stop, align) = stops.after(x);
            p.width = if align == TabAlign::Left {
                stop - x
            } else {
                0.0
            };
            p.trailing = 0.0;
            self.tab = (align != TabAlign::Left).then_some(OpenTab {
                piece: self.pieces.len(),
                room: stop - x,
                align,
                text: 0.0,
                whole: None,
            });
        }
        self.width += p.width;
        if let Some(t) = self.tab.as_mut().filter(|t| t.piece < self.pieces.len()) {
            if t.align == TabAlign::Decimal && t.whole.is_none() {
                if let Some(i) = decimal_sign(&p.text) {
                    t.whole = Some(t.text + measure(fonts, &p.style, &p.text[..i]));
                }
            }
            t.text += p.width;
            let before = match t.align {
                TabAlign::Left => 0.0,
                TabAlign::Center => (t.text - p.trailing) / 2.0,
                TabAlign::Right => t.text - p.trailing,
                TabAlign::Decimal => t.whole.unwrap_or(t.text - p.trailing),
            };
            let w = (t.room - before).max(0.0);
            if let Some(tab) = self.pieces.get_mut(t.piece) {
                self.width += w - tab.width;
                tab.width = w;
            }
        }
        self.pieces.push(p);
    }

    /// Width of the line once `word` is on it (trailing spaces and a tab at its end hang).
    fn width_with(&self, word: &[Piece]) -> f64 {
        let text: f64 = word
            .iter()
            .map(|p| if p.text == "\t" { 0.0 } else { p.width })
            .sum::<f64>()
            - word
                .last()
                .filter(|p| p.text != "\t")
                .map_or(0.0, |p| p.trailing);
        // The free space an aligned tab still gives up.
        let slack = self.tab.as_ref().map_or(0.0, |t| {
            let now = self.pieces.get(t.piece).map_or(0.0, |p| p.width);
            match t.align {
                TabAlign::Right => now.min(text),
                TabAlign::Center => now.min(text / 2.0),
                TabAlign::Decimal if t.whole.is_none() => now.min(text),
                _ => 0.0,
            }
        });
        self.width + text - slack
    }

    /// The pieces of the finished line; an aligned tab with no text after it reaches its stop.
    fn take(&mut self) -> Vec<Piece> {
        if let Some(t) = &self.tab {
            if t.piece + 1 == self.pieces.len() {
                if let Some(p) = self.pieces.last_mut() {
                    p.width = t.room;
                }
            }
        }
        self.tab = None;
        self.width = 0.0;
        std::mem::take(&mut self.pieces)
    }
}

/// Where the decimal sign of a number stands: the last `.` or `,` with a digit after it.
fn decimal_sign(text: &str) -> Option<usize> {
    let mut found = None;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if matches!(c, '.' | ',') && chars.peek().is_some_and(|(_, n)| n.is_ascii_digit()) {
            found = Some(i);
        }
    }
    found
}

/// Widen a line to `avail` (§21.1.10.59 ST_TextAlignType `just`, `dist`): at its spaces, or
/// between all its characters. Text before a tab keeps its place.
fn stretch(line: &mut Line, distribute: bool, fonts: &mut FontManager) {
    let extra = line.avail - line.width;
    let from = line
        .pieces
        .iter()
        .rposition(|p| p.text == "\t")
        .map_or(0, |i| i + 1);
    let Some((last, pieces)) = line.pieces.get_mut(from..).and_then(<[_]>::split_last_mut) else {
        return;
    };
    if extra <= 0.0 || last.math.is_some() || pieces.iter().any(|p| p.math.is_some()) {
        return;
    }
    if distribute {
        let end = last.text.trim_end().to_owned();
        let count = |p: &Piece, fonts: &mut FontManager| clusters(fonts, &p.style, &p.text);
        let inner: usize = pieces.iter().map(|p| count(p, fonts)).sum();
        let tail = clusters(fonts, &last.style, &end);
        let gaps = (inner + tail).saturating_sub(1);
        if gaps == 0 {
            return;
        }
        let add = extra / gaps as f64;
        for p in pieces {
            p.width += add * count(p, fonts) as f64;
            p.style.track += add;
        }
        last.width += add * count(last, fonts) as f64;
        last.style.track += add;
    } else {
        let gaps = pieces.iter().filter(|p| p.trailing > 0.0).count();
        if gaps == 0 {
            return;
        }
        let add = extra / gaps as f64;
        for p in pieces.iter_mut().filter(|p| p.trailing > 0.0) {
            p.width += add;
            p.trailing += add;
        }
    }
    line.width = line.avail;
}

fn spacing(s: Option<Spacing>, size: f64) -> f64 {
    match s {
        Some(Spacing::Percent(p)) => f64::from(p) / 100_000.0 * size * 1.2,
        Some(Spacing::Points(p)) => f64::from(p) / 100.0,
        None => 0.0,
    }
}

/// The one letter of a symbol font (§21.1.2.4.6 buFont) in `text`, in the private-use range
/// U+F020-U+F0FF where such a font has its glyphs; `None` for any other font.
fn symbol_letter(font: &str, text: &str) -> Option<char> {
    let mut chars = text.chars();
    let (c, None) = (chars.next()?, chars.next()) else {
        return None;
    };
    let font = font.to_ascii_lowercase();
    if font != "symbol" && !font.starts_with("wingdings") {
        return None;
    }
    match u32::from(c) {
        0xF020..=0xF0FF => Some(c),
        u @ 0x20..=0xFF => char::from_u32(u + 0xF000),
        _ => None,
    }
}

/// A bullet written with a letter of a symbol font, as the Unicode character it looks like:
/// for when the font is not there, as the letter itself means nothing.
// A table in the order of the fonts.
#[allow(clippy::match_same_arms)]
fn symbol_bullet(font: &str, text: &str) -> Option<&'static str> {
    let code = u32::from(symbol_letter(font, text)?) - 0xF000;
    Some(match (font.to_ascii_lowercase().as_str(), code) {
        ("wingdings", 0x6C) => "\u{25CF}",        // disc
        ("wingdings", 0x6E) => "\u{25A0}",        // square
        ("wingdings", 0x6F..=0x72) => "\u{25A1}", // hollow squares
        ("wingdings", 0x75 | 0x76) => "\u{25C6}", // diamonds
        ("wingdings", 0xA7) => "\u{25AA}",        // small square
        ("wingdings", 0xA8) => "\u{25CB}",        // ring
        ("wingdings", 0xAB) => "\u{2605}",        // star
        ("wingdings", 0xD8) => "\u{25BA}",        // arrowhead
        ("wingdings", 0xE0 | 0xE8) => "\u{2192}", // arrow
        ("wingdings", 0xFC) => "\u{2713}",        // check mark
        ("wingdings 2", 0x50) => "\u{2713}",
        ("wingdings 2", 0x51..=0x54 | 0xA3..=0xAA) => "\u{25A1}", // boxes
        ("wingdings 2", 0x95 | 0x96) => "\u{2022}",
        ("wingdings 2", 0x97 | 0x98) => "\u{25CF}",
        ("wingdings 2", 0x99..=0x9E) => "\u{25CB}",
        ("wingdings 2", 0x9F | 0xA0) => "\u{25AA}",
        ("wingdings 2", 0xA1 | 0xA2) => "\u{25A0}",
        ("wingdings 2", 0xAB..=0xAE | 0xB4..=0xB7) => "\u{25C6}",
        // Filled and hollow triangles; the small ones look the same at the size of a bullet.
        ("wingdings 3", 0x70 | 0x7E | 0x81) => "\u{25B2}",
        ("wingdings 3", 0x71 | 0x80 | 0x82) => "\u{25BC}",
        ("wingdings 3", 0x74 | 0x7C | 0x83) => "\u{25C4}",
        ("wingdings 3", 0x75 | 0x7D | 0x84) => "\u{25BA}",
        ("wingdings 2" | "wingdings 3", _) | ("symbol", 0xB7) => "\u{2022}",
        _ => return None,
    })
}

/// §21.1.2.4.1 buAutoNum schemes (common subset).
pub fn auto_number(scheme: &str, n: i32) -> String {
    fn roman(mut n: i32) -> String {
        const T: [(i32, &str); 13] = [
            (1000, "m"),
            (900, "cm"),
            (500, "d"),
            (400, "cd"),
            (100, "c"),
            (90, "xc"),
            (50, "l"),
            (40, "xl"),
            (10, "x"),
            (9, "ix"),
            (5, "v"),
            (4, "iv"),
            (1, "i"),
        ];
        let mut s = String::new();
        for (v, r) in T {
            while n >= v {
                s.push_str(r);
                n -= v;
            }
        }
        s
    }
    fn alpha(n: i32) -> String {
        let mut n = n.max(1) - 1;
        let mut s = String::new();
        loop {
            s.insert(0, char::from(b'a' + (n % 26) as u8));
            n = n / 26 - 1;
            if n < 0 {
                break;
            }
        }
        s
    }
    // Digits in a circle exist up to 20.
    if let (true, Ok(k @ 1..=20)) = (scheme.starts_with("circleNum"), u32::try_from(n)) {
        return char::from_u32(0x245F + k).map_or_else(String::new, String::from);
    }
    let (body, rest) = if let Some(r) = scheme.strip_prefix("arabic") {
        (n.to_string(), r)
    } else if let Some(r) = scheme.strip_prefix("romanUc") {
        (roman(n).to_uppercase(), r)
    } else if let Some(r) = scheme.strip_prefix("romanLc") {
        (roman(n), r)
    } else if let Some(r) = scheme.strip_prefix("alphaUc") {
        (alpha(n).to_uppercase(), r)
    } else if let Some(r) = scheme.strip_prefix("alphaLc") {
        (alpha(n), r)
    } else {
        (n.to_string(), "Period")
    };
    match rest {
        "Period" => format!("{body}."),
        "ParenR" => format!("{body})"),
        "ParenBoth" => format!("({body})"),
        "Minus" => format!("{body} -"),
        _ => body,
    }
}

struct ParaLayout {
    lines: Vec<Line>,
    space_after: f64,
}

#[allow(clippy::too_many_arguments)]
fn layout_paragraph(
    para: &bo_model::slide::Paragraph,
    ppr: &ParaProps,
    width: f64,
    wrap: bool,
    scale: f64,
    ln_reduction: f64,
    auto_num: Option<i32>,
    env: &TextEnv<'_>,
    fonts: &mut FontManager,
    first: bool,
) -> ParaLayout {
    let mar_l = ppr.mar_l.unwrap_or(0) as f64 / EMU_PT;
    let indent = ppr.indent.unwrap_or(0) as f64 / EMU_PT;
    let mar_r = ppr.mar_r.unwrap_or(0) as f64 / EMU_PT;
    // Flatten runs into (text, style, forced break after, source range) spans.
    let mut spans: Vec<(String, Style, bool, (usize, usize))> = Vec::new();
    // Equations by span index (the span's text is U+FFFC).
    let mut maths: Vec<(usize, std::sync::Arc<bo_layout::EquationGlyphs>)> = Vec::new();
    let mut first_rp: Option<RunProps> = None;
    let mut src = 0usize;
    for r in &para.runs {
        match r {
            TextRun::Run { props, text: raw }
            | TextRun::Field {
                props, text: raw, ..
            } => {
                let rp = TextStyleStack::run(ppr, props);
                let text = match r {
                    TextRun::Field { kind: Some(k), .. } if k == "slidenum" => {
                        if env.slide_number == 0 {
                            "‹#›".to_owned()
                        } else {
                            env.slide_number.to_string()
                        }
                    }
                    _ => apply_caps(&rp, raw),
                };
                let len = raw.chars().count();
                if first_rp.is_none() {
                    first_rp = Some(rp.clone());
                }
                if let Some(st) = run_style(props, &rp, scale, env, fonts) {
                    spans.push((bo_text::nfc(&text), st, false, (src, src + len)));
                }
                src += len;
            }
            TextRun::Break { props } => {
                let rp = TextStyleStack::run(ppr, props);
                if let Some(st) = style_for(&rp, scale, env, fonts) {
                    spans.push((String::new(), st, true, (src, src + 1)));
                }
                src += 1;
            }
            // [MS-ODRAWXML] a14:m: an Office Math zone inside the paragraph.
            TextRun::Other(el) if el.local() == "m" => {
                // The size and the colour are those of the math runs (§21.1.2.3.9 rPr in m:r).
                let rp = match zone_props(el) {
                    Some(own) => TextStyleStack::run(ppr, &own),
                    None => {
                        TextStyleStack::run(ppr, first_rp.as_ref().unwrap_or(&RunProps::default()))
                    }
                };
                let Some(st) = style_for(&rp, scale, env, fonts) else {
                    continue;
                };
                let Some(zone) = el
                    .elements()
                    .find(|e| e.local() == "oMathPara" || e.local() == "oMath")
                else {
                    continue;
                };
                let mut xml = String::new();
                bo_drawingml::dom::write_element(zone, &mut xml);
                if let Some(g) = bo_layout::layout_equation(&xml, st.size as f32, fonts, st.face) {
                    maths.push((spans.len(), std::sync::Arc::new(g)));
                    spans.push(("\u{FFFC}".to_owned(), st, false, (src, src)));
                }
            }
            TextRun::Other(_) => {}
        }
    }
    let end_rp = TextStyleStack::run(ppr, para.end_props.as_ref().unwrap_or(&RunProps::default()));
    let end_style = style_for(first_rp.as_ref().unwrap_or(&end_rp), scale, env, fonts);
    let has_text = spans.iter().any(|(t, _, _, _)| !t.trim().is_empty());

    // Bullet (§21.1.2.4).
    let mut bullet: Option<Piece> = None;
    if has_text {
        let btext = match &ppr.bullet {
            Some(Bullet::Char(c)) => Some(c.clone()),
            Some(Bullet::AutoNum { scheme, .. }) => {
                Some(auto_number(scheme, auto_num.unwrap_or(1)))
            }
            Some(Bullet::Blip(_)) => Some("•".to_owned()),
            _ => None,
        };
        // Its relationship is one of the part the paragraph is in: an inherited one is not
        // known here and gets the round bullet.
        let blip = match para.props.as_ref().and_then(|p| p.bullet.as_ref()) {
            Some(Bullet::Blip(x)) => x
                .child("a:blip")
                .and_then(|b| b.attr("r:embed"))
                .and_then(|rid| env.rels.iter().find(|r| r.id == rid && !r.external))
                .map(|r| bo_opc::resolve_target(env.part, &r.target)),
            _ => None,
        };
        if let (Some(bt), Some(base)) = (btext, first_rp.as_ref()) {
            let mut brp = base.clone();
            brp.u = None;
            brp.strike = None;
            brp.highlight = None;
            brp.spc = None;
            let mut bt = bt;
            // An automatic number is in the font of the text whatever §21.1.2.4.6 buFont says:
            // measured with the reference application, which writes `+mj-lt` beside each.
            let own = !matches!(ppr.bullet, Some(Bullet::AutoNum { .. }));
            if let Some(Some(f)) = ppr.bu_font.as_ref().filter(|_| own) {
                let installed = fonts
                    .display_family(&f.typeface)
                    .is_some_and(|n| n.eq_ignore_ascii_case(&f.typeface));
                if let Some(c) = symbol_bullet(&f.typeface, &bt).filter(|_| !installed) {
                    bt = c.into();
                } else {
                    if let Some(c) = symbol_letter(&f.typeface, &bt).filter(|_| installed) {
                        bt = c.to_string();
                    }
                    brp.latin = Some(f.clone());
                }
            }
            if let Some(Some(c)) = &ppr.bu_clr {
                brp.fill = Some(Fill::Solid(c.clone()));
            }
            let base_sz = base.sz.unwrap_or(1800);
            brp.sz = Some(match ppr.bu_sz {
                Some(Some(Spacing::Percent(p))) => {
                    (i64::from(base_sz) * i64::from(p) / 100_000) as i32
                }
                Some(Some(Spacing::Points(p))) => p,
                _ => base_sz,
            });
            if let Some(st) = style_for(&brp, scale, env, fonts) {
                let w = if blip.is_some() {
                    st.size * BLIP_SIZE
                } else {
                    measure(fonts, &st, &bt)
                };
                bullet = Some(Piece {
                    text: bt,
                    style: st,
                    width: w,
                    trailing: 0.0,
                    src: (0, 0),
                    math: None,
                    blip,
                });
            }
        }
    }

    // Break opportunities (UAX #14) over the whole paragraph text.
    let mut full = String::new();
    let mut span_starts = Vec::new();
    for (t, _, _, _) in &spans {
        span_starts.push(full.len());
        full.push_str(t);
    }
    let breaks: Vec<usize> = unicode_linebreak::linebreaks(&full)
        .map(|(i, _)| i)
        .collect();

    // Words: pieces between break opportunities, split by span.
    let mut words: Vec<(Vec<Piece>, bool)> = Vec::new(); // bool = forced break after word
    let mut cur: Vec<Piece> = Vec::new();
    for (si, (t, st, forced, range)) in spans.iter().enumerate() {
        // An equation is a word of its own.
        if let Some((_, g)) = maths.iter().find(|(k, _)| *k == si) {
            if !cur.is_empty() {
                words.push((std::mem::take(&mut cur), false));
            }
            words.push((
                vec![Piece {
                    text: t.clone(),
                    style: st.clone(),
                    width: f64::from(g.w),
                    trailing: 0.0,
                    src: *range,
                    math: Some(g.clone()),
                    blip: None,
                }],
                false,
            ));
            continue;
        }
        let start = span_starts[si];
        // A line may also end where the run does.
        if !cur.is_empty() && breaks.binary_search(&start).is_ok() {
            words.push((std::mem::take(&mut cur), false));
        }
        let mut pos = 0;
        let map = SrcMap::new(t, *range);
        for &b in breaks.iter().filter(|&&b| b > start && b < start + t.len()) {
            let seg = &t[pos..b - start];
            push_piece(&mut cur, seg, st, fonts, map.range(pos, b - start));
            if let (Some(p), Some(next)) = (cur.last_mut(), t[b - start..].chars().next()) {
                kern_over_space(p, next, fonts);
            }
            words.push((std::mem::take(&mut cur), false));
            pos = b - start;
        }
        push_piece(&mut cur, &t[pos..], st, fonts, map.range(pos, t.len()));
        if *forced {
            words.push((std::mem::take(&mut cur), true));
        }
    }
    if !cur.is_empty() {
        words.push((cur, false));
    }

    // A line may break after every tab, also inside a row of them.
    let words = words.into_iter().flat_map(|(pieces, forced)| {
        let mut parts: Vec<(Vec<Piece>, bool)> = pieces
            .split_inclusive(|p| p.text == "\t")
            .map(|part| (part.to_vec(), false))
            .collect();
        match parts.last_mut() {
            Some(last) => last.1 = forced,
            None => parts.push((Vec::new(), forced)),
        }
        parts
    });

    let algn = ppr.algn.clone().unwrap_or_else(|| "l".into());
    let pct = match ppr.ln_spc {
        Some(Spacing::Percent(p)) => Some((f64::from(p) / 100_000.0 - ln_reduction).max(0.1)),
        Some(Spacing::Points(_)) => None,
        None => Some((1.0 - ln_reduction).max(0.1)),
    };

    let mut lines: Vec<Line> = Vec::new();
    let stops = TabStops::of(ppr);
    let mut fill = Filling::default();
    let new_line_avail = |n: usize| {
        let start = if n == 0 {
            if bullet.is_some() {
                mar_l.max(mar_l + indent + bullet.as_ref().map_or(0.0, |b| b.width))
            } else {
                mar_l + indent
            }
        } else {
            mar_l
        };
        (start, (width - start - mar_r).max(1.0))
    };
    let finish =
        |mut pieces: Vec<Piece>, lines: &mut Vec<Line>, fonts: &FontManager, forced: bool| {
            let n = lines.len();
            let (start, avail) = new_line_avail(n);
            let mut asc: f64 = 0.0;
            let mut desc: f64 = 0.0;
            // Single spacing of the text; an equation takes the height it needs.
            let mut natural: f64 = 0.0;
            let mut size: f64 = 0.0;
            for p in &pieces {
                let (a, d) = match &p.math {
                    Some(g) => equation_line(g, p.style.size),
                    None => single_line(fonts, &p.style),
                };
                asc = asc.max(a);
                desc = desc.max(d);
                natural = natural.max(a + d);
                size = size.max(p.style.size);
            }
            if pieces.is_empty() || pieces.iter().all(|p| p.text.is_empty()) {
                if let Some(es) = &end_style {
                    let (a, d) = single_line(fonts, es);
                    asc = asc.max(a);
                    desc = desc.max(d);
                    natural = natural.max(a + d);
                    size = size.max(es.size);
                }
            }
            let equation = pieces.iter().any(|p| p.math.is_some());
            if equation {
                natural = asc + desc;
            }
            let height = match (pct, ppr.ln_spc) {
                (Some(p), _) => natural * p,
                (None, Some(Spacing::Points(v))) => f64::from(v) / 100.0,
                _ => natural,
            };
            // Fonts of one size share the line; closer lines lose their top, down to a
            // baseline at three quarters of the height, where wider lines have it, too.
            let single = natural * asc / (asc + desc).max(1e-6);
            // What stands under a line of text (measured on equations at 80 and 150 %).
            let below = desc - EQUATION_LINE.1 * size;
            let baseline = if equation && (height - natural).abs() < 1e-6 {
                height - desc
            } else if equation && below > 1e-6 {
                0.75 * height - 0.39 * below
            } else if (height - natural).abs() < 1e-6 {
                single
            } else if env.document {
                // As the lines of the document: room of wider lines is under them.
                pct.map_or(0.8 * height, |p| single * p.min(1.0))
            } else if height < natural {
                (single - (natural - height)).max(0.75 * height)
            } else if env.stacked {
                // Wider columns have the room on their right (measured).
                height - (natural - single)
            } else {
                0.75 * height
            };
            // A tab at the end of the line hangs over its edge.
            if let Some((p, before)) = pieces.split_last_mut().filter(|(p, _)| p.text == "\t") {
                let used: f64 = before.iter().map(|p| p.width).sum();
                p.width = p.width.min((avail - used).max(0.0));
            }
            let width: f64 = pieces.iter().map(|p| p.width).sum::<f64>()
                - pieces.last().map_or(0.0, |p| p.trailing);
            lines.push(Line {
                pieces,
                width,
                descent: height - baseline,
                // The text ends at the descent its last line has in single spacing (measured,
                // layout round 18: 14 boxes, 7 tables; not for equations and stacked letters).
                foot: if equation || env.stacked || env.document {
                    height - baseline
                } else {
                    natural - single
                },
                height,
                indent: start,
                bullet: None,
                bullet_x: mar_l + indent,
                align: String::new(),
                avail,
                space_before: 0.0,
                size,
                forced,
            });
        };
    // A line's whole width with its kerning is rounded up to 1/576 inch before it is held
    // against the room (measured, layout round 19: 29 of 30 lines, 0.03 pt steps), which is
    // the same as taking less room.
    let whole = |room: f64| {
        if env.document {
            room + 5e-4
        } else {
            (room * 8.0 + 1e-6).floor() / 8.0
        }
    };
    for (word, forced) in words {
        let ww: f64 = word.iter().map(|p| p.width).sum();
        let wtrail = word.last().map_or(0.0, |p| match p.text.as_str() {
            "\t" => p.width,
            _ => p.trailing,
        });
        let (_, avail) = new_line_avail(lines.len());
        if wrap && !fill.pieces.is_empty() && fill.width_with(&word) > whole(avail) {
            finish(fill.take(), &mut lines, fonts, false);
        }
        let (_, avail) = new_line_avail(lines.len());
        if wrap && ww - wtrail > whole(avail) && word.iter().all(|p| p.math.is_none()) {
            // A word wider than a whole line breaks between characters where it
            // overflows, as the reference presentation app does (measured: the word
            // starts a line of its own, the text after it continues on its last part).
            for piece in word {
                // One cursor per piece: each line measures only its own characters, so a
                // run of any length without break opportunities lays out in linear time.
                let mut rest = WordCursor::new(piece, fonts);
                loop {
                    let (_, avail) = new_line_avail(lines.len());
                    let (head, more) =
                        rest.next_line(whole(avail) - fill.width, fill.pieces.is_empty(), fonts);
                    if let Some(h) = head {
                        let (start, _) = new_line_avail(lines.len());
                        fill.push(h, start, &stops, fonts);
                    }
                    if !more {
                        break;
                    }
                    finish(fill.take(), &mut lines, fonts, false);
                }
            }
        } else {
            let (start, _) = new_line_avail(lines.len());
            for p in word {
                fill.push(p, start, &stops, fonts);
            }
        }
        if forced {
            finish(fill.take(), &mut lines, fonts, true);
        }
    }
    if !fill.pieces.is_empty() || lines.is_empty() {
        finish(fill.take(), &mut lines, fonts, false);
    }
    if let Some(l) = lines.first_mut() {
        l.bullet = bullet;
        if !first {
            l.space_before = spacing(ppr.spc_bef, l.size);
        }
    }
    let space_after = spacing(ppr.spc_aft, lines.last().map_or(18.0, |l| l.size));
    // §21.1.10.59: justified text leaves the last line and lines ended by a break as they
    // are; distributed text stretches every line.
    let count = lines.len();
    for (i, l) in lines.iter_mut().enumerate() {
        l.align.clone_from(&algn);
        // Only the spaces at the end of the line hang; the others are underlined.
        let distribute = algn == "dist";
        let just = matches!(algn.as_str(), "just" | "justLow" | "thaiDist");
        if wrap && (distribute || (just && i + 1 < count && !l.forced)) {
            stretch(l, distribute, fonts);
        }
        if let Some((_, inner)) = l.pieces.split_last_mut() {
            for p in inner {
                p.trailing = 0.0;
            }
        }
    }
    ParaLayout { lines, space_after }
}

/// Maps byte offsets of a span's displayed (normalised) text to characters of
/// its source run; proportional when normalisation changed the length.
struct SrcMap {
    bytes: Vec<usize>,
    range: (usize, usize),
}

impl SrcMap {
    fn new(text: &str, range: (usize, usize)) -> SrcMap {
        let mut bytes: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
        bytes.push(text.len());
        SrcMap { bytes, range }
    }
    /// Source character offset of byte `b`.
    fn at(&self, b: usize) -> usize {
        let ci = self.bytes.partition_point(|&x| x < b);
        let n = self.bytes.len() - 1;
        let len = self.range.1 - self.range.0;
        if n == len {
            self.range.0 + ci
        } else {
            self.range.0 + (ci * len + n / 2).checked_div(n).unwrap_or(0)
        }
    }
    fn range(&self, a: usize, b: usize) -> (usize, usize) {
        (self.at(a), self.at(b))
    }
}

fn push_piece(
    cur: &mut Vec<Piece>,
    seg: &str,
    st: &Style,
    fonts: &mut FontManager,
    src: (usize, usize),
) {
    if seg.is_empty() {
        return;
    }
    // A tab is a piece of its own: its width comes from the stops when the line is filled.
    if seg.len() > 1 && seg.contains('\t') {
        let map = SrcMap::new(seg, src);
        let mut pos = 0;
        for part in seg.split_inclusive('\t') {
            let end = pos + part.len();
            let text = part.trim_end_matches('\t');
            let tab = pos + text.len();
            push_piece(cur, text, st, fonts, map.range(pos, tab));
            push_piece(cur, &seg[tab..end], st, fonts, map.range(tab, end));
            pos = end;
        }
        return;
    }
    let width = measure(fonts, st, seg);
    let trimmed = seg.trim_end();
    let trailing = if trimmed.len() == seg.len() {
        0.0
    } else {
        width - measure(fonts, st, trimmed)
    };
    cur.push(Piece {
        text: seg.to_owned(),
        style: st.clone(),
        width,
        trailing,
        src,
        math: None,
        blip: None,
    });
}

/// Kerning of the space a word ends with and the letter the next one starts with: Arial and
/// Times New Roman have such pairs (" T", " Y", " A"; measured, layout round 19). It goes with
/// the space, which hangs at the end of a line.
fn kern_over_space(p: &mut Piece, next: char, fonts: &mut FontManager) {
    if !p.style.kern || p.style.stacked || !p.text.ends_with(' ') || next.is_whitespace() {
        return;
    }
    let mut pair = String::from(" ");
    pair.push(next);
    let apart = measure(fonts, &p.style, " ") + measure(fonts, &p.style, &pair[1..]);
    let kern = measure(fonts, &p.style, &pair) - apart;
    // A letter from another font has none.
    if kern.abs() < p.style.size / 4.0 {
        p.width += kern;
        p.trailing += kern;
    }
}

/// Characters of a word beyond which it is broken into lines by summed advances alone.
const LONG_WORD_CHARS: usize = 4096;

/// Advance of the first `i` characters of `text` for every `i` (`len + 1` values), from
/// one shaping of the whole text: each glyph's advance counts at the character that
/// starts its cluster.
fn prefix_advances(fonts: &mut FontManager, st: &Style, text: &str) -> Vec<f64> {
    let starts: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    let mut per_char = vec![0.0f64; starts.len()];
    let mut last = None;
    for (range, face) in fonts.itemize(st.face, text) {
        for (g, advance) in shaped(fonts, st, face, &text[range.clone()]) {
            let byte = range.start + g.cluster as usize;
            let ci = starts.partition_point(|&b| b <= byte).saturating_sub(1);
            if let Some(w) = per_char.get_mut(ci) {
                *w += advance;
                if last != Some(byte) {
                    *w += st.track;
                    last = Some(byte);
                }
            }
        }
    }
    let mut cum = Vec::with_capacity(per_char.len() + 1);
    let mut acc = 0.0;
    cum.push(acc);
    for w in per_char {
        acc += w;
        cum.push(acc);
    }
    cum
}

/// The part of a word piece wider than a line still to be placed: cut line by line at the
/// last character boundary whose text (without trailing spaces) fits.
struct WordCursor {
    piece: Piece,
    /// Byte offset of every character boundary after the first character (the end last).
    bounds: Vec<usize>,
    map: SrcMap,
    /// Advance of the first `i` characters shaped as one text (`cum[0]` = 0): the guess
    /// of where each line ends, checked by measuring the line itself.
    cum: Vec<f64>,
    /// Characters already placed.
    done: usize,
}

impl WordCursor {
    fn new(piece: Piece, fonts: &mut FontManager) -> WordCursor {
        let bounds: Vec<usize> = piece
            .text
            .char_indices()
            .map(|(i, _)| i)
            .skip(1)
            .chain(std::iter::once(piece.text.len()))
            .collect();
        let map = SrcMap::new(&piece.text, piece.src);
        let cum = prefix_advances(fonts, &piece.style, &piece.text);
        WordCursor {
            piece,
            bounds,
            map,
            cum,
            done: 0,
        }
    }

    /// Largest count of the next characters whose summed advances fit in `room`.
    fn guess(&self, room: f64) -> usize {
        let base = self.cum[self.done];
        let left = self.bounds.len() - self.done;
        let (mut lo, mut hi) = (0usize, left);
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if self.cum[self.done + mid] - base <= room {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        lo
    }

    /// Byte offset where the characters still to place start.
    fn start(&self) -> usize {
        match self.done {
            0 => 0,
            n => self.bounds[n - 1],
        }
    }

    /// Width of the next `n` characters (trailing spaces left out).
    fn width_of(&self, n: usize, fonts: &mut FontManager) -> f64 {
        let end = self.bounds[self.done + n - 1];
        measure(
            fonts,
            &self.piece.style,
            self.piece.text[self.start()..end].trim_end(),
        )
    }

    /// The characters that fit in `room` points, and whether some are left for the next
    /// line. A line with nothing on it takes at least one character, so the text always
    /// advances. Each line measures only its own characters, so placing the whole word is
    /// linear in its length rather than O(n²).
    fn next_line(
        &mut self,
        room: f64,
        line_empty: bool,
        fonts: &mut FontManager,
    ) -> (Option<Piece>, bool) {
        let left = self.bounds.len() - self.done;
        if left == 0 {
            return (None, false);
        }
        if self.done == 0 && self.piece.width - self.piece.trailing <= room {
            self.done = self.bounds.len();
            return (Some(self.piece.clone()), false);
        }
        // The summed advances usually give the line exactly (shaping only differs at
        // the cut); otherwise search with exact measures. A word longer than
        // [`LONG_WORD_CHARS`] (no real text: hostile or broken files) takes the summed
        // advances as they are, so each line is shaped once, to be drawn.
        let g = self.guess(room);
        let exact = g > 0
            && (self.bounds.len() > LONG_WORD_CHARS
                || (self.width_of(g, fonts) <= room
                    && (g == left || self.width_of(g + 1, fonts) > room)));
        let lo = if exact {
            g
        } else {
            self.search(room, left, fonts)
        };
        self.take(lo, line_empty, fonts)
    }

    /// Largest count of the next characters (at most `left`) that fits in `room`, by
    /// measuring: galloping from one character up (each probe measures at most twice
    /// the characters of the line found), then a binary search.
    fn search(&self, room: f64, left: usize, fonts: &mut FontManager) -> usize {
        let (mut lo, mut hi) = (0usize, left);
        let mut probe = 1usize;
        while probe <= left {
            if self.width_of(probe, fonts) <= room {
                lo = probe;
                if probe == left {
                    hi = left;
                    break;
                }
                probe = (probe * 2).min(left);
            } else {
                hi = probe - 1;
                break;
            }
        }
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if self.width_of(mid, fonts) <= room {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        lo
    }

    /// Place the next `lo` characters (at least one on an empty line).
    fn take(
        &mut self,
        mut lo: usize,
        line_empty: bool,
        fonts: &mut FontManager,
    ) -> (Option<Piece>, bool) {
        if lo == 0 {
            if !line_empty {
                return (None, true);
            }
            lo = 1;
        }
        let (a, b) = (self.start(), self.bounds[self.done + lo - 1]);
        self.done += lo;
        let mut head = Vec::new();
        push_piece(
            &mut head,
            &self.piece.text[a..b],
            &self.piece.style,
            fonts,
            self.map.range(a, b),
        );
        (head.pop(), self.done < self.bounds.len())
    }
}

/// A line placed in the text box.
struct PlacedLine {
    para: usize,
    line: usize,
    top: f64,
    baseline: f64,
    /// Column origin.
    x0: f64,
    /// Start of the first piece (after alignment).
    x_start: f64,
}

/// Degrees the lines of a body are turned by (§21.1.2.1.1 bodyPr@vert, §20.1.10.83
/// ST_TextVerticalType). Letters stacked upright (`wordArtVert`) stand in lines running down.
pub fn text_turn(bp: &BodyProps) -> f64 {
    match bp.vert.as_deref() {
        Some("vert" | "eaVert" | "mongolianVert" | "wordArtVert" | "wordArtVertRtl") => 90.0,
        Some("vert270") => 270.0,
        _ => 0.0,
    }
}

/// Matrix from the box turned by [`text_turn`] with the text to the `w` × `h` box itself.
pub(crate) fn turn_matrix(turn: f64, (w, h): (f64, f64)) -> [f64; 6] {
    match turn {
        90.0 => [0.0, 1.0, -1.0, 0.0, w, 0.0],
        270.0 => [0.0, -1.0, 1.0, 0.0, 0.0, h],
        _ => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    }
}

/// Whether the letters stand upright below each other (§20.1.10.83 wordArtVert).
fn stacks(bp: &BodyProps) -> bool {
    matches!(bp.vert.as_deref(), Some("wordArtVert" | "wordArtVertRtl"))
}

/// Whether letters of East Asia stand upright and all others lie on their side (§20.1.10.83
/// eaVert, mongolianVert).
fn east(bp: &BodyProps) -> bool {
    matches!(bp.vert.as_deref(), Some("eaVert" | "mongolianVert"))
}

/// Letters standing upright in a line running down among others that lie: ideographs, kana,
/// Hangul and full-width forms (UAX #50, vertical orientation `U`), without the marks that turn.
fn stands(c: char) -> bool {
    matches!(
        c,
        '\u{1100}'..='\u{11FF}'
            | '\u{2E80}'..='\u{A4CF}'
            | '\u{A960}'..='\u{A97F}'
            | '\u{AC00}'..='\u{D7FF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{FE30}'..='\u{FE4F}'
            | '\u{FF01}'..='\u{FF60}'
            | '\u{FFE0}'..='\u{FFE7}'
            | '\u{1F300}'..='\u{1FAFF}'
            | '\u{20000}'..='\u{3FFFD}'
    ) && !lies(c)
}

/// `text` cut where upright letters begin and end.
fn directions(text: &str) -> Vec<(std::ops::Range<usize>, bool)> {
    let mut out: Vec<(std::ops::Range<usize>, bool)> = Vec::new();
    for (i, c) in text.char_indices() {
        let end = i + c.len_utf8();
        match out.last_mut() {
            Some((r, up)) if *up == stands(c) => r.end = end,
            _ => out.push((i..end, stands(c))),
        }
    }
    out
}

/// Whether the lines running down follow each other from the left to the right (§20.1.10.83
/// mongolianVert, wordArtVert).
pub(crate) fn from_left(vert: Option<&str>) -> bool {
    matches!(vert, Some("mongolianVert" | "wordArtVert"))
}

/// The text rectangle `rect` of a `w` × `h` shape and the body properties as the turned text
/// sees them. The insets stay at their sides of the shape (measured, layout round 18).
pub(crate) fn turned_body(
    bp: &BodyProps,
    rect: [f64; 4],
    (w, h): (f64, f64),
) -> ([f64; 4], BodyProps) {
    let turn = text_turn(bp);
    let mut out = bp.clone();
    if turn == 0.0 {
        return (rect, out);
    }
    let [l, t, r, b] = rect;
    let side = Some(bp.l_ins.unwrap_or(91_440));
    let top = Some(bp.t_ins.unwrap_or(45_720));
    let right = Some(bp.r_ins.unwrap_or(91_440));
    let bottom = Some(bp.b_ins.unwrap_or(45_720));
    let sides;
    let rect = if turn == 270.0 {
        sides = [bottom, side, top, right];
        [h - b, l, h - t, r]
    } else {
        // Lines from the left count their first side from there.
        sides = if from_left(bp.vert.as_deref()) {
            [top, side, bottom, right]
        } else {
            [top, right, bottom, side]
        };
        [t, w - r, b, w - l]
    };
    [out.l_ins, out.t_ins, out.r_ins, out.b_ins] = sides;
    (rect, out)
}

/// Ascent and descent of a line of an equation no higher than text, against the size.
const EQUATION_LINE: (f64, f64) = (0.973, 0.227);

/// Ascent and descent an equation of `size` takes on its line. [MS-ODRAWXML] a14:m, measured on
/// the reference presentation app's own pages (layout round 18, 144 lines at 14 to 48 pt): at
/// least those of a line of text, which scripts and brackets of one line stay in; higher ones
/// keep about a seventh of the size free above.
fn equation_line(g: &bo_layout::EquationGlyphs, size: f64) -> (f64, f64) {
    let (asc, desc) = (f64::from(g.asc), f64::from(g.desc));
    let line = (EQUATION_LINE.0 * size, EQUATION_LINE.1 * size);
    (
        // A fraction in a line of text is a little lower than that line and counts as higher.
        if asc > line.0 - 0.06 * size {
            asc + 0.146 * size
        } else {
            line.0
        },
        if desc > line.1 + 0.12 * size {
            desc
        } else {
            line.1
        },
    )
}

/// How text that shrinks on overflow (§21.1.2.1.3 normAutofit) gets its scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fit {
    /// The stored one, and no other: as the reference presentation app shows a slide.
    Stored,
    /// The one the text needs in this box.
    Needed,
}

/// A laid-out text body (shared by drawing and caret geometry).
struct Arranged {
    layout: Vec<ParaLayout>,
    lines: Vec<PlacedLine>,
    /// Height of the text (all columns' tallest) plus the top and bottom insets.
    content_h: f64,
    scale: f64,
    reduction: f64,
}

#[allow(clippy::too_many_lines)]
fn arrange(
    body: &TextBody,
    bp: &BodyProps,
    stack: &TextStyleStack,
    rect: [f64; 4],
    env: &TextEnv<'_>,
    fonts: &mut FontManager,
    fit: Fit,
) -> Arranged {
    let env = &TextEnv {
        stacked: stacks(bp),
        east: east(bp),
        ..env.clone()
    };
    // §21.1.2.1.1 bodyPr insets (defaults 0.1" left/right, 0.05" top/bottom).
    let t_ins = bp.t_ins.unwrap_or(45_720) as f64 / EMU_PT;
    let b_ins = bp.b_ins.unwrap_or(45_720) as f64 / EMU_PT;
    let l = rect[0] + bp.l_ins.unwrap_or(91_440) as f64 / EMU_PT;
    let t = rect[1] + t_ins;
    let r = rect[2] - bp.r_ins.unwrap_or(91_440) as f64 / EMU_PT;
    let b = rect[3] - b_ins;
    let ncol = bp.num_col.unwrap_or(1).clamp(1, 16) as usize;
    let spc_col = bp.spc_col.unwrap_or(0) as f64 / EMU_PT;
    let col_w = ((r - l) - spc_col * (ncol - 1) as f64) / ncol as f64;
    let wrap = bp.wrap.as_deref() != Some("none");
    let box_h = (b - t).max(0.0);

    let (mut scale, mut reduction) = match &bp.autofit {
        Some(Autofit::Normal { .. }) if fit == Fit::Needed => (1.0, 0.0),
        Some(Autofit::Normal {
            font_scale,
            ln_spc_reduction,
        }) => (
            f64::from(font_scale.unwrap_or(100_000)) / 100_000.0,
            f64::from(ln_spc_reduction.unwrap_or(0)) / 100_000.0,
        ),
        _ => (1.0, 0.0),
    };

    let mut layout = layout_all(body, stack, col_w, wrap, scale, reduction, env, fonts);
    // §21.1.2.1.3 normAutofit: shrink while the text overflows, in the reference
    // presentation app's steps (measured): line spacing −10 % then −20 %, then the font in
    // 7.5 % steps (92.5, 85, 77.5, … %).
    if fit == Fit::Needed && matches!(bp.autofit, Some(Autofit::Normal { .. })) {
        let mut guard = 0;
        while columns_needed(&layout, box_h + 0.5) > ncol && guard < 16 {
            if reduction < 0.2 - 1e-9 {
                reduction = ((reduction * 10.0 + 1e-9).floor() + 1.0).min(2.0) / 10.0;
            } else if scale > 0.1 + 1e-9 {
                scale = (((scale - 0.075) * 1000.0).round() / 1000.0).max(0.1);
            } else {
                break;
            }
            layout = layout_all(body, stack, col_w, wrap, scale, reduction, env, fonts);
            guard += 1;
        }
    }

    // Distribute lines into columns: (column, y, para, line).
    let col_h = column_height(&layout, box_h, ncol);
    let mut cols: Vec<Vec<(f64, usize, usize)>> = vec![Vec::new()];
    let mut y = 0.0;
    for (pi, para) in layout.iter().enumerate() {
        for (li, line) in para.lines.iter().enumerate() {
            let before = if li == 0 { line.space_before } else { 0.0 };
            if ncol > 1 && y + before + line.height > col_h && y > 0.0 && cols.len() < ncol {
                cols.push(Vec::new());
                y = 0.0;
            } else {
                y += before;
            }
            if let Some(c) = cols.last_mut() {
                c.push((y, pi, li));
            }
            y += line.height;
        }
        if pi + 1 < layout.len() {
            y += para.space_after;
        }
    }
    let content_h = |c: &Vec<(f64, usize, usize)>| {
        c.last().map_or(0.0, |(y, pi, li)| {
            let line = &layout[*pi].lines[*li];
            y + line.height - line.descent + line.foot
        })
    };
    let tallest = cols.iter().map(content_h).fold(0.0, f64::max);
    // §21.1.2.1.1 anchor
    let dy = match bp.anchor.as_deref() {
        Some("ctr") => (box_h - tallest) / 2.0,
        Some("b") => box_h - tallest,
        _ => 0.0,
    };
    // Text too high for its shape starts at the top in a document (measured).
    let dy = if env.document { dy.max(0.0) } else { dy };
    let mut lines = Vec::new();
    for (ci, col) in cols.iter().enumerate() {
        let x0 = l + ci as f64 * (col_w + spc_col);
        for &(ly, pi, li) in col {
            let line = &layout[pi].lines[li];
            let top = t + dy + ly;
            let baseline = top + line.height - line.descent;
            // Unwrapped text (wrap="none") aligns within the box, not the unbounded line.
            let avail = if wrap {
                line.avail
            } else {
                (col_w - line.indent).max(0.0)
            };
            // Unwrapped text wider than its box sticks out on both sides when it is centred,
            // on the left when it is right-aligned (measured, layout round 18).
            let extra = if wrap {
                (avail - line.width).max(0.0)
            } else {
                avail - line.width
            };
            let x_start = x0
                + line.indent
                + match line.align.as_str() {
                    "ctr" => extra / 2.0,
                    "r" => extra,
                    _ => 0.0,
                };
            lines.push(PlacedLine {
                para: pi,
                line: li,
                top,
                baseline,
                x0,
                x_start,
            });
        }
    }
    // §20.1.10.83 mongolianVert, wordArtVert: the columns run from the left to the right.
    if from_left(bp.vert.as_deref()) {
        for l in &mut lines {
            let line = &layout[l.para].lines[l.line];
            l.top = rect[1] + rect[3] - l.top - line.height;
            l.baseline = l.top + line.height - line.descent;
        }
    }
    Arranged {
        layout,
        lines,
        content_h: tallest + t_ins + b_ins,
        scale,
        reduction,
    }
}

/// Lay out and draw a text body inside `rect` = [l, t, r, b] (points, local). Turned text is
/// drawn in its reading frame: the caller gives the body and rectangle of [`turned_body`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_text(
    body: &TextBody,
    bp: &BodyProps,
    stack: &TextStyleStack,
    rect: [f64; 4],
    env: &TextEnv<'_>,
    fonts: &mut FontManager,
    out: &mut Vec<Command>,
) {
    draw_text_fx(body, bp, stack, rect, env, fonts, out);
}

/// [`draw_text`], also returning the runs drawn as outlines whose fill / outline the
/// caller paints (until then they show in their run colour).
pub(crate) fn draw_text_fx(
    body: &TextBody,
    bp: &BodyProps,
    stack: &TextStyleStack,
    rect: [f64; 4],
    env: &TextEnv<'_>,
    fonts: &mut FontManager,
    out: &mut Vec<Command>,
) -> Vec<TextFx> {
    let mut fx = Vec::new();
    // Nothing to draw: no text and no equation (a14:m) in any paragraph.
    let has_math = |p: &bo_model::slide::Paragraph| {
        p.runs
            .iter()
            .any(|r| matches!(r, TextRun::Other(el) if el.local() == "m"))
    };
    if body
        .paragraphs
        .iter()
        .all(|p| p.text().trim().is_empty() && !has_math(p))
    {
        return fx;
    }
    let mut a = arrange(body, bp, stack, rect, env, fonts, Fit::Stored);
    // Glows lie under all letters: one reaches over the neighbours and the next line.
    for pl in &a.lines {
        let line = &a.layout[pl.para].lines[pl.line];
        let place = line_place(fonts, line, pl.baseline);
        if let Some(bu) = &line.bullet {
            let x = pl.x_start - line.indent + line.bullet_x;
            emit_glow(fonts, bu, x, place, out);
        }
        let mut x = pl.x_start;
        for p in &line.pieces {
            emit_glow(fonts, p, x, place, out);
            x += p.width;
        }
    }
    for line in a.layout.iter_mut().flat_map(|p| &mut p.lines) {
        for p in line.bullet.iter_mut().chain(&mut line.pieces) {
            let left = p.style.effects.take().and_then(|e| e.without_glow());
            p.style.effects = left.map(Arc::new);
        }
    }
    for pl in &a.lines {
        let line = &a.layout[pl.para].lines[pl.line];
        let place = line_place(fonts, line, pl.baseline);
        if let Some(bu) = &line.bullet {
            // The bullet keeps its distance to centred and right-aligned text (measured).
            let shift = pl.x_start - pl.x0 - line.indent;
            let x = pl.x0 + line.bullet_x + shift;
            emit(fonts, bu, x, place, out, &mut fx);
        }
        // Highlights lie under all glyphs of the line: a letter may reach over its neighbour's.
        let mut x = pl.x_start;
        for p in &line.pieces {
            if let (Some(color), true) = (p.style.highlight, p.width > 0.0) {
                let (asc, desc) = if p.style.stacked {
                    single_line(fonts, &p.style)
                } else {
                    metrics(fonts, &p.style)
                };
                out.push(Command::FillRect {
                    x: x as f32,
                    y: (pl.baseline - p.style.baseline - asc) as f32,
                    w: p.width as f32,
                    h: (asc + desc) as f32,
                    color,
                });
            }
            x += p.width;
        }
        let mut x = pl.x_start;
        for p in &line.pieces {
            emit(fonts, p, x, place, out, &mut fx);
            x += p.width;
        }
    }
    fx
}

/// Baseline of a line and the middle of its column of stacked letters, of all sizes on it.
fn line_place(fonts: &FontManager, line: &Line, baseline: f64) -> (f64, f64) {
    let (above, below) = line
        .pieces
        .iter()
        .map(|p| single_line(fonts, &p.style))
        .fold((0.0_f64, 0.0), |m, l| if l.0 > m.0 { l } else { m });
    (baseline, baseline - (above - below) / 2.0)
}

/// A line of a text body for caret placement: offsets are characters of the
/// editing text (paragraphs joined by `\n`, line breaks one character).
#[derive(Debug, Clone, PartialEq)]
pub struct CaretLine {
    /// Paragraph index within the text body.
    pub para: usize,
    /// Offsets `start..=end` covered by the line.
    pub start: usize,
    /// Last offset covered by the line (inclusive).
    pub end: usize,
    /// Top of the line, in points.
    pub top: f64,
    /// Line height, in points.
    pub height: f64,
    /// Baseline y, in points.
    pub baseline: f64,
    /// Caret x for every offset `start..=end`.
    pub xs: Vec<f64>,
    /// Right end of what the line draws; an equation has a width but no offsets.
    pub right: f64,
}

/// Where an equation of a text body is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MathPlace {
    /// Its left edge, in points.
    pub x: f64,
    /// Its baseline, in points.
    pub baseline: f64,
    /// Font size, in points.
    pub size: f64,
    /// Face of the text around it.
    pub face: FaceId,
}

/// Caret geometry of a text body (local points, like [`draw_text`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextGeometry {
    /// Laid-out lines in order.
    pub lines: Vec<CaretLine>,
    /// Text height plus top/bottom insets (what `spAutoFit` sizes the box to).
    pub content_height: f64,
    /// Font scale and line-spacing reduction of the text (normAutofit), as stored.
    pub font_scale: f64,
    /// Line spacing reduction as a fraction (0.2 = 20 %).
    pub ln_spc_reduction: f64,
    /// The equations in reading order, without those that cannot be laid out.
    pub maths: Vec<MathPlace>,
}

impl TextGeometry {
    /// Line index and x of the caret at `offset` (a caret at a soft wrap goes
    /// to the start of the next line).
    pub fn caret(&self, offset: usize) -> Option<(usize, f64)> {
        let mut found = None;
        for (i, l) in self.lines.iter().enumerate() {
            if offset >= l.start && offset <= l.end {
                let x = l.xs.get(offset - l.start).copied().unwrap_or(0.0);
                found = Some((i, x));
                if offset < l.end {
                    break;
                }
            }
        }
        found.or_else(|| {
            self.lines
                .last()
                .map(|l| (self.lines.len() - 1, l.xs.last().copied().unwrap_or(0.0)))
        })
    }

    /// Offset nearest to a local point.
    pub fn offset_at(&self, x: f64, y: f64) -> usize {
        // Lines of `mongolianVert` and `wordArtVert` text go up.
        let up = matches!(&self.lines[..], [a, .., b] if b.top < a.top);
        let Some(line) = self
            .lines
            .iter()
            .find(|l| if up { y >= l.top } else { y < l.top + l.height })
            .or(self.lines.last())
        else {
            return 0;
        };
        let mut best = (line.start, f64::MAX);
        for (i, cx) in line.xs.iter().enumerate() {
            let d = (cx - x).abs();
            if d < best.1 {
                best = (line.start + i, d);
            }
        }
        best.0
    }
}

/// Characters of a text body whose caret positions are measured one by one.
const GEOMETRY_MEASURES: usize = 20_000;

/// Font scale and line spacing reduction (of 1) the text needs to stay in `rect`
/// (§21.1.2.1.3 normAutofit).
pub(crate) fn text_fit(
    body: &TextBody,
    bp: &BodyProps,
    stack: &TextStyleStack,
    rect: [f64; 4],
    env: &TextEnv<'_>,
    fonts: &mut FontManager,
) -> (f64, f64) {
    let a = arrange(body, bp, stack, rect, env, fonts, Fit::Needed);
    (a.scale, a.reduction)
}

/// Height of a text body with its insets, points: `content_height` of [`text_geometry`].
pub(crate) fn text_height(
    body: &TextBody,
    bp: &BodyProps,
    stack: &TextStyleStack,
    rect: [f64; 4],
    env: &TextEnv<'_>,
    fonts: &mut FontManager,
) -> f64 {
    arrange(body, bp, stack, rect, env, fonts, Fit::Stored).content_h
}

/// Lay out a text body and return caret positions instead of drawing.
#[allow(clippy::too_many_arguments)]
pub fn text_geometry(
    body: &TextBody,
    bp: &BodyProps,
    stack: &TextStyleStack,
    rect: [f64; 4],
    env: &TextEnv<'_>,
    fonts: &mut FontManager,
) -> TextGeometry {
    let a = arrange(body, bp, stack, rect, env, fonts, Fit::Stored);
    // Global offset of each paragraph's first character.
    let mut base = Vec::with_capacity(body.paragraphs.len());
    let mut acc = 0;
    for p in &body.paragraphs {
        base.push(acc);
        acc += para_len(p) + 1;
    }
    // Start offset of each line within its paragraph.
    let mut starts: Vec<Vec<usize>> = Vec::with_capacity(a.layout.len());
    for para in &a.layout {
        let mut v = Vec::with_capacity(para.lines.len());
        let mut next = 0;
        for line in &para.lines {
            let start = line.pieces.first().map_or(next, |p| p.src.0);
            v.push(start);
            let end = line.pieces.last().map_or(start, |p| p.src.1);
            next = if line.forced { end + 1 } else { end };
        }
        starts.push(v);
    }
    let mut lines = Vec::with_capacity(a.lines.len());
    // Caret x of each character is the width of the text before it, measured on its own
    // (one shaping per character). Past [`GEOMETRY_MEASURES`] characters — megabytes of
    // text in one box, hostile files — the rest takes the advances of each piece shaped
    // once, so the geometry stays linear in the text.
    let mut budget = GEOMETRY_MEASURES;
    let mut maths = Vec::new();
    for pl in &a.lines {
        let line = &a.layout[pl.para].lines[pl.line];
        let start = starts[pl.para][pl.line];
        let end = line.pieces.last().map_or(start, |p| p.src.1).max(start);
        let mut xs = vec![pl.x_start; end - start + 1];
        let mut x = pl.x_start;
        for p in &line.pieces {
            if p.math.is_some() {
                maths.push(MathPlace {
                    x,
                    baseline: pl.baseline,
                    size: p.style.size,
                    face: p.style.face,
                });
            }
            let n = p.src.1.saturating_sub(p.src.0);
            let chars: Vec<(usize, char)> = p.text.char_indices().collect();
            let cum = if budget >= chars.len() {
                budget -= chars.len();
                None
            } else {
                Some(prefix_advances(fonts, &p.style, &p.text))
            };
            for k in 0..=n {
                let off = p.src.0 + k;
                if off < start || off > end {
                    continue;
                }
                // Displayed characters for k source characters.
                let shown = (k * chars.len() + n / 2).checked_div(n).unwrap_or(0);
                let byte = chars.get(shown).map_or(p.text.len(), |c| c.0);
                let w = if shown >= chars.len() {
                    p.width
                } else if let Some(cum) = &cum {
                    cum[shown]
                } else {
                    measure(fonts, &p.style, &p.text[..byte])
                };
                xs[off - start] = x + w;
            }
            x += p.width;
        }
        let gb = base.get(pl.para).copied().unwrap_or(0);
        lines.push(CaretLine {
            para: pl.para,
            start: gb + start,
            end: gb + end,
            top: pl.top,
            height: line.height,
            baseline: pl.baseline,
            xs,
            right: x,
        });
    }
    TextGeometry {
        lines,
        content_height: a.content_h,
        font_scale: a.scale,
        ln_spc_reduction: a.reduction,
        maths,
    }
}

/// Length of a paragraph in the editing text.
fn para_len(p: &bo_model::slide::Paragraph) -> usize {
    p.runs
        .iter()
        .map(|r| match r {
            TextRun::Run { text, .. } | TextRun::Field { text, .. } => text.chars().count(),
            TextRun::Break { .. } => 1,
            TextRun::Other(_) => 0,
        })
        .sum()
}

/// Height the columns of a box are filled to (§21.1.2.1.1 bodyPr numCol): that of the box
/// while the text fits, otherwise the least at which it takes no more than the `ncol` columns,
/// so that text too long for the box stands evenly in them (measured on the reference app,
/// layout round 18: 22 stories in 16 heights each).
fn column_height(layout: &[ParaLayout], box_h: f64, ncol: usize) -> f64 {
    // Lines that fill the box exactly fit.
    const EPS: f64 = 0.01;
    if ncol < 2 || columns_needed(layout, box_h + EPS) <= ncol {
        return box_h + EPS;
    }
    let all: f64 = layout
        .iter()
        .map(|p| {
            let lines = p.lines.iter().map(|l| l.space_before.max(0.0) + l.height);
            lines.sum::<f64>() + p.space_after.max(0.0)
        })
        .sum();
    let (mut low, mut high) = (box_h, all.max(box_h) + EPS);
    for _ in 0..40 {
        if high - low <= EPS {
            break;
        }
        let mid = f64::midpoint(low, high);
        if columns_needed(layout, mid) > ncol {
            low = mid;
        } else {
            high = mid;
        }
    }
    high
}

/// Columns of the height `box_h` the lines take.
fn columns_needed(layout: &[ParaLayout], box_h: f64) -> usize {
    let mut cols = 1;
    let mut y = 0.0;
    for (pi, para) in layout.iter().enumerate() {
        for (li, line) in para.lines.iter().enumerate() {
            let before = if li == 0 { line.space_before } else { 0.0 };
            if y + before + line.height > box_h && y > 0.0 {
                cols += 1;
                y = 0.0;
            } else {
                y += before;
            }
            y += line.height;
        }
        if pi + 1 < layout.len() {
            y += para.space_after;
        }
    }
    if y > box_h {
        cols += 1;
    }
    cols
}

#[allow(clippy::too_many_arguments)]
fn layout_all(
    body: &TextBody,
    stack: &TextStyleStack,
    col_w: f64,
    wrap: bool,
    scale: f64,
    reduction: f64,
    env: &TextEnv<'_>,
    fonts: &mut FontManager,
) -> Vec<ParaLayout> {
    let mut out = Vec::new();
    // Auto-numbering counters per level (§21.1.2.4.1).
    let mut counters: [Option<(String, i32)>; 9] = Default::default();
    for (i, p) in body.paragraphs.iter().enumerate() {
        let ppr = stack.paragraph(p);
        let lvl = ppr.lvl.unwrap_or(0).min(8) as usize;
        let num = match &ppr.bullet {
            Some(Bullet::AutoNum { scheme, start_at }) if !p.text().trim().is_empty() => {
                let n = match &counters[lvl] {
                    Some((s, n)) if s == scheme => n + 1,
                    _ => start_at.unwrap_or(1),
                };
                counters[lvl] = Some((scheme.clone(), n));
                for c in counters.iter_mut().skip(lvl + 1) {
                    *c = None;
                }
                Some(n)
            }
            _ => {
                if !p.text().trim().is_empty() {
                    // Deeper lists start again as well (measured, layout round 18).
                    counters[lvl..].fill(None);
                }
                None
            }
        };
        let width = if wrap { col_w } else { f64::MAX / 4.0 };
        out.push(layout_paragraph(
            p,
            &ppr,
            width,
            wrap,
            scale,
            reduction,
            num,
            env,
            fonts,
            i == 0,
        ));
    }
    out
}

/// Side of a picture bullet against the font size.
const BLIP_SIZE: f64 = 0.8;

/// The glow of a piece, as outlines: it is no text to read, select or animate.
fn emit_glow(
    fonts: &mut FontManager,
    p: &Piece,
    x: f64,
    place: (f64, f64),
    out: &mut Vec<Command>,
) {
    let Some(glow) = p.style.effects.as_ref().and_then(|e| e.only_glow()) else {
        return;
    };
    let mut lit = p.clone();
    lit.style.effects = Some(Arc::new(glow));
    let mut all = Vec::new();
    emit(fonts, &lit, x, place, &mut all, &mut Vec::new());
    for (i, c) in all.iter().enumerate() {
        if !matches!(c, Command::BlurPath { .. }) {
            continue;
        }
        // Upright letters of a column are drawn turned back.
        let turn = (i.checked_sub(1).and_then(|i| all.get(i)))
            .filter(|c| matches!(c, Command::PushTransform { .. }));
        out.extend(turn.cloned());
        out.push(c.clone());
        out.extend(turn.map(|_| Command::PopTransform));
    }
}

fn emit(
    fonts: &mut FontManager,
    p: &Piece,
    x: f64,
    (baseline, mid): (f64, f64),
    out: &mut Vec<Command>,
    fx: &mut Vec<TextFx>,
) {
    if let Some(g) = &p.math {
        for (rx, ry, face, size, text, glyphs) in &g.runs {
            out.push(Command::Glyphs {
                face: face.0,
                size: *size,
                x: x as f32 + rx,
                y: baseline as f32 + ry,
                color: p.style.color,
                text: text.clone(),
                glyphs: glyphs
                    .iter()
                    .map(|&(id, dx, dy, cluster)| Glyph(id, dx, dy, cluster))
                    .collect(),
            });
        }
        for &(x1, y1, x2, y2, width) in &g.rules {
            out.push(Command::Line {
                x1: x as f32 + x1,
                y1: baseline as f32 + y1,
                x2: x as f32 + x2,
                y2: baseline as f32 + y2,
                width,
                color: p.style.color,
                dash: None,
            });
        }
        return;
    }
    if let Some(image) = &p.blip {
        // A square on the line; the renderer gives it the proportions of the picture.
        let side = p.style.size * BLIP_SIZE;
        out.push(Command::Image {
            x: x as f32,
            y: (baseline - side * 0.95) as f32,
            w: side as f32,
            h: side as f32,
            image: image.clone(),
            crop: None,
            rotation: 0.0,
        });
        return;
    }
    // A tab has no glyph (its underline is drawn).
    let text = p.text.trim_end_matches(['\n', '\r']);
    if text.is_empty() {
        return;
    }
    let st = &p.style;
    if st.stacked {
        emit_stacked(fonts, p, text, (x, mid - st.baseline), out, fx);
        return;
    }
    let y = baseline - st.baseline;
    let mut gx = 0.0_f64;
    let parts = if st.east {
        directions(text)
            .into_iter()
            .flat_map(|(r, up)| {
                let runs = fonts.itemize(st.face, &text[r.clone()]);
                runs.into_iter()
                    .map(move |(x, face)| (r.start + x.start..r.start + x.end, face, up))
            })
            .collect::<Vec<_>>()
    } else {
        let runs = fonts.itemize(st.face, text);
        runs.into_iter().map(|(r, face)| (r, face, false)).collect()
    };
    for (range, face, up) in parts {
        if up {
            gx += emit_east(fonts, st, (face, &text[range]), (x + gx, y), out, fx);
            continue;
        }
        let sub = &text[range.clone()];
        let upem = f64::from(fonts.info(face).units_per_em.max(1));
        let k = st.size / upem * st.adv(face);
        let shaped = shaped(fonts, st, face, sub);
        let mut glyphs = Vec::with_capacity(shaped.len());
        let mut adv = 0.0_f64;
        // Letter spacing so far.
        let mut gap = 0.0_f64;
        let mut last = None;
        for (g, advance) in shaped {
            if last.is_some_and(|c| c != g.cluster) {
                gap += st.track;
            }
            last = Some(g.cluster);
            glyphs.push(Glyph(
                g.glyph_id,
                (adv + f64::from(g.x_offset) * k + gap) as f32,
                (-f64::from(g.y_offset) * k) as f32,
                g.cluster,
            ));
            adv += advance;
        }
        let place = (x + gx, y, adv + gap);
        draw_glyphs(fonts, st, (face, sub), place, glyphs, false, out, fx);
        gx += adv + gap + if last.is_some() { st.track } else { 0.0 };
    }
    let info = fonts.info(st.face);
    let upem = f64::from(info.units_per_em.max(1));
    let k = st.size / upem;
    let thick = (f64::from(info.underline_thickness) * k).max(0.5);
    let w = p.width - p.trailing;
    // §21.1.2.3.9 rPr@u / rPr@strike
    if st.underline {
        let uy = y - f64::from(info.underline_position) * k;
        out.push(line_cmd(x, uy, x + w, thick, st.color));
    }
    if st.strike {
        let sy = y - f64::from(info.strikeout_position) * k;
        out.push(line_cmd(x, sy, x + w, thick, st.color));
    }
}

/// Draws the glyphs of `text`, `width` wide, from (`x`, `y`) with the effects around them,
/// filled or as outlines. `upright` ones lie
/// in the page's own directions: the text there is turned back by 90°, (`x`, `y`) → (`y`, −`x`).
#[allow(clippy::too_many_arguments)]
fn draw_glyphs(
    fonts: &FontManager,
    st: &Style,
    (face, sub): (FaceId, &str),
    (x, y, width): (f64, f64, f64),
    glyphs: Vec<Glyph>,
    upright: bool,
    out: &mut Vec<Command>,
    fx: &mut Vec<TextFx>,
) {
    let path = |at: (f64, f64)| {
        let segs = glyph_path(fonts, face, st.size, at, &glyphs);
        if upright {
            segs.into_iter().map(turned_back).collect::<Vec<_>>()
        } else {
            segs
        }
    };
    let back = [0.0, -1.0, 1.0, 0.0, 0.0, 0.0];
    let filled = st.color.3 > 0 || st.fx.as_ref().is_some_and(|f| f.fill.is_some());
    // The outline has the effects of the letters, too (measured on the reference app).
    let line = st.fx.as_ref().and_then(|f| f.line.as_ref());
    let own = glyphs.clone();
    let around = (st.effects.as_ref())
        .filter(|_| filled && !sub.trim().is_empty())
        .map(|e| {
            let letters = effects::Letters {
                face,
                glyphs: &own,
                x,
                y,
                width,
                size: st.size,
                color: st.color,
                outline: line.map_or(0.0, |l| l.w.unwrap_or(9_525) as f64 / EMU_PT),
                fx: st.fx.as_ref(),
                ascent: effects::ascent(fonts, st),
            };
            (e, letters)
        });
    if let Some((e, letters)) = &around {
        if upright {
            out.push(Command::PushTransform { m: back });
        }
        e.behind(fonts, letters, out, fx);
        if upright {
            out.push(Command::PopTransform);
        }
    }
    if let (Some(f), false) = (&st.fx, sub.trim().is_empty()) {
        // WordArt fill / outline: the glyph outlines as a path, painted by the caller.
        fx.push(TextFx {
            index: out.len(),
            fx: f.clone(),
            copy: false,
        });
        out.push(Command::Path {
            segs: path((x, y)),
            fill: (st.color.3 > 0).then_some(bo_render::Paint::Solid { color: st.color }),
            stroke: None,
        });
    } else if !sub.trim().is_empty() && st.color.3 > 0 {
        if upright {
            out.push(Command::PushTransform { m: back });
        }
        if st.synth_bold {
            // Simulated bold: the run again, smeared to the right.
            out.push(Command::Glyphs {
                face: face.0,
                size: st.size as f32,
                x: (x + st.size * SYNTH_BOLD_SMEAR) as f32,
                y: y as f32,
                color: st.color,
                text: sub.to_owned(),
                glyphs: glyphs.clone(),
            });
        }
        out.push(Command::Glyphs {
            face: face.0,
            size: st.size as f32,
            x: x as f32,
            y: y as f32,
            color: st.color,
            text: sub.to_owned(),
            glyphs,
        });
        if upright {
            out.push(Command::PopTransform);
        }
    }
    if let Some((e, letters)) = &around {
        if upright {
            out.push(Command::PushTransform { m: back });
        }
        e.over(fonts, letters, out);
        if upright {
            out.push(Command::PopTransform);
        }
    }
}

/// Space above the baseline in the square of an East Asian letter, against its size (JIS X 4051:
/// 0.88 above, 0.12 below).
const EAST_ASCENT: f64 = 0.88;

/// Length an upright letter of `eaVert` / `mongolianVert` text takes down the line, and how far
/// its baseline is below its top: the vertical metrics of the font (`vmtx`: the advance height;
/// the top side bearing above the top of the letter). Measured on the reference app, 18 and
/// 36 pt, both directions: six fonts 1.000 of the size, Malgun Gothic 1.0625, STKaiti 1.301.
/// A font without them (not measured): the square of [`EAST_ASCENT`].
fn upright(fonts: &FontManager, face: FaceId, glyph: u16, size: f64) -> (f64, f64) {
    let id = bo_text::ttf::GlyphId(glyph);
    let own = fonts.face(face).and_then(|f| {
        let length = f.glyph_ver_advance(id).filter(|a| *a > 0)?;
        let k = size / f64::from(f.units_per_em().max(1));
        let top = (f.glyph_ver_side_bearing(id))
            .zip(f.glyph_bounding_box(id))
            .map_or(EAST_ASCENT * size, |(above, b)| {
                (f64::from(above) + f64::from(b.y_max)) * k
            });
        Some((f64::from(length) * k, top))
    });
    own.unwrap_or((size, EAST_ASCENT * size))
}

/// How far the middle of the upright letters of `face` is above the baseline of the line. The
/// Windows box of the font (`OS/2.usWin*`) lies in the middle of the line of 1.2 × the size, the
/// letters in the middle of its typographic box (`OS/2.sTypo*`) in there. Measured on the
/// reference app in eight fonts: seven within 0.01 of the size, Microsoft YaHei 0.03 off.
fn upright_middle(fonts: &FontManager, face: FaceId, size: f64) -> f64 {
    let square = (EAST_ASCENT - 0.5) * size;
    let Some(f) = fonts.face(face).filter(|f| f.tables().vmtx.is_some()) else {
        return square;
    };
    let (Some(up), Some(down)) = (f.typographic_ascender(), f.typographic_descender()) else {
        return square;
    };
    let k = size / f64::from(f.units_per_em().max(1));
    let (asc, desc) = face_metrics(fonts, face, size);
    // The line shares its height in the proportion of the two ([`single_line`]).
    let line = (asc - desc) / 2.0 * (size * 1.2 / (asc + desc).max(1e-6) - 1.0);
    line + f64::midpoint(f64::from(up), f64::from(down)) * k
}

/// Draws letters of East Asia upright in a line running down, from (`x`, `y`) on its baseline;
/// answers how far the line went on. Each fills its square: the middle of the letters is over
/// that of the squares the line has for them when they lie.
fn emit_east(
    fonts: &mut FontManager,
    st: &Style,
    (face, sub): (FaceId, &str),
    (x, y): (f64, f64),
    out: &mut Vec<Command>,
    fx: &mut Vec<TextFx>,
) -> f64 {
    let k = st.size / f64::from(fonts.info(face).units_per_em.max(1)) * st.adv(face);
    let mid = y - upright_middle(fonts, face, st.size);
    let shaped = glyph_advances(fonts, st, face, sub);
    let mut gone = 0.0;
    let mut i = 0;
    while i < shaped.len() {
        let at = shaped[i].0.cluster;
        let n = shaped[i..]
            .iter()
            .take_while(|(g, ..)| g.cluster == at)
            .count();
        let end = shaped
            .get(i + n)
            .map_or(sub.len(), |(g, ..)| g.cluster as usize);
        let mut width = 0.0;
        let mut glyphs = Vec::with_capacity(n);
        for (g, advance, _) in &shaped[i..i + n] {
            glyphs.push(Glyph(
                g.glyph_id,
                (width + f64::from(g.x_offset) * k) as f32,
                (-f64::from(g.y_offset) * k) as f32,
                0,
            ));
            width += advance;
        }
        let letter = sub.get(at as usize..end).unwrap_or_default();
        let (length, ascent) = upright(fonts, face, shaped[i].0.glyph_id, st.size);
        let place = (-mid - width / 2.0, x + gone + ascent, width);
        draw_glyphs(fonts, st, (face, letter), place, glyphs, true, out, fx);
        // As [`shaped`] counts it.
        gone += length + st.track;
        i += n;
    }
    gone
}

/// A segment of an upright letter in the directions of the turned text around it.
fn turned_back(s: PathSeg) -> PathSeg {
    match s {
        PathSeg::M(x, y) => PathSeg::M(y, -x),
        PathSeg::L(x, y) => PathSeg::L(y, -x),
        PathSeg::Q(a, b, x, y) => PathSeg::Q(b, -a, y, -x),
        PathSeg::C(a, b, c, d, x, y) => PathSeg::C(b, -a, d, -c, y, -x),
        PathSeg::Z => PathSeg::Z,
    }
}

/// Draws a piece of stacked text ([`Cell`]) from `x` along the line, `mid` its middle across.
fn emit_stacked(
    fonts: &mut FontManager,
    p: &Piece,
    text: &str,
    (x, mid): (f64, f64),
    out: &mut Vec<Command>,
    fx: &mut Vec<TextFx>,
) {
    let st = &p.style;
    let info = fonts.info(st.face);
    let k = st.size / f64::from(info.units_per_em.max(1));
    let thick = (f64::from(info.underline_thickness) * k).max(0.5);
    let under = f64::from(info.underline_position) * k;
    let strike = f64::from(info.strikeout_position) * k;
    let mut gx = x;
    for (range, face) in fonts.itemize(st.face, text) {
        let sub = &text[range];
        let (asc, desc) = face_metrics(fonts, face, st.size);
        let k = st.size / f64::from(fonts.info(face).units_per_em.max(1)) * st.adv(face);
        let cells = cells(fonts, st, face, sub);
        let mut i = 0;
        while i < cells.len() {
            // Letters of one direction together, but each upright one has its effects.
            let upright = cells[i].upright;
            let alone = upright && st.effects.is_some();
            let n = cells[i..]
                .iter()
                .take_while(|c| c.upright == upright)
                .take(if alone { 1 } else { usize::MAX })
                .count();
            let from = cells[i].at;
            let to = cells.get(i + n).map_or(sub.len(), |c| c.at);
            // Where the first letter stands: across and along the line.
            let start = gx;
            let mut glyphs = Vec::new();
            for c in &cells[i..i + n] {
                for (g, at) in &c.glyphs {
                    let (dx, dy) = if upright {
                        (at - c.width / 2.0, gx - start)
                    } else {
                        (gx - start + at, 0.0)
                    };
                    glyphs.push(Glyph(
                        g.glyph_id,
                        (dx + f64::from(g.x_offset) * k) as f32,
                        (dy - f64::from(g.y_offset) * k) as f32,
                        g.cluster - from as u32,
                    ));
                }
                if st.strike {
                    // Each letter is struck through on its own (measured).
                    let along = gx + c.length - desc - strike;
                    out.push(Command::Line {
                        x1: along as f32,
                        y1: (mid - c.width / 2.0) as f32,
                        x2: along as f32,
                        y2: (mid + c.width / 2.0) as f32,
                        width: thick as f32,
                        color: st.color,
                        dash: None,
                    });
                }
                gx += c.length + st.track;
            }
            let run = (face, &sub[from..to]);
            if upright {
                let foot = start + (asc + desc) * STACK_PITCH - desc;
                // Glyphs count from the middle of the column.
                let left = cells[i].width / 2.0;
                for g in &mut glyphs {
                    g.1 += left as f32;
                }
                let place = (-mid - left, foot, cells[i].width);
                draw_glyphs(fonts, st, run, place, glyphs, true, out, fx);
            } else {
                let y = mid + (asc - desc) / 2.0;
                draw_glyphs(
                    fonts,
                    st,
                    run,
                    (start, y, gx - start),
                    glyphs,
                    false,
                    out,
                    fx,
                );
            }
            i += n;
        }
    }
    // §21.1.2.3.9 rPr@u: at the left of the column.
    if st.underline {
        let (asc, desc) = metrics(fonts, st);
        let y = mid + (asc - desc) / 2.0 - under;
        out.push(line_cmd(x, y, x + p.width - p.trailing, thick, st.color));
    }
}

fn line_cmd(x1: f64, y: f64, x2: f64, width: f64, color: Rgba) -> Command {
    Command::Line {
        x1: x1 as f32,
        y1: y as f32,
        x2: x2 as f32,
        y2: y as f32,
        width: width as f32,
        color,
        dash: None,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        auto_number, cells, column_height, draw_text, layout_all, measure, prefix_advances,
        push_piece, style_for, symbol_bullet, symbol_letter, text_geometry, turned_body, CaretLine,
        ParaLayout, Piece, Style, TextEnv, TextGeometry, WordCursor, GEOMETRY_MEASURES,
        LONG_WORD_CHARS,
    };
    use crate::inherit::TextStyleStack;
    use bo_model::slide::{
        Attrs, BodyProps, Bullet, ParaProps, Paragraph, RunProps, Spacing, TabStop, TextBody,
        TextFont, TextRun,
    };
    use bo_render::{Command, Rgba};
    use bo_text::FontManager;

    fn fonts_and_style() -> (FontManager, Style) {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        let mut fm = FontManager::new();
        assert!(fm.add_fonts_from_dir(&dir) > 0, "bundled fonts missing");
        let face = fm.resolve("Calibri", false, false).expect("face");
        let st = Style {
            face,
            size: 20.0,
            color: Rgba(0, 0, 0, 255),
            underline: false,
            strike: false,
            baseline: 0.0,
            fx: None,
            effects: None,
            synth_bold: false,
            stand_in: 1.0,
            highlight: None,
            track: 0.0,
            kern: false,
            stacked: false,
            east: false,
            document: false,
        };
        (fm, st)
    }

    fn word(n: usize) -> String {
        (0..n)
            .map(|i| char::from(b'a' + u8::try_from(i * 7 % 26).unwrap_or(0)))
            .collect()
    }

    /// Cut `text` into lines `room` points wide; the lines and the time taken.
    fn cut(
        fm: &mut FontManager,
        st: &Style,
        text: &str,
        room: f64,
    ) -> (Vec<Piece>, std::time::Duration) {
        let t = std::time::Instant::now();
        let mut pieces = Vec::new();
        push_piece(&mut pieces, text, st, fm, (0, text.chars().count()));
        let mut cur = WordCursor::new(pieces.remove(0), fm);
        let mut lines = Vec::new();
        loop {
            let (head, more) = cur.next_line(room, true, fm);
            lines.extend(head);
            if !more {
                break;
            }
        }
        (lines, t.elapsed())
    }

    #[test]
    fn letters_of_symbol_fonts_are_the_bullets_they_look_like() {
        assert_eq!(symbol_bullet("Wingdings", "\u{A7}"), Some("\u{25AA}"));
        assert_eq!(symbol_bullet("Wingdings", "\u{F0FC}"), Some("\u{2713}"));
        assert_eq!(symbol_bullet("Symbol", "\u{B7}"), Some("\u{2022}"));
        assert_eq!(symbol_bullet("Arial", "\u{A7}"), None);
        assert_eq!(symbol_bullet("Wingdings", "ab"), None);
        assert_eq!(symbol_bullet("Wingdings 3", "\u{F075}"), Some("\u{25BA}"));
        assert_eq!(symbol_letter("Wingdings", "\u{A7}"), Some('\u{F0A7}'));
        assert_eq!(symbol_letter("Arial", "\u{A7}"), None);
    }

    #[test]
    fn a_long_word_breaks_where_it_overflows() {
        let (mut fm, st) = fonts_and_style();
        let text = word(500);
        let (lines, _) = cut(&mut fm, &st, &text, 200.0);
        assert!(lines.len() > 5);
        let mut src = 0;
        for (i, l) in lines.iter().enumerate() {
            // Contiguous source ranges, each line as wide as fits and no wider.
            assert_eq!(l.src.0, src);
            src = l.src.1;
            assert!(
                measure(&mut fm, &st, &l.text) <= 200.0,
                "line {i} overflows"
            );
            if i + 1 < lines.len() {
                let next = lines[i + 1].text.chars().next().unwrap_or('a');
                let more = format!("{}{next}", l.text);
                assert!(measure(&mut fm, &st, &more) > 200.0, "line {i} is short");
            }
        }
        assert_eq!(src, 500);
        assert_eq!(
            lines.iter().map(|l| l.text.as_str()).collect::<String>(),
            text
        );
    }

    /// §21.1.2.3.9 rPr@kern and the 1/576 inch the widths of characters are rounded to.
    #[test]
    fn widths_are_whole_eighths_and_kerning_comes_on_top() {
        let (mut fm, mut st) = fonts_and_style();
        for size in [10.5, 12.0, 17.0, 20.0] {
            st.size = size;
            st.kern = false;
            for text in ["n", "To", "Quy trình", "AVA y,"] {
                let w = measure(&mut fm, &st, text) * 8.0;
                assert!((w - w.round()).abs() < 1e-6, "{text} {size}: {w}");
            }
        }
        let loose = measure(&mut fm, &st, "AVAVAV");
        st.kern = true;
        let tight = measure(&mut fm, &st, "AVAVAV");
        assert!(tight < loose - 1.0, "{tight} {loose}");
        let cum = prefix_advances(&mut fm, &st, "AVAVAV");
        assert!((cum[6] - tight).abs() < 1e-6);
    }

    /// A font with the older `kern` table is kerned by it, another by `GPOS`.
    #[test]
    fn older_kerning_table_comes_first() {
        let (mut fm, mut st) = fonts_and_style();
        st.kern = true;
        assert!(super::glyph_advances(&mut fm, &st, st.face, "AV")[0].2 < -0.1);
        st.face = fm.resolve("Arial", false, false).expect("face");
        let kern = super::glyph_advances(&mut fm, &st, st.face, "AVT\u{1ebf}");
        let expected = [-152.0 * 20.0 / 2048.0, 0.0, 0.0, 0.0];
        assert_eq!(kern.len(), 4);
        for ((_, _, k), e) in kern.iter().zip(expected) {
            assert!((k - e).abs() < 1e-9, "{k} {e}");
        }
    }

    /// The pair of a space and the letter after it is kerned across the end of a word.
    #[test]
    fn a_space_is_kerned_with_the_next_word() {
        let (mut fm, mut st) = fonts_and_style();
        st.kern = true;
        st.face = fm.resolve("Arial", false, false).expect("face");
        let piece = |fm: &mut FontManager, next: char| {
            let mut cur = Vec::new();
            push_piece(&mut cur, "nn ", &st, fm, (0, 3));
            let mut p = cur.remove(0);
            let plain = (p.width, p.trailing);
            super::kern_over_space(&mut p, next, fm);
            (p.width - plain.0, p.trailing - plain.1)
        };
        let (width, trailing) = piece(&mut fm, 'A');
        let expected = -113.0 * 20.0 / 2048.0;
        assert!((width - expected).abs() < 1e-6, "{width} {expected}");
        assert!((trailing - expected).abs() < 1e-6);
        let (width, _) = piece(&mut fm, 'n');
        assert!(width.abs() < 1e-9, "{width}");
    }

    /// Kerned text needs room for its width rounded up to 1/8 pt.
    #[test]
    fn a_kerned_line_is_rounded_up_against_the_room() {
        let (mut fm, mut st) = fonts_and_style();
        st.kern = true;
        let text = "Ta To";
        let width = measure(&mut fm, &st, text);
        let up = (width * 8.0).ceil() / 8.0;
        assert!(up - width > 0.01, "{width}");
        let env = TextEnv {
            theme: None,
            colors: bo_drawingml::color::ColorContext::default(),
            slide_number: 1,
            part: "",
            rels: &[],
            followed: &[],
            stacked: false,
            east: false,
            whole: false,
            document: false,
        };
        let body = TextBody {
            body_pr: BodyProps {
                l_ins: Some(0),
                r_ins: Some(0),
                ..BodyProps::default()
            },
            list_style: None,
            paragraphs: vec![Paragraph {
                props: None,
                runs: vec![TextRun::Run {
                    text: text.into(),
                    props: RunProps {
                        sz: Some(2000),
                        attrs: vec![("kern".into(), "1200".into())],
                        latin: Some(TextFont {
                            typeface: "Calibri".into(),
                            attrs: Attrs::default(),
                        }),
                        ..RunProps::default()
                    },
                }],
                end_props: None,
            }],
        };
        let stack = TextStyleStack::default();
        let mut lines = |room: f64| {
            let rect = [0.0, 0.0, room, 200.0];
            text_geometry(&body, &body.body_pr, &stack, rect, &env, &mut fm)
                .lines
                .len()
        };
        assert_eq!((lines(up), lines(f64::midpoint(width, up))), (1, 2));
    }

    /// Baselines of `n` lines of 20 pt text at `spacing`, from the top of the text.
    fn baselines(spacing: Option<bo_model::slide::Spacing>, sizes: &[i32]) -> Vec<(f64, f64)> {
        let (mut fm, _) = fonts_and_style();
        let run = |sz: &i32| TextRun::Run {
            text: "Hx".into(),
            props: RunProps {
                sz: Some(*sz),
                latin: Some(TextFont {
                    typeface: "Calibri".into(),
                    attrs: Attrs::default(),
                }),
                ..RunProps::default()
            },
        };
        let line = Paragraph {
            props: Some(ParaProps {
                ln_spc: spacing,
                ..ParaProps::default()
            }),
            runs: sizes.iter().map(run).collect(),
            end_props: None,
        };
        let body = TextBody {
            body_pr: BodyProps {
                t_ins: Some(0),
                ..BodyProps::default()
            },
            list_style: None,
            paragraphs: vec![line.clone(), line],
        };
        let env = TextEnv {
            theme: None,
            colors: bo_drawingml::color::ColorContext::default(),
            slide_number: 1,
            part: "",
            rels: &[],
            followed: &[],
            stacked: false,
            east: false,
            whole: false,
            document: false,
        };
        let rect = [0.0, 0.0, 300.0, 200.0];
        let stack = TextStyleStack::default();
        text_geometry(&body, &body.body_pr, &stack, rect, &env, &mut fm)
            .lines
            .iter()
            .map(|l| (l.baseline, l.height))
            .collect()
    }

    /// a14:m: a low equation takes a line of text, a higher one has room above (measured).
    #[test]
    fn equations_stand_on_lines_of_text() {
        let line = |asc: f32, desc: f32| {
            let g = bo_layout::EquationGlyphs {
                asc,
                desc,
                ..bo_layout::EquationGlyphs::default()
            };
            super::equation_line(&g, 20.0)
        };
        for low in [(14.0, 4.0), (17.2, 4.0), (17.8, 6.8)] {
            assert_eq!(line(low.0, low.1), (0.973 * 20.0, 0.227 * 20.0));
        }
        // Fractions, in a line of text and alone.
        assert!((line(19.0, 10.3).0 - 21.92).abs() < 0.01);
        let (asc, desc) = line(24.7, 13.6);
        assert!((asc - 27.62).abs() < 0.01 && (desc - 13.6).abs() < 0.01);
    }

    /// §21.1.2.2.5 lnSpc: single spacing is 1.2 × the size whatever the font; the baseline
    /// of closer and wider lines is measured (layout round 18).
    #[test]
    fn a_line_is_one_fifth_higher_than_its_text() {
        use bo_model::slide::Spacing::{Percent, Points};
        for (spacing, height) in [
            (None, 24.0),
            (Some(Percent(90_000)), 21.6),
            (Some(Percent(150_000)), 36.0),
            (Some(Points(3000)), 30.0),
        ] {
            let l = baselines(spacing, &[2000]);
            assert!((l[0].1 - height).abs() < 1e-6, "{l:?}");
            assert!((l[1].0 - l[0].0 - height).abs() < 1e-6, "{l:?}");
        }
        let at = |s| baselines(s, &[2000])[0].0;
        let single = at(None);
        assert!((at(Some(Percent(90_000))) - (single - 2.4)).abs() < 1e-6);
        assert!((at(Some(Percent(50_000))) - 9.0).abs() < 1e-6);
        assert!((at(Some(Percent(150_000))) - 27.0).abs() < 1e-6);
        // The largest text of a line gives its height.
        assert!((baselines(None, &[1200, 3000])[0].1 - 36.0).abs() < 1e-6);
    }

    /// Text of a drawing in a document: the font's own lines, room of wider lines under them, text
    /// too high for the shape from its top on, any width that fits (measured, layout round 20).
    #[test]
    fn drawings_of_documents_have_the_lines_of_the_document() {
        let (mut fm, _) = fonts_and_style();
        let mut lines_in = |font: &str, document: bool, spacing: i32, width: f64, height: f64| {
            let env = TextEnv {
                theme: None,
                colors: bo_drawingml::color::ColorContext::default(),
                slide_number: 1,
                part: "",
                rels: &[],
                followed: &[],
                stacked: false,
                east: false,
                whole: false,
                document,
            };
            let run = |text: &str| TextRun::Run {
                text: text.into(),
                props: RunProps {
                    sz: Some(1800),
                    latin: Some(TextFont {
                        typeface: font.into(),
                        attrs: Attrs::default(),
                    }),
                    ..RunProps::default()
                },
            };
            let body = TextBody {
                paragraphs: vec![Paragraph {
                    props: Some(ParaProps {
                        ln_spc: Some(Spacing::Percent(spacing)),
                        ..ParaProps::default()
                    }),
                    runs: vec![run("minh hoi nhom hoi minh")],
                    end_props: None,
                }],
                ..TextBody::default()
            };
            let bp = BodyProps {
                l_ins: Some(0),
                t_ins: Some(0),
                r_ins: Some(0),
                b_ins: Some(0),
                anchor: Some("ctr".into()),
                ..BodyProps::default()
            };
            let rect = [0.0, 0.0, width, height];
            let stack = TextStyleStack::default();
            let a = super::arrange(&body, &bp, &stack, rect, &env, &mut fm, super::Fit::Stored);
            a.lines.iter().map(|l| l.baseline).collect::<Vec<_>>()
        };
        let near = |a: f64, b: f64| assert!((a - b).abs() < 0.02, "{a} and not {b}");
        // Tinos has the external leading of Times New Roman, 0.042 em, above the text.
        near(
            lines_in("Times New Roman", true, 100_000, 110.0, 20.0)[0],
            (0.891_113 + 0.042_480) * 18.0,
        );
        let mut set = |document, spacing, width, height| {
            lines_in("Calibri", document, spacing, width, height)
        };
        // Carlito has the 0.952 and 0.269 em of Calibri: 21.97 pt at 18 pt, not 21.6.
        let (asc, line) = (0.952_148 * 18.0, 1.220_703 * 18.0);
        let one = set(true, 100_000, 110.0, 20.0);
        assert_eq!(one.len(), 2);
        near(one[0], asc);
        near(one[1] - one[0], line);
        assert!(
            set(false, 100_000, 110.0, 20.0)[0] < 10.0,
            "a slide centres it"
        );
        let wide = set(true, 150_000, 110.0, 20.0);
        near(wide[0], asc);
        near(wide[1] - wide[0], 1.5 * line);
        near(set(true, 90_000, 110.0, 20.0)[0], 0.9 * asc);
        // In the middle with the room under the last line.
        near(set(true, 150_000, 110.0, 100.0)[0], 50.0 - 1.5 * line + asc);
    }

    /// Without a theme the text of a document's drawing is in Arial (measured).
    #[test]
    fn drawings_of_documents_without_a_theme_have_a_sans_serif_font() {
        let (mut fm, _) = fonts_and_style();
        let mut face = |document: bool, latin: Option<&str>| {
            let env = TextEnv {
                theme: None,
                colors: bo_drawingml::color::ColorContext::default(),
                slide_number: 1,
                part: "",
                rels: &[],
                followed: &[],
                stacked: false,
                east: false,
                whole: false,
                document,
            };
            let rp = RunProps {
                latin: latin.map(|f| TextFont {
                    typeface: f.into(),
                    attrs: Attrs::default(),
                }),
                ..RunProps::default()
            };
            style_for(&rp, 1.0, &env, &mut fm).unwrap().face
        };
        let arial = face(true, Some("Arial"));
        assert_eq!(face(true, None), arial);
        assert_eq!(face(true, Some("+mn-lt")), arial);
        assert_ne!(face(true, Some("Times New Roman")), arial);
    }

    /// §21.1.2.3.9 rPr@kern: the size the limit is held against.
    #[test]
    fn kerning_starts_at_the_full_size_of_raised_text() {
        let (mut fm, _) = fonts_and_style();
        let env = TextEnv {
            theme: None,
            colors: bo_drawingml::color::ColorContext::default(),
            slide_number: 1,
            part: "",
            rels: &[],
            followed: &[],
            stacked: false,
            east: false,
            whole: false,
            document: false,
        };
        let mut kerned = |kern: &str, sz: i32, baseline: Option<i32>, scale: f64| {
            let rp = RunProps {
                sz: Some(sz),
                baseline,
                attrs: vec![("kern".into(), kern.into())],
                ..RunProps::default()
            };
            style_for(&rp, scale, &env, &mut fm).unwrap().kern
        };
        assert!(kerned("1200", 1200, None, 1.0) && !kerned("1200", 1150, None, 1.0));
        assert!(!kerned("0", 4000, None, 1.0) && kerned("1", 600, None, 1.0));
        assert!(
            kerned("1200", 1200, Some(30_000), 1.0) && !kerned("1200", 1100, Some(-25_000), 1.0)
        );
        // 13 pt at 92.5 % is drawn in 12 pt, 12 pt in 11.
        assert!(kerned("1200", 1300, None, 0.925) && !kerned("1200", 1200, None, 0.925));
    }

    /// Geometry of paragraphs of 14 pt text in a 70 × 240 pt shape.
    fn shape_lines(bp: &BodyProps, algn: Option<&str>, texts: &[&str]) -> TextGeometry {
        let (mut fm, _) = fonts_and_style();
        let env = TextEnv {
            theme: None,
            colors: bo_drawingml::color::ColorContext::default(),
            slide_number: 1,
            part: "",
            rels: &[],
            followed: &[],
            stacked: false,
            east: false,
            whole: false,
            document: false,
        };
        let paragraph = |t: &&str| Paragraph {
            props: algn.map(|a| ParaProps {
                algn: Some(a.into()),
                ..ParaProps::default()
            }),
            runs: vec![TextRun::Run {
                props: RunProps {
                    sz: Some(1400),
                    ..RunProps::default()
                },
                text: (*t).to_owned(),
            }],
            end_props: None,
        };
        let body = TextBody {
            body_pr: bp.clone(),
            list_style: None,
            paragraphs: texts.iter().map(paragraph).collect(),
        };
        let (rect, bp) = turned_body(bp, [0.0, 0.0, 70.0, 240.0], (70.0, 240.0));
        let stack = TextStyleStack::default();
        // Whatever has a place can be drawn.
        let mut drawn = Vec::new();
        draw_text(&body, &bp, &stack, rect, &env, &mut fm, &mut drawn);
        assert_ne!(drawn.len(), 0);
        text_geometry(&body, &bp, &stack, rect, &env, &mut fm)
    }

    /// §21.1.2.1.1 vert: the lines of turned text start at the sides measured on the
    /// reference presentation app (layout round 18).
    #[test]
    fn turned_text_starts_at_its_side() {
        let at = |vert: &str| {
            let bp = BodyProps {
                vert: Some(vert.into()),
                ..BodyProps::default()
            };
            shape_lines(&bp, None, &["one", "two"])
        };
        // Down the page: the first column stands at the right inset, below the top one.
        let g = at("vert");
        assert_eq!(g.lines.len(), 2);
        assert!((g.lines[0].top - 7.2).abs() < 1e-6 && (g.lines[0].xs[0] - 3.6).abs() < 1e-6);
        assert!(g.lines[1].top > g.lines[0].top);
        // Up the page: the first column at the left inset, above the bottom one.
        let g = at("vert270");
        assert!((g.lines[0].top - 7.2).abs() < 1e-6 && (g.lines[0].xs[0] - 3.6).abs() < 1e-6);
        // Columns from the left, seen from the right side of the shape.
        let g = at("mongolianVert");
        let first = &g.lines[0];
        assert!((first.top + first.height - (70.0 - 7.2)).abs() < 1e-6);
        assert!(g.lines[1].top < first.top);
        assert_eq!(g.offset_at(0.0, first.top + 1.0), 0);
        assert_eq!(g.offset_at(0.0, g.lines[1].top + 1.0), 4);
    }

    /// §21.1.2.1.1 numCol: 24 pt lines in a box with room for four of them.
    #[test]
    fn text_too_long_for_its_columns_stands_evenly_in_them() {
        let split = |n: usize, columns: usize| {
            let (mut fm, _) = fonts_and_style();
            let env = TextEnv {
                theme: None,
                colors: bo_drawingml::color::ColorContext::default(),
                slide_number: 1,
                part: "",
                rels: &[],
                followed: &[],
                stacked: false,
                east: false,
                whole: false,
                document: false,
            };
            let line = Paragraph {
                props: None,
                runs: vec![TextRun::Run {
                    text: "x".into(),
                    props: RunProps {
                        sz: Some(2000),
                        ..RunProps::default()
                    },
                }],
                end_props: None,
            };
            let body = TextBody {
                body_pr: BodyProps::default(),
                list_style: None,
                paragraphs: vec![line; n],
            };
            let layout = layout_all(
                &body,
                &TextStyleStack::default(),
                100.0,
                true,
                1.0,
                0.0,
                &env,
                &mut fm,
            );
            (column_height(&layout, 96.0, columns) / 24.0 * 100.0).round() / 100.0
        };
        // Four lines fill the box exactly; what fits is not spread.
        for (n, columns, lines) in [
            (4, 2, 4.0),
            (7, 2, 4.0),
            (8, 2, 4.0),
            (9, 2, 5.0),
            (16, 2, 8.0),
            (13, 3, 5.0),
        ] {
            assert_eq!(split(n, columns), lines, "{n} in {columns}");
        }
    }

    /// §20.1.10.83 wordArtVert: upright letters in cells of 7/6 of the letter height; the
    /// columns run from the left, those of wordArtVertRtl from the right (measured).
    #[test]
    fn stacked_letters_run_down_in_columns() {
        let at = |vert: &str, text: &[&str]| {
            let bp = BodyProps {
                vert: Some(vert.into()),
                ..BodyProps::default()
            };
            shape_lines(&bp, None, text)
        };
        let g = at("wordArtVertRtl", &["iWm", "(i"]);
        let (first, second) = (&g.lines[0], &g.lines[1]);
        let pitch = first.xs[1] - first.xs[0];
        assert!((first.xs[0] - 3.6).abs() < 1e-6);
        assert!((first.xs[3] - first.xs[0] - 3.0 * pitch).abs() < 1e-6);
        // A column is as wide as a letter is high; the first one stands at the right inset.
        assert!(
            (first.height - pitch).abs() < 1e-6,
            "{} {pitch}",
            first.height
        );
        assert!((first.top - 7.2).abs() < 1e-6 && second.top > first.top);
        // A bracket lies on its side and takes its own width.
        assert!(second.xs[1] - second.xs[0] < pitch / 2.0);
        let g = at("wordArtVert", &["iWm", "(i"]);
        assert!((g.lines[0].top + pitch - (70.0 - 7.2)).abs() < 1e-6);
        assert!(g.lines[1].top < g.lines[0].top);
        // Right to left letters stand in reading order.
        let (mut fm, st) = fonts_and_style();
        let at: Vec<usize> = cells(&mut fm, &st, st.face, "שלום")
            .iter()
            .map(|c| c.at)
            .collect();
        assert_eq!(at, [0, 2, 4, 6]);
        for vert in ["wordArtVert", "wordArtVertRtl"] {
            let bp = BodyProps {
                vert: Some(vert.into()),
                ..BodyProps::default()
            };
            let g = shape_lines(&bp, None, &["שלום", "a שלום (1)"]);
            assert!(g.lines.len() >= 2, "{vert}");
        }
    }

    /// §21.1.2.1.1 wrap `none`: text wider than its box is centred over it (measured).
    #[test]
    fn unwrapped_text_sticks_out_on_both_sides() {
        let bp = BodyProps {
            wrap: Some("none".into()),
            ..BodyProps::default()
        };
        let ends = |algn| {
            let g = shape_lines(&bp, Some(algn), &["much wider than its own box"]);
            let xs = &g.lines[0].xs;
            (xs[0], *xs.last().unwrap())
        };
        assert!((ends("l").0 - 7.2).abs() < 1e-6);
        let (a, b) = ends("ctr");
        assert!(a < 0.0 && (a + b - 70.0).abs() < 0.05, "{a} {b}");
        let (a, b) = ends("r");
        assert!(a < 0.0 && (b - 62.8).abs() < 0.05, "{a} {b}");
    }

    /// Lines of `paragraphs` in a box `width` points wide: their text with the bullet.
    fn laid(paragraphs: Vec<Paragraph>, width: f64) -> Vec<ParaLayout> {
        let (mut fm, _) = fonts_and_style();
        let env = TextEnv {
            theme: None,
            colors: bo_drawingml::color::ColorContext::default(),
            slide_number: 1,
            part: "",
            rels: &[],
            followed: &[],
            stacked: false,
            east: false,
            whole: false,
            document: false,
        };
        let body = TextBody {
            body_pr: BodyProps::default(),
            list_style: None,
            paragraphs,
        };
        let stack = TextStyleStack::default();
        layout_all(&body, &stack, width, true, 1.0, 0.0, &env, &mut fm)
    }

    fn line_texts(paragraphs: Vec<Paragraph>, width: f64) -> Vec<String> {
        laid(paragraphs, width)
            .iter()
            .flat_map(|p| &p.lines)
            .map(|l| {
                let text = l.bullet.iter().chain(&l.pieces);
                text.map(|p| p.text.as_str()).collect()
            })
            .collect()
    }

    fn sized(text: &str, sz: i32) -> TextRun {
        TextRun::Run {
            text: text.into(),
            props: RunProps {
                sz: Some(sz),
                ..RunProps::default()
            },
        }
    }

    /// A line may end between two runs as it may inside one.
    #[test]
    fn a_line_may_end_where_a_run_does() {
        let p = Paragraph {
            props: None,
            runs: vec![sized("aaaa bbbb ", 1000), sized("cccccccccccccccc", 2000)],
            end_props: None,
        };
        let lines = line_texts(vec![p], 160.0);
        assert_eq!(lines, ["aaaa bbbb ", "cccccccccccccccc"]);
    }

    /// §21.1.2.4.1 buAutoNum: a paragraph of a higher level starts the lists below it again,
    /// numbered or not (measured, layout round 18).
    #[test]
    fn a_higher_paragraph_starts_deeper_lists_again() {
        let item = |lvl: u8, numbered: bool| Paragraph {
            props: Some(ParaProps {
                lvl: Some(lvl),
                bullet: Some(if numbered {
                    Bullet::AutoNum {
                        scheme: "arabicPeriod".into(),
                        start_at: None,
                    }
                } else {
                    Bullet::Char("-".into())
                }),
                ..ParaProps::default()
            }),
            runs: vec![sized("a", 1000)],
            end_props: None,
        };
        let list = [(1, true), (1, true), (0, false), (2, false), (1, true)];
        let lines = line_texts(list.map(|(l, n)| item(l, n)).to_vec(), 400.0);
        assert_eq!(lines, ["1.a", "2.a", "-a", "-a", "1.a"]);
    }

    /// §21.1.2.4.6 buFont is for characters; a number is in the font of the text (measured).
    #[test]
    fn numbers_are_in_the_font_of_the_text() {
        let font = |name: &str| TextFont {
            typeface: name.into(),
            attrs: Attrs::default(),
        };
        let same_face = |bullet: Bullet| {
            let p = Paragraph {
                props: Some(ParaProps {
                    bullet: Some(bullet),
                    bu_font: Some(Some(font("Times New Roman"))),
                    ..ParaProps::default()
                }),
                runs: vec![TextRun::Run {
                    text: "a".into(),
                    props: RunProps {
                        latin: Some(font("Calibri")),
                        ..RunProps::default()
                    },
                }],
                end_props: None,
            };
            let out = laid(vec![p], 400.0);
            let line = &out[0].lines[0];
            line.bullet.as_ref().unwrap().style.face == line.pieces[0].style.face
        };
        assert!(same_face(Bullet::AutoNum {
            scheme: "arabicPeriod".into(),
            start_at: None,
        }));
        assert!(!same_face(Bullet::Char("-".into())));
    }

    /// One text box holding a run of megabytes without a break opportunity (hostile
    /// files): cutting it into lines is linear, not quadratic, in its length.
    #[test]
    fn cutting_a_huge_word_is_linear() {
        let (mut fm, st) = fonts_and_style();
        let small = word(40_000);
        let big = word(160_000);
        assert!(small.len() > LONG_WORD_CHARS);
        // Warm the face tables up.
        let _ = cut(&mut fm, &st, &word(5_000), 300.0);
        let (a, ta) = cut(&mut fm, &st, &small, 300.0);
        let (b, tb) = cut(&mut fm, &st, &big, 300.0);
        // Summed advances: within kerning of the room.
        assert!(a.iter().all(|l| l.width <= 301.0));
        assert_eq!(b.iter().map(|l| l.text.len()).sum::<usize>(), big.len());
        // 4× the text: 4× the time when linear, 16× when quadratic.
        let ratio = tb.as_secs_f64() / ta.as_secs_f64().max(1e-6);
        assert!(
            ratio < 9.0,
            "{ta:?} for 40 000, {tb:?} for 160 000 characters"
        );
    }

    /// Caret geometry of one paragraph of `text` in a 300 × 40 pt box, and its time.
    fn geometry(fm: &mut FontManager, text: &str) -> (TextGeometry, std::time::Duration) {
        let body = TextBody {
            body_pr: BodyProps::default(),
            list_style: None,
            paragraphs: vec![Paragraph {
                props: None,
                runs: vec![TextRun::Run {
                    props: RunProps {
                        sz: Some(2000),
                        latin: Some(TextFont {
                            typeface: "Calibri".into(),
                            attrs: Attrs::default(),
                        }),
                        ..RunProps::default()
                    },
                    text: text.to_owned(),
                }],
                end_props: None,
            }],
        };
        let env = TextEnv {
            theme: None,
            colors: bo_drawingml::color::ColorContext::default(),
            slide_number: 1,
            part: "",
            rels: &[],
            followed: &[],
            stacked: false,
            east: false,
            whole: false,
            document: false,
        };
        let t = std::time::Instant::now();
        let g = text_geometry(
            &body,
            &body.body_pr,
            &TextStyleStack::default(),
            [0.0, 0.0, 300.0, 40.0],
            &env,
            fm,
        );
        (g, t.elapsed())
    }

    /// The lines of `runs` in a paragraph with `props`, in a box of 300 pt without insets.
    fn lines_of(props: ParaProps, run: &RunProps, text: &str) -> Vec<CaretLine> {
        geometry_of(props, run, text).lines
    }

    fn geometry_of(props: ParaProps, run: &RunProps, text: &str) -> TextGeometry {
        let (mut fm, _) = fonts_and_style();
        let body = TextBody {
            body_pr: BodyProps {
                l_ins: Some(0),
                r_ins: Some(0),
                ..BodyProps::default()
            },
            list_style: None,
            paragraphs: vec![Paragraph {
                props: Some(props),
                runs: vec![TextRun::Run {
                    props: RunProps {
                        sz: Some(2000),
                        latin: Some(TextFont {
                            typeface: "Calibri".into(),
                            attrs: Attrs::default(),
                        }),
                        ..run.clone()
                    },
                    text: text.to_owned(),
                }],
                end_props: None,
            }],
        };
        let env = TextEnv {
            theme: None,
            colors: bo_drawingml::color::ColorContext::default(),
            slide_number: 1,
            part: "",
            rels: &[],
            followed: &[],
            stacked: false,
            east: false,
            whole: false,
            document: false,
        };
        let rect = [0.0, 0.0, 300.0, 400.0];
        let stack = TextStyleStack::default();
        text_geometry(&body, &body.body_pr, &stack, rect, &env, &mut fm)
    }

    /// Below the last line stands its descent in single spacing, however far the lines are
    /// apart.
    #[test]
    fn the_text_ends_at_the_descent_of_its_last_line() {
        let height = |pct: i32| {
            let props = ParaProps {
                ln_spc: Some(Spacing::Percent(pct)),
                ..ParaProps::default()
            };
            let g = geometry_of(props, &RunProps::default(), &"word ".repeat(12));
            assert_eq!(g.lines.len(), 2);
            (g.content_height, g.lines[1].baseline)
        };
        let (h, base) = height(100_000);
        for pct in [90_000, 120_000, 150_000, 200_000] {
            let (h2, base2) = height(pct);
            near(h2 - base2, h - base);
        }
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 0.05, "{a} is not {b}");
    }

    #[test]
    fn a_glow_lies_under_all_letters_and_grows_with_their_size() {
        let (mut fm, _) = fonts_and_style();
        let run = |text: &str, sz: i32, glow: bool| {
            let mut props = RunProps {
                sz: Some(sz),
                ..RunProps::default()
            };
            if glow {
                let xml = |name: &str, attrs: &[(&str, &str)], kids: Vec<_>| {
                    let mut e = bo_model::slide::XmlElement::new(name);
                    e.attrs = (attrs.iter())
                        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                        .collect();
                    e.children = (kids.into_iter())
                        .map(bo_model::slide::XmlNode::Element)
                        .collect();
                    e
                };
                let color = xml("a:srgbClr", &[("val", "FFC000")], Vec::new());
                let glow = xml("a:glow", &[("rad", "127000")], vec![color]);
                props.extra.push(bo_model::slide::Extra {
                    key: 0,
                    xml: xml("a:effectLst", &[], vec![glow]),
                });
            }
            TextRun::Run {
                props,
                text: text.to_owned(),
            }
        };
        let mut spread = |sz: i32| {
            let body = TextBody {
                body_pr: BodyProps::default(),
                list_style: None,
                paragraphs: vec![Paragraph {
                    props: None,
                    runs: vec![run("before", sz, false), run("lit", sz, true)],
                    end_props: None,
                }],
            };
            let env = TextEnv {
                theme: None,
                colors: bo_drawingml::color::ColorContext::default(),
                slide_number: 1,
                part: "",
                rels: &[],
                followed: &[],
                stacked: false,
                east: false,
                whole: false,
                document: false,
            };
            let mut out = Vec::new();
            let stack = TextStyleStack::default();
            let rect = [0.0, 0.0, 900.0, 400.0];
            super::draw_text(&body, &body.body_pr, &stack, rect, &env, &mut fm, &mut out);
            assert!(matches!(out[0], Command::BlurPath { .. }));
            let glows: Vec<f32> = (out.iter())
                .filter_map(|c| match c {
                    Command::BlurPath { spread, color, .. } => {
                        assert_eq!(*color, Rgba(255, 192, 0, 255));
                        Some(*spread)
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(glows.len(), 1, "only the lit run");
            f64::from(glows[0])
        };
        // As measured, 10 pt of glow: 2.31, 4.07 and 6.48 pt.
        for (sz, far) in [(2800, 2.31), (6000, 4.07), (12_000, 6.48)] {
            let got = spread(sz);
            assert!((got - far).abs() < 0.2, "{sz}: {got}");
        }
    }

    #[test]
    fn text_stands_at_its_tab_stops() {
        let stop = |pos: i64, algn: &str| TabStop {
            pos: Some(pos * 12_700),
            algn: Some(algn.into()),
        };
        let tabs = |t: Vec<TabStop>| ParaProps {
            tabs: Some(t),
            ..ParaProps::default()
        };
        let none = RunProps::default();
        // Default stops, an inch apart; a second tab takes the next one.
        let l = &lines_of(ParaProps::default(), &none, "a\tb\t\tc")[0];
        near(l.xs[2], 72.0);
        near(l.xs[5], 216.0);
        // Own stops: left, centred, right; the default ones go on after them.
        let l = &lines_of(tabs(vec![stop(50, "l")]), &none, "a\tb\tc")[0];
        near(l.xs[2], 50.0);
        near(l.xs[4], 72.0);
        let l = &lines_of(
            tabs(vec![stop(150, "ctr"), stop(280, "r")]),
            &none,
            "\tmiddle\tend",
        )[0];
        near(f64::midpoint(l.xs[1], l.xs[7]), 150.0);
        near(l.xs[11], 280.0);
        // The decimal signs stand under each other.
        for text in ["\t7.25", "\t1,234.5", "\t12"] {
            let l = &lines_of(tabs(vec![stop(100, "dec")]), &none, text)[0];
            let sign = text.rfind('.').unwrap_or(text.len());
            near(l.xs[sign], 100.0);
        }
        // A tab past the edge puts the text on the next line, a row of tabs too.
        let l = lines_of(ParaProps::default(), &none, "a\t\t\t\t\tb");
        assert_eq!(l.len(), 2);
        assert!(l[0].xs.iter().all(|x| *x <= 300.01));
        // Hanging indent: the first tab reaches the text.
        let hang = ParaProps {
            mar_l: Some(30 * 12_700),
            indent: Some(-30 * 12_700),
            ..ParaProps::default()
        };
        near(lines_of(hang, &none, "a\tb")[0].xs[2], 30.0);
    }

    #[test]
    fn a_row_of_a_hundred_thousand_tabs_is_laid_out() {
        let text = "\t".repeat(100_000);
        let l = lines_of(ParaProps::default(), &RunProps::default(), &text);
        assert_eq!(l.last().map(|l| l.end), Some(100_000));
    }

    #[test]
    fn justified_and_distributed_lines_reach_the_edge() {
        let text = "Several words that take more than one line of this narrow box";
        let of = |algn: &str| {
            let props = ParaProps {
                algn: Some(algn.into()),
                ..ParaProps::default()
            };
            lines_of(props, &RunProps::default(), text)
        };
        let (left, just, dist) = (of("l"), of("just"), of("dist"));
        assert_eq!((left.len(), just.len(), dist.len()), (2, 2, 2));
        let last = |l: &CaretLine| l.xs.last().copied().unwrap_or(0.0);
        // The last letter ends at the edge, the space after it hangs.
        let edge = |l: &CaretLine| l.xs[l.xs.len() - 2];
        assert!(edge(&left[0]) < 299.0);
        near(edge(&just[0]), 300.0);
        // (The caret stands after the space of the last letter.)
        let gap = (dist[0].xs[1] - left[0].xs[1]).max(0.0);
        near(edge(&dist[0]), 300.0 + gap);
        // Only distributing moves the letters of a word apart and stretches the last line.
        near(just[0].xs[3], left[0].xs[3]);
        assert!(dist[0].xs[3] > left[0].xs[3] + 0.1);
        near(last(&just[1]), last(&left[1]));
        assert!(last(&dist[1]) > 299.0);
    }

    #[test]
    fn letters_are_spaced() {
        let wide = RunProps {
            spc: Some(300),
            ..RunProps::default()
        };
        let a = &lines_of(ParaProps::default(), &RunProps::default(), "word")[0];
        let b = &lines_of(ParaProps::default(), &wide, "word")[0];
        near(b.xs[4] - a.xs[4], 12.0);
        near(b.xs[1] - a.xs[1], 3.0);
    }

    /// Clicking into a text box of megabytes without a break opportunity (hostile files)
    /// computes its caret positions in linear time; ordinary text keeps measured ones.
    #[test]
    fn caret_geometry_of_a_huge_text_is_linear() {
        let (mut fm, st) = fonts_and_style();
        let small = word(GEOMETRY_MEASURES * 2);
        let big = word(GEOMETRY_MEASURES * 8);
        let _ = geometry(&mut fm, &word(500));
        let (a, ta) = geometry(&mut fm, &small);
        let (b, tb) = geometry(&mut fm, &big);
        for g in [&a, &b] {
            assert_eq!(g.lines.first().map(|l| l.start), Some(0));
            for l in &g.lines {
                assert_eq!(l.xs.len(), l.end - l.start + 1);
                assert!(
                    l.xs.windows(2).all(|w| w[1] + 1e-6 >= w[0]),
                    "carets go back"
                );
            }
        }
        assert_eq!(b.lines.last().map(|l| l.end), Some(big.chars().count()));
        // The first lines are measured one character at a time, as before.
        let first = &a.lines[0];
        let x0 = first.xs[0];
        for k in 1..first.xs.len() {
            let w = measure(&mut fm, &st, &small[..k]);
            assert!((first.xs[k] - x0 - w).abs() < 1e-6, "caret {k}");
        }
        let ratio = tb.as_secs_f64() / ta.as_secs_f64().max(1e-6);
        assert!(
            ratio < 9.0,
            "{ta:?} for 40 000, {tb:?} for 160 000 characters"
        );
    }

    #[test]
    fn auto_numbers() {
        assert_eq!(auto_number("arabicPeriod", 3), "3.");
        assert_eq!(auto_number("arabicParenR", 2), "2)");
        assert_eq!(auto_number("romanUcPeriod", 4), "IV.");
        assert_eq!(auto_number("romanLcParenBoth", 9), "(ix)");
        assert_eq!(auto_number("alphaLcParenR", 27), "aa)");
        assert_eq!(auto_number("alphaUcPeriod", 2), "B.");
        assert_eq!(auto_number("circleNumDbPlain", 3), "③");
    }
}
