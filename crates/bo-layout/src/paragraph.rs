//! Paragraph layout: itemization, shaping, line breaking, tabs, alignment, line height.
//! Output is position-independent (relative to the content box) and cacheable.

use crate::bidi::{bidi_levels, mirror, object_levels, visual_order};
use crate::blocks::Ctx;
use crate::drawing::{shape_drawing, Drawing, Float};
use crate::style::{para_style_run, revision_style, run_props, run_style, slot_of, RunStyle, Slot};
use crate::types::{Fragment, GlyphPos, NoteKey, PageItem};
use crate::LayoutError;
use crate::RevisionView;
use bo_model::index::para_index;
use bo_model::{
    Alignment, Borders, Color, Document, Image, LineSpacing, ParaProps, Paragraph, RunContent,
    RunProps, TabAlign, TabLeader, TabStop, Twips, WrapText,
};
use bo_text::{FaceId, FontManager, ShapedGlyph};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// A [`Fragment`] being built (its text and glyphs still growing).
struct Draft {
    face: FaceId,
    size: f32,
    x: f32,
    y: f32,
    width: f32,
    color: Color,
    underline: bo_model::Underline,
    strike: bool,
    double_strike: bool,
    text: String,
    glyphs: Vec<GlyphPos>,
    link: Option<String>,
    fx: Option<Arc<crate::charfx::TextFx>>,
    slant: bool,
    leader: Option<f32>,
}

impl Draft {
    fn finish(self) -> Fragment {
        Fragment {
            face: self.face,
            size: self.size,
            x: self.x,
            y: self.y,
            width: self.width,
            color: self.color,
            underline: self.underline,
            strike: self.strike,
            double_strike: self.double_strike,
            text: self.text.into(),
            glyphs: self.glyphs.into(),
            link: self.link,
            fx: self.fx,
            slant: self.slant,
            leader: self.leader,
        }
    }
}

/// Area kept free of text by a square/tight-wrapped picture (ECMA-376 Part 1,
/// §20.4.2.17 wrapSquare, §20.4.2.20 wrapTight), relative to the paragraph: y from
/// the top of its first line, x from the left of its content box. Distances from
/// text (`distT`…) are included.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WrapZone {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
    /// Sides text may flow on (§20.4.3.7 `ST_WrapText`).
    pub side: WrapText,
    /// Tight wrap polygon in the same coordinates: the area kept clear on a line
    /// is the polygon's extent at that line's height (§20.4.2.20).
    pub outline: Option<crate::flow::Outline>,
}

impl WrapZone {
    /// The whole width kept free of text (§20.4.2.18 wrapTopAndBottom): lines start below it.
    pub fn band(top: f32, bottom: f32) -> WrapZone {
        WrapZone {
            top,
            bottom,
            left: f32::NEG_INFINITY,
            right: f32::INFINITY,
            side: WrapText::BothSides,
            outline: None,
        }
    }

    pub fn is_band(&self) -> bool {
        self.left == f32::NEG_INFINITY && self.right == f32::INFINITY
    }

    /// The zone seen from the right edge of a content box `width` wide.
    fn mirrored(&self, width: f32) -> Self {
        Self {
            left: width - self.right,
            right: width - self.left,
            side: match self.side {
                WrapText::Left => WrapText::Right,
                WrapText::Right => WrapText::Left,
                s => s,
            },
            outline: self.outline.as_ref().map(|o| crate::flow::Outline {
                points: o.points.iter().map(|&(x, y)| (width - x, y)).collect(),
                pad: (o.pad.1, o.pad.0),
                reach: o.reach,
            }),
            ..self.clone()
        }
    }
}

/// Narrowest text segment beside a wrapped picture (narrower gaps stay empty).
pub(crate) const MIN_SEGMENT: f32 = 18.0;

/// Text segments `(start x, width)` of a line spanning `y..y + h` between `x0` and
/// `x1`, left to right, around the zones it overlaps. `modern`: compatibility mode 15 or later.
fn segments(
    zones: &[WrapZone],
    (x0, x1): (f32, f32),
    y: f32,
    h: f32,
    modern: bool,
) -> Vec<(f32, f32)> {
    let mut segs = vec![(x0, x1)];
    for z in zones.iter().filter(|z| !z.is_band()) {
        if y >= z.bottom || y + h <= z.top + 0.05 {
            continue;
        }
        let (zl, zr) = match &z.outline {
            Some(o) => match o.extent(y, y + h) {
                Some(e) => e,
                None => continue,
            },
            None => (z.left, z.right),
        };
        // The larger side is that of the whole line from compatibility mode 15 on, before it
        // that of what other objects leave of it (measured, layout round 18: 32 pairs of
        // objects in each mode).
        let side = match z.side {
            WrapText::Largest if modern && x1 - zr > zl - x0 => WrapText::Right,
            WrapText::Largest if modern => WrapText::Left,
            side => side,
        };
        let mut next = Vec::with_capacity(segs.len() + 1);
        // §20.4.3.7 ST_WrapText: text on one side only also leaves the other side of
        // the object empty where it is already cut by another object (measured
        // black-box: no text right of a `left`-wrapped picture beside another one).
        for &(a, b) in &segs {
            if zr <= a || zl >= b {
                let right_of = zr <= a;
                let keep = match side {
                    WrapText::BothSides | WrapText::Largest => true,
                    WrapText::Left => !right_of,
                    WrapText::Right => right_of,
                };
                if keep {
                    next.push((a, b));
                }
                continue;
            }
            let left = (a, zl.min(b));
            let right = (zr.max(a), b);
            let wl = left.1 - left.0;
            let wr = right.1 - right.0;
            match side {
                WrapText::BothSides => {
                    next.push(left);
                    next.push(right);
                }
                WrapText::Left => next.push(left),
                WrapText::Right => next.push(right),
                WrapText::Largest => next.push(if wr > wl { right } else { left }),
            }
        }
        segs = next;
    }
    let out: Vec<(f32, f32)> = segs
        .into_iter()
        .filter(|(a, b)| b - a >= MIN_SEGMENT)
        .map(|(a, b)| (a, (b - a).max(1.0)))
        .collect();
    if out.is_empty() {
        // No room beside the picture: the flow moves such lines below it.
        vec![(x0, (x1 - x0).max(1.0))]
    } else {
        out
    }
}

/// Indents of one line (ECMA-376 Part 1, §17.3.1.12 ind), in the content box.
struct LineIndent {
    left: f32,
    /// First-line (positive) or hanging (negative) indent; 0 after the first line.
    first: f32,
    /// Where the line ends: the box's width less the right indent.
    right: f32,
    /// Compatibility mode 15 or later.
    modern: bool,
}

/// [`segments`] of the content box, `width` wide, inside the line's indents. Measured
/// (layout round 17, 314 paragraphs of 6 pt characters beside pictures): whether a gap
/// takes text is decided before the indents, which may leave it narrower; an object that
/// pushes the line's start in replaces the left indent when it reaches further, and the
/// first-line indent starts from there. A hanging indent does not move a pushed line back
/// past the object; before compatibility mode 15 the hanging line's own start is added to
/// the object's edge instead.
fn indented_segments(
    zones: &[WrapZone],
    ind: &LineIndent,
    width: f32,
    y: f32,
    h: f32,
) -> Vec<(f32, f32)> {
    let hung = ind.left + ind.first;
    let (lo, hi) = (hung.min(ind.left).min(0.0), width.max(ind.right));
    let mut out = Vec::new();
    for (a, b) in segments(zones, (lo, hi), y, h, ind.modern) {
        let pushed = a > lo + 0.01;
        let start = if !out.is_empty() {
            a.max(ind.left)
        } else if ind.first >= 0.0 {
            a.max(ind.left) + ind.first
        } else if pushed && !ind.modern {
            a + hung
        } else {
            a.max(hung)
        };
        let end = (a + b).min(ind.right);
        if end - start > 0.5 {
            out.push((start, end - start));
        }
    }
    if out.is_empty() {
        out.push((hung, (ind.right - hung).max(1.0)));
    }
    out
}

/// Text extents of a line's runs (ECMA-376 Part 1, §17.3.1.33), in points. Measured
/// black-box in the reference word processor (docs/ui/REPORT.md "Dàn trang vòng 2"):
/// the line top is the highest ascent + external leading of any run (an 11 pt Times
/// run, whose ascent + leading is below Calibri's ascent, leaves a Calibri line as it
/// is), and a list label's descent does not lower the line bottom.
#[derive(Default, Clone, Copy)]
struct Extents {
    ascent: f32,
    top: f32,
    descent: f32,
    /// Top and descent of the text as if none of it were raised or lowered.
    flat: (f32, f32),
    /// Added above and below the text, against its size ([`VERTICAL_ROOM`]).
    extra: f32,
    /// Highest ascent + external leading of the text and of the list label.
    text_top: f32,
    label_top: f32,
}

/// Room vertical text has more above and below its line than horizontal text, against the
/// font size. It belongs to the font's height: multiples of single spacing scale it, exact and
/// minimum heights and the space between paragraphs do not (measured, layout round 18: 84
/// boxes, four fonts of 10 to 22 pt).
const VERTICAL_ROOM: f32 = 0.0163;

impl Extents {
    fn new(vertical: bool) -> Self {
        Extents {
            extra: if vertical { VERTICAL_ROOM } else { 0.0 },
            ..Extents::default()
        }
    }

    /// Add a run: its own font's extents, not those of a fallback face that only
    /// supplies missing glyphs (Cambria lines keep Cambria's height where our
    /// stand-in lacks Vietnamese glyphs).
    fn add(&mut self, st: &RunStyle) {
        self.add_face(st, None);
    }

    /// [`Extents::add`] for text drawn with `face`: the East Asian slot's own font gives
    /// its extents.
    fn add_face(&mut self, st: &RunStyle, face: Option<FaceId>) {
        let (a, d, g) = match face {
            Some(f) if f == st.faces[2] && f != st.face => st.line_ea,
            _ => st.line,
        };
        let (a, d) = (a + self.extra, d + self.extra);
        let (size, shift) = match st.script {
            Some((base, s)) => (base, st.shift - s),
            None => (st.size, st.shift),
        };
        // §17.3.2.24 position moves the run's whole box, neither part below nothing: a line
        // of text lowered 6 pt keeps its height, raised 6 pt it grows by 6 pt less the
        // descent (measured, layout round 17: Times New Roman 12 and Calibri 11, ±3 / ±6 pt).
        let ascent = a * size - shift;
        self.ascent = self.ascent.max(ascent);
        self.top = self.top.max(ascent + g * size);
        if st.label {
            self.label_top = self.label_top.max(ascent + g * size);
        } else {
            self.text_top = self.text_top.max(ascent + g * size);
            self.flat.0 = self.flat.0.max((a + g) * size);
            self.descent = self.descent.max(d * size + shift);
            self.flat.1 = self.flat.1.max(d * size);
        }
    }

    /// A picture bullet `height` pt high: a line it makes higher has no external leading above
    /// it (measured, layout round 18).
    fn add_bullet_picture(&mut self, height: f32) {
        self.ascent = self.ascent.max(height);
        self.top = self.top.max(height);
    }

    /// External leading above the highest ascent.
    fn gap(&self) -> f32 {
        (self.top - self.ascent).max(0.0)
    }

    /// How far the list label lifts the line above its text and objects `obj` pt high.
    fn label_lift(&self, obj: f32) -> f32 {
        (self.label_top - self.text_top.max(obj)).max(0.0)
    }

    /// Single line height of the line's text, or of the paragraph mark's font on a line
    /// holding only objects: what a multiple of single spacing scales (§17.3.1.33). Raising
    /// or lowering text does not count (measured, layout round 17: 6 pt raised beside plain
    /// text adds 6 pt at 1.25 lines too), nor does a list label (layout round 19: a label adds
    /// the same height from 0.8 to 3 lines, Symbol 12 pt and a number of 20 pt).
    fn text_line(&self, mark: &RunStyle) -> f32 {
        let (top, descent) = self.flat;
        if top > 0.0 || descent > 0.0 {
            top + descent
        } else {
            let (a, d, g) = mark.line;
            (a + d + g + 2.0 * self.extra) * mark.size
        }
    }
}

/// The line has no content of its own: only virtual pieces or a list label (the
/// paragraph mark's font then gives the line its extents).
fn needs_mark_extents(pieces: &[Piece], styles: &[RunStyle]) -> bool {
    pieces.iter().all(|p| {
        !matches!(p.kind, Kind::Text | Kind::Space | Kind::Object)
            || (p.kind != Kind::Object && styles[p.style].label)
    })
}

/// Height of a line made of `pieces`, `ext` a line without any (same rules as the positioning pass, §17.3.1.33).
fn row_height(
    mut ext: Extents,
    pieces: &[Piece],
    styles: &[RunStyle],
    mark: &RunStyle,
    spacing: LineSpacing,
) -> f32 {
    let mut obj = 0.0f32;
    let mut obj_depth = 0.0f32;
    for p in pieces {
        if p.kind == Kind::Object && p.image.is_some() {
            obj = obj.max(p.obj_h);
            obj_depth = obj_depth.max(p.obj_d);
            if styles[p.style].label {
                ext.add_bullet_picture(p.obj_h);
            }
        } else {
            ext.add_face(&styles[p.style], Some(p.face));
        }
    }
    if needs_mark_extents(pieces, styles) {
        ext.add(&RunStyle {
            shift: 0.0,
            label: false,
            script: None,
            ..mark.clone()
        });
    }
    let natural = ext.ascent.max(obj) + ext.descent.max(obj_depth) + ext.gap();
    match spacing {
        LineSpacing::Auto(v) => natural + ext.text_line(mark) * (v as f32 / 240.0 - 1.0),
        LineSpacing::Exact(t) => t.to_pt(),
        LineSpacing::AtLeast(t) => natural.max(t.to_pt()),
    }
}

const LINE_SEP: char = '\u{2028}';
const PAGE_SEP: char = '\u{000C}';
const COL_SEP: char = '\u{000B}';

/// Values of page-dependent fields.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct FieldContext {
    /// 1-based number of the current page (PAGE).
    pub page: u32,
    /// Total number of pages (NUMPAGES).
    pub pages: u32,
    /// Number of pages in the current section (SECTIONPAGES).
    pub section_pages: u32,
    /// Show field codes instead of results.
    pub codes: bool,
    /// Page number format of the current page's section (§17.6.12 pgNumType @w:fmt).
    pub page_format: bo_model::PageNumberFormat,
}

/// Inputs of a paragraph layout.
pub(crate) struct ParaInput<'a> {
    pub doc: &'a Document,
    pub para: &'a Paragraph,
    /// Effective paragraph properties.
    pub props: ParaProps,
    /// List label (text, level run props, suffix).
    pub label: Option<(String, RunProps, String)>,
    pub width: f32,
    pub fields: FieldContext,
    pub default_tab: f32,
    /// The paragraph is in a table cell.
    pub in_cell: bool,
    /// Vertical text of a box or a cell.
    pub vertical: bool,
    /// Note numbering: (endnote?, id) → displayed number.
    pub note_numbers: &'a HashMap<NoteKey, String>,
    /// Number shown by a `footnoteRef` mark inside a note's own text.
    pub note_mark: Option<&'a str>,
    /// Square/tight-wrapped pictures the lines flow around (empty: none).
    pub wrap: &'a [WrapZone],
    /// How tracked changes are shown.
    pub view: RevisionView,
    /// Markup filter of the all-markup view.
    pub marks: crate::MarkFilter,
    /// Shading behind the paragraph from its container (a table cell's fill).
    pub background: Option<bo_model::Color>,
    /// Character grid of the section (§17.6.5 docGrid).
    pub char_grid: CharGrid,
}

/// Character grid of a section (ECMA-376 Part 1, §17.6.5 docGrid, §17.18.14 ST_DocGrid).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum CharGrid {
    /// No character grid.
    #[default]
    None,
    /// `linesAndChars`: every character advances by its own width plus this many points
    /// (`w:charSpace` / 4096).
    Add(f32),
    /// `snapToChars`: each line is divided into units of this many points ([MS-OE376]
    /// §2.18.18): an East Asian character is centred in the units it needs, one at the size
    /// of the Normal style and more when it is larger; a stretch of other text is centred in
    /// the units it needs, complex script text starts at their left edge.
    Snap(f32),
}

impl CharGrid {
    fn of(doc: &Document, g: Option<bo_model::DocGrid>) -> Self {
        let Some(g) = g else {
            return CharGrid::None;
        };
        let add = g.char_space as f32 / 4096.0;
        match g.kind {
            bo_model::DocGridType::LinesAndChars if g.char_space != 0 => CharGrid::Add(add),
            bo_model::DocGridType::SnapToChars => {
                // The pitch of a full-width character of the Normal style.
                let normal = para_style_run(doc, &ParaProps::default());
                let size = normal.size.map_or(10.0, |s| s.0 as f32 / 2.0);
                CharGrid::Snap((size + add).max(1.0))
            }
            _ => CharGrid::None,
        }
    }

    /// Of section `si` of `doc`.
    pub(crate) fn of_section(doc: &Document, si: usize) -> Self {
        Self::of(doc, doc.sections.get(si).and_then(|s| s.layout.doc_grid))
    }

    fn bits(self) -> (u8, u32) {
        match self {
            CharGrid::None => (0, 0),
            CharGrid::Add(v) => (1, v.to_bits()),
            CharGrid::Snap(v) => (2, v.to_bits()),
        }
    }
}

/// Cache of laid-out paragraphs (see crate docs, "Incremental layout").
#[derive(Default)]
pub struct LayoutCache {
    map: HashMap<u64, Arc<ParaLayout>>,
    hits: u64,
    misses: u64,
}

impl LayoutCache {
    /// Create an empty cache.
    pub fn new() -> Self {
        Self::default()
    }
    /// (hits, misses) since creation.
    pub fn stats(&self) -> (u64, u64) {
        (self.hits, self.misses)
    }
    /// Drop everything (e.g. after fonts change, or when the document closes).
    pub fn clear(&mut self) {
        self.map = HashMap::new();
    }
    /// Number of cached paragraph layouts (memory diagnostics).
    pub fn len(&self) -> usize {
        self.map.len()
    }
    /// True when nothing is cached.
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

/// An inline picture positioned in a line (bottom on the baseline).
#[derive(Debug, Clone)]
pub(crate) struct RelObject {
    pub x: f32,
    pub w: f32,
    pub h: f32,
    pub image: Image,
    /// Shape / text box drawn in the object box.
    pub drawing: Option<Arc<Drawing>>,
    /// Tracked insertion/deletion of the picture (§17.13.5.18 / §17.13.5.14 on its run).
    pub revision: Option<(Color, bool)>,
}

/// Lines of one paragraph, positioned relative to the content box.
#[derive(Debug)]
pub(crate) struct ParaLayout {
    pub lines: Vec<RelLine>,
    pub space_before: f32,
    pub space_after: f32,
    pub page_break_before: bool,
    pub keep_next: bool,
    pub keep_lines: bool,
    pub widow_control: bool,
    pub contextual_spacing: bool,
    pub style: Option<String>,
    pub shading: Option<Color>,
    /// Screen pattern of the shading (§17.18.78).
    pub shading_pattern: Option<crate::ShadePattern>,
    pub borders: Option<Borders>,
    pub indent_left: f32,
    pub indent_right: f32,
    /// Anchored (floating) pictures of this paragraph.
    pub floats: Vec<Float>,
    /// Drop cap frame (§17.3.1.11 framePr `w:dropCap`).
    pub frame: Option<bo_model::FrameProps>,
    /// The lines are counted by line numbering (§17.3.1.35 suppressLineNumbers off).
    pub numbered: bool,
}

/// Automatic hyphenation of a paragraph (ECMA-376 Part 1, §17.15.1.10).
struct Hyph {
    /// §17.15.1.52 hyphenationZone (points), of files before compatibility mode 15 only.
    zone: Option<f32>,
    /// §17.15.1.21 consecutiveHyphenLimit (0 = none).
    limit: usize,
    /// §17.15.1.40 doNotHyphenateCaps.
    no_caps: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct RelLine {
    pub height: f32,
    /// Height the line's text needs where a top-and-bottom wrapped object begins below
    /// it (see [`crate::blocks::Band::text_h`]).
    pub text_h: f32,
    /// Baseline offset from line top.
    pub baseline: f32,
    /// x relative to content left, y = 0 (baseline-relative glyph offsets).
    pub fragments: Vec<Fragment>,
    pub carets: crate::types::Carets,
    pub objects: Vec<RelObject>,
    /// Highlight rectangles: (x, w, color, screen pattern) spanning ascent..descent.
    pub highlights: Vec<(f32, f32, Color, Option<crate::ShadePattern>)>,
    /// Character borders (§17.3.2.4 bdr): (x, w, border) spanning ascent..descent.
    pub borders: Vec<(f32, f32, bo_model::Border)>,
    pub ascent: f32,
    pub descent: f32,
    pub start: u32,
    pub end: u32,
    pub page_break_after: bool,
    pub column_break_after: bool,
    /// Automatic hyphenation (§17.15.1.10) ended the line inside a word.
    pub hyphenated: bool,
    /// Notes referenced on this line.
    pub notes: Vec<NoteKey>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Space,
    Tab,
    LineBreak,
    PageBreak,
    ColumnBreak,
    Object,
}

#[derive(Debug, Clone)]
struct Piece {
    style: usize,
    face: FaceId,
    kind: Kind,
    /// Display text (after caps transform).
    text: String,
    glyphs: Arc<[ShapedGlyph]>,
    width: f32,
    /// Original byte offsets of each display char start, plus the end offset.
    offsets: Vec<u32>,
    /// Label pieces have no caret positions.
    virtual_: bool,
    /// Picture (boxed: pieces are kept per line, most of them text).
    image: Option<Box<Image>>,
    drawing: Option<Arc<Drawing>>,
    /// Object height above baseline (pictures).
    obj_h: f32,
    /// Object depth below the baseline (equations).
    obj_d: f32,
    note: Option<NoteKey>,
    /// Part of `width` that keeps East Asian and other text apart ([`space_scripts`]).
    auto: f32,
    /// Bidirectional embedding level (UAX #9; odd = right to left).
    level: u8,
    /// Font slot (§17.3.2.26) of its characters: what they are on a character grid.
    slot: Slot,
}

impl Piece {
    fn start(&self) -> u32 {
        self.offsets.first().copied().unwrap_or(0)
    }
    fn end(&self) -> u32 {
        self.offsets.last().copied().unwrap_or(0)
    }
    /// The other fields, without the text, glyphs and offsets (copied separately).
    fn clone_shallow(&self) -> Self {
        Self {
            style: self.style,
            face: self.face,
            kind: self.kind,
            text: String::new(),
            glyphs: Arc::from(Vec::new()),
            width: self.width,
            offsets: Vec::new(),
            virtual_: self.virtual_,
            image: self.image.clone(),
            drawing: self.drawing.clone(),
            obj_h: self.obj_h,
            obj_d: self.obj_d,
            note: self.note,
            auto: self.auto,
            level: self.level,
            slot: self.slot,
        }
    }
}

/// Longest run of characters without a break opportunity laid out as one word. Longer
/// runs (no natural language has such words; hostile or generated files do) are cut
/// into chunks of [`CHUNK_CHARS`] characters at grapheme boundaries, and an overflowing
/// chunk is cut where the line ends instead of being split into one word per grapheme:
/// the memory and time of laying out such a run stay linear and small.
const MAX_WORD_CHARS: usize = 4096;
/// Characters per chunk of an over-long run (a few lines' worth: cutting a chunk at a
/// line end copies the rest of it).
const CHUNK_CHARS: usize = 256;

/// Whether a word is a chunk of an over-long run (see [`MAX_WORD_CHARS`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chunk {
    /// An ordinary word.
    No,
    /// The first chunk of a run: placed like a word.
    First,
    /// A following chunk: continues the line the previous chunk ended on.
    Next,
}

#[derive(Debug, Clone)]
struct Word {
    pieces: Vec<Piece>,
    chunk: Chunk,
    /// A chunk not shaped yet: its byte range of the index text (shaped when the line
    /// breaker reaches it, so that one chunk at a time holds glyphs).
    lazy: Option<(usize, usize)>,
}

impl Word {
    fn new(pieces: Vec<Piece>) -> Self {
        Self {
            pieces,
            chunk: Chunk::No,
            lazy: None,
        }
    }
    fn brk(&self) -> Option<Kind> {
        self.pieces
            .iter()
            .rev()
            .find(|p| {
                matches!(
                    p.kind,
                    Kind::LineBreak | Kind::PageBreak | Kind::ColumnBreak
                )
            })
            .map(|p| p.kind)
    }
    fn char_count(&self) -> usize {
        self.pieces
            .iter()
            .filter(|p| p.kind == Kind::Text)
            .map(|p| p.text.chars().count())
            .sum()
    }
}

fn hash_inputs(inp: &ParaInput<'_>) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    inp.para.props.hash(&mut h);
    inp.para.runs.hash(&mut h);
    // Signature lines leave their signed state out of their hash (display only);
    // it changes their drawing all the same.
    for c in inp.para.runs.iter().flat_map(|r| &r.content) {
        if let RunContent::Image(img) = c {
            if let Some(l) = img
                .shape
                .as_ref()
                .and_then(|s| s.art.as_ref())
                .and_then(|a| a.signature_line.as_ref())
            {
                l.signed.hash(&mut h);
            }
        }
    }
    inp.props.hash(&mut h);
    inp.label.hash(&mut h);
    if let Some(n) = inp.props.num.filter(|_| inp.label.is_some()) {
        crate::style::label_picture(inp.doc, n, 12.0).hash(&mut h);
        crate::style::label_align(inp.doc, n).hash(&mut h);
    }
    inp.width.to_bits().hash(&mut h);
    inp.char_grid.bits().hash(&mut h);
    inp.default_tab.to_bits().hash(&mut h);
    inp.in_cell.hash(&mut h);
    inp.vertical.hash(&mut h);
    inp.doc.default_run.hash(&mut h);
    inp.doc.theme_fonts.hash(&mut h);
    inp.doc.hyphenation.hash(&mut h);
    inp.doc.compat_mode.hash(&mut h);
    inp.doc.no_east_asian_default.hash(&mut h);
    inp.doc.design.do_not_shade_form_data.hash(&mut h);
    inp.doc.design.math.hash(&mut h);
    // Run properties coming from the style definitions (ECMA-376 Part 1,
    // §17.7.2 style hierarchy): the paragraph style chain and the character
    // styles of the runs. The paragraph and runs above only name the styles, so
    // a changed definition (another document, undo, a collaborator's edit) must
    // not be served from the cache.
    crate::style::para_style_run(inp.doc, &inp.props).hash(&mut h);
    let mut char_styles: Vec<&str> = inp
        .para
        .runs
        .iter()
        .map(|r| &r.props)
        .chain(inp.props.mark_run.as_deref())
        .filter_map(|p| p.style.as_deref())
        .collect();
    char_styles.sort_unstable();
    char_styles.dedup();
    for id in char_styles {
        inp.doc.styles.resolve_character(id).hash(&mut h);
    }
    inp.note_mark.hash(&mut h);
    inp.view.hash(&mut h);
    inp.marks.hash(&mut h);
    for z in inp.wrap {
        for v in [z.top, z.bottom, z.left, z.right] {
            v.to_bits().hash(&mut h);
        }
        z.side.hash(&mut h);
        if let Some(o) = &z.outline {
            for &(x, y) in o.points.iter() {
                x.to_bits().hash(&mut h);
                y.to_bits().hash(&mut h);
            }
            o.pad.0.to_bits().hash(&mut h);
            o.pad.1.to_bits().hash(&mut h);
            o.reach.0.to_bits().hash(&mut h);
            o.reach.1.to_bits().hash(&mut h);
        }
    }
    // Page-dependent fields and note numbers only matter when present: the numbers
    // of the notes this paragraph references (hashing the whole note map made the
    // layout quadratic in the number of notes). Drawings (text boxes) may reference
    // notes of their own, so they hash every number.
    let mut fields = false;
    let mut drawings = false;
    for c in inp.para.runs.iter().flat_map(|r| &r.content) {
        match c {
            RunContent::Field { .. } => fields = true,
            RunContent::FootnoteRef(id) | RunContent::EndnoteRef(id) => {
                fields = true;
                let key = (matches!(c, RunContent::EndnoteRef(_)), *id);
                inp.note_numbers.get(&key).hash(&mut h);
            }
            RunContent::Image(img) if img.shape.is_some() => drawings = true,
            _ => {}
        }
    }
    if fields || drawings {
        inp.fields.hash(&mut h);
    }
    if drawings {
        // A linked text-box story breaks its lines at the widths of the frames that
        // follow its first box elsewhere in the document.
        for c in inp.para.runs.iter().flat_map(|r| &r.content) {
            if let RunContent::Image(img) = c {
                if let Some(frames) = img
                    .shape
                    .as_deref()
                    .and_then(|s| crate::drawing::chain_frames(inp.doc, s))
                {
                    for (a, b, c) in frames {
                        a.to_bits().hash(&mut h);
                        b.to_bits().hash(&mut h);
                        c.to_bits().hash(&mut h);
                    }
                }
            }
        }
        let mut notes: Vec<_> = inp.note_numbers.iter().collect();
        notes.sort();
        notes.hash(&mut h);
    }
    h.finish()
}

pub(crate) fn layout_paragraph(
    inp: &ParaInput<'_>,
    fonts: &mut FontManager,
    cache: &mut LayoutCache,
) -> Result<Arc<ParaLayout>, LayoutError> {
    let key = hash_inputs(inp);
    if let Some(l) = cache.map.get(&key) {
        cache.hits += 1;
        return Ok(l.clone());
    }
    cache.misses += 1;
    let l = Arc::new(layout_uncached(inp, fonts, cache)?);
    if cache.map.len() > 100_000 {
        cache.map.clear();
    }
    cache.map.insert(key, l.clone());
    Ok(l)
}

/// Shading of form field results (light grey, as the classic format shows them unless
/// the doNotShadeFormData setting of §17.15.1 is on).
const FORM_SHADING: Color = Color {
    r: 0xD9,
    g: 0xD9,
    b: 0xD9,
};

/// Colour of the placeholder text of a content control (§17.5.2.39 showingPlcHdr).
const PLACEHOLDER_GREY: Color = Color {
    r: 0x80,
    g: 0x80,
    b: 0x80,
};

fn field_text(instr: &str, cached: &str, f: FieldContext) -> String {
    if f.codes {
        return format!("{{ {} }}", instr.trim());
    }
    let kind = instr
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    // The general switches apply (§17.16.4: `PAGE \* ROMAN`, `\# "00"`).
    let n = |v: u32| {
        bo_model::field::format(
            &bo_model::field::FieldValue::Number(f64::from(v)),
            instr,
            true,
        )
    };
    match kind.as_str() {
        // Without a number switch PAGE shows the section's page number format
        // (§17.6.12 pgNumType @w:fmt; `\* MERGEFORMAT` / `CHARFORMAT` are not number formats).
        "PAGE"
            if f.page > 0
                && !f.page_format.is_decimal()
                && bo_model::field::switch_values(instr, "\\#").is_empty()
                && bo_model::field::switch_values(instr, "\\*")
                    .iter()
                    .all(|v| {
                        v.eq_ignore_ascii_case("MERGEFORMAT")
                            || v.eq_ignore_ascii_case("CHARFORMAT")
                    }) =>
        {
            f.page_format.format(f.page)
        }
        "PAGE" if f.page > 0 => n(f.page),
        "NUMPAGES" if f.pages > 0 => n(f.pages),
        "SECTIONPAGES" if f.section_pages > 0 => n(f.section_pages),
        _ => cached.to_owned(),
    }
}

/// Split pieces whose characters have different embedding levels (re-shaped per
/// level run) and record each piece's level.
fn split_by_level(
    pieces: Vec<Piece>,
    levels: &[u8],
    styles: &[RunStyle],
    fonts: &mut FontManager,
) -> Vec<Piece> {
    let lv = |o: u32| levels.get(o as usize).copied().unwrap_or(0);
    let mut out: Vec<Piece> = Vec::with_capacity(pieces.len());
    // First piece and offset of the inline object whose shown text is being collected.
    let mut object: Option<(usize, u32)> = None;
    for mut p in pieces {
        let shaped_text = matches!(p.kind, Kind::Text | Kind::Space)
            && !p.virtual_
            && p.offsets.len() == p.text.chars().count() + 1;
        if !shaped_text {
            p.level = lv(p.start());
            if p.image.is_none() && !p.text.is_empty() && !p.virtual_ {
                object = match object {
                    Some((from, at)) if at == p.start() => Some((from, at)),
                    _ => Some((out.len(), p.start())),
                };
            }
            out.push(p);
            // The words of a field result or note number: levels of the text it shows.
            if let Some((from, _)) = object {
                let texts: Vec<&str> = out[from..].iter().map(|p| p.text.as_str()).collect();
                let lv = object_levels(&texts, lv(out[from].start()));
                for (p, l) in out[from..].iter_mut().zip(lv) {
                    p.level = l;
                }
            }
            continue;
        }
        object = None;
        let chars: Vec<(usize, char)> = p.text.char_indices().collect();
        let mut k = 0;
        while k < chars.len() {
            let l = lv(p.offsets[k]);
            let mut j = k + 1;
            while j < chars.len() && lv(p.offsets[j]) == l {
                j += 1;
            }
            let odd_mirrored = l % 2 == 1 && p.text.chars().any(|c| mirror(c) != c);
            if k == 0 && j == chars.len() && !odd_mirrored {
                p.level = l;
                out.push(p);
                break;
            }
            let b0 = chars[k].0;
            let b1 = chars.get(j).map_or(p.text.len(), |c| c.0);
            let sub = &p.text[b0..b1];
            let st = &styles[p.style];
            // UAX #9 rule L4: right-to-left characters with a mirrored form show it.
            let glyphs = if l % 2 == 1 {
                let mirrored: String = sub.chars().map(mirror).collect();
                shape_run(fonts, p.face, &mirrored, st)
            } else {
                shape_run(fonts, p.face, sub, st)
            };
            let upem = f32::from(fonts.info(p.face).units_per_em);
            let width = glyphs.iter().map(|g| i64::from(g.x_advance)).sum::<i64>() as f32 * st.size
                / upem
                + st.spacing * glyphs.len() as f32;
            out.push(Piece {
                text: sub.to_owned(),
                glyphs,
                width,
                offsets: p.offsets[k..=j].to_vec(),
                level: l,
                ..p.clone()
            });
            k = j;
        }
    }
    out
}

/// Split pieces for a character grid ([`CharGrid::Snap`]): East Asian characters one by
/// one (with their combining marks), other text where its script changes.
fn split_for_grid(pieces: Vec<Piece>, styles: &[RunStyle], fonts: &mut FontManager) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::with_capacity(pieces.len());
    for p in pieces {
        let st = &styles[p.style];
        let slot = |c: char| match slot_of(c, st.hint_east_asia, st.complex) {
            Slot::HAnsi => Slot::Ascii,
            s => s,
        };
        if !matches!(p.kind, Kind::Text | Kind::Space)
            || p.image.is_some()
            || p.offsets.len() != p.text.chars().count() + 1
        {
            let slot = p.text.chars().next().map_or(Slot::Ascii, slot);
            // An object's text (a field result) is one stretch of its script.
            let slot = match slot {
                Slot::Cs => Slot::Cs,
                _ => Slot::Ascii,
            };
            out.push(Piece { slot, ..p });
            continue;
        }
        let chars: Vec<(usize, char)> = p.text.char_indices().collect();
        let mut k = 0;
        while k < chars.len() {
            let sl = slot(chars[k].1);
            let mut j = k + 1;
            while j < chars.len()
                && (is_combining(chars[j].1) || (sl != Slot::EastAsia && slot(chars[j].1) == sl))
            {
                j += 1;
            }
            if k == 0 && j == chars.len() {
                out.push(Piece { slot: sl, ..p });
                break;
            }
            let b0 = chars[k].0;
            let b1 = chars.get(j).map_or(p.text.len(), |c| c.0);
            let sub = &p.text[b0..b1];
            let glyphs = shape_run(fonts, p.face, sub, st);
            let upem = f32::from(fonts.info(p.face).units_per_em);
            let width = glyphs.iter().map(|g| i64::from(g.x_advance)).sum::<i64>() as f32 * st.size
                / upem
                + st.spacing * glyphs.len() as f32;
            out.push(Piece {
                text: sub.to_owned(),
                glyphs,
                width,
                offsets: p.offsets[k..=j].to_vec(),
                slot: sl,
                ..p.clone_shallow()
            });
            k = j;
        }
    }
    out
}

/// Pieces of a list label (virtual: no caret positions) with their embedding levels.
fn label_pieces(
    label: &str,
    rtl: bool,
    style: usize,
    styles: &[RunStyle],
    fonts: &mut FontManager,
) -> Vec<Piece> {
    let own = 0..if rtl { label.len() } else { 0 };
    let Some(levels) = bidi_levels(label, rtl, std::slice::from_ref(&own)) else {
        return text_pieces(label, &[], style, styles, fonts, true);
    };
    let mut out = Vec::new();
    let mut a = 0;
    for (i, c) in label.char_indices() {
        let b = i + c.len_utf8();
        if b < label.len() && levels[b] == levels[a] {
            continue;
        }
        let l = levels[a];
        let text: String = if l % 2 == 1 {
            label[a..b].chars().map(mirror).collect()
        } else {
            label[a..b].to_owned()
        };
        out.extend(
            text_pieces(&text, &[], style, styles, fonts, true)
                .into_iter()
                .map(|p| Piece { level: l, ..p }),
        );
        a = b;
    }
    out
}

/// Combining marks (they keep the font of the character they attach to).
fn is_combining(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}

fn kind_of(c: char) -> Kind {
    match c {
        ' ' | '\u{3000}' | '\u{00A0}' => Kind::Space,
        '\t' => Kind::Tab,
        LINE_SEP | '\n' | '\r' => Kind::LineBreak,
        PAGE_SEP => Kind::PageBreak,
        COL_SEP => Kind::ColumnBreak,
        _ => Kind::Text,
    }
}

/// An atom of paragraph content between index offsets.
struct Atom {
    start: usize,
    end: usize,
    style: usize,
    /// Display text (text items, field results, note numbers).
    text: String,
    /// Atomic object (picture, field, note reference): one caret unit.
    object: bool,
    image: Option<Image>,
    /// Laid-out shape / text box of an inline drawing object.
    drawing: Option<Arc<Drawing>>,
    note: Option<NoteKey>,
    /// Depth below the baseline (equations).
    obj_d: f32,
}

/// Leading above a math text run in its line ([`math_object`]): Cambria Math's MathLeading.
const MATH_LEADING: f32 = 0.146;

/// An Office Math zone (ECMA-376 Part 1, §22.1) as an inline object: the placeholder picture (box above
/// the baseline), its drawing (glyph runs + rules, origin at the box top) and its depth below the baseline.
fn math_object(
    xml: &str,
    st: &RunStyle,
    fonts: &mut FontManager,
    set: &bo_model::MathSettings,
    room: Option<f32>,
) -> Option<(Image, Arc<Drawing>, f32)> {
    let b = math_box(xml, st, fonts, set, room)?;
    // The line holds each text run's ink plus the math font's leading above it (black-box,
    // office-29: the reference's line tops sit 0.80 em over a superscript "2" (ink 0.674 em) and
    // 0.59 em over a numerator "a" (ink 0.47 em) — the ink plus its math font's MathLeading,
    // 0.146 em, ISO/IEC 14496-22 §6.3.6.3). Large operators, radical signs and delimiters drawn
    // on their own (office-29 ∑, √, the grown brackets of (1 + r/100)) keep their ink. The
    // equation's own layout keeps the ink boxes.
    let top =
        b.runs
            .iter()
            .filter(|r| {
                let delimiters = !r.text.is_empty()
                    && r.text.chars().all(|c| {
                        matches!(
                            c,
                            '(' | ')' | '[' | ']' | '{' | '}' | '|' | '‖' | '⟨' | '⟩' | '⌈'..='⌋'
                        )
                    });
                !delimiters
                    && !r.text.chars().any(
                        |c| matches!(c, '∑' | '∏' | '∐' | '∫'..='∳' | '√' | '∛' | '∜' | '⋀'..='⋃'),
                    )
            })
            .map(|r| {
                let scale = r.size / f32::from(fonts.info(r.face).units_per_em);
                let ink = r
                    .glyphs
                    .iter()
                    .map(|&(id, _, dy, _)| {
                        f32::from(fonts.glyph_extents(r.face, id).y_max) * scale - dy
                    })
                    .fold(0.0, f32::max);
                -r.y + ink + MATH_LEADING * r.size
            })
            .fold(b.asc, f32::max);
    let fragments = b
        .runs
        .into_iter()
        .map(|r| Fragment {
            face: r.face,
            size: r.size,
            x: r.x,
            y: top + r.y,
            width: r.width,
            color: r.color.unwrap_or(st.color),
            underline: bo_model::Underline::None,
            strike: false,
            double_strike: false,
            text: r.text.into(),
            glyphs: r
                .glyphs
                .iter()
                .map(|&(id, x, y, cluster)| GlyphPos { id, x, y, cluster })
                .collect::<Vec<_>>()
                .into(),
            link: None,
            fx: None,
            slant: false,
            leader: None,
        })
        .collect();
    let items = b
        .rules
        .iter()
        .map(|&(x1, y1, x2, y2, width)| crate::types::PageItem::Rule {
            x1,
            y1: top + y1,
            x2,
            y2: top + y2,
            width,
            color: st.color,
            style: "single".into(),
        })
        .collect();
    let line = crate::types::Line {
        top: 0.0,
        height: 0.0,
        baseline: top,
        fragments,
        source: crate::types::LineSource::Other,
        start: 0,
        end: 0,
        carets: crate::types::Carets::default(),
        rotation: None,
        clip: None,
        cell: None,
    };
    let emu = |pt: f32| bo_model::Emu((pt * 12_700.0).round() as i64);
    let image = Image {
        label: None,
        media: String::new(),
        width: emu(b.w),
        height: emu(top),
        anchor: None,
        crop: None,
        rotation: 0,
        description: "equation".into(),
        shape: None,
        format: None,
        src: None,
        ole: None,
    };
    Some((
        image,
        Arc::new(Drawing {
            items,
            lines: vec![line],
        }),
        b.desc,
    ))
}

/// An Office Math zone laid out in the style of its run: upright and italic faces of the run's family
/// and the document's math font (OMML default Cambria Math, §22.1.2.61 mathFont) or a substitute with
/// a MATH table (bundled STIX Two Math); the text font when none has one.
fn math_box(
    xml: &str,
    st: &RunStyle,
    fonts: &mut FontManager,
    set: &bo_model::MathSettings,
    room: Option<f32>,
) -> Option<crate::math::MathBox> {
    let family = fonts.info(st.face).family.clone();
    let bold = fonts.info(st.face).bold;
    let upright = fonts.resolve(&family, bold, false).unwrap_or(st.face);
    let italic = fonts.resolve(&family, bold, true).unwrap_or(upright);
    let math = [set.font.to_lowercase().as_str(), "cambria math"]
        .into_iter()
        .find_map(|name| {
            fonts
                .resolve(name, false, false)
                .filter(|f| fonts.math_constants(*f).is_some())
        });
    crate::math::layout_math(xml, st.size, fonts, upright, italic, math, set, room)
}

/// Slot geometry (CORE-MATH-010) of the equation at index offset `offset` of `para`, laid out from
/// `xml` (the zone as written from its tree) in the style of the equation's run, as the paragraph lays
/// it out: coordinates from the equation's left edge (its caret stop) and the line's baseline. `width`
/// is the width it has there: a display equation wider than that is in several lines.
pub fn equation_geometry(
    doc: &bo_model::Document,
    fonts: &mut FontManager,
    para: &Paragraph,
    offset: usize,
    xml: &str,
    width: Option<f32>,
) -> Option<crate::math::EquationGeometry> {
    let (_, spans) = para_index(para);
    let sp = spans.iter().find(|sp| {
        sp.start == offset
            && matches!(
                para.runs.get(sp.run).and_then(|r| r.content.get(sp.item)),
                Some(RunContent::Markup(raw)) if bo_model::index::is_math_xml(&raw.xml)
            )
    })?;
    let props = crate::style::para_props(doc, para);
    let base = para_style_run(doc, &props);
    let rp = run_props(doc, &base, &para.runs.get(sp.run)?.props);
    let st = run_style(doc, fonts, &rp)?;
    let b = math_box(xml, &st, fonts, &doc.design.math, width)?;
    Some(crate::math::EquationGeometry::of(b))
}

/// Lay out the shape / text box of drawing object `img` at index offset `at`.
fn drawing_of(
    inp: &ParaInput<'_>,
    fonts: &mut FontManager,
    cache: &mut LayoutCache,
    img: &Image,
    shape: &bo_model::Shape,
    at: usize,
) -> Result<Drawing, LayoutError> {
    let mut ctx = Ctx {
        doc: inp.doc,
        fonts,
        cache,
        lists: crate::style::ListCounters::default(),
        other_lists: crate::style::ListCounters::default(),
        notes: inp.note_numbers.clone(),
        fields: inp.fields,
        default_tab: inp.default_tab,
        next_id: 0,
        id_origin: 0,
        endnote_order: Vec::new(),
        view: inp.view,
        marks: inp.marks,
        note: None,
        textbox: None,
        story_zones: None,
        cell_wrap: None,
        background: None,
        in_cell: false,
        vertical: inp.vertical,
        line_grid: None,
        char_grid: CharGrid::None,
    };
    shape_drawing(&mut ctx, img, shape, at as u32, inp.width)
}

fn layout_uncached(
    inp: &ParaInput<'_>,
    fonts: &mut FontManager,
    cache: &mut LayoutCache,
) -> Result<ParaLayout, LayoutError> {
    let props = &inp.props;
    let doc = inp.doc;
    let indent_left = props.indent_left.unwrap_or(Twips(0)).to_pt();
    let indent_right = props.indent_right.unwrap_or(Twips(0)).to_pt();
    let mut first = props.indent_first_line.unwrap_or(Twips(0)).to_pt();
    // §17.3.1.6 bidi: in a right-to-left paragraph `left`/`right` (alignment, indents, tab
    // stops) are the logical start/end edges (start = right). Its lines are laid out from
    // the start edge and mirrored in step 4; the areas to flow around are mirrored here.
    let rtl = props.bidi.unwrap_or(false);
    let align = props.align.unwrap_or_default();
    let mirrored: Vec<WrapZone>;
    let wrap: &[WrapZone] = if rtl {
        mirrored = inp.wrap.iter().map(|z| z.mirrored(inp.width)).collect();
        &mirrored
    } else {
        inp.wrap
    };
    let spacing = props.line_spacing.unwrap_or_default();
    let base_run = para_style_run(doc, props);

    // 1. Styles per run, atoms over the index text.
    let (mut index_text, spans) = para_index(inp.para);
    show_soft_hyphens(inp.para, &spans, &mut index_text);
    let mut styles: Vec<RunStyle> = Vec::new();
    let mut run_style_idx: Vec<usize> = Vec::new();
    // Effective run properties (phonetic guides inherit them).
    let mut run_rps: Vec<RunProps> = Vec::new();
    // Runs that follow the section's character grid (§17.3.2.34 snapToGrid).
    let mut on_grid: Vec<bool> = Vec::new();
    for r in &inp.para.runs {
        // The original view shows the formatting before a tracked change (§17.13.5.31).
        let direct = match (&r.props.change, inp.view) {
            (Some(c), RevisionView::Original) => RunProps {
                ins: r.props.ins.clone(),
                del: r.props.del.clone(),
                link: r.props.link.clone(),
                ..c.old.clone()
            },
            _ => r.props.clone(),
        };
        let rp = run_props(doc, &base_run, &direct);
        run_rps.push(rp.clone());
        // Bold / italic revision marks change the face.
        let marked = crate::style::revision_props(&rp, inp.view, &inp.marks);
        let mut st =
            run_style(doc, fonts, marked.as_ref().unwrap_or(&rp)).ok_or(LayoutError::NoFonts)?;
        // §17.3.2.6 color `auto`: white on a dark run / paragraph / cell shading.
        if doc.run_color(&rp).is_none() {
            let bg = st
                .highlight
                .or_else(|| {
                    crate::charfx::mixed_shading(props.shading, props.shading_pattern.as_ref())
                })
                .or(inp.background);
            if let Some(bg) = bg {
                st.color = crate::style::auto_text_on(bg);
            }
        }
        let mut st = revision_style(st, &rp, inp.view, &inp.marks);
        // §17.6.5 docGrid `linesAndChars`: every character advances by its width plus
        // `w:charSpace` / 4096 pt (measured, layout round 15, r14-12: MS Mincho 11 pt on a
        // 11.28 pt pitch, Times New Roman letters 0.28 pt wider each).
        let grid = !run_off_grid(&r.props);
        if let (CharGrid::Add(v), true) = (inp.char_grid, grid) {
            st.spacing += v;
        }
        on_grid.push(grid);
        run_style_idx.push(push_style(&mut styles, st));
    }
    let snap = match inp.char_grid {
        CharGrid::Snap(pitch) if !rtl => Some(pitch),
        _ => None,
    };
    // The paragraph mark (§17.3.1.29 pPr/rPr over the paragraph style), not the last run,
    // gives a line without text its extents: measured (cal-40) an empty run of 10 pt in a
    // 13 pt paragraph keeps the 13 pt line, a 20 pt mark makes it 23 pt, a 8 pt mark 9.2 pt
    // whatever the empty run's size; a mark never changes a line that has text.
    let mark_rp = match &props.mark_run {
        Some(m) => run_props(doc, &base_run, m),
        None => base_run.clone(),
    };
    let mark_style = run_style(doc, fonts, &mark_rp).ok_or(LayoutError::NoFonts)?;
    let no_text = Extents::new(inp.vertical);
    if styles.is_empty() {
        styles.push(mark_style.clone());
    }
    let mut atoms: Vec<Atom> = Vec::new();
    let mut floats = Vec::new();
    // Display equations (m:oMathPara) by start offset: alignment of their own line.
    let mut display_at: HashMap<u32, Alignment> = HashMap::new();
    // Legacy form fields (§17.16.17): open fields (text field?) and the shaded / resized
    // variants of the run styles.
    let mut forms: Vec<bool> = Vec::new();
    let mut form_styles: HashMap<(usize, Option<u32>), usize> = HashMap::new();
    // Inline content controls open here: whether each shows its placeholder (§17.5.2.39
    // showingPlcHdr), and the grey variants of the run styles placeholder text is shown in.
    let mut controls: Vec<bool> = Vec::new();
    let mut placeholder_styles: HashMap<usize, usize> = HashMap::new();
    // §17.3.3.30 sym: the run styles in the fonts of its symbol characters.
    let mut sign_styles: HashMap<(usize, String), usize> = HashMap::new();
    let mut signs: Vec<(usize, usize)> = Vec::new();
    // A deletion shown as a caret / hash: one symbol per run of deleted text.
    let mut in_symbol = false;
    for sp in &spans {
        let run = &inp.para.runs[sp.run];
        let mut style = run_style_idx[sp.run];
        let item = &run.content[sp.item];
        match item {
            RunContent::ControlStart(cc) if !cc.block => controls.push(cc.placeholder),
            RunContent::ControlEnd(false) => {
                controls.pop();
            }
            _ => {}
        }
        // Placeholder text in an automatic colour shows grey, as editors show placeholders.
        if controls.last() == Some(&true) && run_rps[sp.run].color.is_none() {
            style = *placeholder_styles.entry(style).or_insert_with(|| {
                let mut st = styles[style].clone();
                st.color = PLACEHOLDER_GREY;
                push_style(&mut styles, st)
            });
        }
        match item {
            RunContent::FormField(f) => forms.push(f.is_text()),
            RunContent::FormEnd => {
                forms.pop();
                continue;
            }
            // The result of a check box / drop-down field is not shown, its state is.
            _ if forms.last() == Some(&false) => continue,
            _ => {}
        }
        if !forms.is_empty() {
            // Form field results are shaded; a check box of a fixed size (§17.16.29) has it.
            let size = match item {
                RunContent::FormField(f) => match &f.kind {
                    bo_model::FormFieldKind::CheckBox(c) => c.size,
                    _ => None,
                },
                _ => None,
            };
            style = *form_styles.entry((style, size)).or_insert_with(|| {
                let mut st = styles[style].clone();
                if st.highlight.is_none() && !doc.design.do_not_shade_form_data {
                    st.highlight = Some(FORM_SHADING);
                }
                if let Some(hp) = size {
                    st.size = hp.max(2) as f32 / 2.0;
                }
                push_style(&mut styles, st)
            });
        }
        let mut sign = None;
        if let RunContent::Opaque(raw) = item {
            if let Some((font, c)) = bo_model::index::symbol_char(&raw.xml) {
                if let Some(at) = sign_styles.get(&(style, font.clone())) {
                    style = *at;
                } else {
                    let own = RunProps {
                        font: Some(font.clone()),
                        font_h_ansi: None,
                        font_east_asia: None,
                        font_cs: None,
                        theme_ascii: None,
                        theme_h_ansi: None,
                        theme_east_asia: None,
                        theme_cs: None,
                        ..run_rps[sp.run].clone()
                    };
                    let of = run_style(doc, fonts, &own).ok_or(LayoutError::NoFonts)?;
                    let st = RunStyle {
                        face: of.face,
                        faces: of.faces,
                        stand_in: of.stand_in,
                        line: of.line,
                        line_ea: of.line_ea,
                        small: None,
                        caps: false,
                        ..styles[style].clone()
                    };
                    let at = push_style(&mut styles, st);
                    sign_styles.insert((style, font.clone()), at);
                    style = at;
                }
                let own = c.to_string();
                sign = Some(if fonts.draws_signs(styles[style].face, &own) {
                    own
                } else {
                    crate::style::shown_signs(fonts, styles[style].face, &own, Some(&font))
                });
                // It is a letter of the word it stands in (measured, layout round 20).
                signs.push((sp.start, sp.end));
            }
        }
        let math = match item {
            RunContent::Markup(raw) if bo_model::index::is_math_xml(&raw.xml) => {
                if let Some(a) = crate::math::display_alignment(&raw.xml, &doc.design.math) {
                    display_at.insert(sp.start as u32, a);
                }
                // The line of a display equation, less its margins (§22.1.2.59 lMargin, §22.1.2.91
                // rMargin).
                let set = &doc.design.math;
                let margins = if set.display_defaults {
                    set.left_margin.to_pt() + set.right_margin.to_pt()
                } else {
                    0.0
                };
                let room = inp.width - indent_left - indent_right - margins;
                math_object(&raw.xml, &styles[style], fonts, set, Some(room))
            }
            // §17.3.3.25 ruby; §17.3.2.10 eastAsianLayout combine.
            RunContent::Opaque(raw) if bo_model::index::is_ruby_xml(&raw.xml) => {
                crate::ruby::ruby_object(&raw.xml, &run_rps[sp.run], doc, fonts)
            }
            RunContent::Text(t) if styles[style].combine && !styles[style].hidden => {
                crate::ruby::combine_object(t, &styles[style], fonts)
            }
            // §17.16.5.17 EQ: the equation drawn by the math layout while its result shows.
            RunContent::Field { instr, codes, .. }
                if inp.fields.codes == *codes
                    && instr
                        .split_whitespace()
                        .next()
                        .is_some_and(|k| k.eq_ignore_ascii_case("EQ")) =>
            {
                match bo_model::enclose::Enclosed::parse(instr) {
                    Some(e) => crate::enclose::enclosed_object(&e, &styles[style], fonts),
                    None => bo_model::eq::to_omml(instr).and_then(|x| {
                        math_object(&x, &styles[style], fonts, &doc.design.math, None)
                    }),
                }
            }
            _ => None,
        };
        let drawing = match item {
            RunContent::Image(img) => match &img.shape {
                Some(s) => Some(Arc::new(drawing_of(inp, fonts, cache, img, s, sp.start)?)),
                None => None,
            },
            _ => math.as_ref().map(|m| m.1.clone()),
        };
        if let RunContent::Image(img) = item {
            if img.anchor.is_some() {
                // A floating picture deleted (final view) or inserted (original view)
                // by a tracked change is not shown (§17.13.5.14, §17.13.5.18), nor is a
                // hidden object (§20.4.2.5 docPr), which leaves its place to the text
                // (measured: the text flows as without it).
                if !styles[style].hidden && !img.is_hidden() {
                    let mut img = (**img).clone();
                    // Text wraps around a box at the size its text gives it.
                    let fitted = img
                        .shape
                        .as_ref()
                        .and_then(|s| s.style.as_ref())
                        .is_some_and(|s| s.auto_fit);
                    if let (true, Some(PageItem::Shape { h, .. })) =
                        (fitted, drawing.as_ref().and_then(|d| d.items.first()))
                    {
                        if (h - img.height.to_pt()).abs() > 0.01 {
                            img.height = bo_model::Emu::from_pt(*h);
                        }
                    }
                    floats.push(Float {
                        img,
                        drawing,
                        para: None,
                    });
                }
                continue;
            }
        }
        if let Some(sym) = (sp.start != sp.end)
            .then(|| crate::style::deletion_symbol(&run_rps[sp.run], inp.view, &inp.marks))
            .flatten()
        {
            if !std::mem::replace(&mut in_symbol, true) {
                atoms.push(Atom {
                    start: sp.start,
                    end: sp.end,
                    style,
                    text: sym.to_owned(),
                    object: true,
                    image: None,
                    drawing: None,
                    note: None,
                    obj_d: 0.0,
                });
            }
            continue;
        }
        in_symbol = false;
        if styles[style].hidden || sp.start == sp.end {
            continue;
        }
        let (text, object, image, note) = match item {
            RunContent::Opaque(_) if sign.is_some() => (sign.unwrap_or_default(), true, None, None),
            RunContent::Image(img) => (String::new(), true, Some((**img).clone()), None),
            RunContent::Markup(_) | RunContent::Opaque(_) | RunContent::Text(_)
                if math.is_some() =>
            {
                (
                    String::new(),
                    true,
                    math.as_ref().map(|m| m.0.clone()),
                    None,
                )
            }
            // An EQ field drawn as an equation.
            RunContent::Field { .. } if math.is_some() => (
                String::new(),
                true,
                math.as_ref().map(|m| m.0.clone()),
                None,
            ),
            RunContent::Field {
                instr,
                cached,
                codes,
                ..
            } => {
                // A field toggled by itself (Shift+F9) shows the other view.
                let f = FieldContext {
                    codes: inp.fields.codes != *codes,
                    ..inp.fields
                };
                (field_text(instr, cached, f), true, None, None)
            }
            RunContent::FormField(f) => (
                if inp.fields.codes {
                    format!("{{ {} }}", f.kind.keyword())
                } else {
                    f.display().unwrap_or_default()
                },
                true,
                None,
                None,
            ),
            RunContent::FootnoteRef(id) | RunContent::EndnoteRef(id) => {
                let key = (matches!(item, RunContent::EndnoteRef(_)), *id);
                (
                    inp.note_numbers
                        .get(&key)
                        .cloned()
                        .unwrap_or_else(|| "*".to_owned()),
                    true,
                    None,
                    Some(key),
                )
            }
            RunContent::NoteMark => (
                inp.note_mark.unwrap_or_default().to_owned(),
                true,
                None,
                None,
            ),
            // §17.3.3.29 softHyphen: with the formatting marks shown, an optional hyphen
            // shows as "¬" and takes its width, as in the reference word processor (same
            // UTF-8 length, so offsets stay); otherwise it is invisible.
            _ if inp.marks.show_hidden => (
                index_text[sp.start..sp.end].replace('\u{00AD}', "\u{00AC}"),
                false,
                None,
                None,
            ),
            _ => (index_text[sp.start..sp.end].to_owned(), false, None, None),
        };
        atoms.push(Atom {
            start: sp.start,
            end: sp.end,
            style,
            text,
            object,
            image,
            drawing,
            note,
            obj_d: math.as_ref().map_or(0.0, |m| m.2),
        });
    }

    // 2. Words at the break opportunities, then pieces.
    let mut words: Vec<Word> = Vec::new();
    if let Some((label, lrp, suffix)) = &inp.label {
        // §17.3.1.29: the number looks as the paragraph mark does, where its level (§17.9.24)
        // does not say otherwise, but for underline, shading and hidden text (measured, layout
        // round 20: 17 properties). Small capitals do not reach it from anywhere.
        let of_mark = props.mark_run.as_ref().map(|m| {
            let m = RunProps {
                underline: None,
                underline_color: None,
                underline_theme: None,
                shading: None,
                shading_theme: None,
                shading_pattern: None,
                hidden: None,
                ..RunProps::clone(m)
            };
            run_props(doc, &base_run, &m)
        });
        let under = of_mark.as_ref().unwrap_or(&base_run);
        let of_label = |own: &RunProps| RunProps {
            small_caps: None,
            // Its letters are never kerned (measured: 48 numbers in 4 fonts).
            kern: None,
            ..own.inherit(under)
        };
        let mut lstyle = run_style(doc, fonts, &of_label(lrp)).ok_or(LayoutError::NoFonts)?;
        lstyle.label = true;
        let picture = props
            .num
            .and_then(|n| crate::style::label_picture(doc, n, lstyle.size));
        if picture.is_some() {
            // The picture stands on a line of the paragraph's font, not of the font of the
            // text it replaces (reference, layout round 18: Courier New beside Symbol).
            let lrp = RunProps {
                font: None,
                font_h_ansi: None,
                theme_ascii: None,
                theme_h_ansi: None,
                ..lrp.clone()
            };
            lstyle = run_style(doc, fonts, &of_label(&lrp)).ok_or(LayoutError::NoFonts)?;
            lstyle.label = true;
        }
        let si = push_style(&mut styles, lstyle);
        let mut pieces = Vec::new();
        if let Some(img) = picture {
            pieces.push(Piece {
                kind: Kind::Object,
                text: "\u{FFFC}".into(),
                width: img.width.to_pt(),
                obj_h: img.height.to_pt(),
                image: Some(Box::new(img)),
                level: u8::from(rtl),
                ..special_piece(Kind::Tab, si, &styles, 0, true)
            });
        } else if !label.is_empty() {
            // The signs of a symbol font that is not installed show as Unicode characters.
            let text = if fonts.draws_signs(styles[si].face, label) {
                label.clone()
            } else {
                crate::style::shown_signs(fonts, styles[si].face, label, lrp.font.as_deref())
            };
            pieces.extend(label_pieces(&text, rtl, si, &styles, fonts));
        }
        match suffix.as_str() {
            "space" => {
                // In Arial when the level names no font, whatever the font of the number, on
                // the line of the number (measured, layout round 20: 84 numbers).
                let own = [
                    &lrp.font,
                    &lrp.font_h_ansi,
                    &lrp.theme_ascii,
                    &lrp.theme_h_ansi,
                ];
                let named = own.iter().any(|f| f.is_some());
                let of_space = if named || label.is_empty() {
                    si
                } else {
                    let rp = RunProps {
                        font: Some("Arial".into()),
                        font_h_ansi: None,
                        theme_ascii: None,
                        theme_h_ansi: None,
                        ..of_label(lrp)
                    };
                    let mut st = run_style(doc, fonts, &rp).ok_or(LayoutError::NoFonts)?;
                    st.label = true;
                    push_style(&mut styles, st)
                };
                let space = label_pieces(" ", rtl, of_space, &styles, fonts);
                pieces.extend(space.into_iter().map(|p| Piece { style: si, ..p }));
            }
            "nothing" => {}
            _ => pieces.push(Piece {
                level: u8::from(rtl),
                ..special_piece(Kind::Tab, si, &styles, 0, true)
            }),
        }
        // §17.9.7 lvlJc: the number ends at the first line's indent or has its middle there, a
        // space after it counted in; its tab may stop at the left indent the number ends at
        // (measured, layout round 20: 252 numbers). Right-to-left paragraphs: not measured.
        let part = match props.num.map(|n| crate::style::label_align(doc, n)) {
            Some(Alignment::Right) if !rtl => 1.0,
            Some(Alignment::Center) if !rtl => 0.5,
            _ => 0.0,
        };
        if part > 0.0 {
            let own = pieces.iter().filter(|p| p.kind != Kind::Tab);
            let tab = pieces.last().is_some_and(|p| p.kind == Kind::Tab);
            let slack = if tab && first == 0.0 && part > 0.5 {
                0.02
            } else {
                0.0
            };
            first -= own.map(|p| p.width).sum::<f32>() * part + slack;
        }
        if !pieces.is_empty() {
            words.push(Word::new(pieces));
        }
    }
    let mut prev = 0;
    // §17.3.2.20 lang@eastAsia of the paragraph's first East Asian text.
    let east_asian = crate::breaks::EastAsian::of(
        spans
            .iter()
            .find(|sp| {
                let mut text = index_text[sp.start..sp.end].chars();
                text.any(|c| c >= '\u{2E80}' && c != '\u{FFFC}')
            })
            .and_then(|sp| run_rps[sp.run].lang.as_ref())
            .and_then(|l| l.east_asia.as_deref()),
    );
    // §17.3.1.21 overflowPunct: punctuation past the end of the line, from compatibility
    // mode 15 on of justified text only (measured, layout round 18).
    let overhang = |pieces: &[Piece]| {
        if doc.no_east_asian_default {
            0.0
        } else if align == Alignment::Justify || !doc.modern_layout() {
            overhang(pieces, east_asian)
        } else {
            0.0
        }
    };
    let breaks = crate::breaks::opportunities(&index_text, east_asian);
    // A footnote / endnote reference (§17.11.14, §17.11.7) sticks to the text it touches: the
    // reference word processor never breaks between "dung." and its mark (r13-28, docs/ui/
    // REPORT.md "Dàn trang vòng 13"); the object character would allow a break on both sides.
    let notes = atoms.iter().filter(|a| a.note.is_some());
    let notes = notes.map(|a| (a.start, a.end));
    let notes: Vec<(usize, usize)> = notes.chain(signs).collect();
    let glued = |i: usize| {
        let b = index_text.as_bytes();
        notes.iter().any(|&(s, e)| {
            (s == i && i > 0 && !b[i - 1].is_ascii_whitespace())
                || (e == i && i < b.len() && !b[i].is_ascii_whitespace())
        })
    };
    let breaks: Vec<usize> = breaks
        .into_iter()
        .filter(|&i| i >= index_text.len() || !glued(i))
        .collect();
    let base_level = u8::from(rtl);
    let rtl_runs: Vec<std::ops::Range<usize>> = spans
        .iter()
        .filter(|sp| run_rps[sp.run].rtl == Some(true) && sp.end > sp.start)
        .map(|sp| sp.start..sp.end)
        .collect();
    let levels = bidi_levels(&index_text, rtl, &rtl_runs);
    for idx in breaks {
        if idx > prev {
            let ranges = chunk_ranges(&index_text, prev, idx);
            if ranges.len() > 1 {
                // Chunks are shaped when reached (see `Word::lazy`).
                for (k, range) in ranges.into_iter().enumerate() {
                    words.push(Word {
                        pieces: Vec::new(),
                        chunk: if k == 0 { Chunk::First } else { Chunk::Next },
                        lazy: Some(range),
                    });
                }
            } else {
                let mut pieces = word_pieces(&atoms, prev, idx, &styles, fonts);
                if let Some(lv) = &levels {
                    pieces = split_by_level(pieces, lv, &styles, fonts);
                } else if snap.is_some() {
                    pieces = split_for_grid(pieces, &styles, fonts);
                }
                kern_trailing_space(&mut pieces, &atoms, idx, &styles, fonts, levels.is_some());
                if !pieces.is_empty() {
                    words.push(Word::new(pieces));
                }
            }
        }
        prev = idx;
    }

    // U+3000 and above start with these bytes.
    if snap.is_none() && index_text.bytes().any(|b| b >= 0xE3) {
        let on = |v: Option<bool>| v.unwrap_or(true) && !doc.no_east_asian_default;
        let kinds = (on(props.auto_space_de), on(props.auto_space_dn));
        // A `linesAndChars` grid widens the space with the characters (measured, 3 sizes).
        let grid = match inp.char_grid {
            CharGrid::Add(v) => v,
            _ => 0.0,
        };
        space_scripts(&mut words, kinds, grid, &styles, fonts);
    }

    // A display equation takes a line of its own: virtual line breaks end the text before it and the
    // equation itself (unless it ends the paragraph).
    if !display_at.is_empty() {
        let mut out: Vec<Word> = Vec::with_capacity(words.len() + 2);
        for mut w in words {
            shape_lazy(
                &mut w,
                &atoms,
                &styles,
                fonts,
                levels.as_deref(),
                snap.is_some(),
            );
            let mut rest: Vec<Piece> = Vec::new();
            for p in w.pieces {
                let display = p.kind == Kind::Object && display_at.contains_key(&p.start());
                if !display {
                    // Spaces right after an equation stay on its line (before its break).
                    let after_eq = rest.is_empty()
                        && p.kind == Kind::Space
                        && out.last().is_some_and(|w: &Word| {
                            w.pieces
                                .last()
                                .is_some_and(|b| b.kind == Kind::LineBreak && b.virtual_)
                        });
                    if after_eq {
                        if let Some(w) = out.last_mut() {
                            let at = w.pieces.len() - 1;
                            w.pieces.insert(at, p);
                        }
                    } else {
                        rest.push(p);
                    }
                    continue;
                }
                let ps = p.style;
                let brk = |at: u32| special_piece(Kind::LineBreak, ps, &styles, at, true);
                if !rest.is_empty() {
                    rest.push(brk(p.start()));
                    out.push(Word {
                        pieces: std::mem::take(&mut rest),
                        chunk: w.chunk,
                        lazy: None,
                    });
                } else if let Some(prev) = out.last_mut() {
                    if prev.brk().is_none() {
                        prev.pieces.push(brk(p.start()));
                    }
                }
                let end = p.end();
                let mut obj = vec![p];
                obj.push(brk(end));
                out.push(Word::new(obj));
            }
            if !rest.is_empty() {
                out.push(Word {
                    pieces: rest,
                    chunk: w.chunk,
                    lazy: None,
                });
            }
        }
        // No empty line after an equation that ends the paragraph.
        if let Some(last) = out.last_mut() {
            let only_trailing = last
                .pieces
                .last()
                .is_some_and(|p| p.kind == Kind::LineBreak && p.virtual_);
            if only_trailing {
                last.pieces.pop();
            }
        }
        words = out;
    }

    // Whether pieces end at an optional hyphen (§17.3.3.29), which shows when the line
    // breaks after it (with the formatting marks shown it is always there).
    let has_soft = !inp.marks.show_hidden && index_text.contains('\u{AD}');
    let soft_hyphen = |pieces: &[Piece]| {
        has_soft
            && pieces.iter().rev().find(|p| !p.virtual_).is_some_and(|p| {
                // An optional hyphen is an item of its own and leaves no piece.
                let end = p.end() as usize;
                let ends = |t: &str| t.ends_with('\u{00AD}');
                index_text.get(..end).is_some_and(ends)
                    || index_text
                        .get(end..)
                        .is_some_and(|t| t.starts_with('\u{00AD}'))
            })
    };

    // 3. Greedy line filling.
    let tabs: Vec<TabStop> = props.tabs.clone().unwrap_or_default();
    let tab_ctx = TabCtx {
        stops: &tabs,
        default: inp.default_tab.max(1.0),
        hanging_at: if first < 0.0 { Some(indent_left) } else { None },
        right_edge: inp.width - indent_right,
        margin: inp.width.max(inp.width - indent_right),
        auto_decimal: cell_decimal_stop(inp.in_cell, props, &tabs),
        aligned: aligned_tabs(inp.para, inp.width, indent_left, indent_right),
        snap: snap.filter(|_| levels.is_none()),
        off_grid: spans
            .iter()
            .filter(|sp| !on_grid[sp.run] && sp.end > sp.start)
            .map(|sp| (sp.start as u32, sp.end as u32))
            .collect(),
    };
    let avail = |first_line: bool| {
        (inp.width - indent_left - indent_right - if first_line { first } else { 0.0 }).max(1.0)
    };
    let mut lines: Vec<Vec<Piece>> = Vec::new();
    let mut line_breaks: Vec<Option<Kind>> = Vec::new();
    let mut cur: Vec<Piece> = Vec::new();
    let mut queue: std::collections::VecDeque<Word> = words.into();
    // §17.15.1.10 autoHyphenation unless §17.3.1.34 suppressAutoHyphens.
    let hyph = (doc.hyphenation.auto && !props.suppress_auto_hyphens.unwrap_or(false)).then(|| {
        let h = &doc.hyphenation;
        Hyph {
            zone: (!doc.modern_layout()).then(|| {
                h.zone
                    .unwrap_or(bo_model::Hyphenation::DEFAULT_ZONE)
                    .to_pt()
                    .max(0.0)
            }),
            limit: usize::from(h.consecutive_limit.unwrap_or(0)),
            no_caps: h.no_caps,
        }
    });
    // Lines ending in an automatic hyphen, and how many in a row end so.
    let mut hyph_lines: std::collections::HashSet<usize> = std::collections::HashSet::new();
    let mut in_row = 0usize;
    // Segments of each line: (first piece, start x, width). One per line unless the
    // line flows around a wrapped picture.
    let mut segs: Vec<Vec<(usize, f32, f32)>> = Vec::new();
    // Empty lines that move a word too wide for the segments beside a picture down to
    // the picture's bottom: line index → height.
    let mut skip_h: HashMap<usize, f32> = HashMap::new();
    if !wrap.is_empty() {
        let x1 = inp.width - indent_right;
        let mut y = 0.0f32;
        let mut prev_h: Option<f32> = None;
        let mut row: Vec<(f32, f32)> = Vec::new();
        let mut cur_segs: Vec<(usize, f32, f32)> = Vec::new();
        let mut skipped = 0u32;
        while let Some(mut word) = queue.pop_front() {
            shape_lazy(
                &mut word,
                &atoms,
                &styles,
                fonts,
                levels.as_deref(),
                snap.is_some(),
            );
            if word.pieces.is_empty() {
                continue;
            }
            let is_first = lines.is_empty();
            if row.is_empty() {
                let h = prev_h.unwrap_or_else(|| {
                    row_height(no_text, &word.pieces, &styles, &mark_style, spacing)
                });
                let ind = LineIndent {
                    left: indent_left,
                    first: if is_first { first } else { 0.0 },
                    right: x1,
                    modern: doc.modern_layout(),
                };
                // From compatibility mode 15 on, the extra room of multiple line spacing
                // (§17.3.1.33) may lie over an object (measured, layout round 18).
                let inked = match spacing {
                    LineSpacing::Auto(m) if ind.modern && m > 240 => h * 240.0 / m as f32,
                    _ => h,
                };
                while let Some(z) = wrap
                    .iter()
                    .find(|z| z.is_band() && y < z.bottom - 0.01 && y + inked > z.top + 0.01)
                {
                    y = z.bottom;
                }
                row = indented_segments(wrap, &ind, inp.width, y, inked);
                cur_segs = vec![(0, row[0].0, row[0].1)];
            }
            let seg = cur_segs.len() - 1;
            let (seg_start, start_x, max) = cur_segs[seg];
            let mut trial = cur[seg_start..].to_vec();
            trial.extend(word.pieces.iter().cloned());
            let (_, ink) = position(&trial, start_x, &tab_ctx);
            let ink = if hanging_tabs(&word, &cur[seg_start..], start_x, &tab_ctx) {
                0.0
            } else {
                ink
            };
            let room = if ink <= max && !has_soft {
                max
            } else if align == Alignment::Justify && doc.modern_layout() {
                let (_, before) = position(&cur[seg_start..], start_x, &tab_ctx);
                max + squeeze_room(&trial, ink - before) + overhang(&trial)
            } else {
                max + overhang(&trial)
            };
            let overflow = ink > room + FIT_EPS
                || (!cur[seg_start..].is_empty()
                    && soft_hyphen(&word.pieces)
                    && !hyphen_fits(&word, &queue, room - ink, &soft_hyphen, &styles, fonts));
            if overflow && seg + 1 < row.len() {
                // Continue on the other side of the picture.
                cur_segs.push((cur.len(), row[seg + 1].0, row[seg + 1].1));
                queue.push_front(word);
                continue;
            }
            // A word wider than every segment beside the picture but not than the column
            // moves down a line at a time until it fits (measured black-box in the
            // reference word processor, docs/ui/REPORT.md "Dàn trang vòng 7": an 88 pt word
            // beside an 85 pt segment starts the first line below the picture, unbroken).
            if overflow && cur.is_empty() && word.chunk == Chunk::No && skipped < 256 {
                let x0 = indent_left + if is_first { first } else { 0.0 };
                let narrowed = row.len() > 1 || row[0].1 < x1 - x0 - 0.01;
                if narrowed && ink - start_x <= x1 - x0 + 0.01 {
                    let h = prev_h.unwrap_or_else(|| {
                        row_height(no_text, &word.pieces, &styles, &mark_style, spacing)
                    });
                    // Down to the bottom of the nearest object beside the line.
                    let gap = wrap
                        .iter()
                        .filter(|z| y < z.bottom && y + h > z.top)
                        .map(|z| z.bottom - y)
                        .fold(f32::INFINITY, f32::min);
                    let gap = if gap.is_finite() { gap.max(0.5) } else { h };
                    skip_h.insert(lines.len(), gap);
                    lines.push(Vec::new());
                    line_breaks.push(None);
                    segs.push(std::mem::take(&mut cur_segs));
                    row.clear();
                    y += gap;
                    prev_h = Some(h);
                    skipped += 1;
                    queue.push_front(word);
                    continue;
                }
            }
            if overflow && cur.is_empty() {
                if let Some((tabs, text)) = split_tabs(&word) {
                    cur.extend(tabs.pieces);
                    queue.push_front(text);
                    continue;
                }
            }
            // A chunk of an over-long run is cut where the segment ends.
            let cut = if overflow
                && (word.chunk == Chunk::Next || (word.chunk == Chunk::First && cur.is_empty()))
            {
                let (_, used) = position(&cur[seg_start..], start_x, &tab_ctx);
                fit_split(&word, max - used, cur.is_empty())
            } else {
                None
            };
            if cut.is_none() && overflow && cur.is_empty() && word.char_count() > 1 {
                // One part back means the word cannot be divided (a single grapheme of
                // several characters, e.g. a letter with combining marks): it overflows
                // the line as it is. Queuing it again would never end.
                let parts = explode(&word, fonts);
                if parts.len() > 1 {
                    for w2 in parts.into_iter().rev() {
                        queue.push_front(w2);
                    }
                    continue;
                }
            }
            let end = if let Some((head, tail)) = cut {
                cur.extend(head.pieces);
                queue.push_front(tail);
                in_row = 0;
                Some(None)
            } else {
                None
            };
            let split = if end.is_some() {
                None
            } else if overflow && !cur.is_empty() && word.chunk == Chunk::No {
                hyph.as_ref()
                    .filter(|h| h.limit == 0 || in_row < h.limit)
                    .and_then(|h| {
                        hyphenate(
                            &word,
                            &cur[seg_start..],
                            start_x,
                            max,
                            &tab_ctx,
                            &styles,
                            fonts,
                            h,
                            align == Alignment::Justify && doc.modern_layout(),
                        )
                    })
            } else {
                None
            };
            let end = if end.is_some() {
                end
            } else if let Some((head, tail)) = split {
                cur.extend(head.pieces);
                queue.push_front(tail);
                hyph_lines.insert(lines.len());
                in_row += 1;
                Some(None)
            } else if overflow && !cur.is_empty() {
                queue.push_front(word);
                in_row = 0;
                Some(None)
            } else {
                let brk = word.brk();
                cur.extend(word.pieces);
                brk.map(Some)
            };
            if let Some(brk) = end {
                let h = row_height(no_text, &cur, &styles, &mark_style, spacing);
                lines.push(std::mem::take(&mut cur));
                line_breaks.push(brk);
                segs.push(std::mem::take(&mut cur_segs));
                row.clear();
                y += h;
                prev_h = Some(h);
            }
        }
        if !cur_segs.is_empty() {
            segs.push(cur_segs);
        }
    }
    while let Some(mut word) = queue.pop_front() {
        shape_lazy(
            &mut word,
            &atoms,
            &styles,
            fonts,
            levels.as_deref(),
            snap.is_some(),
        );
        if word.pieces.is_empty() {
            continue;
        }
        let is_first = lines.is_empty();
        let start_x = indent_left + if is_first { first } else { 0.0 };
        let max = avail(is_first);
        // Measure the line with the word appended, then take the word back: moving the
        // pieces avoids cloning the whole line for every word (CORE-PERF-001).
        let base = cur.len();
        cur.append(&mut word.pieces);
        let (_, ink) = position(&cur, start_x, &tab_ctx);
        let max = max + room_past_indent(&cur, start_x, &tab_ctx);
        word.pieces = cur.split_off(base);
        // Only a tab with text after it takes that text to the next line.
        let ink = if hanging_tabs(&word, &cur, start_x, &tab_ctx) {
            0.0
        } else {
            ink
        };
        // Narrower spaces and signs past the end: only for a word that would not fit.
        let room = if ink <= max && !has_soft {
            max
        } else if align == Alignment::Justify && doc.modern_layout() && !cur.is_empty() {
            let (_, before) = position(&cur, start_x, &tab_ctx);
            cur.append(&mut word.pieces);
            let r = squeeze_room(&cur, ink - before) + overhang(&cur);
            word.pieces = cur.split_off(base);
            max + r
        } else {
            max + overhang(&word.pieces)
        };
        // Tabs that start the line stay on it when the text after them is too long.
        if ink > max + FIT_EPS && cur.is_empty() {
            if let Some((tabs, text)) = split_tabs(&word) {
                cur.extend(tabs.pieces);
                queue.push_front(text);
                continue;
            }
        }
        // A chunk of an over-long run continues the line and is cut where it ends.
        if ink > max + FIT_EPS
            && (word.chunk == Chunk::Next || (word.chunk == Chunk::First && cur.is_empty()))
        {
            let (_, used) = position(&cur, start_x, &tab_ctx);
            if let Some((head, tail)) = fit_split(&word, max - used, cur.is_empty()) {
                cur.extend(head.pieces);
                lines.push(std::mem::take(&mut cur));
                line_breaks.push(None);
                queue.push_front(tail);
                in_row = 0;
                continue;
            }
        }
        if ink > room + FIT_EPS && word.chunk == Chunk::No {
            // §17.15.1.10 autoHyphenation: the first part of the word and a hyphen.
            let split = hyph
                .as_ref()
                .filter(|h| h.limit == 0 || in_row < h.limit)
                .and_then(|h| {
                    let squeeze = align == Alignment::Justify && doc.modern_layout();
                    hyphenate(
                        &word, &cur, start_x, max, &tab_ctx, &styles, fonts, h, squeeze,
                    )
                });
            if let Some((head, tail)) = split {
                cur.extend(head.pieces);
                hyph_lines.insert(lines.len());
                lines.push(std::mem::take(&mut cur));
                line_breaks.push(None);
                queue.push_front(tail);
                in_row += 1;
                continue;
            }
        }
        if !cur.is_empty()
            && (ink > room + FIT_EPS
                || (soft_hyphen(&word.pieces)
                    && !hyphen_fits(&word, &queue, room - ink, &soft_hyphen, &styles, fonts)))
        {
            lines.push(std::mem::take(&mut cur));
            line_breaks.push(None);
            queue.push_front(word);
            in_row = 0;
            continue;
        }
        if cur.is_empty() && ink > max + FIT_EPS && word.char_count() > 1 {
            // See the wrapped case above: an indivisible word is placed as it is.
            let parts = explode(&word, fonts);
            if parts.len() > 1 {
                for w2 in parts.into_iter().rev() {
                    queue.push_front(w2);
                }
                continue;
            }
        }
        let brk = word.brk();
        cur.extend(word.pieces);
        if brk.is_some() {
            lines.push(std::mem::take(&mut cur));
            line_breaks.push(brk);
        }
    }
    // A paragraph ending in a text wrapping break or a §17.18.3 column break keeps a line for
    // its mark (after a column break: at the top of the next column / page; measured black-box
    // in the reference word processor, compat 14 and 15, 1–3 columns — r13-11, docs/ui/REPORT.md
    // "Dàn trang vòng 13"); after a page break the mark stays on the break's line.
    let ended_with_line_break = matches!(
        line_breaks.last().copied().flatten(),
        Some(Kind::LineBreak | Kind::ColumnBreak)
    );
    if !cur.is_empty() || lines.is_empty() || ended_with_line_break {
        lines.push(cur);
        line_breaks.push(None);
    }
    let n_lines = lines.len();
    segs.truncate(n_lines);
    while segs.len() < n_lines {
        let is_first = segs.is_empty();
        segs.push(vec![(
            0,
            indent_left + if is_first { first } else { 0.0 },
            avail(is_first),
        )]);
    }

    // 4. Position pieces → fragments, carets, alignment and line height.
    let mut out: Vec<RelLine> = Vec::with_capacity(n_lines);
    let para_end = index_text.len() as u32;
    for (li, mut line_pieces) in lines.into_iter().enumerate() {
        let is_last = li + 1 == n_lines;
        let brk = line_breaks[li];
        // §17.3.3.29 softHyphen: a line broken at an optional hyphen shows a hyphen; so does
        // a line ended by automatic hyphenation (§17.15.1.10). It is part of the line: a
        // justified or right-aligned one ends with the hyphen at the margin.
        let hyphen_at =
            (!is_last && brk.is_none() && (hyph_lines.contains(&li) || soft_hyphen(&line_pieces)))
                .then(|| line_pieces.iter().rposition(|p| p.kind == Kind::Text))
                .flatten()
                .map(|i| {
                    let h = hyphen_piece(&line_pieces[i], &styles, fonts);
                    line_pieces.insert(i + 1, h);
                    i + 1
                });
        // A display equation's line follows its m:jc instead of the paragraph alignment.
        let equation = line_pieces.iter().find_map(|p| {
            (p.kind == Kind::Object)
                .then(|| display_at.get(&p.start()).copied())
                .flatten()
        });
        let align = equation.unwrap_or(align);
        // §22.1.2.59 lMargin, §22.1.2.91 rMargin: added to the paragraph's on that line.
        let math = &doc.design.math;
        let (math_left, math_right) = if equation.is_some() && math.display_defaults {
            (math.left_margin.to_pt(), math.right_margin.to_pt())
        } else {
            (0.0, 0.0)
        };
        let mut ext = no_text;
        let mut obj_ascent = 0.0f32;
        let mut obj_descent = 0.0f32;
        let mut frags: Vec<Draft> = Vec::new();
        let mut carets: Vec<(u32, f32)> = Vec::new();
        let mut objects = Vec::new();
        let mut highlights = Vec::new();
        let mut borders: Vec<(f32, f32, bo_model::Border)> = Vec::new();
        let mut notes = Vec::new();
        let mut first_caret = None;
        let line_segs = &segs[li];
        for (sk, &(s0, start_x, max)) in line_segs.iter().enumerate() {
            let s1 = line_segs.get(sk + 1).map_or(line_pieces.len(), |s| s.0);
            let pieces = &line_pieces[s0.min(s1)..s1];
            let last_seg = sk + 1 == line_segs.len();
            let (xs, mut ink_end) = position(pieces, start_x, &tab_ctx);
            if ink_end > max + 0.01 {
                ink_end -= overhang(pieces);
            }
            // A justified line kept by narrowing its spaces (see `squeeze_room`) is
            // justified even when it is the paragraph's last.
            let squeezed = align == Alignment::Justify
                && doc.modern_layout()
                && ink_end > max + 0.01
                && ink_end <= max + squeeze_room(pieces, f32::INFINITY) + 0.01;
            // The space between scripts after the last character is not part of the line.
            let inked = pieces.iter().rposition(|p| p.kind != Kind::Space);
            ink_end -= inked.map_or(0.0, |i| pieces[i].auto);
            let slack = if squeezed {
                max - ink_end
            } else {
                (max - ink_end).max(0.0)
            };
            // Round 27: a distributed paragraph (§17.18.44 distribute) fills every line, its
            // last too, with the room spread between all its characters.
            let distribute = align == Alignment::Distribute;
            // A line ending in a text-wrapping break is stretched too unless the document
            // sets doNotExpandShiftReturn (§17.15.3; measured, layout round 14 `jc-shiftret`).
            let stretch_break = brk == Some(Kind::LineBreak) && !doc.do_not_expand_shift_return;
            let justify = distribute
                || (align == Alignment::Justify
                    && (squeezed || !last_seg || (!is_last && (brk.is_none() || stretch_break))));
            let last_tab = pieces.iter().rposition(|p| p.kind == Kind::Tab);
            // Room of the space between scripts, which stretches and narrows with the spaces;
            // a line of East Asian text without either spreads its characters (measured,
            // layout round 18).
            let inner = Inner::of(pieces);
            let inner_width = inner.spaces(pieces).1;
            let auto: f32 = if justify && !distribute {
                let from = last_tab.map_or(0, |t| t + 1);
                let to = inked.unwrap_or(0).max(from);
                pieces[from..to].iter().map(|p| p.auto).sum()
            } else {
                0.0
            };
            let spread = justify
                && !distribute
                && auto <= 0.0
                && inner_width <= 0.0
                && pieces
                    .iter()
                    .any(|p| p.text.chars().any(crate::breaks::is_wide));
            let stretchable = |i: usize, _: &Piece| {
                if distribute || spread {
                    inner.is_shared(pieces, i)
                } else {
                    inner.is_space(pieces, i)
                }
            };
            let space_count: usize = if justify {
                pieces
                    .iter()
                    .enumerate()
                    .filter(|(i, p)| stretchable(*i, p))
                    .map(|(_, p)| p.text.chars().count())
                    .sum()
            } else {
                0
            };
            // Shares by width: each gap stretches by the same part of itself.
            let tighten = if auto > 0.0 {
                (slack / (auto + inner_width)).max(-1.0)
            } else {
                0.0
            };
            let per_space = if spread {
                slack / space_count.saturating_sub(1).max(1) as f32
            } else if auto > 0.0 && space_count > 0 {
                tighten * inner_width / space_count as f32
            } else if space_count > 0 {
                slack / space_count as f32
            } else {
                0.0
            };
            // A single word in a justified segment that starts at a wrapped picture's
            // edge goes to the segment's right end (measured black-box in the reference
            // word processor, docs/ui/REPORT.md "Dàn trang vòng 7"; one at the margin
            // stays left).
            let line_left = indent_left + if li == 0 { first } else { 0.0 };
            let lone_word_right =
                justify && space_count == 0 && auto <= 0.0 && start_x > line_left + 0.01;
            let offset = if last_tab.is_some() {
                0.0
            } else if inp.width >= MEASURE_WIDTH && inp.width < MEASURE_WIDTH + 1.0 {
                // Only the width of the line counts: it starts at the left whatever its
                // alignment.
                if rtl {
                    slack.max(0.0)
                } else {
                    0.0
                }
            } else if lone_word_right {
                slack
            } else {
                match align {
                    Alignment::Center => (slack + math_left - math_right) / 2.0,
                    Alignment::Right => slack - math_right,
                    _ => math_left,
                }
                .clamp(0.0, slack.max(0.0))
            };
            first_caret.get_or_insert(if rtl {
                inp.width - start_x - offset
            } else {
                start_x + offset
            });

            // The spaces a wrapped line ends with are neither highlighted nor underlined
            // (black-box, docs/ui/REPORT.md "Dàn trang vòng 10": a highlighted, underlined
            // run stops at the last word of each wrapped line; the paragraph's last line
            // and lines ended by a break keep theirs).
            let trail_from = if last_seg && !is_last && brk.is_none() {
                pieces
                    .iter()
                    .rposition(|p| p.kind != Kind::Space)
                    .map_or(0, |i| i + 1)
            } else {
                pieces.len()
            };
            let mut extra = 0.0f32;
            // UAX #9: the pieces in visual order, `x0` / `x_next` from their widths.
            let visual = levels.as_ref().map(|_| {
                let lv: Vec<u8> = pieces.iter().map(|p| p.level).collect();
                let hanging = pieces
                    .iter()
                    .rev()
                    .take_while(|p| !matches!(p.kind, Kind::Text | Kind::Object))
                    .count();
                visual_order(&lv, hanging, base_level)
            });
            let mut vx = if rtl {
                let end = xs.last().copied().unwrap_or(start_x);
                inp.width - offset - end - per_space * space_count as f32
            } else {
                offset + start_x
            };
            for k in 0..pieces.len() {
                let i = visual.as_ref().map_or(k, |v| v[k]);
                let p = &pieces[i];
                let st = &styles[p.style];
                let trailing = i >= trail_from;
                let underline = if trailing {
                    bo_model::Underline::None
                } else {
                    st.underline
                };
                let info = fonts.info(p.face);
                let scale = st.size / f32::from(info.units_per_em);
                if p.kind == Kind::Object && p.image.is_some() {
                    obj_ascent = obj_ascent.max(p.obj_h);
                    obj_descent = obj_descent.max(p.obj_d);
                    if st.label {
                        ext.add_bullet_picture(p.obj_h);
                    }
                } else {
                    ext.add_face(st, Some(p.face));
                }
                let (x0, x_next) = if visual.is_some() {
                    let x0 = vx;
                    vx += xs[i + 1] - xs[i];
                    (x0 + extra, vx + extra)
                } else {
                    (offset + xs[i] + extra, offset + xs[i + 1] + extra)
                };
                if p.kind == Kind::Tab {
                    // The leader of the stop this tab goes to (§17.3.1.37 tab `w:leader`):
                    // a tab to a stop without leader draws none, even when a later stop
                    // has one.
                    let leader = match tab_ctx.aligned(p) {
                        Some(s) => Some(s.leader).filter(|l| *l != TabLeader::None),
                        None => leader_at(&tab_ctx, next_stop(&tab_ctx, xs[i]).0),
                    };
                    if let Some(leader) = leader {
                        if let Some(f) = leader_fragment(fonts, st, p.face, leader, x0, x_next) {
                            frags.push(f);
                        }
                    }
                }
                if !p.virtual_ {
                    let w = if p.kind == Kind::Tab {
                        x_next - x0
                    } else {
                        p.width
                    };
                    let more = if spread && stretchable(i, p) {
                        per_space
                    } else {
                        0.0
                    };
                    let w = w + more * p.text.chars().count() as f32;
                    push_carets(&mut carets, p, x0, w, scale, st.spacing + more);
                }
                if let Some(n) = p.note {
                    notes.push(n);
                }
                match p.kind {
                    Kind::Object if p.image.is_some() => {
                        if let Some(img) = &p.image {
                            objects.push(RelObject {
                                x: x0,
                                w: p.width,
                                h: p.obj_h,
                                image: (**img).clone(),
                                drawing: p.drawing.clone(),
                                revision: st.revision,
                            });
                        }
                        continue;
                    }
                    Kind::LineBreak | Kind::PageBreak | Kind::ColumnBreak | Kind::Tab => continue,
                    _ => {}
                }
                let stretch_here = per_space.abs() > f32::EPSILON && stretchable(i, p);
                let mut glyphs = Vec::with_capacity(p.glyphs.len());
                let mut gx = 0.0f32;
                for g in p.glyphs.iter() {
                    glyphs.push(GlyphPos {
                        id: g.glyph_id,
                        x: gx + g.x_offset as f32 * scale,
                        y: -(g.y_offset as f32) * scale + st.shift,
                        cluster: g.cluster,
                    });
                    gx += g.x_advance as f32 * scale + st.spacing;
                    if stretch_here {
                        gx += per_space;
                    }
                }
                if stretch_here {
                    extra += per_space * p.text.chars().count() as f32;
                }
                extra += tighten * p.auto;
                if let Some(h) = st.highlight.filter(|_| !trailing) {
                    highlights.push((x0, gx, h, st.shade));
                }
                // §17.3.2.4 bdr: adjacent runs with the same border share one box.
                if let Some(b) = &st.border {
                    match borders.last_mut() {
                        Some(l) if l.2 == *b && (l.0 + l.1 - x0).abs() < 0.01 => l.1 += gx,
                        _ => borders.push((x0, gx, b.clone())),
                    }
                }
                // The hyphen of a broken line is drawn on its own, without the lines of its word.
                let hyphen = hyphen_at == Some(s0 + i);
                let slant = st.slants(fonts, p.face);
                if let Some(last) = frags.last_mut().filter(|_| !hyphen) {
                    let same = last.face == p.face
                        && last.size == st.size
                        && last.color == st.color
                        && last.underline == underline
                        && last.strike == st.strike
                        && last.double_strike == st.double_strike
                        && last.link == st.link
                        && last.fx == st.fx
                        && last.slant == slant
                        && last.leader.is_none()
                        && (last.x + last.width - x0).abs() < 0.001
                        && last.glyphs.iter().all(|g| (g.y - st.shift).abs() < 1e-4)
                        && glyphs.iter().all(|g| (g.y - st.shift).abs() < 1e-4);
                    if same {
                        let dx = x0 - last.x;
                        let base = last.text.len() as u32;
                        last.glyphs.extend(glyphs.into_iter().map(|g| GlyphPos {
                            x: g.x + dx,
                            cluster: g.cluster + base,
                            ..g
                        }));
                        last.width = dx + gx;
                        last.text.push_str(&readable(fonts, p.face, &p.text));
                        continue;
                    }
                }
                frags.push(Draft {
                    face: p.face,
                    size: st.size,
                    x: x0,
                    y: 0.0,
                    width: gx,
                    color: st.color,
                    underline: if hyphen {
                        bo_model::Underline::None
                    } else {
                        underline
                    },
                    strike: st.strike && !hyphen,
                    double_strike: st.double_strike && !hyphen,
                    text: readable(fonts, p.face, &p.text).into_owned(),
                    glyphs,
                    link: st.link.clone(),
                    fx: st.fx.clone(),
                    slant,
                    leader: None,
                });
            }
        }
        let pieces = &line_pieces;
        if needs_mark_extents(pieces, &styles) {
            ext.add(&RunStyle {
                shift: 0.0,
                label: false,
                script: None,
                ..mark_style.clone()
            });
        }
        let gap = ext.gap();
        let ascent = ext.ascent.max(obj_ascent);
        let descent = ext.descent.max(obj_descent);
        let natural = ascent + descent + gap;
        // Line height (ECMA-376 Part 1, §17.3.1.33 spacing/@line, @lineRule) and where the
        // baseline sits in it, as the reference word processor places it (measured black-box,
        // docs/ui/REPORT.md Fidelity round 1): the external leading above the ascent; a
        // multiple of single spacing adds its extra space below the text; "at least" adds it
        // above; an exact height puts the baseline at 80 % of the line whatever the font.
        // The multiple scales the text's single line only: an inline picture keeps its
        // height, the line grows by (multiple − 1) × the font's line (measured black-box,
        // docs/ui/REPORT.md "Dàn trang vòng 3", cal-33: a 54 pt picture in a Calibri 11 pt
        // line at 1.15 / 1.5 / 2 lines adds 2.0 / 6.6 / 13.4 pt, in body and table cells).
        let text_line = ext.text_line(&mark_style);
        let (height, baseline) = match spacing {
            _ if skip_h.contains_key(&li) => {
                let h = skip_h.get(&li).copied().unwrap_or(0.0);
                (h, h)
            }
            LineSpacing::Auto(v) => {
                let m = v as f32 / 240.0;
                let h = natural + text_line * (m - 1.0);
                // Below single spacing the reference scales the part above the baseline
                // too (layout round 12: Calibri 11 / 20, Times 12, Arial 10 at 0.5 / 0.7 /
                // 0.8 / 0.9 lines, baselines within 0.2 pt; the space below each line keeps
                // the steps unchanged).
                let base = if m < 1.0 {
                    let lift = ext.label_lift(obj_ascent);
                    (gap + ascent - lift) * m.max(0.0) + lift
                } else {
                    gap + ascent
                };
                (h, base)
            }
            LineSpacing::Exact(t) => {
                let h = t.to_pt();
                (h, h * 0.8)
            }
            LineSpacing::AtLeast(t) => {
                let h = natural.max(t.to_pt());
                (h, h - descent)
            }
        };
        let real: Vec<&Piece> = pieces.iter().filter(|p| !p.virtual_).collect();
        let (start, end) = if real.is_empty() {
            let at = out.last().map_or(0, |l| l.end).min(para_end);
            (at, at)
        } else {
            (
                real.iter().map(|p| p.start()).min().unwrap_or(0),
                real.iter().map(|p| p.end()).max().unwrap_or(0),
            )
        };
        if carets.is_empty() {
            carets.push((
                start,
                first_caret.unwrap_or(if rtl {
                    inp.width - indent_left
                } else {
                    indent_left
                }),
            ));
        }
        carets.sort_by(|a, b| {
            // One stop per offset: the one nearer the start edge.
            let x = a.1.total_cmp(&b.1);
            a.0.cmp(&b.0).then(if rtl { x.reverse() } else { x })
        });
        carets.dedup_by_key(|c| c.0);
        out.push(RelLine {
            height,
            // A multiple of single spacing adds its space below the text, which may
            // reach into a top-and-bottom wrapped object below the line (measured
            // black-box: a 1.5-line Calibri 11 pt line sits above a box 14 pt down).
            text_h: match spacing {
                LineSpacing::Auto(_) => natural.min(height),
                _ => height,
            },
            baseline,
            fragments: frags.into_iter().map(Draft::finish).collect(),
            carets: carets.into(),
            objects,
            highlights,
            borders,
            ascent,
            descent,
            start,
            end,
            page_break_after: brk == Some(Kind::PageBreak),
            column_break_after: brk == Some(Kind::ColumnBreak),
            hyphenated: hyph_lines.contains(&li),
            notes,
        });
    }

    Ok(ParaLayout {
        lines: out,
        space_before: props.space_before.unwrap_or(Twips(0)).to_pt(),
        space_after: props.space_after.unwrap_or(Twips(0)).to_pt(),
        page_break_before: props.page_break_before.unwrap_or(false),
        keep_next: props.keep_next.unwrap_or(false),
        keep_lines: props.keep_lines.unwrap_or(false),
        widow_control: props.widow_control.unwrap_or(true),
        contextual_spacing: props.contextual_spacing.unwrap_or(false),
        style: props.style.clone(),
        shading: crate::charfx::mixed_shading(props.shading, props.shading_pattern.as_ref()),
        shading_pattern: crate::charfx::shade_pattern(
            props.shading,
            props.shading_pattern.as_ref(),
        ),
        borders: props.borders.clone(),
        // Physical edges for the box and shading of the paragraph.
        indent_left: if rtl { indent_right } else { indent_left },
        indent_right: if rtl { indent_left } else { indent_right },
        floats,
        frame: props.frame,
        numbered: !props.suppress_line_numbers.unwrap_or(false),
    })
}

/// Width of the box in which the natural width of a content is measured (columns sized by
/// their content, vertical cells): nothing wraps in it, and no line is aligned to its far
/// edge or its middle.
pub(crate) const MEASURE_WIDTH: f32 = 19_000.0;

/// Slack allowed when a word is tested against the line's room (points). The reference
/// word processor moves a word down once it passes the right edge by 0.006 pt (black-box:
/// a framed paragraph whose `hSpace` moves from 198 to 200 twips pushes the line's last
/// word down), so only float rounding is tolerated here. Layout round 20: 252 lines whose
/// room is a whole number of twips fit at +0.0000 pt and break from +0.0008 pt on.
const FIT_EPS: f32 = 0.0005;

/// Split `word` at an automatic hyphenation point (ECMA-376 Part 1, §17.15.1.10)
/// so that its first part and a hyphen fit after `cur` in a line `max` wide: the
/// last point that fits, when the gap left without hyphenating is at least the
/// hyphenation zone (§17.15.1.52, before compatibility mode 15) and the word is not in capitals with
/// §17.15.1.40 doNotHyphenateCaps. In a justified line (`squeeze`) the first part may be
/// kept by narrowing the spaces, as a whole word is ([`squeeze_room`]), but against the
/// line the next shorter part would leave (layout round 17: 960 lines, Times New Roman 11
/// and 15 pt, 4 to 15 spaces, factor in [0.493, 0.518)).
#[allow(clippy::too_many_arguments)]
fn hyphenate(
    word: &Word,
    cur: &[Piece],
    start_x: f32,
    max: f32,
    tab: &TabCtx<'_>,
    styles: &[RunStyle],
    fonts: &mut FontManager,
    h: &Hyph,
    squeeze: bool,
) -> Option<(Word, Word)> {
    let (_, ink0) = position(cur, start_x, tab);
    // Measured (layout round 17, 432 lines, zones of 18 and 36 pt): mode 15 has no zone; before
    // it the zone starts after the space behind the last word.
    let space = cur.last().filter(|p| p.kind == Kind::Space);
    if h.zone
        .is_some_and(|zone| !cur.is_empty() && max - ink0 - space.map_or(0.0, |p| p.width) < zone)
    {
        return None;
    }
    // The leading text pieces (real text with one offset per character).
    let n_text = word
        .pieces
        .iter()
        .take_while(|p| {
            p.kind == Kind::Text
                && !p.virtual_
                && p.image.is_none()
                && p.note.is_none()
                && p.offsets.len() == p.text.chars().count() + 1
        })
        .count();
    if n_text == 0 {
        return None;
    }
    let text: String = word.pieces[..n_text]
        .iter()
        .map(|p| p.text.as_str())
        .collect();
    let letters_len = text.bytes().take_while(u8::is_ascii_alphabetic).count();
    let letters = &text[..letters_len];
    if h.no_caps && letters.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    // The line with the part of the word tried last; the parts are tried from the longest on,
    // and the next shorter one is only measured when the decision needs it.
    let mut trial = cur.to_vec();
    let try_at = |at: usize, trial: &mut Vec<Piece>, fonts: &mut FontManager| {
        let (head, tail) = split_word(word, n_text, at, styles, fonts)?;
        let hyphen = hyphen_piece(head.pieces.last()?, styles, fonts).width;
        trial.truncate(cur.len());
        trial.extend(head.pieces.iter().cloned());
        let (_, ink) = position(trial, start_x, tab);
        Some((ink + hyphen, head, tail))
    };
    let points = crate::hyphen::points(letters);
    let mut shorter = None;
    for (i, &at) in points.iter().enumerate().rev() {
        let (ink, head, tail) = match shorter.take() {
            Some(part) => part,
            None => try_at(at, &mut trial, fonts)?,
        };
        if ink <= max + 0.01 {
            return Some((head, tail));
        }
        if !squeeze || cur.is_empty() {
            continue;
        }
        let room = if i > 0 {
            // Kept when that narrows the spaces by at most half of what the next shorter
            // part would widen them.
            let most = Inner::of(&trial).spaces(&trial).1 * 0.25;
            if ink > max + most + 0.01 {
                continue;
            }
            let next = try_at(points[i - 1], &mut trial, fonts)?;
            let room = max + most.min(0.5 * (max - next.0).max(0.0));
            shorter = Some(next);
            room
        } else {
            max + squeeze_room(&trial, ink - ink0)
        };
        if ink <= room + 0.01 {
            return Some((head, tail));
        }
    }
    None
}

/// The hyphen shown after `p` at the end of a broken line: in its font, at its level.
fn hyphen_piece(p: &Piece, styles: &[RunStyle], fonts: &mut FontManager) -> Piece {
    let glyphs = fonts.shape_kern(p.face, "-", false);
    let upem = f32::from(fonts.info(p.face).units_per_em);
    let width = glyphs.iter().map(|g| i64::from(g.x_advance)).sum::<i64>() as f32
        * styles[p.style].size
        / upem;
    Piece {
        kind: Kind::Text,
        text: "-".into(),
        glyphs,
        width,
        offsets: vec![p.end(); 2],
        virtual_: true,
        image: None,
        drawing: None,
        note: None,
        auto: 0.0,
        ..p.clone_shallow()
    }
}

/// Whether a line may take `word`, which ends at an optional hyphen (§17.3.3.29) and
/// leaves `room` points: either the hyphen fits as well, or the line goes on to a later
/// break (`queue`: the words after it).
fn hyphen_fits(
    word: &Word,
    queue: &std::collections::VecDeque<Word>,
    mut room: f32,
    soft_hyphen: &dyn Fn(&[Piece]) -> bool,
    styles: &[RunStyle],
    fonts: &mut FontManager,
) -> bool {
    let Some(p) = word.pieces.iter().rfind(|p| p.kind == Kind::Text) else {
        return true;
    };
    let hyphen = hyphen_piece(p, styles, fonts).width;
    if hyphen <= room + FIT_EPS {
        return true;
    }
    for w in queue {
        room -= w
            .pieces
            .iter()
            .take_while(|p| matches!(p.kind, Kind::Text | Kind::Object))
            .map(|p| p.width)
            .sum::<f32>();
        if room < -FIT_EPS {
            return false;
        }
        if !soft_hyphen(&w.pieces) || hyphen <= room + FIT_EPS {
            return true;
        }
    }
    true
}

/// Split `word` at byte `at` of the text of its first `n_text` pieces (the piece
/// holding that offset is shaped again in two).
fn split_word(
    word: &Word,
    n_text: usize,
    at: usize,
    styles: &[RunStyle],
    fonts: &mut FontManager,
) -> Option<(Word, Word)> {
    let mut head = Vec::new();
    let mut tail = Vec::new();
    let mut acc = 0usize;
    for (i, p) in word.pieces.iter().enumerate() {
        let len = p.text.len();
        if i >= n_text || acc >= at {
            tail.push(p.clone());
        } else if acc + len <= at {
            head.push(p.clone());
        } else {
            let k = at - acc;
            if !p.text.is_char_boundary(k) {
                return None;
            }
            let ci = p.text[..k].chars().count();
            let st = &styles[p.style];
            let upem = f32::from(fonts.info(p.face).units_per_em);
            let mut part = |t: &str, offs: &[u32]| {
                let glyphs = shape_run(fonts, p.face, t, st);
                let width = glyphs.iter().map(|g| i64::from(g.x_advance)).sum::<i64>() as f32
                    * st.size
                    / upem
                    + st.spacing * glyphs.len() as f32;
                Piece {
                    text: t.to_owned(),
                    glyphs,
                    width,
                    offsets: offs.to_vec(),
                    ..p.clone()
                }
            };
            head.push(part(&p.text[..k], &p.offsets[..=ci]));
            tail.push(part(&p.text[k..], &p.offsets[ci..]));
        }
        acc += len;
    }
    if head.is_empty() || tail.is_empty() {
        return None;
    }
    Some((Word::new(head), Word::new(tail)))
}

/// Shape a lazy chunk (see [`Word::lazy`]); its glyphs stay out of the shaping cache
/// (they are shaped once). Other words are left as they are.
fn shape_lazy(
    word: &mut Word,
    atoms: &[Atom],
    styles: &[RunStyle],
    fonts: &mut FontManager,
    levels: Option<&[u8]>,
    snap: bool,
) {
    let Some((a, b)) = word.lazy.take() else {
        return;
    };
    fonts.set_shape_caching(false);
    let mut pieces = word_pieces(atoms, a, b, styles, fonts);
    if let Some(lv) = levels {
        pieces = split_by_level(pieces, lv, styles, fonts);
    } else if snap {
        pieces = split_for_grid(pieces, styles, fonts);
    }
    fonts.set_shape_caching(true);
    kern_trailing_space(&mut pieces, atoms, b, styles, fonts, levels.is_some());
    word.pieces = pieces;
}

/// Byte ranges of the run `text[a..b]` (no break opportunity inside): the run itself, or
/// chunks of [`CHUNK_CHARS`] characters cut at grapheme boundaries (UAX #29) when it is
/// longer than [`MAX_WORD_CHARS`].
fn chunk_ranges(text: &str, a: usize, b: usize) -> Vec<(usize, usize)> {
    use unicode_segmentation::UnicodeSegmentation;
    let Some(run) = text.get(a..b) else {
        return vec![(a, b)];
    };
    // Bytes ≥ characters: a short run in bytes is short in characters.
    if run.len() <= MAX_WORD_CHARS || run.chars().count() <= MAX_WORD_CHARS {
        return vec![(a, b)];
    }
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut chars = 0usize;
    for (i, g) in run.grapheme_indices(true) {
        let n = g.chars().count();
        if chars > 0 && chars + n > CHUNK_CHARS {
            out.push((a + start, a + i));
            start = i;
            chars = 0;
        }
        chars += n;
    }
    out.push((a + start, b));
    out
}

/// Cut a chunk of an over-long run (see [`MAX_WORD_CHARS`]) where `room` points of ink
/// end: the head holds the graphemes that fit (at least one when `force`), the tail the
/// rest. Both reuse the shaped glyphs — the cut is at a cluster start that is also a
/// grapheme boundary, so no glyph is split and nothing is shaped again. `None` when
/// nothing fits (and not `force`) or the word cannot be cut there (a tab, an atom).
fn fit_split(word: &Word, room: f32, force: bool) -> Option<(Word, Word)> {
    use unicode_segmentation::UnicodeSegmentation;
    let mut x = 0.0f32;
    for (i, p) in word.pieces.iter().enumerate() {
        let plain = p.kind == Kind::Text
            && !p.glyphs.is_empty()
            && p.image.is_none()
            && p.note.is_none()
            && !p.virtual_
            && p.offsets.len() == p.text.chars().count() + 1;
        match p.kind {
            Kind::Tab => return None,
            Kind::Space | Kind::LineBreak | Kind::PageBreak | Kind::ColumnBreak => {
                x += p.width;
                continue;
            }
            Kind::Text | Kind::Object => {}
        }
        if x + p.width <= room + 0.01 {
            x += p.width;
            continue;
        }
        let at_piece = |i: usize| {
            (i > 0).then(|| {
                (
                    Word {
                        pieces: word.pieces[..i].to_vec(),
                        chunk: word.chunk,
                        lazy: None,
                    },
                    Word {
                        pieces: word.pieces[i..].to_vec(),
                        chunk: Chunk::Next,
                        lazy: None,
                    },
                )
            })
        };
        if !plain {
            return at_piece(i);
        }
        let len = p.text.len();
        // Advance of the glyphs of each cluster, by byte; cluster starts.
        let mut adv = vec![0i64; len + 1];
        let mut starts = vec![false; len + 1];
        for g in p.glyphs.iter() {
            let c = (g.cluster as usize).min(len);
            adv[c] += i64::from(g.x_advance);
            starts[c] = true;
        }
        let total: i64 = adv.iter().sum();
        let per_unit = p.width / total.max(1) as f32;
        // The last cut that fits, else (forced, first piece) the first possible cut.
        let mut best = None;
        let mut first_cut = None;
        let mut acc = 0i64;
        let mut done = 0usize;
        for (gi, g) in p.text.grapheme_indices(true) {
            let k = gi + g.len();
            acc += adv[done..k].iter().sum::<i64>();
            done = k;
            if k >= len || !starts[k] {
                continue;
            }
            if x + acc as f32 * per_unit <= room + 0.01 {
                best = Some(k);
            } else {
                first_cut.get_or_insert(k);
                break;
            }
        }
        let k = match best {
            Some(k) => k,
            None if i > 0 => return at_piece(i),
            None if force => first_cut?,
            None => return None,
        };
        let ci = p.text[..k].chars().count();
        let head_adv: i64 = adv[..k].iter().sum();
        let head_w = head_adv as f32 * per_unit;
        let kc = u32::try_from(k).ok()?;
        let mut head = word.pieces[..i].to_vec();
        head.push(Piece {
            text: p.text[..k].to_owned(),
            glyphs: p
                .glyphs
                .iter()
                .filter(|g| g.cluster < kc)
                .copied()
                .collect(),
            width: head_w,
            offsets: p.offsets[..=ci].to_vec(),
            auto: 0.0,
            ..p.clone_shallow()
        });
        let mut tail = vec![Piece {
            text: p.text[k..].to_owned(),
            glyphs: p
                .glyphs
                .iter()
                .filter(|g| g.cluster >= kc)
                .map(|g| ShapedGlyph {
                    cluster: g.cluster - kc,
                    ..*g
                })
                .collect(),
            width: p.width - head_w,
            offsets: p.offsets[ci..].to_vec(),
            ..p.clone_shallow()
        }];
        tail.extend(word.pieces[i + 1..].iter().cloned());
        return Some((
            Word {
                pieces: head,
                chunk: word.chunk,
                lazy: None,
            },
            Word {
                pieces: tail,
                chunk: Chunk::Next,
                lazy: None,
            },
        ));
    }
    None
}

/// Caret stops for a piece: one per original char boundary.
fn push_carets(
    carets: &mut Vec<(u32, f32)>,
    p: &Piece,
    x0: f32,
    width: f32,
    scale: f32,
    spacing: f32,
) {
    if p.offsets.len() < 2 {
        return;
    }
    let shaped_text = matches!(p.kind, Kind::Text | Kind::Space) && !p.glyphs.is_empty();
    let char_count = p.text.chars().count();
    if !shaped_text || p.offsets.len() != char_count + 1 {
        // Atomic: start and end.
        let (a, b) = if p.level % 2 == 1 {
            (x0 + width, x0)
        } else {
            (x0, x0 + width)
        };
        carets.push((p.start(), a));
        carets.push((p.end(), b));
        return;
    }
    if p.level % 2 == 1 {
        // Right to left: the caret before a character is right of the glyphs of the
        // characters before it (glyphs come in visual order).
        for (k, (cb, _)) in p.text.char_indices().enumerate() {
            let before: f32 = p
                .glyphs
                .iter()
                .filter(|g| (g.cluster as usize) < cb)
                .map(|g| g.x_advance as f32 * scale + spacing)
                .sum();
            carets.push((p.offsets[k], x0 + (width - before).max(0.0)));
        }
        carets.push((p.end(), x0));
        return;
    }
    let mut adv_before: Vec<f32> = Vec::with_capacity(p.glyphs.len());
    let mut x = 0.0;
    for g in p.glyphs.iter() {
        adv_before.push(x);
        x += g.x_advance as f32 * scale + spacing;
    }
    // The first glyph of a cluster at or after each character: with clusters in
    // increasing order (left-to-right text) one forward scan finds them all.
    let monotonic = p.glyphs.windows(2).all(|w| w[0].cluster <= w[1].cluster);
    let mut gi = 0usize;
    for (k, (cb, _)) in p.text.char_indices().enumerate() {
        let found = if monotonic {
            while gi < p.glyphs.len() && (p.glyphs[gi].cluster as usize) < cb {
                gi += 1;
            }
            (gi < p.glyphs.len()).then_some(gi)
        } else {
            p.glyphs.iter().position(|g| g.cluster as usize >= cb)
        };
        let cx = found.map_or(x, |i| adv_before[i]);
        carets.push((p.offsets[k], x0 + cx.min(width)));
    }
    carets.push((p.end(), x0 + width));
}

struct TabCtx<'a> {
    stops: &'a [TabStop],
    default: f32,
    hanging_at: Option<f32>,
    /// Right edge of the text (content-relative): the right indent.
    right_edge: f32,
    /// Right margin of the text (content-relative), or the right indent when that is
    /// farther out.
    margin: f32,
    /// Stop the start of every line is aligned to ([`cell_decimal_stop`]).
    auto_decimal: Option<f32>,
    /// Alignment tabs of the paragraph by their index-text offset.
    aligned: Vec<(u32, AlignedStop)>,
    /// Unit of the character grid text snaps to ([`CharGrid::Snap`]).
    snap: Option<f32>,
    /// Text that does not follow that grid (§17.3.2.34 snapToGrid off).
    off_grid: Vec<(u32, u32)>,
}

/// Where an alignment tab goes (§17.3.3.23 ptab), content-relative.
#[derive(Clone, Copy)]
struct AlignedStop {
    x: f32,
    align: TabAlign,
    leader: TabLeader,
}

impl TabCtx<'_> {
    fn aligned(&self, p: &Piece) -> Option<AlignedStop> {
        let at = p.start();
        self.aligned
            .iter()
            .find(|(o, _)| *o == at && !p.virtual_)
            .map(|(_, s)| *s)
    }
}

/// The stop the tab `p` at `x` goes to: its own for an alignment tab, else [`next_stop`].
fn stop_of(t: &TabCtx<'_>, p: &Piece, x: f32) -> (f32, TabAlign) {
    match t.aligned(p) {
        Some(s) => (s.x.max(x), s.align),
        None => next_stop(t, x),
    }
}

/// The alignment tabs of `p` in a line `width` wide: relative to the margins (the whole
/// width) or to the indents.
fn aligned_tabs(p: &Paragraph, width: f32, left: f32, right: f32) -> Vec<(u32, AlignedStop)> {
    let mut out = Vec::new();
    if !p.runs.iter().flat_map(|r| &r.content).any(
        |c| matches!(c, RunContent::Opaque(raw) if bo_model::index::align_tab(&raw.xml).is_some()),
    ) {
        return out;
    }
    for sp in bo_model::index::para_index(p).1 {
        let RunContent::Opaque(raw) = &p.runs[sp.run].content[sp.item] else {
            continue;
        };
        let Some(t) = bo_model::index::align_tab(&raw.xml) else {
            continue;
        };
        let (a, b) = if t.margin {
            (0.0, width)
        } else {
            (left, width - right)
        };
        let x = match t.align {
            TabAlign::Center => f32::midpoint(a, b),
            TabAlign::Right => b,
            _ => a,
        };
        out.push((
            sp.start as u32,
            AlignedStop {
                x,
                align: t.align,
                leader: t.leader,
            },
        ));
    }
    out
}

/// Next tab stop after `x` (content-relative): custom stops, the hanging-indent stop, then defaults
/// (ECMA-376 Part 1, §17.3.1.37 tab; §17.15.1.25 defaultTabStop).
fn next_stop(t: &TabCtx<'_>, x: f32) -> (f32, TabAlign) {
    let mut best: Option<(f32, TabAlign)> = None;
    for s in t.stops {
        if s.align == TabAlign::Clear || s.align == TabAlign::Bar {
            continue;
        }
        let mut p = s.pos.to_pt();
        let mut align = s.align;
        // A right, centre or decimal tab set past the right margin aligns its text at the
        // right indent (measured black-box: the reference word processor's header "Right"
        // stop at 6.5 in on a 6.27 in line); one between the indent and the margin stays
        // where it is (layout round 17: stops at 380 / 440 / 468 / 480 pt, indent at 360,
        // margin at 468).
        if is_past_margin(t, *s) && x < t.right_edge - 0.01 {
            p = t.right_edge;
            align = TabAlign::Right;
        }
        if p > x + 0.01 && best.is_none_or(|b| p < b.0) {
            best = Some((p, align));
        }
    }
    if let Some(h) = t.hanging_at {
        if h > x + 0.01 && best.is_none_or(|b| h < b.0) {
            best = Some((h, TabAlign::Left));
        }
    }
    // A stop the text reaches but for rounding is behind it, as with the stops above.
    best.unwrap_or_else(|| {
        (
            (((x + 0.01) / t.default).floor() + 1.0) * t.default,
            TabAlign::Left,
        )
    })
}

/// A stop that aligns text to its left, set past the right margin (see [`next_stop`]).
fn is_past_margin(t: &TabCtx<'_>, s: TabStop) -> bool {
    matches!(
        s.align,
        TabAlign::Right | TabAlign::Center | TabAlign::Decimal
    ) && s.pos.to_pt() > t.margin + 0.01
}

/// Extra room of a line whose last tab goes to a custom stop at the right indent or past it:
/// the text after it may run to the margin (measured, layout round 17: indent at 360 pt,
/// margin at 468 pt, stops at 360 and 380 pt; words stay up to 464 pt and move from 474 pt).
fn room_past_indent(pieces: &[Piece], start_x: f32, t: &TabCtx<'_>) -> f32 {
    if t.margin <= t.right_edge + 0.01 || t.stops.is_empty() {
        return 0.0;
    }
    let Some(i) = pieces.iter().rposition(|p| p.kind == Kind::Tab) else {
        return 0.0;
    };
    let (xs, _) = position(&pieces[..i], start_x, t);
    let (stop, _) = stop_of(t, &pieces[i], xs[i]);
    let custom = t.stops.iter().any(|s| {
        (s.pos.to_pt() - stop).abs() < 0.01 && !matches!(s.align, TabAlign::Clear | TabAlign::Bar)
    });
    if custom && stop > t.right_edge - 0.01 {
        t.margin - t.right_edge
    } else {
        0.0
    }
}

/// A word's leading tabs and the text after them, to be cut where the line ends (measured,
/// layout round 17: a word too long for the room after its tab fills it and goes on below).
fn split_tabs(word: &Word) -> Option<(Word, Word)> {
    let at = word.pieces.iter().position(|p| p.kind != Kind::Tab)?;
    (at > 0).then(|| {
        (
            Word::new(word.pieces[..at].to_vec()),
            Word {
                pieces: word.pieces[at..].to_vec(),
                chunk: Chunk::Next,
                lazy: None,
            },
        )
    })
}

/// Tabs with no text after them that stay on the line of `cur`: they go to a stop set for
/// the paragraph, past the right edge too. One that finds only a default stop beyond the
/// edge starts the next line (measured, layout round 17: 160 lines of 5 to 75 characters).
fn hanging_tabs(word: &Word, cur: &[Piece], start_x: f32, t: &TabCtx<'_>) -> bool {
    let breaks = |k| matches!(k, Kind::LineBreak | Kind::PageBreak | Kind::ColumnBreak);
    if !word.pieces.iter().any(|p| p.kind == Kind::Tab)
        || !word
            .pieces
            .iter()
            .all(|p| p.kind == Kind::Tab || breaks(p.kind))
    {
        return false;
    }
    let set = |stop: f32| {
        stop <= t.right_edge + 0.5 || t.stops.iter().any(|s| (s.pos.to_pt() - stop).abs() < 0.5)
    };
    let mut x = position(cur, start_x, t)
        .0
        .last()
        .copied()
        .unwrap_or(start_x);
    cur.is_empty()
        || word.pieces.iter().filter(|p| p.kind == Kind::Tab).all(|p| {
            let stop = stop_of(t, p, x).0;
            x = stop.max(x);
            set(stop)
        })
}

/// Leader of the custom stop located at `stop_x` (a right stop past the right margin
/// sits at the indent, see [`next_stop`]).
fn leader_at(t: &TabCtx<'_>, stop_x: f32) -> Option<TabLeader> {
    t.stops
        .iter()
        .filter(|s| s.leader != TabLeader::None)
        .find(|s| {
            let p = s.pos.to_pt();
            (p - stop_x).abs() < 0.5
                || (is_past_margin(t, **s) && (stop_x - t.right_edge).abs() < 0.5)
        })
        .map(|s| s.leader)
}

fn leader_fragment(
    fonts: &mut FontManager,
    st: &RunStyle,
    face: FaceId,
    leader: TabLeader,
    x0: f32,
    x1: f32,
) -> Option<Draft> {
    let ch = match leader {
        TabLeader::Dot => ".",
        TabLeader::Hyphen => "-",
        TabLeader::Underscore => "_",
        TabLeader::None => return None,
    };
    let shaped = fonts.shape(face, ch);
    let g = shaped.first()?;
    let scale = st.size / f32::from(fonts.info(face).units_per_em);
    let adv = g.x_advance as f32 * scale;
    if adv <= 0.1 || x1 - x0 < adv * 2.0 {
        return None;
    }
    // Leader glyphs end exactly at the tab position (the following text starts there),
    // counted back from it: lines sharing a tab stop line up, and no gap is left before
    // the page number, as desktop word processors draw TOC leaders (ECMA-376 Part 1,
    // §17.3.1.37 tab, leader attribute).
    let count = ((x1 - x0) / adv + 0.001).floor().max(0.0) as usize;
    let start = x1 - count as f32 * adv;
    let mut glyphs = Vec::new();
    let mut x = start;
    let mut text = String::new();
    for _ in 0..count {
        glyphs.push(GlyphPos {
            id: g.glyph_id,
            x: x - start,
            y: 0.0,
            cluster: text.len() as u32,
        });
        text.push_str(ch);
        x += adv;
    }
    Some(Draft {
        face,
        size: st.size,
        x: start,
        y: 0.0,
        width: x - start,
        color: st.color,
        underline: bo_model::Underline::None,
        strike: false,
        double_strike: false,
        text,
        glyphs,
        link: None,
        fx: None,
        slant: false,
        leader: Some(start - x0),
    })
}

/// Content-relative x of each piece start (plus the end) and the ink end relative to `start_x`
/// (trailing spaces and breaks excluded). Right/center/decimal tabs align the following segment.
fn position(pieces: &[Piece], start_x: f32, t: &TabCtx<'_>) -> (Vec<f32>, f32) {
    if let Some(pitch) = t.snap {
        return position_on_grid(pieces, start_x, t, pitch);
    }
    let mut xs = Vec::with_capacity(pieces.len() + 1);
    let mut x = start_x;
    if let Some(stop) = t.auto_decimal {
        let (seg, dec) = segment(pieces);
        // Too close to the edge for any text: the tab at the start of the line goes there.
        if seg > 0.0 || stop < t.right_edge - 1.0 {
            x = (stop - dec).min(t.right_edge - seg).max(x);
        }
    }
    let mut ink = start_x;
    for (i, p) in pieces.iter().enumerate() {
        xs.push(x);
        match p.kind {
            Kind::Tab => {
                let (stop, al) = stop_of(t, p, x);
                let (seg, dec) = segment(&pieces[i + 1..]);
                x = match al {
                    TabAlign::Right => (stop - seg).max(x),
                    // Text that would run out at the right moves left (layout round 17).
                    TabAlign::Center | TabAlign::Decimal => {
                        let before = if al == TabAlign::Center {
                            seg / 2.0
                        } else {
                            dec
                        };
                        let at = stop - before;
                        if stop <= t.right_edge + 0.01 {
                            at.min(t.right_edge - seg).max(x)
                        } else {
                            at.max(x)
                        }
                    }
                    // After an aligned line start no stop lies beyond the edge.
                    _ if t.auto_decimal.is_some() && stop > t.right_edge => {
                        if seg > 0.0 {
                            (t.right_edge - seg).max(x)
                        } else {
                            x
                        }
                    }
                    _ => stop,
                };
                ink = ink.max(x);
            }
            Kind::LineBreak | Kind::PageBreak | Kind::ColumnBreak => {}
            Kind::Space => x += p.width,
            Kind::Text | Kind::Object => {
                x += p.width;
                ink = ink.max(x - p.auto);
            }
        }
    }
    xs.push(x);
    (xs, ink - start_x)
}

/// Width of the text up to the next tab or break and of its part before the decimal sign.
///
/// Measured (layout round 17, 60 texts, region format with a decimal point): the part ends at
/// the first "."; after a digit at the first character that is neither a digit nor ","
/// ("12|%", "12| 345", "USD 1,250|.5", "ab 12|"); else it is the whole text.
fn segment(pieces: &[Piece]) -> (f32, f32) {
    let mut width = 0.0;
    let mut dec = None;
    let mut digit = false;
    for p in pieces {
        if matches!(
            p.kind,
            Kind::Tab | Kind::LineBreak | Kind::PageBreak | Kind::ColumnBreak
        ) {
            break;
        }
        if dec.is_none() {
            let end = p.text.char_indices().find(|&(_, c)| {
                let number = c.is_ascii_digit();
                let stop = c == '.' || (digit && !number && c != ',');
                digit |= number;
                stop
            });
            if let Some((at, _)) = end {
                let total: i64 = p.glyphs.iter().map(|g| i64::from(g.x_advance)).sum();
                let before: i64 = p
                    .glyphs
                    .iter()
                    .filter(|g| (g.cluster as usize) < at)
                    .map(|g| i64::from(g.x_advance))
                    .sum();
                dec = Some(width + p.width * before as f32 / total.max(1) as f32);
            }
        }
        width += p.width;
    }
    (width, dec.unwrap_or(width))
}

/// §17.3.1.37 tab, §17.18.84 ST_TabJc `decimal`: in a table cell every line of a paragraph
/// whose only stop is a decimal one is aligned to it without a tab character. Measured
/// (layout round 17): any second stop, a bar too, and any alignment but left and justified
/// turn it off.
fn cell_decimal_stop(in_cell: bool, props: &ParaProps, tabs: &[TabStop]) -> Option<f32> {
    let mut set = tabs.iter().filter(|s| s.align != TabAlign::Clear);
    let only = set.next().filter(|_| set.next().is_none())?;
    (in_cell
        && only.align == TabAlign::Decimal
        && matches!(
            props.align,
            None | Some(bo_model::Alignment::Left | bo_model::Alignment::Justify)
        ))
    .then(|| only.pos.to_pt())
}

/// Stands in the text for a U+00AD typed as a character: same length in UTF-8, no text of
/// its own.
const TEXT_HYPHEN: char = '\u{80}';

/// Only §17.3.3.29 softHyphen is an optional hyphen; the character U+00AD in §17.3.3.31 t is
/// drawn as a hyphen where it stands, and no line ends at it (measured, layout round 17).
fn show_soft_hyphens(p: &Paragraph, spans: &[bo_model::index::ItemSpan], text: &mut String) {
    if !text.contains('\u{AD}') {
        return;
    }
    let mut out = String::with_capacity(text.len());
    for sp in spans {
        let part = &text[sp.start..sp.end];
        if matches!(p.runs[sp.run].content[sp.item], RunContent::Text(_)) {
            out.extend(part.chars().map(|c| match c {
                '\u{AD}' => TEXT_HYPHEN,
                c => c,
            }));
        } else {
            out.push_str(part);
        }
    }
    if out.len() == text.len() {
        *text = out;
    }
}

/// [`position`] on a character grid of `pitch` points ([`CharGrid::Snap`]). A tab goes to
/// its stop (the text after it is not aligned to it from the right or the middle by grid
/// units: its natural width counts), the text after it continues on the grid.
fn position_on_grid(pieces: &[Piece], start_x: f32, t: &TabCtx<'_>, pitch: f32) -> (Vec<f32>, f32) {
    // What a piece is on the grid: `None` for tabs, breaks, pictures and text off the grid.
    let region = |p: &Piece| {
        let text = matches!(p.kind, Kind::Text | Kind::Space) && p.image.is_none() && !p.virtual_;
        let off = t
            .off_grid
            .iter()
            .any(|&(a, b)| p.start() >= a && p.start() < b);
        (text && !off).then_some(p.slot)
    };
    let units = |w: f32| ((w / pitch - 0.01).ceil().max(1.0)) * pitch;
    let mut xs = Vec::with_capacity(pieces.len() + 1);
    let mut x = start_x;
    let mut ink = start_x;
    let mut i = 0;
    while i < pieces.len() {
        let Some(slot) = region(&pieces[i]) else {
            // One piece as without a grid; a tab sees the text it aligns.
            let end = if pieces[i].kind == Kind::Tab {
                pieces.len()
            } else {
                i + 1
            };
            let plain = TabCtx {
                snap: None,
                aligned: t.aligned.clone(),
                off_grid: Vec::new(),
                auto_decimal: None,
                ..*t
            };
            let (px, _) = position(&pieces[i..end], x, &plain);
            xs.push(x);
            x = px[1];
            if !matches!(
                pieces[i].kind,
                Kind::LineBreak | Kind::PageBreak | Kind::ColumnBreak | Kind::Space
            ) {
                ink = ink.max(x);
            }
            i += 1;
            continue;
        };
        // An East Asian character by itself, other text up to the next change of script.
        let mut j = i + 1;
        while slot != Slot::EastAsia && j < pieces.len() && region(&pieces[j]) == Some(slot) {
            j += 1;
        }
        // Spaces at the end of the line hang off the text.
        let last = pieces[i..j]
            .iter()
            .rposition(|p| p.kind == Kind::Text)
            .map_or(i, |k| i + k + 1);
        let hanging = j == pieces.len();
        let w: f32 = pieces[i..if hanging { last } else { j }]
            .iter()
            .map(|p| p.width)
            .sum();
        let cell = units(w);
        let pad = if slot == Slot::Cs {
            0.0
        } else {
            (cell - w) / 2.0
        };
        let mut px = x + pad;
        for (k, p) in pieces[i..j].iter().enumerate() {
            if i + k == last && hanging && last > i {
                px = x + cell;
            }
            xs.push(px);
            px += p.width;
        }
        if last > i {
            ink = ink.max(x + cell);
        }
        x = if hanging { px.max(x + cell) } else { x + cell };
        i = j;
    }
    xs.push(x);
    (xs, ink - start_x)
}

/// §17.3.2.34 snapToGrid off on a run (kept verbatim among its properties).
fn run_off_grid(p: &RunProps) -> bool {
    p.unknown.iter().any(|r| {
        let x = r.xml.trim_start();
        x.starts_with("<w:snapToGrid")
            && ["\"0\"", "\"false\"", "\"off\""]
                .iter()
                .any(|v| x.contains(v))
    })
}

/// The part of a line a justified paragraph stretches or narrows: after its last tab, up to
/// its last ink.
#[derive(Clone, Copy)]
struct Inner {
    from: usize,
    last: usize,
}

impl Inner {
    fn of(pieces: &[Piece]) -> Self {
        let mut last = None;
        for (i, p) in pieces.iter().enumerate().rev() {
            match p.kind {
                Kind::Tab => {
                    return Self {
                        from: i + 1,
                        last: last.unwrap_or(0),
                    }
                }
                Kind::Text | Kind::Object if last.is_none() => last = Some(i),
                _ => {}
            }
        }
        match last {
            Some(last) => Self { from: 0, last },
            None => Self { from: 1, last: 0 },
        }
    }

    /// Whether piece `i` is a space that stretches or narrows.
    fn is_space(self, pieces: &[Piece], i: usize) -> bool {
        pieces[i].kind == Kind::Space && i >= self.from && i < self.last
    }

    /// Round 27: a piece whose characters take a share of a distributed line's room.
    fn is_shared(self, pieces: &[Piece], i: usize) -> bool {
        matches!(pieces[i].kind, Kind::Text | Kind::Space) && i >= self.from && i <= self.last
    }

    /// Number and total width of the spaces.
    fn spaces(self, pieces: &[Piece]) -> (f32, f32) {
        (self.from..self.last)
            .filter(|&i| pieces[i].kind == Kind::Space)
            .fold((0.0, 0.0), |(n, w), i| (n + 1.0, w + pieces[i].width))
    }
}

/// Width a justified line (§17.18.44 `ST_Jc` `both`) may exceed its room by, narrowing its
/// inter-word spaces to keep its last word (`last`: that word's width with the space
/// before it). Measured black-box in the reference word processor (docs/ui/REPORT.md,
/// Fidelity round 1; round 4 calibration cal-41: 1 176 lines, Times New Roman 10–16 pt,
/// last words of 1–12 letters, every one classified right): the spaces give up at most a
/// quarter of their width, and each of the `n` spaces narrows by at most about half of what
/// each of the `n − 1` spaces would stretch if the word moved down:
/// overflow / n ≤ c × (`last` − overflow) / (n − 1) with c in [0.4972, 0.5006) from cal-41
/// and a Times New Roman 13 pt line of office-13 that moves its word at 0.50064.
/// Round 14 (`jc-*`: Times New Roman, Arial, Calibri 10–14 pt, 4 455 breaks): c in
/// [0.49994, 0.5003) for every font and size, so c = ½; widths are those of the nominal
/// size (the PDF export draws at sizes rounded to 1/600 in, which do not fit the breaks).
///
/// Round 18: the space between East Asian and other text gives up half of itself, the one
/// after the line's last character too, which is not part of the line (measured: 8 lines
/// at 57 widths), and counts among the spaces for the second condition.
fn squeeze_room(pieces: &[Piece], last: f32) -> f32 {
    const C: f32 = 0.5;
    let inner = Inner::of(pieces);
    let (mut n, spaces) = inner.spaces(pieces);
    let mut room = spaces * 0.25;
    // Gaps the line keeps without its last word.
    let mut kept = n - 1.0;
    let auto: f32 = pieces.iter().map(|p| p.auto).sum();
    if auto > 0.0 {
        room += auto * 0.5;
        n += pieces.iter().filter(|p| p.auto > 0.0).count() as f32;
        kept = n;
        let mut word = last - 0.01;
        for (i, p) in pieces.iter().enumerate().rev() {
            if word <= 0.0 {
                break;
            }
            word -= p.width;
            if p.auto > 0.0 || inner.is_space(pieces, i) {
                kept -= 1.0;
            }
        }
    }
    if n < 1.0 {
        return 0.0;
    }
    // A line at the second limit stays (measured, layout round 20: Calibri 11 pt, 21 spaces,
    // between 0.0005 and 0.003 pt over it; c above has that much room).
    room.min(C * last * n / (kept.max(0.0) + C * n) + 0.0025)
}

/// Width of the sign at the end of `pieces` that may stand past the end of the line.
fn overhang(pieces: &[Piece], rules: crate::breaks::EastAsian) -> f32 {
    if !rules.has_signs() {
        return 0.0;
    }
    let mut text = pieces.iter().rev().skip_while(|p| p.kind == Kind::Space);
    let Some(last) = text.next().filter(|p| p.kind == Kind::Text) else {
        return 0.0;
    };
    let mut chars = last.text.chars().rev();
    let sign = chars.next();
    let before = chars
        .next()
        .or_else(|| text.next().and_then(|p| p.text.chars().next_back()));
    let (Some(sign), Some(before)) = (sign, before) else {
        return 0.0;
    };
    if !rules.hangs(before, sign) {
        return 0.0;
    }
    let whole: i32 = last.glyphs.iter().map(|g| g.x_advance).sum();
    match last.glyphs.last() {
        Some(g) if whole > 0 => (last.width - last.auto) * g.x_advance as f32 / whole as f32,
        _ => 0.0,
    }
}

/// Script a character counts as for the space between East Asian and other text
/// (§17.3.1.2 autoSpaceDE, §17.3.1.3 autoSpaceDN).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Script {
    EastAsian,
    Letter,
    Digit,
    Other,
}

/// Measured (layout round 18, 76 pairs in five fonts): Han, kana, hangul and bopomofo letters
/// against Latin, Greek and Cyrillic letters and digits. Signs, the length mark, the
/// iteration mark and full- and half-width forms take no space.
fn script_of(c: char) -> Script {
    match c {
        '0'..='9' => Script::Digit,
        'a'..='z' | 'A'..='Z' => Script::Letter,
        '\u{3041}'..='\u{3096}'
        | '\u{30A1}'..='\u{30FA}'
        | '\u{3105}'..='\u{312F}'
        | '\u{3131}'..='\u{318E}'
        | '\u{31F0}'..='\u{31FF}'
        | '\u{3400}'..='\u{4DBF}'
        | '\u{4E00}'..='\u{9FFF}'
        | '\u{AC00}'..='\u{D7A3}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{20000}'..='\u{3FFFF}' => Script::EastAsian,
        '\u{00C0}'..='\u{052F}' | '\u{1E00}'..='\u{1FFF}' if c.is_alphabetic() => Script::Letter,
        _ => Script::Other,
    }
}

/// `range` of `text` cut where East Asian text meets letters or digits.
fn split_scripts(
    text: &str,
    range: std::ops::Range<usize>,
) -> impl Iterator<Item = std::ops::Range<usize>> {
    let part = &text[range.clone()];
    // Where parts end but the last; most text has none.
    let mut cuts = Vec::new();
    if part.bytes().any(|b| b >= 0xE3) {
        let mut before = Script::Other;
        for (i, c) in part.char_indices() {
            if is_combining(c) {
                continue;
            }
            let now = script_of(c);
            let meet = (before == Script::EastAsian) != (now == Script::EastAsian);
            if meet && before != Script::Other && now != Script::Other {
                cuts.push(range.start + i);
            }
            before = now;
        }
    }
    let mut start = range.start;
    (0..=cuts.len()).map(move |k| {
        let from = start;
        start = cuts.get(k).copied().unwrap_or(range.end);
        from..start
    })
}

/// Keeps East Asian text and the letters (`kinds.0`, §17.3.1.2 autoSpaceDE) and digits
/// (`kinds.1`, §17.3.1.3 autoSpaceDN) next to it apart.
///
/// Measured (layout round 18, five fonts at 8 to 20 pt): an East Asian character is
/// followed by a quarter of its size, another by half the mean character width of its font
/// (`OS/2.xAvgCharWidth`), in an East Asian font by a quarter of its size as well.
fn space_scripts(
    words: &mut [Word],
    kinds: (bool, bool),
    grid: f32,
    styles: &[RunStyle],
    fonts: &FontManager,
) {
    let mut before: Option<(usize, usize, Script)> = None;
    for w in 0..words.len() {
        for i in 0..words[w].pieces.len() {
            let p = &words[w].pieces[i];
            if p.kind != Kind::Text || p.virtual_ || p.image.is_some() {
                before = None;
                continue;
            }
            let mut chars = p.text.chars().filter(|c| !is_combining(*c));
            let first = chars.next().map_or(Script::Other, script_of);
            let last = chars.next_back().map_or(first, script_of);
            if let Some((bw, bi, script)) = before {
                let other = match (script, first) {
                    (Script::EastAsian, s) | (s, Script::EastAsian) => s,
                    _ => Script::Other,
                };
                let apart = match other {
                    Script::Letter => kinds.0,
                    Script::Digit => kinds.1,
                    _ => false,
                };
                if apart {
                    let b = &mut words[bw].pieces[bi];
                    let st = &styles[b.style];
                    let info = fonts.info(b.face);
                    let em = if script == Script::EastAsian || info.east_asian {
                        0.25
                    } else {
                        f32::from(info.avg_width) / f32::from(info.units_per_em) / 2.0
                    };
                    b.auto = em * (st.size + grid);
                    b.width += b.auto;
                }
            }
            before = Some((w, i, last));
        }
    }
}

fn special_piece(kind: Kind, style: usize, styles: &[RunStyle], at: u32, virtual_: bool) -> Piece {
    Piece {
        style,
        face: styles[style].face,
        kind,
        text: String::new(),
        glyphs: Arc::from(Vec::new()),
        width: 0.0,
        offsets: vec![at, at + u32::from(!virtual_)],
        virtual_,
        image: None,
        drawing: None,
        level: 0,
        slot: Slot::Ascii,
        obj_h: 0.0,
        obj_d: 0.0,
        note: None,
        auto: 0.0,
    }
}

/// Standard and contextual ligatures off (OpenType feature registry: `liga`, `clig`).
const NO_LIGATURES: [([u8; 4], u32); 2] = [(*b"liga", 0), (*b"clig", 0)];

/// Shape `text` with a run's kerning and OpenType features ([MS-DOCX] w14 typography),
/// advances scaled by its horizontal scale (§17.3.2.43 w).
pub(crate) fn shape_run(
    fonts: &mut FontManager,
    face: FaceId,
    text: &str,
    st: &RunStyle,
) -> Arc<[ShapedGlyph]> {
    // [MS-DOCX] w14:ligatures: a run without the property has no ligatures (measured, layout
    // round 17: "shift", "After", "tiến" of Calibri keep the width of their single letters).
    // Scripts that need ligatures to be drawn (Arabic…) keep the font's defaults.
    let set = st.features.iter().any(|(t, _)| t == b"liga");
    // With ligatures the older `kern` table of a font no longer counts (measured, layout
    // round 19: Tahoma; six other fonts kern through GPOS either way).
    let kern = st.kern
        && !(st.features.iter().any(|&(t, v)| t == *b"liga" && v > 0)
            && fonts.info(face).kern_table_only);
    let simple = bo_text::is_simple_script(text);
    let g = if !simple || set && !kern {
        fonts.shape_features(face, text, kern, &st.features)
    } else if st.features.is_empty() && !kern {
        fonts.shape_features(face, text, kern, &NO_LIGATURES)
    } else {
        let mut all = st.features.to_vec();
        if !set {
            all.extend(NO_LIGATURES);
        }
        // Kerned text takes its letters apart where the font does: Cambria kerns "Yế" as "Ye"
        // (measured, layout round 19).
        if kern && !all.iter().any(|(t, _)| t == b"ccmp") {
            all.push((*b"ccmp", 1));
        }
        fonts.shape_features(face, text, kern, &all)
    };
    let stand_in = if face == st.face { st.stand_in } else { 1.0 };
    let scale = st.scale_x * stand_in;
    if (scale - 1.0).abs() < 1e-6 {
        return g;
    }
    g.iter()
        .map(|g| ShapedGlyph {
            x_advance: (g.x_advance as f32 * scale).round() as i32,
            x_offset: (g.x_offset as f32 * scale).round() as i32,
            ..*g
        })
        .collect()
}

/// Add a style; that of its lower-case letters follows a small caps one.
/// `text` drawn with `face` for searching and copying: the signs of a symbol font as Unicode
/// characters (of the same length, so that the glyphs' clusters stay).
fn readable<'a>(fonts: &FontManager, face: FaceId, text: &'a str) -> std::borrow::Cow<'a, str> {
    if text.bytes().any(|b| b == 0xEF) {
        let sign = crate::style::symbol_font_text(text, Some(&fonts.info(face).family));
        if sign.len() == text.len() && sign != text {
            return sign.into();
        }
    }
    text.into()
}

fn push_style(styles: &mut Vec<RunStyle>, st: RunStyle) -> usize {
    let small = crate::style::small_caps_style(&st);
    styles.push(st);
    let at = styles.len() - 1;
    styles.extend(small);
    at
}

/// [`text_pieces`] of small caps text (§17.3.2.33 smallCaps): lower-case letters and spaces
/// in the smaller size; capitals, digits and signs in the run's own (measured, layout round
/// 17: Courier New 10, 11 and 13 pt).
fn small_caps_pieces(
    text: &str,
    offsets: &[u32],
    style: usize,
    styles: &[RunStyle],
    fonts: &mut FontManager,
    virtual_: bool,
) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut part = String::new();
    let mut from = 0;
    let mut small = false;
    let count = text.chars().count();
    let mut flush = |part: &mut String, from: usize, to: usize, small: bool| {
        if !part.is_empty() {
            let offs = match offsets.get(from..=to) {
                Some(o) if offsets.len() == count + 1 => o,
                _ => &offsets[..offsets.len().min(1)],
            };
            let idx = style + usize::from(small);
            out.extend(plain_pieces(part, offs, idx, styles, fonts, virtual_));
            part.clear();
        }
    };
    for (i, c) in text.chars().enumerate() {
        let is_small = if is_combining(c) {
            small
        } else {
            c.is_lowercase() || kind_of(c) == Kind::Space
        };
        if is_small != small {
            flush(&mut part, from, i, small);
            from = i;
            small = is_small;
        }
        part.push(c);
    }
    flush(&mut part, from, count, small);
    out
}

/// Shape `text` (one style) into Text/Space pieces. `offsets` gives the original byte
/// offset of each char plus the end (empty → all zero, used for virtual pieces).
fn text_pieces(
    text: &str,
    offsets: &[u32],
    style: usize,
    styles: &[RunStyle],
    fonts: &mut FontManager,
    virtual_: bool,
) -> Vec<Piece> {
    let st = &styles[style];
    if st.small.is_some() && styles.get(style + 1).is_some_and(|s| s.is_small) {
        return small_caps_pieces(text, offsets, style, styles, fonts, virtual_);
    }
    plain_pieces(text, offsets, style, styles, fonts, virtual_)
}

/// [`text_pieces`] with every character in the style `style`.
fn plain_pieces(
    text: &str,
    offsets: &[u32],
    style: usize,
    styles: &[RunStyle],
    fonts: &mut FontManager,
    virtual_: bool,
) -> Vec<Piece> {
    let st = &styles[style];
    let display: String = if st.caps {
        text.chars()
            .map(|c| c.to_uppercase().next().unwrap_or(c))
            .collect()
    } else {
        text.to_owned()
    };
    let n_chars = display.chars().count();
    let offs: Vec<u32> = if offsets.len() == n_chars + 1 {
        offsets.to_vec()
    } else {
        vec![offsets.first().copied().unwrap_or(0); n_chars + 1]
    };
    let class = |c: char| {
        if kind_of(c) == Kind::Space {
            Kind::Space
        } else {
            Kind::Text
        }
    };
    let chars: Vec<(usize, char)> = display.char_indices().collect();
    let mut out = Vec::new();
    let mut k = 0;
    while k < chars.len() {
        let kind = class(chars[k].1);
        let mut j = k + 1;
        while j < chars.len() && class(chars[j].1) == kind {
            j += 1;
        }
        let b0 = chars[k].0;
        let b1 = if j < chars.len() {
            chars[j].0
        } else {
            display.len()
        };
        let group = &display[b0..b1];
        let mut cursor = k;
        // §17.3.2.26: split by font slot (marks stay with their base character), then
        // by glyph coverage.
        let mut slots: Vec<(std::ops::Range<usize>, FaceId)> = Vec::new();
        if st.faces.iter().all(|f| *f == st.face) {
            slots.push((0..group.len(), st.face));
        } else {
            for (i, c) in group.char_indices() {
                let face = if is_combining(c) {
                    slots.last().map_or(st.face, |s| s.1)
                } else {
                    st.faces[slot_of(c, st.hint_east_asia, st.complex) as usize]
                };
                let end = i + c.len_utf8();
                match slots.last_mut() {
                    Some(s) if s.1 == face => s.0.end = end,
                    _ => slots.push((i..end, face)),
                }
            }
        }
        let items: Vec<(std::ops::Range<usize>, FaceId, FaceId)> = slots
            .into_iter()
            .flat_map(|(r, f)| {
                let base = r.start;
                fonts
                    .itemize(f, &group[r])
                    .into_iter()
                    .map(move |(rr, ff)| (rr.start + base..rr.end + base, ff, f))
                    .collect::<Vec<_>>()
            })
            .collect();
        let items = items.into_iter().flat_map(|(r, face, primary)| {
            split_scripts(group, r).map(move |r| (r, face, primary))
        });
        for (r, face, primary) in items {
            let t = &group[r];
            let nc = t.chars().count();
            let mut glyphs = shape_run(fonts, face, t, st);
            let upem = f32::from(fonts.info(face).units_per_em);
            if face != primary {
                glyphs = stand_in_widths(fonts, primary, upem, t, glyphs);
            }
            let width = glyphs.iter().map(|g| i64::from(g.x_advance)).sum::<i64>() as f32 * st.size
                / upem
                + st.spacing * glyphs.len() as f32;
            out.push(Piece {
                style,
                face,
                kind,
                text: t.to_owned(),
                glyphs,
                width,
                offsets: offs[cursor..=cursor + nc].to_vec(),
                virtual_,
                image: None,
                drawing: None,
                level: 0,
                slot: Slot::Ascii,
                obj_h: 0.0,
                obj_d: 0.0,
                note: None,
                auto: 0.0,
            });
            cursor += nc;
        }
        k = j;
    }
    if st.kern {
        kern_across_spaces(&mut out, st, fonts);
    }
    out
}

/// Pair kerning between a space and the letter next to it (§17.3.2.19 kern): words and
/// spaces are shaped as separate pieces, so the pair the font gives a space and a letter
/// (" V", " A", "Y " in Times New Roman / Tinos, Liberation Sans) is applied to the first
/// piece's last advance here. Measured: r13-15 (Times New Roman 13 pt, kerning on) keeps
/// a word on a justified line that fits only with the space–"V" pair of −37 / 2048 em
/// (docs/ui/REPORT.md "Dàn trang vòng 14").
fn kern_across_spaces(pieces: &mut [Piece], st: &RunStyle, fonts: &mut FontManager) {
    for i in 1..pieces.len() {
        let (a, b) = (&pieces[i - 1], &pieces[i]);
        if a.face != b.face || (a.kind == Kind::Space) == (b.kind == Kind::Space) {
            continue;
        }
        if let Some(cb) = b.text.chars().next() {
            kern_with_next(&mut pieces[i - 1], cb, st, fonts);
        }
    }
}

/// A word's trailing space kerns with the first letter of the next word in the same run
/// (see [`kern_across_spaces`]; r13-15: the space before "Văn"). `end`: the word's end
/// offset. Not in bidirectional paragraphs (pieces in visual order).
fn kern_trailing_space(
    pieces: &mut [Piece],
    atoms: &[Atom],
    end: usize,
    styles: &[RunStyle],
    fonts: &mut FontManager,
    bidi: bool,
) {
    let Some(last) = pieces.last_mut().filter(|p| p.kind == Kind::Space) else {
        return;
    };
    let st = &styles[last.style];
    if !st.kern || bidi {
        return;
    }
    let next = atoms
        .iter()
        .find(|at| !at.object && at.start <= end && end < at.end && at.style == last.style)
        .and_then(|at| at.text.get(end - at.start..))
        .and_then(|t| t.chars().next());
    if let Some(c) = next {
        kern_with_next(last, c, st, fonts);
    }
}

/// Add the kerning pair of `piece`'s last character and `next` (shaped in `piece`'s face)
/// to `piece`'s last advance and width.
fn kern_with_next(piece: &mut Piece, next: char, st: &RunStyle, fonts: &mut FontManager) {
    let Some(ca) = piece.text.chars().next_back() else {
        return;
    };
    if piece.glyphs.is_empty() || piece.virtual_ {
        return;
    }
    let adv = |g: &[ShapedGlyph]| g.iter().map(|g| i64::from(g.x_advance)).sum::<i64>();
    let pair = adv(&shape_run(fonts, piece.face, &format!("{ca}{next}"), st));
    let single = adv(&shape_run(fonts, piece.face, &ca.to_string(), st))
        + adv(&shape_run(fonts, piece.face, &next.to_string(), st));
    let delta = pair - single;
    if delta == 0 {
        return;
    }
    let upem = f32::from(fonts.info(piece.face).units_per_em);
    let mut g = piece.glyphs.to_vec();
    if let Some(last) = g.last_mut() {
        #[allow(clippy::cast_possible_truncation)]
        {
            last.x_advance += delta as i32;
        }
    }
    piece.glyphs = Arc::from(g);
    #[allow(clippy::cast_precision_loss)]
    {
        piece.width += delta as f32 * st.size / upem;
    }
}

/// Glyphs a fallback face draws for letters missing from a metric-compatible stand-in
/// take the advance the stand-in's family gives them ([`FontManager::stand_in_advance`]),
/// centred in it, so that lines break where the reference word processor breaks them.
fn stand_in_widths(
    fonts: &FontManager,
    primary: FaceId,
    upem: f32,
    text: &str,
    glyphs: Arc<[ShapedGlyph]>,
) -> Arc<[ShapedGlyph]> {
    let mut out = glyphs.to_vec();
    let mut changed = false;
    for g in &mut out {
        let Some(c) = text
            .get(g.cluster as usize..)
            .and_then(|s| s.chars().next())
        else {
            continue;
        };
        if let Some(em) = fonts.stand_in_advance(primary, c) {
            #[allow(clippy::cast_possible_truncation)]
            let adv = (em * upem).round() as i32;
            g.x_offset += (adv - g.x_advance) / 2;
            g.x_advance = adv;
            changed = true;
        }
    }
    if changed {
        Arc::from(out)
    } else {
        glyphs
    }
}

fn word_pieces(
    atoms: &[Atom],
    a: usize,
    b: usize,
    styles: &[RunStyle],
    fonts: &mut FontManager,
) -> Vec<Piece> {
    let mut pieces = Vec::new();
    for at in atoms {
        let s = at.start.max(a);
        let e = at.end.min(b);
        if s >= e {
            continue;
        }
        if at.object {
            // A multi-character object (two lines in one) belongs to its first word.
            if at.start < a {
                continue;
            }
            if let Some(img) = &at.image {
                pieces.push(Piece {
                    style: at.style,
                    face: styles[at.style].face,
                    kind: Kind::Object,
                    text: "\u{FFFC}".into(),
                    glyphs: Arc::from(Vec::new()),
                    // Round 19: with the room its effects take (§20.4.2.6).
                    width: img.width.to_pt()
                        + crate::picstyle::extent_pt(img)[0]
                        + crate::picstyle::extent_pt(img)[2],
                    offsets: vec![at.start as u32, at.end as u32],
                    virtual_: false,
                    image: Some(Box::new(img.clone())),
                    drawing: at.drawing.clone(),
                    level: 0,
                    slot: Slot::Ascii,
                    obj_h: img.height.to_pt()
                        + crate::picstyle::extent_pt(img)[1]
                        + crate::picstyle::extent_pt(img)[3],
                    obj_d: at.obj_d,
                    note: None,
                    auto: 0.0,
                });
                continue;
            }
            // Field result / note number: shaped text mapped to one caret unit.
            let mut sub = text_pieces(&at.text, &[], at.style, styles, fonts, false);
            if sub.is_empty() {
                let mut p = special_piece(Kind::Object, at.style, styles, at.start as u32, false);
                p.offsets = vec![at.start as u32, at.end as u32];
                sub.push(p);
            }
            let n = sub.len();
            for (i, p) in sub.iter_mut().enumerate() {
                // The unit's start is left of its first piece, its end right of its last
                // one (a field code "{ = 2+3 }" shapes into several pieces; the caret
                // after the field goes after the closing brace).
                let o1 = if i + 1 == n { at.end } else { at.start };
                p.offsets = vec![at.start as u32, o1 as u32];
                p.note = if i + 1 == n { at.note } else { None };
            }
            pieces.extend(sub);
            continue;
        }
        let sub = &at.text[s - at.start..e - at.start];
        let mut buf = String::new();
        let mut buf_offs: Vec<u32> = Vec::new();
        for (bi, c) in sub.char_indices() {
            let off = (s + bi) as u32;
            let k = kind_of(c);
            match k {
                Kind::Tab | Kind::LineBreak | Kind::PageBreak | Kind::ColumnBreak => {
                    if !buf.is_empty() {
                        buf_offs.push(off);
                        pieces.extend(text_pieces(&buf, &buf_offs, at.style, styles, fonts, false));
                        buf.clear();
                        buf_offs.clear();
                    }
                    let mut sp = special_piece(k, at.style, styles, off, false);
                    sp.offsets = vec![off, off + c.len_utf8() as u32];
                    pieces.push(sp);
                }
                // Soft hyphen (§17.3.3.29): invisible; a hyphen is drawn when a line breaks there.
                _ if c == '\u{00AD}' => {}
                _ => {
                    let c = if c == TEXT_HYPHEN { '-' } else { c };
                    buf.push(c);
                    buf_offs.push(off);
                }
            }
        }
        if !buf.is_empty() {
            buf_offs.push(e as u32);
            pieces.extend(text_pieces(&buf, &buf_offs, at.style, styles, fonts, false));
        }
    }
    pieces
}

/// Split a word into one word per grapheme cluster (emergency breaking).
fn explode(word: &Word, fonts: &mut FontManager) -> Vec<Word> {
    use unicode_segmentation::UnicodeSegmentation;
    let mut out = Vec::new();
    for p in &word.pieces {
        if p.kind != Kind::Text
            || p.glyphs.is_empty()
            || p.offsets.len() != p.text.chars().count() + 1
        {
            match out.last_mut() {
                Some(Word { pieces, .. }) => pieces.push(p.clone()),
                None => out.push(Word::new(vec![p.clone()])),
            }
            continue;
        }
        let per_unit = p.width
            / p.glyphs
                .iter()
                .map(|g| i64::from(g.x_advance))
                .sum::<i64>()
                .max(1) as f32;
        // The other fields of every grapheme piece, without the word's text and offsets:
        // cloning the whole piece per grapheme made a long unbroken word quadratic.
        let template = Piece {
            text: String::new(),
            offsets: Vec::new(),
            ..p.clone()
        };
        let mut ci = 0usize;
        for g in p.text.graphemes(true) {
            let nc = g.chars().count();
            let glyphs = fonts.shape(p.face, g);
            let width =
                glyphs.iter().map(|x| i64::from(x.x_advance)).sum::<i64>() as f32 * per_unit;
            out.push(Word::new(vec![Piece {
                text: g.to_owned(),
                glyphs,
                width,
                offsets: p.offsets[ci..=ci + nc].to_vec(),
                ..template.clone()
            }]));
            ci += nc;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_runs_are_cut_into_chunks_at_grapheme_boundaries() {
        // Short runs stay whole.
        let short = "a".repeat(MAX_WORD_CHARS);
        assert_eq!(chunk_ranges(&short, 0, short.len()), vec![(0, short.len())]);
        // A long run: chunks of CHUNK_CHARS characters, contiguous, never splitting
        // "e" from its combining acute accent.
        let long: String = (0..MAX_WORD_CHARS + 500)
            .map(|i| if i % 3 == 0 { "e\u{301}" } else { "x" })
            .collect();
        let r = chunk_ranges(&long, 0, long.len());
        assert!(r.len() > 1);
        assert_eq!(r.first().map(|c| c.0), Some(0));
        assert_eq!(r.last().map(|c| c.1), Some(long.len()));
        for w in r.windows(2) {
            assert_eq!(w[0].1, w[1].0);
        }
        for &(a, b) in &r {
            let chunk = &long[a..b];
            assert!(chunk.chars().count() <= CHUNK_CHARS);
            assert!(!chunk.starts_with('\u{301}'));
        }
    }

    #[test]
    fn tab_stops() {
        let t = TabCtx {
            stops: &[],
            default: 36.0,
            hanging_at: None,
            right_edge: f32::INFINITY,
            margin: f32::INFINITY,
            auto_decimal: None,
            aligned: Vec::new(),
            snap: None,
            off_grid: Vec::new(),
        };
        assert_eq!(next_stop(&t, 0.0).0, 36.0);
        assert_eq!(next_stop(&t, 36.0).0, 72.0);
        let stops = [TabStop {
            pos: Twips(2000),
            align: TabAlign::Right,
            leader: TabLeader::Dot,
        }];
        let t = TabCtx {
            stops: &stops,
            default: 36.0,
            hanging_at: Some(18.0),
            right_edge: f32::INFINITY,
            margin: f32::INFINITY,
            auto_decimal: None,
            aligned: Vec::new(),
            snap: None,
            off_grid: Vec::new(),
        };
        assert_eq!(next_stop(&t, 0.0), (18.0, TabAlign::Left));
        assert_eq!(next_stop(&t, 20.0), (100.0, TabAlign::Right));
        assert_eq!(next_stop(&t, 120.0).0, 144.0);
        assert_eq!(leader_at(&t, 100.0), Some(TabLeader::Dot));
        // A right stop past the right margin aligns at the indent, keeping its leader.
        let t = TabCtx {
            right_edge: 90.0,
            margin: 95.0,
            auto_decimal: None,
            aligned: Vec::new(),
            ..t
        };
        assert_eq!(next_stop(&t, 20.0), (90.0, TabAlign::Right));
        assert_eq!(leader_at(&t, 90.0), Some(TabLeader::Dot));
        // Between the right indent and the margin it stays where it is (measured, layout
        // round 17).
        let t = TabCtx {
            margin: 110.0,
            auto_decimal: None,
            aligned: Vec::new(),
            off_grid: Vec::new(),
            ..t
        };
        assert_eq!(next_stop(&t, 20.0), (100.0, TabAlign::Right));
        assert_eq!(leader_at(&t, 100.0), Some(TabLeader::Dot));
    }

    #[test]
    fn fields() {
        let f = FieldContext {
            page: 3,
            pages: 9,
            section_pages: 2,
            codes: false,
            page_format: bo_model::PageNumberFormat::Decimal,
        };
        // Field codes shown instead of results (Alt+F9).
        assert_eq!(
            field_text("PAGE", "1", FieldContext { codes: true, ..f }),
            "{ PAGE }"
        );
        assert_eq!(field_text("PAGE \\* MERGEFORMAT", "1", f), "3");
        assert_eq!(field_text("NUMPAGES", "1", f), "9");
        // §17.16.4.3 general formats on page numbers.
        assert_eq!(field_text("PAGE \\* ROMAN", "1", f), "III");
        assert_eq!(field_text("PAGE \\# \"00\"", "1", f), "03");
        assert_eq!(
            field_text("DATE \\@ dd/MM/yyyy", "05/11/2026", f),
            "05/11/2026"
        );
    }
}
