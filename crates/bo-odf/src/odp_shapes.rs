//! `.odp` slides with their drawing (ODF 1.3 Part 3): page size (§16.5
//! `style:page-layout`), shapes (§10.3 `draw:rect`, `draw:ellipse`, `draw:line`,
//! `draw:custom-shape` with §10.6.2 `draw:enhanced-geometry`, §10.4.2
//! `draw:frame` holding a §10.4.3 `draw:text-box` or a §10.4.4 `draw:image`),
//! positions (§19.541 `svg:x`/`svg:y`, §19.229 `draw:transform`), graphic styles
//! (§20.110 `draw:fill`, §20.114 `draw:fill-color`, §20.155 `draw:stroke`,
//! §20.540 `svg:stroke-color`, §20.541 `svg:stroke-width`), text styles
//! (§20.183 `fo:font-weight`, §20.181 `fo:font-style`, §20.179 `fo:font-size`,
//! §20.174 `fo:color`, §20.380 `style:text-underline-style`, §20.216
//! `fo:text-align`) and slide backgrounds.

use crate::dom::{self, Element, Node};
use crate::ns::{BO, DRAW, FO, OFFICE, PRESENTATION, STYLE, SVG, TABLE, TEXT};
use crate::package::{link_from_document, OdfPackage};
use crate::units::parse_length;
use crate::{OdfError, Result, MIME_ODP};
use std::collections::HashMap;

const XLINK: &str = "http://www.w3.org/1999/xlink";
const SCRIPT: &str = "urn:oasis:names:tc:opendocument:xmlns:script:1.0";
const MATHML: &str = "http://www.w3.org/1998/Math/MathML";
/// `officeooo`: where LibreOffice has the comments of slides, which ODF 1.3 gives no place.
pub(crate) const OFFICE_EXT: &str = "http://openoffice.org/2009/office";
/// Shapes kept per slide.
const MAX_SHAPES: usize = 4096;
/// Style inheritance followed at most this deep.
const MAX_STYLE_DEPTH: usize = 16;

/// A presentation with its drawing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OdpDeck {
    /// Page size in EMU.
    pub width: i64,
    /// Page height in EMU.
    pub height: i64,
    /// Slides in document order.
    pub slides: Vec<OdpSlide>,
    /// The master pages (§16.9 `style:master-page`) that have something on them.
    pub masters: Vec<OdpMaster>,
}

/// A master page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OdpMaster {
    /// `style:name` when it is written; empty: one is made. The format has no layouts: the
    /// reference application names the pages of a master `Master1-Theme` and then
    /// `Master1-Layout1-title-Title-Slide`, … and makes a master with these layouts of them.
    pub name: String,
    /// How many of the first shapes of a layout are those of its master, repeated.
    pub of_master: usize,
    /// A layout that does not show the shapes of its master.
    pub hides_master: bool,
    /// A layout with a background of its own.
    pub own_background: bool,
    /// Its shapes and placeholders.
    pub shapes: Vec<OdpShape>,
    /// Its background: what the page style says.
    pub background: OdpBackground,
    /// Text of titles.
    pub title: Option<OdpLevel>,
    /// Text of subtitles.
    pub subtitle: Vec<OdpLevel>,
    /// Text of outlines by level.
    pub body: Vec<OdpLevel>,
}

/// What a page is filled with: a colour, a gradient or a picture that is repeated or not.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OdpBackground {
    /// `RRGGBB`.
    pub color: Option<String>,
    /// Gradient over the colour.
    pub gradient: Option<OdpGradient>,
    /// Picture over both.
    pub picture: Option<OdpFillPicture>,
}

/// The bytes and extension of a picture that fills a shape, and whether it is repeated
/// (§20.355 `style:repeat`).
pub type OdpFillPicture = ((Vec<u8>, String), bool);

/// The formatting of a level of text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OdpLevel {
    /// Of its paragraphs (no runs).
    pub paragraph: OdpParagraph,
    /// Of its characters (no text).
    pub run: OdpRun,
}

/// One `draw:page`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OdpSlide {
    /// `draw:name` of the page.
    pub name: String,
    /// Left out of the show (`presentation:visibility="hidden"` of the page's style).
    pub hidden: bool,
    /// Shapes in z-order (back to front).
    pub shapes: Vec<OdpShape>,
    /// Paragraphs of the speaker notes (`presentation:notes`).
    pub notes: Vec<String>,
    /// Solid background `RRGGBB`.
    pub background: Option<String>,
    /// Gradient background (over `background`).
    pub background_gradient: Option<OdpGradient>,
    /// Transition to this slide.
    pub transition: Option<OdpTransition>,
    /// Main-sequence entrance and exit effects (§19 `anim:*`).
    pub animations: Vec<crate::OdpAnim>,
    /// Index of its master page in [`OdpDeck::masters`].
    pub master: Option<usize>,
    /// `presentation:background-objects-visible="false"`: no shapes of the master.
    pub hide_master_shapes: bool,
    /// Picture that fills the background.
    pub background_picture: Option<OdpFillPicture>,
    /// Comments (§14.1 `office:annotation`); a reply follows what it answers.
    pub comments: Vec<OdpComment>,
}

/// A comment on a slide.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OdpComment {
    /// `dc:creator`.
    pub author: String,
    /// `dc:date`.
    pub date: String,
    /// Its paragraphs, a line each.
    pub text: String,
    /// Where it is on the slide in EMU (`svg:x`, `svg:y`).
    pub pos: Option<(i64, i64)>,
    /// It answers the last one that is no reply (`bo:reply`: the format has no threads).
    pub reply: bool,
    /// The thread is settled (`bo:resolved`).
    pub resolved: bool,
}

/// A slide transition (ODF §16.?: the transition attributes of a drawing-page style,
/// SMIL 2.0 transition types).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OdpTransition {
    /// §20.226 `smil:type` (`fade`, `pushWipe`, `barWipe`, …); empty: none.
    pub smil_type: String,
    /// §20.225 `smil:subtype` (`crossfade`, `fromRight`, `leftToRight`, …).
    pub subtype: String,
    /// §20.222 `smil:direction="reverse"`.
    pub reverse: bool,
    /// §20.223 `smil:fadeColor` `RRGGBB`.
    pub fade_color: Option<String>,
    /// §20.218 `presentation:transition-speed`: `slow`, `medium` or `fast`.
    pub speed: Option<String>,
    /// Advance after this many milliseconds (§20.208 `transition-type="automatic"`,
    /// §20.193 `presentation:duration`).
    pub advance_after_ms: Option<u32>,
    /// The PresentationML transition this one stands for, when SMIL has no type for it.
    pub original: Option<OdpOriginalTransition>,
}

/// A PresentationML transition without a SMIL counterpart, kept in BlueOffice's own
/// attributes (`bo:transition…`, which other programs ignore) beside the SMIL one they play.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OdpOriginalTransition {
    /// Name of the effect element (`cut`, `p14:vortex`, `p15:prstTrans`, `p159:morph`).
    pub effect: String,
    /// Its attributes.
    pub attrs: Vec<(String, String)>,
    /// Exact duration, ms.
    pub dur_ms: Option<u32>,
}

/// An ISO 8601 duration of seconds (`PT5S`, `PT1M2.5S`, `PT0H0M5S`) in milliseconds.
fn duration_ms(v: &str) -> Option<u32> {
    let t = v.trim().strip_prefix("PT")?;
    let mut ms = 0f64;
    let mut num = String::new();
    for c in t.chars() {
        match c {
            '0'..='9' | '.' => num.push(c),
            'H' | 'M' | 'S' => {
                let n: f64 = num.parse().ok()?;
                num.clear();
                ms += n * match c {
                    'H' => 3_600_000.0,
                    'M' => 60_000.0,
                    _ => 1000.0,
                };
            }
            _ => return None,
        }
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some(ms.round().max(0.0) as u32)
}

/// A video or audio clip stored in the package.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OdpMedia {
    /// The clip's bytes.
    pub data: Vec<u8>,
    /// File extension (`mp4`, `mp3`, …).
    pub ext: String,
    /// A video (else audio).
    pub video: bool,
}

/// A shadow (§20.136 `draw:shadow="visible"`): a copy of the shape moved by an offset.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OdpShadow {
    /// Offset right in EMU (§20.137 `draw:shadow-offset-x`).
    pub dx: i64,
    /// Offset down in EMU (§20.138 `draw:shadow-offset-y`).
    pub dy: i64,
    /// `RRGGBB` (§20.135 `draw:shadow-color`).
    pub color: String,
    /// Opacity in percent (§20.139 `draw:shadow-opacity`).
    pub opacity: u8,
}

/// A dash pattern (§16.38 `draw:stroke-dash`), lengths in percent of the line width.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OdpDash {
    /// §20.150 `draw:style`: `rect` or `round` ends.
    pub style: String,
    /// §20.89 `draw:dots1`: dashes of the first kind.
    pub dots1: u32,
    /// §20.90 `draw:dots1-length`.
    pub dots1_length: u32,
    /// §20.91 `draw:dots2`: dashes of the second kind after them.
    pub dots2: u32,
    /// §20.92 `draw:dots2-length`.
    pub dots2_length: u32,
    /// §20.93 `draw:distance` between dashes.
    pub distance: u32,
    /// Another program wrote it.
    pub foreign: bool,
}

/// A line end (§16.37 `draw:marker`, §20.120 `draw:marker-start` / §20.118 `marker-end`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OdpMarker {
    /// Shape: `triangle`, `stealth`, `arrow` (open), `diamond` or `oval`.
    pub kind: String,
    /// Width across the line in EMU (§20.121 `draw:marker-start-width`).
    pub width: i64,
    /// Length along the line in EMU (from the marker's `svg:viewBox` aspect).
    pub length: i64,
}

/// A hatch (§16.39 `draw:hatch`): parallel lines over the fill colour.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OdpHatch {
    /// §20.151 `draw:style`: `single`, `double` (crossed) or `triple` (crossed and diagonal).
    pub style: String,
    /// Line colour `RRGGBB` (§20.85 `draw:color`).
    pub color: String,
    /// Distance between the lines in EMU (§20.93 `draw:distance`).
    pub distance: i64,
    /// Line angle in tenths of a degree, counter-clockwise from horizontal (§20.146
    /// `draw:rotation`).
    pub rotation: i32,
    /// Fill colour under the lines (§20.103 `draw:fill-hatch-solid` with `draw:fill-color`);
    /// `None`: transparent.
    pub background: Option<String>,
}

/// A two-colour gradient (§16.40 `draw:gradient`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OdpGradient {
    /// §20.150 `draw:style`: `linear`, `axial`, `radial`, `ellipsoid`, `square`, `rectangular`.
    pub style: String,
    /// §20.98 `draw:angle` in tenths of a degree, counter-clockwise; 0 = start colour at the
    /// top.
    pub angle: i32,
    /// `RRGGBB` (§20.152 `draw:start-color`): the top of a linear gradient, the edges of an
    /// axial or radial one.
    pub start: String,
    /// `RRGGBB` (§20.94 `draw:end-color`).
    pub end: String,
    /// Centre of a radial gradient in percent (§20.86 `draw:cx`, §20.87 `draw:cy`).
    pub center: (u8, u8),
}

/// Fill or stroke state from the graphic style.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Paint {
    /// Not specified (inherited).
    #[default]
    Inherit,
    /// Explicitly not painted (`draw:fill="none"` / `draw:stroke="none"`).
    None,
    /// Solid colour `RRGGBB`.
    Solid(String),
}

/// What a group of shapes (§10.3.15 `draw:g`) is itself.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdpGroup {
    /// Its number in [`OdpShape::group`].
    pub number: u32,
    /// Its name (§19.197 `draw:name`).
    pub name: String,
    /// Title and description (§10.3.17 `svg:title`, §10.3.18 `svg:desc`).
    pub alt: [String; 2],
}

/// A shape, in EMU.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OdpShape {
    /// A connector: what it holds on to.
    pub connector: Option<crate::OdpConnector>,
    /// `draw:name`.
    pub name: String,
    /// Title and description for people who do not see it (§10.3.17 `svg:title`, §10.3.18
    /// `svg:desc`).
    pub alt: [String; 2],
    /// Columns of the text and the space between them in EMU (§17.12 `style:columns`).
    pub columns: Option<(u32, i64)>,
    /// The formula in the frame (§10.4.6 `draw:object`), a MathML document; `image` is what
    /// programs show that do not know it.
    pub math: Option<String>,
    /// DrawingML preset geometry name (ECMA-376 §20.1.10.56).
    pub geometry: String,
    /// `presentation:class` of a placeholder frame.
    pub class: Option<String>,
    /// Left edge in EMU (`svg:x`).
    pub x: i64,
    /// Top edge in EMU (`svg:y`).
    pub y: i64,
    /// Width in EMU (`svg:width`).
    pub cx: i64,
    /// Height in EMU (`svg:height`).
    pub cy: i64,
    /// Clockwise rotation in 60 000ths of a degree.
    pub rotation: i32,
    /// Mirrored left to right before the rotation (§19.155 `draw:mirror-horizontal`; a line
    /// drawn from right to left).
    pub flip_h: bool,
    /// Mirrored top to bottom (§19.156 `draw:mirror-vertical`; a line drawn upwards).
    pub flip_v: bool,
    /// Fill (`draw:fill`, `draw:fill-color`).
    pub fill: Paint,
    /// Stroke (`draw:stroke`, `svg:stroke-color`).
    pub stroke: Paint,
    /// Stroke width in EMU.
    pub stroke_width: Option<i64>,
    /// Picture data and extension (`png`, `jpeg`, `gif`, …).
    pub image: Option<(Vec<u8>, String)>,
    /// A clip the picture plays (§10.4.7 `draw:plugin` beside the `draw:image` poster).
    pub media: Option<OdpMedia>,
    /// Text paragraphs of the shape.
    pub paragraphs: Vec<OdpParagraph>,
    /// `t`, `ctr`, `b` (§20.192 `draw:textarea-vertical-align`).
    pub anchor: Option<String>,
    /// Text and shape fitting each other; `None`: not said.
    pub autofit: Option<OdpAutofit>,
    /// A table in the frame (§9.1.2 `table:table` in a `draw:frame`).
    pub table: Option<OdpTable>,
    /// Gradient fill (§20.97 `draw:fill="gradient"`, over `fill`).
    pub gradient: Option<OdpGradient>,
    /// Hatch fill (§20.97 `draw:fill="hatch"`, over `fill`).
    pub hatch: Option<OdpHatch>,
    /// Dashed outline (§20.157 `draw:stroke="dash"`); `None`: solid.
    pub dash: Option<OdpDash>,
    /// Line end at the start of the line or path.
    pub marker_start: Option<OdpMarker>,
    /// Line end at its end.
    pub marker_end: Option<OdpMarker>,
    /// Shadow.
    pub shadow: Option<OdpShadow>,
    /// Free outline (§19.145 `draw:enhanced-path` of a `draw:custom-shape`), in EMU from the
    /// shape's top-left corner; over `geometry`.
    pub path: Option<Vec<OdpPath>>,
    /// Where the text stands in `path` (§19.227 `draw:text-areas`): left, top, right, bottom in
    /// EMU; `None`: the whole box.
    pub text_area: Option<[i64; 4]>,
    /// Adjust values of a preset (ECMA-376 Part 1, §20.1.9.5 avLst): ODF has none for them, so
    /// they stand beside the outline in attributes of our own.
    pub adjust: Vec<(String, i64)>,
    /// A placeholder to be filled in (§19.401 `presentation:placeholder`).
    pub vacant: bool,
    /// The groups around the shape (§10.3.15 `draw:g`), outermost first, by a number of their
    /// own on the slide. The shapes of a group follow each other.
    pub group: Vec<u32>,
    /// What the groups that start with this shape are themselves.
    pub group_looks: Vec<OdpGroup>,
    /// Address a click leads to (`xlink:href` of a §10.9.2 `presentation:event-listener` or a
    /// §10.4.12 `draw:a`); `#` and the name of a page in this file.
    pub link: Option<String>,
    /// What else a click does in the show: `presentation:action` of the listener (`next-page`,
    /// `previous-page`, `first-page`, `last-page`, `last-visited-page`, `stop`).
    pub action: Option<String>,
    /// Space around the text left, top, right, bottom (`fo:padding`).
    pub insets: Option<[i64; 4]>,
    /// `fo:wrap-option="no-wrap"`.
    pub no_wrap: bool,
    /// Opacity of the fill in 1/1000 % (`draw:opacity`), when not full.
    pub fill_opacity: Option<i32>,
    /// Picture that fills the shape.
    pub fill_picture: Option<OdpFillPicture>,
    /// Parts of the image cut off left, top, right, bottom in 1/1000 % (`fo:clip`).
    pub crop: [i32; 4],
    /// The chart in the frame (§10.4.6 `draw:object`).
    pub chart: Option<crate::OdpChart>,
}

/// One sub-path set of an enhanced path, ended by `N` (§19.145 `draw:enhanced-path`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OdpPath {
    /// Filled (no `F` nofill command).
    pub fill: bool,
    /// Outlined (no `S` nostroke command).
    pub stroke: bool,
    /// Segments.
    pub segs: Vec<OdpSeg>,
}

/// An enhanced-path command with its points (`M` moveto, `L` lineto, `Q` quadratic and `C`
/// cubic curveto, `Z` closepath).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdpSeg {
    /// `M`.
    Move(i64, i64),
    /// `L`.
    Line(i64, i64),
    /// `Q`: control point, end point.
    Quad(i64, i64, i64, i64),
    /// `C`: two control points, end point.
    Cubic(i64, i64, i64, i64, i64, i64),
    /// `Z`.
    Close,
}

/// A table of a slide, in EMU.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OdpTable {
    /// Column widths (§19.616 `style:column-width`).
    pub columns: Vec<i64>,
    /// Rows.
    pub rows: Vec<OdpRow>,
    /// `table:template-name`: the look the cells take what they do not say from.
    pub template: Option<String>,
    /// Which parts of the look are used: first row, last row, first column, last column, rows
    /// and columns in turn (§19.735 `table:use-first-row-styles` …).
    pub parts: [bool; 6],
}

/// A table row (§9.1.3 `table:table-row`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OdpRow {
    /// Height (§19.632 `style:row-height`).
    pub height: i64,
    /// One cell per column, covered cells included.
    pub cells: Vec<OdpCell>,
}

/// A table cell (§9.1.4 `table:table-cell`, §9.1.5 `table:covered-table-cell`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OdpCell {
    /// Columns spanned (§19.680 `table:number-columns-spanned`), 1 when not merged.
    pub col_span: u32,
    /// Rows spanned (§19.682 `table:number-rows-spanned`).
    pub row_span: u32,
    /// Covered by a spanning cell.
    pub covered: bool,
    /// Background (§20.175 `fo:background-color`).
    pub fill: Paint,
    /// Borders left, right, top, bottom (§20.176 `fo:border-*`): `RRGGBB` and width in EMU;
    /// `None` = no border.
    pub borders: [Option<(String, i64)>; 4],
    /// Padding left, right, top, bottom in EMU (§20.218 `fo:padding-*`).
    pub padding: [Option<i64>; 4],
    /// `t`, `ctr`, `b` (§20.386 `style:vertical-align`).
    pub anchor: Option<String>,
    /// Text.
    pub paragraphs: Vec<OdpParagraph>,
}

/// A paragraph.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OdpParagraph {
    /// Formatted runs (`text:span`).
    pub runs: Vec<OdpRun>,
    /// `l`, `ctr`, `r`, `just`.
    pub align: Option<String>,
    /// List nesting level (0 = not in a list).
    pub level: u8,
    /// Inside a `text:list`.
    pub bullet: bool,
    /// The list level is numbered (§16.32 `text:list-level-style-number` of the list's
    /// `text:list-style`).
    pub numbered: bool,
    /// DrawingML scheme of the number (ECMA-376 Part 1, §20.1.10.61
    /// ST_TextAutonumberScheme); `None`: `arabicPeriod`.
    pub number_scheme: Option<String>,
    /// First number of the sequence (§19.874 `text:start-value`) when it is not 1.
    pub number_start: Option<i32>,
    /// Left margin of the text in EMU, that of the list level included (§20.207
    /// `fo:margin-left`; §20.435 `text:space-before` + §20.433 `text:min-label-width`).
    pub margin_left: Option<i64>,
    /// First-line indent in EMU from that margin, negative for hanging (§20.225
    /// `fo:text-indent` less the label width).
    pub indent: Option<i64>,
    /// Height of the lines (`fo:line-height`).
    pub line_spacing: Option<OdpSpacing>,
    /// `fo:margin-top`.
    pub space_before: Option<OdpSpacing>,
    /// `fo:margin-bottom`.
    pub space_after: Option<OdpSpacing>,
    /// Bullet (`text:bullet-char`) when the list style names one.
    pub bullet_char: Option<String>,
    /// Font of the bullet.
    pub bullet_font: Option<String>,
    /// Colour of the bullet, `RRGGBB`.
    pub bullet_color: Option<String>,
    /// Size of the bullet in percent of the text, when not 100.
    pub bullet_size: Option<i32>,
}

/// A height of lines or space between paragraphs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdpSpacing {
    /// 1/1000 % of the line.
    Percent(i32),
    /// 1/100 pt.
    Points(i32),
}

fn spacing(v: &str) -> Option<OdpSpacing> {
    let v = v.trim();
    #[allow(clippy::cast_possible_truncation)]
    if let Some(p) = v.strip_suffix('%') {
        let p = p.trim().parse::<f64>().ok()?;
        return (0.0..=1_000.0)
            .contains(&p)
            .then(|| OdpSpacing::Percent((p * 1000.0).round() as i32));
    }
    // Twips.
    let t = parse_length(v)?.0;
    (0..=31_680).contains(&t).then(|| OdpSpacing::Points(t * 5))
}

/// How the text of a shape and the shape fit each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdpAutofit {
    /// Neither changes.
    None,
    /// The text shrinks (§20.360 `style:shrink-to-fit`): the size of the characters and what
    /// comes off the line spacing in 1/1000 % as last worked out (`bo:`; ODF has neither).
    Shrink {
        /// Font scale.
        font_scale: Option<i32>,
        /// Line spacing reduction.
        line_reduction: Option<i32>,
    },
    /// The shape grows (§20.98 `draw:auto-grow-height`).
    Grow,
}

/// `style:num-prefix`, `style:num-format`, `style:num-suffix` (§19.506, §19.504, §19.507) of a
/// DrawingML numbering scheme (ECMA-376 Part 1, §20.1.10.61); digits for the scripts ODF has no
/// format for.
pub(crate) fn number_format(scheme: &str) -> (&'static str, &'static str, &'static str) {
    let format = ["alphaLc", "alphaUc", "romanLc", "romanUc"]
        .iter()
        .position(|p| scheme.starts_with(p))
        .map_or("1", |i| ["a", "A", "i", "I"][i]);
    if scheme.ends_with("ParenBoth") {
        ("(", format, ")")
    } else if scheme.ends_with("ParenR") {
        ("", format, ")")
    } else if scheme.ends_with("Plain") {
        ("", format, "")
    } else {
        ("", format, ".")
    }
}

/// The scheme of a number format (inverse of [`number_format`]); `None`: no number is shown.
fn number_scheme(prefix: &str, format: &str, suffix: &str) -> Option<String> {
    let kind = match format {
        "" => return None,
        "a" => "alphaLc",
        "A" => "alphaUc",
        "i" => "romanLc",
        "I" => "romanUc",
        _ => "arabic",
    };
    let around = match (prefix.trim(), suffix.trim()) {
        ("(", ")") => "ParenBoth",
        (_, ")") => "ParenR",
        ("", "") if kind == "arabic" => "Plain",
        _ => "Period",
    };
    Some(format!("{kind}{around}"))
}

/// A level of a list style (§16.33 `text:list-level-style-bullet`, §16.34
/// `text:list-level-style-number`).
#[derive(Debug, Clone, Default)]
struct ListLevel {
    /// Shows a bullet or number.
    mark: bool,
    /// Scheme of its number.
    scheme: Option<String>,
    start: Option<i32>,
    /// Margin of the text and position of the first line from it.
    indents: Option<(i64, i64)>,
    /// §20.431 `label-alignment`: a paragraph's own indents replace the level's.
    replaced: bool,
    /// Bullet and its font, colour and size.
    bullet: Option<String>,
    font: Option<String>,
    color: Option<String>,
    size: Option<i32>,
}

/// `text:start-value`, as DrawingML counts (ECMA-376 Part 1, §20.1.10.68: 1–32767).
fn start_value(e: &Element) -> Option<i32> {
    e.attr(TEXT, "start-value")?
        .trim()
        .parse()
        .ok()
        .filter(|n| (1..=32_767).contains(n))
}

fn read_list_level(l: &Element) -> ListLevel {
    let mut out = ListLevel::default();
    if l.name == "list-level-style-number" {
        let a = |n| l.attr(STYLE, n).unwrap_or_default();
        let read = (a("num-prefix"), a("num-format"), a("num-suffix"));
        out.scheme = l
            .attr(crate::ns::BO, "num-scheme")
            .filter(|s| number_format(s) == read)
            .map(str::to_owned)
            .or_else(|| number_scheme(read.0, read.1, read.2));
        out.mark = out.scheme.is_some();
        out.start = start_value(l);
    } else {
        out.mark = true;
        // §19.758 text:bullet-char, §19.762 text:bullet-relative-size, §17.7 text properties.
        // A character of a private area means nothing without its font, and some writers put
        // U+FFFD for one they cannot name.
        out.bullet = l
            .attr(TEXT, "bullet-char")
            .filter(|c| c.chars().count() == 1 && !c.starts_with(['\u{FFFD}', ' ', '\u{2022}']))
            .map(str::to_owned);
        let t = l.child(STYLE, "text-properties");
        let t = |ns, a| t.and_then(|t| t.attr(ns, a));
        out.font = t(FO, "font-family")
            .filter(|_| out.bullet.is_some())
            .map(|f| f.trim_matches(['\'', '"']).to_owned());
        out.color = t(FO, "color").and_then(hex);
        out.size = l
            .attr(TEXT, "bullet-relative-size")
            .or_else(|| t(FO, "font-size"))
            .and_then(|v| v.trim().strip_suffix('%')?.trim().parse::<f64>().ok())
            .filter(|v| (25.0..=400.0).contains(v))
            .map(|v| v.round() as i32)
            .filter(|v| *v != 100);
    }
    // Indents our writer chose for a deck that names none stay unsaid.
    if let Some(p) = l
        .child(STYLE, "list-level-properties")
        .filter(|p| p.attr(crate::ns::BO, "default-indents") != Some("true"))
    {
        if p.attr(TEXT, "list-level-position-and-space-mode") == Some("label-alignment") {
            // §17.20 style:list-level-label-alignment.
            out.replaced = true;
            out.indents = p.child(STYLE, "list-level-label-alignment").map(|a| {
                let v = |n| emu(a.attr(FO, n)).unwrap_or(0);
                (v("margin-left"), v("text-indent"))
            });
        } else {
            let space = emu(p.attr(TEXT, "space-before"));
            let label = emu(p.attr(TEXT, "min-label-width"));
            out.indents = (space.is_some() || label.is_some()).then(|| {
                let label = label.unwrap_or(0).max(0);
                (space.unwrap_or(0) + label, -label)
            });
        }
    }
    out
}

/// Where the paragraphs of a list are.
#[derive(Clone, Copy, Default)]
struct ListPlace<'a> {
    /// Nesting level; 0: in no list.
    level: u8,
    /// Name of the list style.
    style: Option<&'a str>,
    /// Whether the next paragraph carries the item's mark: the first one of a `text:list-item`
    /// (§5.3.4), none of a `text:list-header` (§5.3.3).
    mark: bool,
    /// `text:start-value` of this or an earlier item of the list (§19.874.3).
    start: Option<i32>,
}

/// A run of text with its formatting.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OdpRun {
    /// Text of the run.
    pub text: String,
    /// Bold (`fo:font-weight`).
    pub bold: bool,
    /// Italic (`fo:font-style`).
    pub italic: bool,
    /// Underlined (`style:text-underline-style`).
    pub underline: bool,
    /// Hundredths of a point.
    pub size: Option<u32>,
    /// `RRGGBB`.
    pub color: Option<String>,
    /// Font family (`fo:font-family` / `style:font-name`).
    pub font: Option<String>,
    /// Address of the hyperlink around the run (§6.1.8 `text:a`, `xlink:href`).
    pub link: Option<String>,
    /// Raised (positive) or lowered in percent (`style:text-position`); 0: neither.
    pub position: i32,
    /// Shadow of the letters (`fo:text-shadow`): right, down and blur in EMU, colour.
    pub shadow: Option<(i64, i64, i64, String)>,
    /// The run stands for this; `text` is what it shows.
    pub field: Option<OdpField>,
    /// `single` or `double` line through the text (`style:text-line-through-style`, `-type`).
    pub strike: Option<String>,
    /// Colour behind the text (`fo:background-color`), `RRGGBB`.
    pub highlight: Option<String>,
    /// `small` (`fo:font-variant`) or `all` (`fo:text-transform`) capitals.
    pub caps: Option<String>,
    /// Space between the characters in hundredths of a point (`fo:letter-spacing`).
    pub spacing: i32,
    /// The run is an equation, `text` its linear form: Office Math in `bo:omml`, which other
    /// programs pass over.
    pub omml: Option<String>,
}

/// Fields of a slide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdpField {
    /// `text:page-number` (§7.3.3).
    PageNumber,
    /// `text:date` (§7.3.2) that is not fixed, or `presentation:date-time` (§10.9.3.5).
    Date,
    /// `presentation:footer` (§10.9.3.3).
    Footer,
}

/// Properties collected from one style (and its parents).
#[derive(Debug, Clone, Default)]
struct Props {
    fill: Paint,
    /// Gradient of a `draw:fill="gradient"` (then `fill` is its start colour).
    gradient: Option<OdpGradient>,
    /// Hatch of a `draw:fill="hatch"` (then `fill` is its background or line colour).
    hatch: Option<OdpHatch>,
    stroke: Paint,
    stroke_width: Option<i64>,
    /// `Some(None)`: a solid stroke set over a dashed parent.
    #[allow(clippy::option_option)]
    dash: Option<Option<OdpDash>>,
    marker_start: Option<OdpMarker>,
    marker_end: Option<OdpMarker>,
    /// Transition of a drawing-page style.
    transition: Option<OdpTransition>,
    /// `presentation:visibility` of a drawing-page style.
    page_hidden: Option<bool>,
    /// Address of the `text:a` around the text (no style property; inherited like one).
    link: Option<String>,
    /// `Some(None)`: `draw:shadow="hidden"` over a parent's shadow.
    #[allow(clippy::option_option)]
    shadow: Option<Option<OdpShadow>>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    size: Option<u32>,
    color: Option<String>,
    font: Option<String>,
    /// Line through the text, colour behind it and capitals; empty: explicitly none.
    strike: Option<String>,
    highlight: Option<String>,
    caps: Option<String>,
    letter_spacing: Option<i32>,
    columns: Option<(u32, i64)>,
    align: Option<String>,
    anchor: Option<String>,
    margin_left: Option<i64>,
    indent: Option<i64>,
    /// `style:shrink-to-fit` with the scale and reduction of [`OdpAutofit::Shrink`].
    shrink: Option<(bool, Option<i32>, Option<i32>)>,
    /// `draw:auto-grow-height`.
    grow: Option<bool>,
    /// `draw:opacity` in 1/1000 %.
    opacity: Option<i32>,
    /// Address of the picture of a `draw:fill="bitmap"` and whether it is repeated.
    picture: Option<(String, bool)>,
    no_wrap: Option<bool>,
    clip: Option<String>,
    position: Option<i32>,
    #[allow(clippy::option_option)] // unset (inherit) / no shadow / a shadow
    text_shadow: Option<Option<(i64, i64, i64, String)>>,
    line_spacing: Option<OdpSpacing>,
    space_before: Option<OdpSpacing>,
    space_after: Option<OdpSpacing>,
    /// `presentation:background-objects-visible` of a drawing-page style.
    master_shapes: Option<bool>,
    /// `presentation:display-date-time`, `-footer`, `-page-number` of a drawing-page style.
    feet: [Option<bool>; 3],
    /// Cell borders left, right, top, bottom: `Some(None)` = explicitly none.
    #[allow(clippy::option_option)] // unset (inherit) / no border / a border
    borders: [Option<Option<(String, i64)>>; 4],
    /// Cell padding left, right, top, bottom.
    padding: [Option<i64>; 4],
}

/// §20.176 border value (`0.75pt solid #000000`): colour and width; `none` → `None`.
fn border(v: &str) -> Option<(String, i64)> {
    let mut width = 9525;
    let mut color = "000000".to_owned();
    for tok in v.split_whitespace() {
        match tok {
            "none" | "hidden" => return None,
            "thin" => width = 6350,
            "medium" => width = 12_700,
            "thick" => width = 25_400,
            _ => {
                if let Some(c) = hex(tok) {
                    color = c;
                } else if let Some(w) = emu(Some(tok)) {
                    width = w;
                }
            }
        }
    }
    Some((color, width))
}

/// Borders and padding of a properties element (`fo:border`, `fo:border-left`, …).
fn edges(e: &Element, p: &mut Props) {
    for (i, side) in ["left", "right", "top", "bottom"].iter().enumerate() {
        if let Some(v) = e
            .attr(FO, &format!("border-{side}"))
            .or_else(|| e.attr(FO, "border"))
        {
            p.borders[i] = Some(border(v));
        }
        if let Some(v) = emu(e
            .attr(FO, &format!("padding-{side}"))
            .or_else(|| e.attr(FO, "padding")))
        {
            p.padding[i] = Some(v);
        }
    }
}

impl Props {
    /// `self` with unset fields taken from `base`.
    fn over(&self, base: &Props) -> Props {
        Props {
            fill: if self.fill == Paint::Inherit {
                base.fill.clone()
            } else {
                self.fill.clone()
            },
            gradient: if self.fill == Paint::Inherit {
                base.gradient.clone()
            } else {
                self.gradient.clone()
            },
            hatch: if self.fill == Paint::Inherit {
                base.hatch.clone()
            } else {
                self.hatch.clone()
            },
            stroke: if self.stroke == Paint::Inherit {
                base.stroke.clone()
            } else {
                self.stroke.clone()
            },
            stroke_width: self.stroke_width.or(base.stroke_width),
            dash: self.dash.clone().or_else(|| base.dash.clone()),
            marker_start: self
                .marker_start
                .clone()
                .or_else(|| base.marker_start.clone()),
            marker_end: self.marker_end.clone().or_else(|| base.marker_end.clone()),
            shadow: self.shadow.clone().or_else(|| base.shadow.clone()),
            transition: self.transition.clone().or_else(|| base.transition.clone()),
            page_hidden: self.page_hidden.or(base.page_hidden),
            link: self.link.clone().or_else(|| base.link.clone()),
            bold: self.bold.or(base.bold),
            italic: self.italic.or(base.italic),
            underline: self.underline.or(base.underline),
            size: self.size.or(base.size),
            color: self.color.clone().or_else(|| base.color.clone()),
            font: self.font.clone().or_else(|| base.font.clone()),
            strike: self.strike.clone().or_else(|| base.strike.clone()),
            highlight: self.highlight.clone().or_else(|| base.highlight.clone()),
            caps: self.caps.clone().or_else(|| base.caps.clone()),
            letter_spacing: self.letter_spacing.or(base.letter_spacing),
            columns: self.columns.or(base.columns),
            align: self.align.clone().or_else(|| base.align.clone()),
            anchor: self.anchor.clone().or_else(|| base.anchor.clone()),
            margin_left: self.margin_left.or(base.margin_left),
            indent: self.indent.or(base.indent),
            shrink: self.shrink.or(base.shrink),
            grow: self.grow.or(base.grow),
            opacity: self.opacity.or(base.opacity),
            picture: if self.fill == Paint::Inherit {
                base.picture.clone()
            } else {
                self.picture.clone()
            },
            no_wrap: self.no_wrap.or(base.no_wrap),
            clip: self.clip.clone().or_else(|| base.clip.clone()),
            position: self.position.or(base.position),
            text_shadow: self
                .text_shadow
                .clone()
                .or_else(|| base.text_shadow.clone()),
            line_spacing: self.line_spacing.or(base.line_spacing),
            space_before: self.space_before.or(base.space_before),
            space_after: self.space_after.or(base.space_after),
            master_shapes: self.master_shapes.or(base.master_shapes),
            feet: std::array::from_fn(|i| self.feet[i].or(base.feet[i])),
            borders: std::array::from_fn(|i| {
                self.borders[i].clone().or_else(|| base.borders[i].clone())
            }),
            padding: std::array::from_fn(|i| self.padding[i].or(base.padding[i])),
        }
    }
}

/// Named styles: name → (own properties, parent).
#[derive(Default)]
struct Styles {
    map: HashMap<String, (Props, Option<String>)>,
    fonts: HashMap<String, String>,
    /// List style name → levels 1–10 (§16.32 `text:list-style`).
    lists: HashMap<String, [Option<ListLevel>; 10]>,
    /// Column / row style name → width / height (§17.16, §17.17).
    extents: HashMap<String, i64>,
    /// Gradient name → gradient (§16.40 `draw:gradient`).
    gradients: HashMap<String, OdpGradient>,
    /// Hatch name → hatch (§16.39 `draw:hatch`, without its background).
    hatches: HashMap<String, OdpHatch>,
    /// Dash name → dash (§16.38 `draw:stroke-dash`).
    /// Whether it has lengths of its own rather than parts of the line's width.
    dashes: HashMap<String, (OdpDash, bool)>,
    /// Fill image name → address of the picture (§16.42 `draw:fill-image`).
    images: HashMap<String, String>,
    /// Marker name → (kind, length / width), §16.37 `draw:marker`.
    markers: HashMap<String, (String, f64)>,
}

/// A `draw:stroke-dash` (§16.38); absolute lengths count a point as one line width.
fn read_dash(d: &Element) -> OdpDash {
    let len = |a: &str| {
        d.attr(DRAW, a).map_or(100, |v| {
            let v = v.trim();
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            if let Some(p) = v.strip_suffix('%') {
                p.trim()
                    .parse::<f64>()
                    .map_or(100, |p| p.max(0.0).round() as u32)
            } else {
                emu(Some(v)).map_or(100, |e| (e.max(0) * 100 / 12_700) as u32)
            }
        })
    };
    let count = |a: &str| {
        d.attr(DRAW, a)
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0)
    };
    OdpDash {
        style: d.attr(DRAW, "style").unwrap_or("rect").to_owned(),
        dots1: count("dots1"),
        dots1_length: len("dots1-length"),
        dots2: count("dots2"),
        dots2_length: len("dots2-length"),
        distance: len("distance"),
        foreign: !d
            .attr(DRAW, "name")
            .and_then(|n| n.strip_prefix("Dash_"))
            .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())),
    }
}

/// A `draw:marker` (§16.37): its shape from the name this writer gives (`BO_<kind>_…`) or
/// `foreign` of another producer, and its length / width from `svg:viewBox`.
fn read_marker(m: &Element) -> (String, f64) {
    let name = m.attr(DRAW, "name").unwrap_or_default();
    let own = name.strip_prefix("BO_").and_then(|r| r.split('_').next());
    let kind = own.unwrap_or("foreign").to_owned();
    let aspect = m
        .attr(SVG, "viewBox")
        .map(|v| {
            v.split([' ', ','])
                .filter_map(|t| t.parse::<f64>().ok())
                .collect::<Vec<_>>()
        })
        .filter(|v| v.len() == 4 && v[2] > 0.0)
        .map_or(1.0, |v| v[3] / v[2]);
    (kind, aspect)
}

/// §20.98 `draw:angle` in tenths of a degree: a unit (`deg`, `grad`, `rad`) as given, a bare
/// number in tenths of a degree as ODF 1.2 producers write it.
fn angle_tenths(v: &str) -> i32 {
    let v = v.trim();
    let num = |s: &str| s.trim().parse::<f64>().ok();
    let deg = if let Some(d) = v.strip_suffix("deg").and_then(num) {
        d
    } else if let Some(g) = v.strip_suffix("grad").and_then(num) {
        g * 0.9
    } else if let Some(r) = v.strip_suffix("rad").and_then(num) {
        r.to_degrees()
    } else {
        num(v).unwrap_or(0.0) / 10.0
    };
    #[allow(clippy::cast_possible_truncation)]
    {
        ((deg * 10.0).round() as i32).rem_euclid(3600)
    }
}

/// A `draw:hatch` element (§16.39).
fn read_hatch(h: &Element) -> OdpHatch {
    OdpHatch {
        style: h.attr(DRAW, "style").unwrap_or("single").to_owned(),
        color: h
            .attr(DRAW, "color")
            .and_then(hex)
            .unwrap_or_else(|| "000000".into()),
        distance: emu(h.attr(DRAW, "distance")).unwrap_or(0).max(0),
        rotation: h.attr(DRAW, "rotation").map_or(0, angle_tenths),
        background: None,
    }
}

/// A `draw:gradient` element (§16.40).
fn read_gradient(g: &Element) -> OdpGradient {
    let pct = |a: &str| {
        g.attr(DRAW, a)
            .and_then(|v| v.trim().trim_end_matches('%').parse::<f64>().ok())
            .map_or(50, |v| {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                {
                    v.clamp(0.0, 100.0).round() as u8
                }
            })
    };
    OdpGradient {
        style: g.attr(DRAW, "style").unwrap_or("linear").to_owned(),
        angle: g.attr(DRAW, "angle").map_or(0, angle_tenths),
        start: g
            .attr(DRAW, "start-color")
            .and_then(hex)
            .unwrap_or_else(|| "000000".into()),
        end: g
            .attr(DRAW, "end-color")
            .and_then(hex)
            .unwrap_or_else(|| "FFFFFF".into()),
        center: (pct("cx"), pct("cy")),
    }
}

fn hex(c: &str) -> Option<String> {
    let h = c.trim().strip_prefix('#')?;
    (h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| h.to_ascii_uppercase())
}

/// EMU of an ODF length.
fn emu(s: Option<&str>) -> Option<i64> {
    parse_length(s?).map(|t| i64::from(t.0) * 635)
}

impl Styles {
    fn collect(&mut self, root: &Element) {
        for container in root.elements() {
            if container.is(OFFICE, "font-face-decls") {
                for f in container.children_named(STYLE, "font-face") {
                    if let (Some(n), Some(fam)) =
                        (f.attr(STYLE, "name"), f.attr(SVG, "font-family"))
                    {
                        self.fonts
                            .insert(n.to_owned(), fam.trim_matches(['\'', '"']).to_owned());
                    }
                }
            }
            if !(container.is(OFFICE, "styles") || container.is(OFFICE, "automatic-styles")) {
                continue;
            }
            for d in container.children_named(DRAW, "stroke-dash") {
                if let Some(name) = d.attr(DRAW, "name") {
                    let own = ["dots1-length", "dots2-length", "distance"]
                        .iter()
                        .filter_map(|a| d.attr(DRAW, a))
                        .any(|v| {
                            !v.trim().ends_with('%') && parse_length(v).is_some_and(|l| l.0 > 0)
                        });
                    self.dashes.insert(name.to_owned(), (read_dash(d), own));
                }
            }
            for m in container.children_named(DRAW, "marker") {
                if let Some(name) = m.attr(DRAW, "name") {
                    self.markers.insert(name.to_owned(), read_marker(m));
                }
            }
            for i in container.children_named(DRAW, "fill-image") {
                if let (Some(name), Some(href)) = (i.attr(DRAW, "name"), i.attr(XLINK, "href")) {
                    self.images.insert(name.to_owned(), href.to_owned());
                }
            }
            for h in container.children_named(DRAW, "hatch") {
                if let Some(name) = h.attr(DRAW, "name") {
                    self.hatches.insert(name.to_owned(), read_hatch(h));
                }
            }
            for g in container.children_named(DRAW, "gradient") {
                if let Some(name) = g.attr(DRAW, "name") {
                    self.gradients.insert(name.to_owned(), read_gradient(g));
                }
            }
            for ls in container.children_named(TEXT, "list-style") {
                let Some(name) = ls.attr(STYLE, "name") else {
                    continue;
                };
                let mut levels: [Option<ListLevel>; 10] = Default::default();
                for l in ls.elements().filter(|l| {
                    l.is(TEXT, "list-level-style-number") || l.is(TEXT, "list-level-style-bullet")
                }) {
                    if let Some(n) = l
                        .attr(TEXT, "level")
                        .and_then(|v| v.parse::<usize>().ok())
                        .filter(|n| (1..=10).contains(n))
                    {
                        levels[n - 1] = Some(read_list_level(l));
                    }
                }
                self.lists.insert(name.to_owned(), levels);
            }
            for st in container.children_named(STYLE, "style") {
                let Some(name) = st.attr(STYLE, "name") else {
                    continue;
                };
                let parent = st.attr(STYLE, "parent-style-name").map(str::to_owned);
                if let Some(v) = st
                    .child(STYLE, "table-column-properties")
                    .and_then(|c| emu(c.attr(STYLE, "column-width")))
                    .or_else(|| {
                        st.child(STYLE, "table-row-properties").and_then(|r| {
                            emu(r.attr(STYLE, "row-height"))
                                .or_else(|| emu(r.attr(STYLE, "min-row-height")))
                        })
                    })
                {
                    self.extents.insert(name.to_owned(), v);
                }
                self.map.insert(name.to_owned(), (self.props(st), parent));
            }
        }
    }

    fn props(&self, st: &Element) -> Props {
        let mut p = Props::default();
        for e in st.elements() {
            if e.is(STYLE, "table-cell-properties") {
                // §17.18 cell background, borders, padding and vertical alignment.
                match e.attr(FO, "background-color") {
                    Some("transparent") => p.fill = Paint::None,
                    Some(c) => {
                        if let Some(c) = hex(c) {
                            p.fill = Paint::Solid(c);
                        }
                    }
                    None => {}
                }
                edges(e, &mut p);
                p.anchor = e.attr(STYLE, "vertical-align").and_then(|a| match a {
                    "middle" => Some("ctr".to_owned()),
                    "bottom" => Some("b".to_owned()),
                    "top" => Some("t".to_owned()),
                    _ => None,
                });
            }
            if e.is(STYLE, "graphic-properties") || e.is(STYLE, "drawing-page-properties") {
                p.fill = match e.attr(DRAW, "fill") {
                    Some("none") => Paint::None,
                    Some("gradient") => {
                        p.gradient = e
                            .attr(DRAW, "fill-gradient-name")
                            .and_then(|n| self.gradients.get(n))
                            .cloned();
                        p.gradient
                            .as_ref()
                            .map_or(Paint::Inherit, |g| Paint::Solid(g.start.clone()))
                    }
                    Some("hatch") => {
                        let solid = e.attr(DRAW, "fill-hatch-solid") == Some("true");
                        let bg = e.attr(DRAW, "fill-color").and_then(hex);
                        p.hatch = e
                            .attr(DRAW, "fill-hatch-name")
                            .and_then(|n| self.hatches.get(n))
                            .map(|h| OdpHatch {
                                background: if solid { bg.clone() } else { None },
                                ..h.clone()
                            });
                        p.hatch.as_ref().map_or(Paint::Inherit, |h| {
                            Paint::Solid(h.background.clone().unwrap_or_else(|| h.color.clone()))
                        })
                    }
                    Some("bitmap") => {
                        p.picture = e
                            .attr(DRAW, "fill-image-name")
                            .and_then(|n| self.images.get(n))
                            .map(|h| (h.clone(), e.attr(STYLE, "repeat") == Some("repeat")));
                        if p.picture.is_some() {
                            Paint::None
                        } else {
                            Paint::Inherit
                        }
                    }
                    Some(v) if v != "solid" => Paint::Inherit,
                    // `solid`, or a fill colour without `draw:fill`.
                    _ => e
                        .attr(DRAW, "fill-color")
                        .and_then(hex)
                        .map_or(Paint::Inherit, Paint::Solid),
                };
                p.opacity = e
                    .attr(DRAW, "opacity")
                    .and_then(|v| v.trim().strip_suffix('%')?.trim().parse::<f64>().ok())
                    .map(|v| (v.clamp(0.0, 100.0) * 1000.0).round() as i32);
                p.no_wrap = e.attr(FO, "wrap-option").map(|v| v == "no-wrap");
                p.columns = e.child(STYLE, "columns").and_then(|c| {
                    let n = c.attr(FO, "column-count")?.trim().parse::<u32>().ok()?;
                    let gap = emu(c.attr(FO, "column-gap")).unwrap_or(0);
                    Some((n.clamp(1, 16), gap.max(0)))
                });
                p.clip = e.attr(FO, "clip").map(str::to_owned);
                p.stroke = match e.attr(DRAW, "stroke") {
                    Some("none") => Paint::None,
                    Some(_) | None => e
                        .attr(SVG, "stroke-color")
                        .and_then(hex)
                        .map_or(Paint::Inherit, Paint::Solid),
                };
                if e.attr(DRAW, "stroke") == Some("solid") && p.stroke == Paint::Inherit {
                    p.stroke = Paint::Solid("000000".into());
                }
                p.stroke_width = emu(e.attr(SVG, "stroke-width"));
                p.dash = match e.attr(DRAW, "stroke") {
                    Some("dash") => Some(e.attr(DRAW, "stroke-dash").and_then(|n| {
                        let (dash, lengths) = self.dashes.get(n)?;
                        Some(match (lengths, p.stroke_width) {
                            (true, Some(w)) if w > 0 => {
                                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                                let part =
                                    |v: u32| (i64::from(v) * 12_700 / w).clamp(0, 1_000_000) as u32;
                                OdpDash {
                                    dots1_length: part(dash.dots1_length),
                                    dots2_length: part(dash.dots2_length),
                                    distance: part(dash.distance),
                                    ..dash.clone()
                                }
                            }
                            _ => dash.clone(),
                        })
                    })),
                    Some(_) => Some(None),
                    None => None,
                };
                // §20.120 / §20.118 markers with their widths (§20.121 / §20.119).
                let marker = |name: &str, width: &str| {
                    let (kind, aspect) = self.markers.get(e.attr(DRAW, name)?)?;
                    // Without a width three times the line's.
                    let w = emu(e.attr(DRAW, width))
                        .unwrap_or_else(|| p.stroke_width.map_or(76_200, |w| w * 3));
                    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
                    let length = (w as f64 * aspect).round() as i64;
                    Some(OdpMarker {
                        kind: kind.clone(),
                        width: w,
                        length,
                    })
                };
                p.shadow = match e.attr(DRAW, "shadow") {
                    Some("visible") => Some(Some(OdpShadow {
                        dx: emu(e.attr(DRAW, "shadow-offset-x")).unwrap_or(25_400),
                        dy: emu(e.attr(DRAW, "shadow-offset-y")).unwrap_or(25_400),
                        color: e
                            .attr(DRAW, "shadow-color")
                            .and_then(hex)
                            .unwrap_or_else(|| "808080".into()),
                        opacity: e
                            .attr(DRAW, "shadow-opacity")
                            .and_then(|v| v.trim().trim_end_matches('%').parse::<f64>().ok())
                            .map_or(100, |v| {
                                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                                {
                                    v.clamp(0.0, 100.0).round() as u8
                                }
                            }),
                    })),
                    Some(_) => Some(None),
                    None => None,
                };
                if e.is(STYLE, "drawing-page-properties") {
                    p.page_hidden = e.attr(PRESENTATION, "visibility").map(|v| v == "hidden");
                    let yes = |a: &str| e.attr(PRESENTATION, a).map(|v| v == "true");
                    p.master_shapes = yes("background-objects-visible");
                    p.feet = [
                        yes("display-date-time"),
                        yes("display-footer"),
                        yes("display-page-number"),
                    ];
                    let smil = |a: &str| e.attr(crate::ns::SMIL, a);
                    let advance = (e.attr(PRESENTATION, "transition-type") == Some("automatic"))
                        .then(|| e.attr(PRESENTATION, "duration").and_then(duration_ms))
                        .flatten();
                    let own = |a: &str| e.attr(crate::ns::BO, a);
                    let original =
                        own("transition").map(|effect| crate::odp_shapes::OdpOriginalTransition {
                            effect: effect.to_owned(),
                            attrs: own("transition-attributes")
                                .unwrap_or_default()
                                .split_whitespace()
                                .filter_map(|kv| kv.split_once('='))
                                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                                .collect(),
                            dur_ms: own("transition-duration").and_then(duration_ms),
                        });
                    // §20.239 presentation:transition-style of effects without a SMIL type.
                    let styled = match e.attr(PRESENTATION, "transition-style") {
                        _ if smil("type").is_some() => None,
                        Some("random") => Some(("random", "random")),
                        Some("dissolve") => Some(("dissolve", "default")),
                        Some("vertical-lines") => Some(("randomBarWipe", "vertical")),
                        Some("horizontal-lines") => Some(("randomBarWipe", "horizontal")),
                        Some("vertical-checkerboard") => Some(("checkerBoardWipe", "down")),
                        Some("horizontal-checkerboard") => Some(("checkerBoardWipe", "across")),
                        _ => None,
                    };
                    let smil = |a: &str| match (a, styled) {
                        ("type", Some((t, _))) => Some(t),
                        ("subtype", Some((_, s))) => Some(s),
                        _ => smil(a),
                    };
                    if smil("type").is_some() || advance.is_some() || original.is_some() {
                        p.transition = Some(OdpTransition {
                            smil_type: smil("type").unwrap_or_default().to_owned(),
                            subtype: smil("subtype").unwrap_or_default().to_owned(),
                            reverse: smil("direction") == Some("reverse"),
                            fade_color: smil("fadeColor").and_then(hex),
                            speed: e.attr(PRESENTATION, "transition-speed").map(str::to_owned),
                            advance_after_ms: advance,
                            original,
                        });
                    }
                }
                p.marker_start = marker("marker-start", "marker-start-width");
                p.marker_end = marker("marker-end", "marker-end-width");
                let own = |a: &str| {
                    let v = e.attr(crate::ns::BO, a)?.trim().parse::<i32>().ok()?;
                    (0..=100_000).contains(&v).then_some(v)
                };
                p.shrink = e.attr(STYLE, "shrink-to-fit").map(|v| {
                    let on = v == "true";
                    (
                        on,
                        own("font-scale").filter(|_| on),
                        own("line-space-reduction").filter(|_| on),
                    )
                });
                p.grow = e.attr(DRAW, "auto-grow-height").map(|v| v == "true");
                p.anchor = e.attr(DRAW, "textarea-vertical-align").map(|a| {
                    match a {
                        "middle" => "ctr",
                        "bottom" => "b",
                        _ => "t",
                    }
                    .to_owned()
                });
            }
            if e.is(STYLE, "text-properties") {
                p.bold = e
                    .attr(FO, "font-weight")
                    .map(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600));
                p.italic = e
                    .attr(FO, "font-style")
                    .map(|s| s == "italic" || s == "oblique");
                p.underline = e.attr(STYLE, "text-underline-style").map(|u| u != "none");
                p.size = e
                    .attr(FO, "font-size")
                    .and_then(parse_length)
                    .and_then(|t| u32::try_from(t.0).ok())
                    // ECMA-376 Part 1, §20.1.10.72 ST_TextFontSize: at most 4000 pt.
                    .map(|tw| tw.min(80_000) * 5);
                p.color = e.attr(FO, "color").and_then(hex);
                p.strike = match e.attr(STYLE, "text-line-through-style") {
                    Some("none") => Some(String::new()),
                    Some(_) => Some(
                        match e.attr(STYLE, "text-line-through-type") {
                            Some("none") => "",
                            Some("double") => "double",
                            _ => "single",
                        }
                        .into(),
                    ),
                    None => None,
                };
                p.highlight = e
                    .attr(FO, "background-color")
                    .map(|c| hex(c).unwrap_or_default());
                p.caps = match (e.attr(FO, "text-transform"), e.attr(FO, "font-variant")) {
                    (Some("uppercase"), _) => Some("all".into()),
                    (_, Some("small-caps")) => Some("small".into()),
                    (None, None) => None,
                    _ => Some(String::new()),
                };
                p.letter_spacing = e.attr(FO, "letter-spacing").and_then(|v| {
                    if v == "normal" {
                        return Some(0);
                    }
                    // A point is 12 700 EMU.
                    i32::try_from(emu(Some(v))? / 127).ok()
                });
                p.text_shadow = e.attr(FO, "text-shadow").map(text_shadow);
                // §20.384 text-position: how far, then the size of the characters.
                p.position = e.attr(STYLE, "text-position").and_then(|v| {
                    Some(match v.split_whitespace().next()? {
                        "super" => 30,
                        "sub" => -25,
                        v => v
                            .strip_suffix('%')?
                            .parse::<f64>()
                            .ok()?
                            .clamp(-100.0, 100.0)
                            .round() as i32,
                    })
                });
                p.font = e
                    .attr(STYLE, "font-name")
                    .and_then(|n| self.fonts.get(n).cloned())
                    .or_else(|| {
                        e.attr(FO, "font-family")
                            .map(|f| f.trim_matches(['\'', '"']).to_owned())
                    });
            }
            if e.is(STYLE, "paragraph-properties") || e.is(STYLE, "graphic-properties") {
                // Cell styles of other producers put borders and padding here.
                let mut q = Props::default();
                edges(e, &mut q);
                for i in 0..4 {
                    p.borders[i] = q.borders[i].clone().or_else(|| p.borders[i].clone());
                    p.padding[i] = q.padding[i].or(p.padding[i]);
                }
            }
            if e.is(STYLE, "paragraph-properties") {
                p.margin_left = emu(e.attr(FO, "margin-left"));
                p.indent = emu(e.attr(FO, "text-indent"));
                let gap = |a: &str| e.attr(FO, a).and_then(spacing);
                p.line_spacing = gap("line-height");
                // A margin in percent is one of the parent style's.
                let margin = |a: &str| gap(a).filter(|g| matches!(g, OdpSpacing::Points(_)));
                p.space_before = margin("margin-top");
                p.space_after = margin("margin-bottom");
                p.align = e.attr(FO, "text-align").map(|a| {
                    match a {
                        "center" => "ctr",
                        "end" | "right" => "r",
                        "justify" => "just",
                        _ => "l",
                    }
                    .to_owned()
                });
            }
        }
        p
    }

    /// Resolved properties of a style name (parents applied).
    fn resolve(&self, name: Option<&str>) -> Props {
        let mut out = Props::default();
        let mut cur = name.map(str::to_owned);
        for _ in 0..MAX_STYLE_DEPTH {
            let Some(n) = cur else { break };
            let Some((p, parent)) = self.map.get(&n) else {
                break;
            };
            out = out.over(p);
            cur = parent.clone();
        }
        out
    }
}

/// The preset and its adjust values that the writer put beside the outline.
fn own_preset(geo: &Element) -> Option<(String, Vec<(String, i64)>)> {
    let word = |s: &str| {
        (1..40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    };
    let name = geo.attr(BO, "preset").filter(|n| word(n))?;
    if matches!(name, "table" | "chart" | "line") {
        return None;
    }
    let adjust = geo.attr(BO, "adjust").unwrap_or_default();
    let adjust = adjust
        .split_ascii_whitespace()
        .filter_map(|p| {
            let (n, v) = p.split_once('=')?;
            word(n).then_some((n.to_owned(), v.parse().ok()?))
        })
        .collect();
    Some((name.to_owned(), adjust))
}

/// DrawingML preset for an enhanced-geometry `draw:type` (ODF §19.145).
fn preset_of(kind: &str) -> &'static str {
    // The types the writers use first, so a written shape reads back as itself.
    if let Some((p, _)) = crate::odt_write::PRESETS.iter().find(|(_, o)| *o == kind) {
        return p;
    }
    match kind {
        "ellipse" | "circle" => "ellipse",
        "round-rectangle" | "round-square" => "roundRect",
        "diamond" | "flowchart-decision" => "diamond",
        "isosceles-triangle" => "triangle",
        "right-triangle" => "rtTriangle",
        "parallelogram" | "flowchart-data" => "parallelogram",
        "trapezoid" => "trapezoid",
        "hexagon" => "hexagon",
        "octagon" => "octagon",
        "pentagon" => "pentagon",
        "star4" => "star4",
        "star5" => "star5",
        "star8" => "star8",
        "star24" => "star24",
        "right-arrow" => "rightArrow",
        "left-arrow" => "leftArrow",
        "up-arrow" => "upArrow",
        "down-arrow" => "downArrow",
        "left-right-arrow" => "leftRightArrow",
        "up-down-arrow" => "upDownArrow",
        "heart" => "heart",
        "smiley" => "smileyFace",
        "moon" => "moon",
        "sun" => "sun",
        "cloud" => "cloud",
        "can" | "flowchart-magnetic-disk" => "can",
        "cube" => "cube",
        "cross" => "plus",
        "block-arc" => "blockArc",
        "flowchart-terminator" => "flowChartTerminator",
        "flowchart-alternate-process" => "flowChartAlternateProcess",
        "chevron" => "chevron",
        "lightning" => "lightningBolt",
        _ => "rect",
    }
}

/// `draw:transform` "rotate (a) translate (x y)" (§19.229): rotation in
/// radians (counter-clockwise) and translation of the shape's origin.
pub(crate) fn transform(t: &str) -> (f64, Option<(i64, i64)>) {
    let mut angle = 0.0;
    let mut tr = None;
    let mut rest = t;
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim();
        let Some(close) = rest[open..].find(')') else {
            break;
        };
        let args: Vec<&str> = rest[open + 1..open + close]
            .split([' ', ','])
            .filter(|s| !s.is_empty())
            .collect();
        match name {
            "rotate" => {
                angle += args
                    .first()
                    .and_then(|a| a.parse::<f64>().ok())
                    .unwrap_or(0.0);
            }
            "translate" => {
                tr = match (emu(args.first().copied()), emu(args.get(1).copied())) {
                    (Some(x), Some(y)) => Some((x, y)),
                    _ => tr,
                };
            }
            _ => {}
        }
        rest = &rest[open + close + 1..];
    }
    (angle, tr)
}

/// The steps of `draw:transform` in turn on a point of a shape at the origin: the angle it is
/// turned by, and where the point comes to when something moves it.
#[allow(clippy::cast_precision_loss)]
fn turned(t: &str, point: (f64, f64)) -> (f64, Option<(f64, f64)>) {
    let mut at = point;
    let mut moved = false;
    let mut angle = 0.0;
    for step in t.split_inclusive(')') {
        let (a, tr) = transform(step);
        if let Some((x, y)) = tr {
            at = (at.0 + x as f64, at.1 + y as f64);
            moved = true;
        }
        let (s, c) = f64::sin_cos(a);
        at = (at.0 * c + at.1 * s, at.1 * c - at.0 * s);
        angle += a;
    }
    (angle, moved.then_some(at))
}

/// Most table cells of a deck made by repeating one, a long text counted as several.
const MAX_REPEATED: usize = 500_000;

struct Ctx<'a> {
    /// What is left of [`MAX_REPEATED`].
    repeats: std::cell::Cell<usize>,
    styles: &'a Styles,
    pkg: &'a OdfPackage,
}

impl Ctx<'_> {
    fn picture(&self, href: &str) -> Option<(Vec<u8>, String)> {
        let href = href.trim_start_matches("./");
        let data = self.pkg.file(href)?.to_vec();
        let ext = if data.starts_with(&[0x89, b'P', b'N', b'G']) {
            "png"
        } else if data.starts_with(&[0xFF, 0xD8]) {
            "jpeg"
        } else if data.starts_with(b"GIF8") {
            "gif"
        } else if data.starts_with(b"BM") {
            "bmp"
        } else if data.starts_with(b"II*\0") || data.starts_with(b"MM\0*") {
            "tiff"
        } else if data.get(40..44) == Some(b" EMF") {
            // [MS-EMF] 2.3.4.2 EMR_HEADER: its signature.
            "emf"
        } else if data.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A]) {
            // [MS-WMF] 2.3.2.3 META_PLACEABLE.
            "wmf"
        } else {
            return None;
        };
        Some((data, ext.to_owned()))
    }

    fn fill_picture(&self, p: &Props) -> Option<OdpFillPicture> {
        let (href, tile) = p.picture.as_ref()?;
        Some((self.picture(href)?, *tile))
    }

    /// The formula of a `draw:object` (§14.5 `math:math`), as the MathML document it is.
    fn formula(&self, o: &Element) -> Option<String> {
        let dir = o
            .attr(XLINK, "href")?
            .trim_start_matches("./")
            .trim_end_matches('/');
        let part = format!("{dir}/content.xml");
        let data = self.pkg.file(&part)?;
        let root = dom::parse(data, &part).ok()?;
        (root.ns == MATHML && root.name == "math")
            .then(|| String::from_utf8_lossy(data).into_owned())
    }

    /// The chart of a `draw:object`: the document in the package it names.
    fn chart(&self, o: &Element) -> Option<crate::OdpChart> {
        let dir = o
            .attr(XLINK, "href")?
            .trim_start_matches("./")
            .trim_end_matches('/');
        let part = format!("{dir}/content.xml");
        crate::ods_chart::own_chart(&dom::parse(self.pkg.file(&part)?, &part).ok()?)
    }

    /// The formatting of text with the properties `p`.
    fn level(p: &Props) -> OdpLevel {
        OdpLevel {
            paragraph: OdpParagraph {
                align: p.align.clone(),
                margin_left: p.margin_left,
                indent: p.indent,
                line_spacing: p.line_spacing,
                space_before: p.space_before,
                space_after: p.space_after,
                ..OdpParagraph::default()
            },
            run: run_of(p),
        }
    }

    /// A master page (§16.9): its shapes, and how its placeholders write.
    fn master(&self, m: &Element) -> OdpMaster {
        let mut out = OdpMaster::default();
        self.shapes(m, &mut out.shapes, 0);
        let bg = self.styles.resolve(m.attr(DRAW, "style-name"));
        out.background = self.background(&bg);
        let named = |class: &str| {
            m.children_named(DRAW, "frame")
                .find(|f| f.attr(PRESENTATION, "class") == Some(class))
                .and_then(|f| f.attr(PRESENTATION, "style-name"))
        };
        let shown = |class: &str| -> Vec<OdpLevel> {
            let mut levels: Vec<OdpLevel> = Vec::new();
            let shape = out
                .shapes
                .iter()
                .find(|s| s.class.as_deref() == Some(class));
            for p in shape.iter().flat_map(|s| &s.paragraphs) {
                if usize::from(p.level) == levels.len() && levels.len() < 9 {
                    let mut run = p.runs.first().cloned().unwrap_or_default();
                    run.text.clear();
                    levels.push(OdpLevel {
                        paragraph: OdpParagraph {
                            runs: Vec::new(),
                            ..p.clone()
                        },
                        run,
                    });
                }
            }
            levels
        };
        // Without sample text, the style of the placeholder and, for an outline, those named
        // after it by level (`…outline1`, `…outline2`).
        let styled = |class: &str| -> Vec<OdpLevel> {
            let Some(name) = named(class) else {
                return Vec::new();
            };
            let Some(stem) = name.strip_suffix('1').filter(|_| class == "outline") else {
                return vec![Self::level(&self.styles.resolve(Some(name)))];
            };
            (1..=9u8)
                .map(|n| (n, format!("{stem}{n}")))
                .take_while(|(_, n)| self.styles.map.contains_key(n))
                .map(|(n, name)| {
                    let mut l = Self::level(&self.styles.resolve(Some(&name)));
                    l.paragraph.level = n - 1;
                    l
                })
                .collect()
        };
        let levels = |class: &str| {
            let l = shown(class);
            if l.is_empty() {
                styled(class)
            } else {
                l
            }
        };
        let (title, body, subtitle) = (levels("title"), levels("outline"), levels("subtitle"));
        out.title = title.into_iter().next();
        (out.body, out.subtitle) = (body, subtitle);
        out
    }

    fn background(&self, bg: &Props) -> OdpBackground {
        OdpBackground {
            color: match &bg.fill {
                Paint::Solid(c) => Some(c.clone()),
                _ => None,
            },
            gradient: bg.gradient.clone(),
            picture: self.fill_picture(bg),
        }
    }

    /// Runs of a paragraph-like element with the inherited `base` style.
    fn runs(&self, el: &Element, base: &Props, out: &mut Vec<OdpRun>, depth: usize) {
        if depth > dom::MAX_DEPTH {
            return;
        }
        for n in &el.children {
            match n {
                Node::Text(t) => {
                    let mut s = String::new();
                    let mut last_space = out.last().is_some_and(|r| r.text.ends_with(' '));
                    for c in t.chars() {
                        if matches!(c, ' ' | '\t' | '\n' | '\r') {
                            if !last_space {
                                s.push(' ');
                                last_space = true;
                            }
                        } else {
                            s.push(c);
                            last_space = false;
                        }
                    }
                    push_run(out, s, base);
                }
                Node::Element(e) if e.is(TEXT, "span") => {
                    let p = self.styles.resolve(e.attr(TEXT, "style-name")).over(base);
                    if let Some(m) = e.attr(crate::ns::BO, "omml") {
                        out.push(OdpRun {
                            text: plain_text(e),
                            omml: Some(m.to_owned()),
                            ..run_of(&p)
                        });
                        continue;
                    }
                    self.runs(e, &p, out, depth + 1);
                }
                Node::Element(e) if e.is(TEXT, "s") => {
                    let c = e
                        .attr(TEXT, "c")
                        .and_then(|c| c.parse().ok())
                        .unwrap_or(1usize)
                        .clamp(1, 1000);
                    push_run(out, " ".repeat(c), &linked(e, base));
                }
                Node::Element(e) if e.is(TEXT, "tab") => {
                    push_run(out, "\t".into(), &linked(e, base));
                }
                Node::Element(e) if e.is(TEXT, "line-break") => {
                    push_run(out, "\u{2028}".into(), &linked(e, base));
                }
                Node::Element(e) if e.is(TEXT, "a") => {
                    // §6.1.8 text:a: its address, over the formatting around it.
                    let mut p = base.clone();
                    p.link = e
                        .attr(XLINK, "href")
                        .filter(|h| !h.trim().is_empty())
                        .map(|h| link_from_document(h).to_owned());
                    self.runs(e, &p, out, depth + 1);
                }
                Node::Element(e) if e.ns == TEXT && e.name == "note" => {}
                Node::Element(e) if field_of(e).is_some() => {
                    let mut shown = Vec::new();
                    for n in &e.children {
                        if let Node::Text(t) = n {
                            shown.push(t.trim());
                        }
                    }
                    out.push(OdpRun {
                        text: shown.concat(),
                        field: field_of(e),
                        ..run_of(base)
                    });
                }
                Node::Element(e) => self.runs(e, base, out, depth + 1),
            }
        }
    }

    fn paragraphs(
        &self,
        el: &Element,
        base: &Props,
        mut at: ListPlace<'_>,
        out: &mut Vec<OdpParagraph>,
        depth: usize,
    ) {
        if depth > dom::MAX_DEPTH {
            return;
        }
        for e in el.elements() {
            if e.is(TEXT, "p") || e.is(TEXT, "h") {
                let ps = self.styles.resolve(e.attr(TEXT, "style-name")).over(base);
                let mut runs = Vec::new();
                self.runs(e, &ps, &mut runs, depth + 1);
                if let Some(last) = runs.last_mut() {
                    let t = last.text.trim_end_matches(' ').len();
                    last.text.truncate(t);
                }
                let list = at.style.and_then(|l| self.styles.lists.get(l));
                let level = list
                    .filter(|_| at.level > 0)
                    .and_then(|l| l[usize::from(at.level.max(1) - 1).min(9)].as_ref());
                // A list style without this level has no mark for it.
                let mark = at.level > 0 && at.mark && level.map_or(list.is_none(), |l| l.mark);
                let number = level.filter(|_| mark).filter(|l| l.scheme.is_some());
                // §20.435: the level's space comes on top of the paragraph's margin.
                let (margin_left, indent) = match level.and_then(|l| Some((l.indents?, l.replaced)))
                {
                    Some(((m, i), true)) => (
                        Some(ps.margin_left.unwrap_or(m)),
                        Some(ps.indent.unwrap_or(i)),
                    ),
                    // A hanging first line of the paragraph's own is where the label stands
                    // already: its writer says the place in both.
                    Some(_) if mark && ps.indent.is_some_and(|i| i < 0) => {
                        (ps.margin_left, ps.indent)
                    }
                    // Only the paragraph with the label has its first line at the label.
                    Some(((m, i), false)) => (
                        Some(m + ps.margin_left.unwrap_or(0)),
                        Some(if mark { i } else { 0 } + ps.indent.unwrap_or(0)),
                    ),
                    None => (ps.margin_left, ps.indent),
                };
                out.push(OdpParagraph {
                    runs,
                    align: ps.align.clone(),
                    level: at.level.saturating_sub(1),
                    bullet: mark,
                    numbered: number.is_some(),
                    number_scheme: number
                        .and_then(|l| l.scheme.clone())
                        .filter(|s| s != "arabicPeriod"),
                    number_start: number
                        .and_then(|l| at.start.or(l.start))
                        .filter(|n| *n != 1),
                    margin_left,
                    indent,
                    line_spacing: ps.line_spacing,
                    space_before: ps.space_before,
                    space_after: ps.space_after,
                    bullet_char: level.filter(|_| mark).and_then(|l| l.bullet.clone()),
                    bullet_font: level.filter(|_| mark).and_then(|l| l.font.clone()),
                    bullet_color: level.filter(|_| mark).and_then(|l| l.color.clone()),
                    bullet_size: level.filter(|_| mark).and_then(|l| l.size),
                });
                at.mark = false;
            } else if e.is(TEXT, "list") {
                // A nested list keeps the list style of its outer list unless it names one.
                let inner = ListPlace {
                    level: at.level.saturating_add(1).min(10),
                    style: e.attr(TEXT, "style-name").or(at.style),
                    mark: false,
                    start: None,
                };
                self.paragraphs(e, base, inner, out, depth + 1);
            } else if e.ns == TEXT
                && matches!(e.name.as_str(), "list-item" | "list-header" | "section")
            {
                if e.name == "list-item" {
                    at.start = start_value(e).or(at.start);
                }
                let inner = ListPlace {
                    mark: at.mark || e.name == "list-item",
                    ..at
                };
                self.paragraphs(e, base, inner, out, depth + 1);
            }
        }
    }

    fn shapes(&self, el: &Element, out: &mut Vec<OdpShape>, depth: usize) {
        self.shapes_with_ids(el, out, &mut Vec::new(), depth);
    }

    /// The shapes of `el`, recording which of them each element id (§19.914 xml:id,
    /// §19.126 draw:id) produced.
    fn shapes_with_ids(
        &self,
        el: &Element,
        out: &mut Vec<OdpShape>,
        ids: &mut Vec<crate::odp_anim::Target>,
        depth: usize,
    ) {
        if depth > dom::MAX_DEPTH {
            return;
        }
        for e in el.elements() {
            if e.ns != DRAW || out.len() >= MAX_SHAPES {
                continue;
            }
            let first = out.len();
            match e.name.as_str() {
                // §10.3.15 draw:g
                "g" => {
                    self.shapes_with_ids(e, out, ids, depth + 1);
                    // Two groups of one level never start at the same shape.
                    let id = u32::try_from(first).unwrap_or(u32::MAX);
                    for s in &mut out[first..] {
                        s.group.insert(0, id);
                    }
                    if let Some(s) = out.get_mut(first) {
                        s.group_looks.push(OdpGroup {
                            number: id,
                            name: e.attr(DRAW, "name").unwrap_or_default().to_owned(),
                            alt: alt_of(e),
                        });
                    }
                    // A click on the group is one on each of its shapes without one of its own.
                    let (link, action) = click(e);
                    clicked(&mut out[first..], link.as_ref(), action.as_ref());
                }
                // §10.4.12 draw:a around shapes.
                "a" => {
                    self.shapes_with_ids(e, out, ids, depth + 1);
                    let href = e.attr(XLINK, "href").filter(|h| !h.trim().is_empty());
                    clicked(
                        &mut out[first..],
                        href.map(|h| link_from_document(h).to_owned()).as_ref(),
                        None,
                    );
                }
                "frame" | "rect" | "ellipse" | "circle" | "custom-shape" | "line" | "connector"
                | "polygon" | "polyline" | "path" => {
                    if let Some(s) = self.shape(e, depth) {
                        // An effect on a paragraph targets the paragraph's own id.
                        crate::odp_anim::paragraph_ids(e, out.len(), s.paragraphs.len(), ids);
                        out.push(s);
                    }
                }
                _ => {}
            }
            if let Some(id) = crate::odp_anim::element_id(e) {
                if out.len() > first {
                    ids.push(crate::odp_anim::Target {
                        id: id.to_owned(),
                        shapes: (first..out.len()).collect(),
                        paragraph: None,
                    });
                }
            }
        }
    }

    /// A table (§9.1.2): column widths from the column styles (repeated columns expanded),
    /// rows with their heights and cells with the cell style's fill, borders, padding and
    /// text.
    fn table(&self, t: &Element, depth: usize) -> OdpTable {
        const MAX_CELLS: usize = 1 << 16;
        let uses = |part: &str| t.attr(TABLE, &format!("use-{part}-styles")) == Some("true");
        let mut table = OdpTable {
            template: t.attr(TABLE, "template-name").map(str::to_owned),
            parts: [
                uses("first-row"),
                uses("last-row"),
                uses("first-column"),
                uses("last-column"),
                uses("banding-rows"),
                uses("banding-columns"),
            ],
            ..OdpTable::default()
        };
        if depth > dom::MAX_DEPTH {
            return table;
        }
        let mut columns = Vec::new();
        let mut rows = Vec::new();
        walk(t, &mut columns, &mut rows, 0);
        for c in columns {
            let n = c
                .attr(TABLE, "number-columns-repeated")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(1)
                .clamp(1, 1024);
            let w = self
                .styles
                .extents
                .get(c.attr(TABLE, "style-name").unwrap_or_default())
                .copied()
                .unwrap_or(914_400);
            for _ in 0..n {
                if table.columns.len() < 1024 {
                    table.columns.push(w);
                }
            }
        }
        let mut count = 0;
        for r in rows {
            let height = self
                .styles
                .extents
                .get(r.attr(TABLE, "style-name").unwrap_or_default())
                .copied()
                .unwrap_or(370_840);
            let mut row = OdpRow {
                height,
                cells: Vec::new(),
            };
            for c in r.elements() {
                let covered = c.is(TABLE, "covered-table-cell");
                if !(covered || c.is(TABLE, "table-cell")) {
                    continue;
                }
                let n = c
                    .attr(TABLE, "number-columns-repeated")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, 1024);
                let style = self.styles.resolve(c.attr(TABLE, "style-name"));
                let span = |a| {
                    c.attr(TABLE, a)
                        .and_then(|v| v.parse::<u32>().ok())
                        .unwrap_or(1)
                        .clamp(1, 1024)
                };
                let mut cell = OdpCell {
                    col_span: span("number-columns-spanned"),
                    row_span: span("number-rows-spanned"),
                    covered,
                    fill: style.fill.clone(),
                    borders: std::array::from_fn(|i| style.borders[i].clone().flatten()),
                    padding: style.padding,
                    anchor: style.anchor.clone(),
                    paragraphs: Vec::new(),
                };
                self.paragraphs(
                    c,
                    &style,
                    ListPlace::default(),
                    &mut cell.paragraphs,
                    depth + 1,
                );
                let runs = cell.paragraphs.iter().flat_map(|p| &p.runs);
                let size = 1 + runs.map(|r| 1 + r.text.len() / 8).sum::<usize>();
                for k in 0..n {
                    count += 1;
                    if count > MAX_CELLS {
                        break;
                    }
                    if k > 0 {
                        let left = self.repeats.get().checked_sub(size);
                        self.repeats.set(left.unwrap_or(0));
                        if left.is_none() {
                            break;
                        }
                    }
                    row.cells.push(cell.clone());
                }
            }
            table.rows.push(row);
            if count > MAX_CELLS {
                break;
            }
        }
        table
    }

    fn shape(&self, e: &Element, depth: usize) -> Option<OdpShape> {
        let style = self
            .styles
            .resolve(e.attr(PRESENTATION, "style-name"))
            .over(&self.styles.resolve(e.attr(DRAW, "style-name")));
        let mut s = OdpShape {
            class: e.attr(PRESENTATION, "class").map(str::to_owned),
            vacant: e.attr(PRESENTATION, "placeholder") == Some("true"),
            name: e.attr(DRAW, "name").unwrap_or_default().to_owned(),
            alt: alt_of(e),
            columns: style.columns.filter(|(n, _)| *n > 1),
            fill: style.fill.clone(),
            stroke: style.stroke.clone(),
            stroke_width: style.stroke_width,
            autofit: match (style.shrink, style.grow) {
                (Some((true, font_scale, line_reduction)), _) => Some(OdpAutofit::Shrink {
                    font_scale,
                    line_reduction,
                }),
                (_, Some(true)) => Some(OdpAutofit::Grow),
                // A height that stays, alone, is what every shape has that says nothing.
                (None, _) => None,
                (Some(_), _) => Some(OdpAutofit::None),
            },
            anchor: style.anchor.clone(),
            gradient: style.gradient.clone(),
            hatch: style.hatch.clone(),
            dash: style.dash.clone().flatten(),
            marker_start: style.marker_start.clone(),
            marker_end: style.marker_end.clone(),
            shadow: style.shadow.clone().flatten(),
            no_wrap: style.no_wrap == Some(true),
            fill_opacity: style.opacity.filter(|o| *o < 100_000),
            fill_picture: self.fill_picture(&style),
            insets: style.padding.iter().any(Option::is_some).then(|| {
                // Left, right, top, bottom in the style.
                [0, 2, 1, 3].map(|i| style.padding[i].unwrap_or(0).max(0))
            }),
            ..OdpShape::default()
        };
        (s.link, s.action) = click(e);
        if s.class.as_deref() == Some("page") {
            return None;
        }
        let w = emu(e.attr(SVG, "width")).unwrap_or(0);
        let h = emu(e.attr(SVG, "height")).unwrap_or(0);
        let (mut x, mut y) = (
            emu(e.attr(SVG, "x")).unwrap_or(0),
            emu(e.attr(SVG, "y")).unwrap_or(0),
        );
        let mut cx = w;
        let mut cy = h;
        match e.name.as_str() {
            "line" | "connector" => {
                let x1 = emu(e.attr(SVG, "x1")).unwrap_or(0);
                let y1 = emu(e.attr(SVG, "y1")).unwrap_or(0);
                let x2 = emu(e.attr(SVG, "x2")).unwrap_or(0);
                let y2 = emu(e.attr(SVG, "y2")).unwrap_or(0);
                x = x1.min(x2);
                y = y1.min(y2);
                cx = (x2 - x1).abs();
                cy = (y2 - y1).abs();
                s.flip_h = x2 < x1;
                s.flip_v = y2 < y1;
                s.geometry = "line".into();
                s.connector = (e.name == "connector").then(|| crate::OdpConnector::read(e));
                // §19.229 draw:type of a connector; `standard` when it is not said.
                let kind = e.attr(DRAW, "type").unwrap_or("standard");
                if e.name == "connector"
                    && kind != "line"
                    && (cx > 0 && cy > 0 || own_preset(e).is_some())
                {
                    s.geometry = if kind == "curve" {
                        "curvedConnector3"
                    } else {
                        "bentConnector3"
                    }
                    .into();
                    if let Some((name, adjust)) = own_preset(e) {
                        (s.geometry, s.adjust) = (name, adjust);
                        crate::odp_connector::place(&mut s, e, (x1, y1), (x2, y2));
                        (x, y, cx, cy) = (s.x, s.y, s.cx, s.cy);
                    } else
                    // §19.215 start-glue-point 0 and 2: it leaves upwards or downwards, as the
                    // preset turned by a quarter does.
                    if matches!(e.attr(DRAW, "start-glue-point"), Some("0" | "2")) {
                        s.rotation = 5_400_000;
                        (x, y) = (x + (cx - cy) / 2, y + (cy - cx) / 2);
                        (cx, cy) = (cy, cx);
                        (s.flip_h, s.flip_v) = (y2 < y1, x2 > x1);
                    }
                }
                if s.stroke == Paint::Inherit {
                    s.stroke = Paint::Solid("000000".into());
                }
            }
            "ellipse" | "circle" => s.geometry = "ellipse".into(),
            "custom-shape" => {
                let geo = e.child(DRAW, "enhanced-geometry");
                s.flip_h = geo.and_then(|g| g.attr(DRAW, "mirror-horizontal")) == Some("true");
                s.flip_v = geo.and_then(|g| g.attr(DRAW, "mirror-vertical")) == Some("true");
                let kind = geo.and_then(|g| g.attr(DRAW, "type"));
                s.geometry = preset_of(kind.unwrap_or("rectangle")).into();
                if let Some((name, adjust)) = geo.and_then(own_preset) {
                    (s.geometry, s.adjust) = (name, adjust);
                } else
                // A free outline: no shape type of its own, or one this reader has no preset for.
                if kind.is_none_or(|k| k == "non-primitive" || s.geometry == "rect") {
                    let own = geo.and_then(|g| crate::odp_geom::outline(g, cx, cy));
                    if let Some((path, text)) = own {
                        if !crate::odp_geom::is_box(&path, cx, cy) {
                            (s.path, s.text_area) = (Some(path), text);
                        }
                    }
                }
            }
            "polygon" | "polyline" | "path" => {
                s.geometry = "rect".into();
                s.path = crate::odp_geom::drawn(e, cx, cy);
            }
            "frame" => {
                s.geometry = "rect".into();
                if let Some(t) = e.child(TABLE, "table") {
                    s.geometry = "table".into();
                    s.table = Some(self.table(t, depth + 1));
                } else if let Some(c) = e.child(DRAW, "object").and_then(|o| self.chart(o)) {
                    s.geometry = "chart".into();
                    s.chart = Some(c);
                    // What it looks like, for a kind the reader has no chart for.
                    let href = e.child(DRAW, "image").and_then(|i| i.attr(XLINK, "href"));
                    s.image = href.and_then(|h| self.picture(h));
                } else if let Some(m) = e.child(DRAW, "object").and_then(|o| self.formula(o)) {
                    s.math = Some(m);
                } else if let Some(img) = e.child(DRAW, "image") {
                    if let Some(href) = img.attr(XLINK, "href") {
                        s.image = self.picture(href);
                    }
                    if let (Some(clip), Some((data, _))) = (&style.clip, &s.image) {
                        s.crop = crate::picture::crop(clip, data).unwrap_or_default();
                    }
                    // §10.4.7 draw:plugin: a clip in the package, the image its poster.
                    s.media = e.child(DRAW, "plugin").and_then(|pl| {
                        let href = pl.attr(XLINK, "href")?.trim_start_matches("./");
                        let data = self.pkg.file(href)?.to_vec();
                        let ext = href.rsplit('.').next()?.to_ascii_lowercase();
                        let mime = pl.attr(DRAW, "mime-type").unwrap_or_default();
                        let video = mime.starts_with("video/")
                            || matches!(
                                ext.as_str(),
                                "mp4" | "m4v" | "webm" | "ogv" | "mov" | "wmv" | "avi"
                            );
                        Some(OdpMedia { data, ext, video })
                    });
                }
            }
            _ => s.geometry = "rect".into(),
        }
        if let Some(t) = e.attr(DRAW, "transform") {
            // Centre of the rotated box, then the unrotated box about it.
            #[allow(clippy::cast_precision_loss)]
            let (angle, centre) = turned(t, (cx as f64 / 2.0, cy as f64 / 2.0));
            if let Some((ccx, ccy)) = centre {
                #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
                {
                    x = (ccx - cx as f64 / 2.0).round() as i64;
                    y = (ccy - cy as f64 / 2.0).round() as i64;
                }
            }
            let deg = (-angle.to_degrees()).rem_euclid(360.0);
            #[allow(clippy::cast_possible_truncation)]
            {
                s.rotation = (deg * 60_000.0).round() as i32;
            }
        }
        (s.x, s.y, s.cx, s.cy) = (x, y, cx.max(0), cy.max(0));
        let text_root = e.child(DRAW, "text-box").unwrap_or(e);
        self.paragraphs(
            text_root,
            &style,
            ListPlace::default(),
            &mut s.paragraphs,
            depth + 1,
        );
        if e.name == "frame"
            && s.image.is_none()
            && s.table.is_none()
            && s.chart.is_none()
            && s.math.is_none()
            && s.paragraphs.is_empty()
            && s.class.is_none()
        {
            return None;
        }
        Some(s)
    }
}

/// All text in an element.
fn plain_text(e: &Element) -> String {
    fn add(e: &Element, out: &mut String, depth: usize) {
        for n in &e.children {
            match n {
                Node::Text(t) => out.push_str(t),
                Node::Element(e) if e.is(TEXT, "s") => {
                    let c = e.attr(TEXT, "c").and_then(|c| c.parse().ok());
                    out.push_str(&" ".repeat(c.unwrap_or(1usize).clamp(1, 1000)));
                }
                Node::Element(e) if e.is(TEXT, "tab") => out.push('\t'),
                Node::Element(e) if depth < dom::MAX_DEPTH => add(e, out, depth + 1),
                Node::Element(_) => {}
            }
        }
    }
    let mut out = String::new();
    add(e, &mut out, 0);
    out
}

/// §14.1 `office:annotation` of a page.
fn comment(e: &Element) -> OdpComment {
    use crate::ns::{BO, DC};
    let of = |name: &str| e.child(DC, name).map(plain_text).unwrap_or_default();
    let lines: Vec<String> = e
        .elements()
        .filter(|p| p.ns == TEXT)
        .map(plain_text)
        .collect();
    OdpComment {
        author: of("creator"),
        date: of("date"),
        text: lines.join("\n"),
        pos: emu(e.attr(SVG, "x")).zip(emu(e.attr(SVG, "y"))),
        reply: e.attr(BO, "reply") == Some("true"),
        resolved: e.attr(BO, "resolved") == Some("true"),
    }
}

/// Title and description of a shape or group (§10.3.17 `svg:title`, §10.3.18 `svg:desc`).
fn alt_of(e: &Element) -> [String; 2] {
    ["title", "desc"].map(|n| e.child(SVG, n).map(plain_text).unwrap_or_default())
}

/// Address and action of the click listener of a shape or group (§10.3.19
/// `office:event-listeners`, §10.9.2 `presentation:event-listener`).
fn click(e: &Element) -> (Option<String>, Option<String>) {
    let listener = e.child(OFFICE, "event-listeners").and_then(|l| {
        l.children_named(PRESENTATION, "event-listener")
            // `dom:click`; older files write `click`.
            .find(|l| {
                l.attr(SCRIPT, "event-name")
                    .is_some_and(|n| n.rsplit(':').next() == Some("click"))
            })
    });
    let Some(l) = listener else {
        return (None, None);
    };
    match l.attr(PRESENTATION, "action") {
        Some("show") => (
            l.attr(XLINK, "href")
                .filter(|h| !h.trim().is_empty())
                .map(|h| link_from_document(h).to_owned()),
            None,
        ),
        Some(a) => (None, SHOW_ACTIONS.contains(&a).then(|| a.to_owned())),
        None => (None, None),
    }
}

/// Values of `presentation:action` that move through the show.
const SHOW_ACTIONS: [&str; 6] = [
    "next-page",
    "previous-page",
    "first-page",
    "last-page",
    "last-visited-page",
    "stop",
];

/// Gives the shapes without a click of their own this one.
fn clicked(shapes: &mut [OdpShape], link: Option<&String>, action: Option<&String>) {
    for s in shapes {
        if s.link.is_none() && s.action.is_none() {
            s.link = link.cloned();
            s.action = action.cloned();
        }
    }
}

/// The columns and rows of a table; they may sit in header / row groups (§9.1.11 – §9.1.13).
fn walk<'a>(
    el: &'a Element,
    columns: &mut Vec<&'a Element>,
    rows: &mut Vec<&'a Element>,
    depth: usize,
) {
    if depth > 8 {
        return;
    }
    for c in el.elements().filter(|c| c.ns == TABLE) {
        match c.name.as_str() {
            "table-column" => columns.push(c),
            "table-row" => rows.push(c),
            "table-columns"
            | "table-header-columns"
            | "table-column-group"
            | "table-rows"
            | "table-header-rows"
            | "table-row-group" => {
                walk(c, columns, rows, depth + 1);
            }
            _ => {}
        }
    }
}

/// The properties of a space or break: those around it, with the link it was written in.
fn linked<'a>(e: &Element, base: &'a Props) -> std::borrow::Cow<'a, Props> {
    match e.attr(crate::ns::BO, "href") {
        Some(href) if base.link.is_none() => std::borrow::Cow::Owned(Props {
            link: Some(href.to_owned()),
            ..base.clone()
        }),
        _ => std::borrow::Cow::Borrowed(base),
    }
}

/// The field an element stands for.
fn field_of(e: &Element) -> Option<OdpField> {
    let fixed = e.attr(TEXT, "fixed") == Some("true");
    match (e.ns.as_str(), e.name.as_str()) {
        (TEXT, "page-number") => Some(OdpField::PageNumber),
        (TEXT, "date" | "time") if !fixed => Some(OdpField::Date),
        (PRESENTATION, "date-time") => Some(OdpField::Date),
        (PRESENTATION, "footer") => Some(OdpField::Footer),
        _ => None,
    }
}

/// A run without text.
/// `fo:text-shadow` (§20.226): how far right and down, then the blur, and the colour
/// before or after them (black without one); the first of a list.
fn text_shadow(v: &str) -> Option<(i64, i64, i64, String)> {
    let first = v.split(',').next()?;
    let mut lengths = Vec::new();
    let mut color = None;
    for part in first.split_whitespace() {
        match hex(part) {
            Some(c) => color = Some(c),
            None => lengths.push(emu(Some(part))?),
        }
    }
    let (dx, dy) = (*lengths.first()?, *lengths.get(1)?);
    let blur = lengths.get(2).copied().unwrap_or(0).max(0);
    Some((dx, dy, blur, color.unwrap_or_else(|| "000000".into())))
}

fn run_of(p: &Props) -> OdpRun {
    OdpRun {
        text: String::new(),
        bold: p.bold.unwrap_or(false),
        italic: p.italic.unwrap_or(false),
        underline: p.underline.unwrap_or(false),
        size: p.size,
        color: p.color.clone(),
        font: p.font.clone(),
        link: p.link.clone(),
        position: p.position.unwrap_or(0),
        shadow: p.text_shadow.clone().flatten(),
        field: None,
        strike: p.strike.clone().filter(|v| !v.is_empty()),
        highlight: p.highlight.clone().filter(|v| !v.is_empty()),
        caps: p.caps.clone().filter(|v| !v.is_empty()),
        spacing: p.letter_spacing.unwrap_or(0),
        omml: None,
    }
}

fn push_run(out: &mut Vec<OdpRun>, text: String, p: &Props) {
    if text.is_empty() {
        return;
    }
    let run = OdpRun { text, ..run_of(p) };
    if let Some(last) = out.last_mut() {
        // An equation or field is never the same as text.
        let same = *last
            == OdpRun {
                text: last.text.clone(),
                ..run.clone()
            };
        if same {
            last.text.push_str(&run.text);
            return;
        }
    }
    out.push(run);
}

/// Reads an `.odp` with its drawing.
pub fn read_odp_deck(bytes: &[u8]) -> Result<OdpDeck> {
    let pkg = OdfPackage::read(bytes)?;
    pkg.expect_mimetype(MIME_ODP)?;
    let content = dom::parse(pkg.require("content.xml")?, "content.xml")?;
    let styles_doc = match pkg.file("styles.xml") {
        Some(b) => Some(dom::parse(b, "styles.xml")?),
        None => None,
    };
    let mut styles = Styles::default();
    if let Some(sd) = &styles_doc {
        styles.collect(sd);
    }
    styles.collect(&content);
    // Page size: the page layout of the first master page (§16.9, §16.5).
    let mut deck = OdpDeck {
        width: 28 * 360_000,
        height: 15_750 * 360,
        slides: Vec::new(),
        masters: Vec::new(),
    };
    if let Some(sd) = &styles_doc {
        let layouts: HashMap<&str, &Element> = sd
            .elements()
            .filter(|c| c.is(OFFICE, "automatic-styles") || c.is(OFFICE, "styles"))
            .flat_map(|c| c.children_named(STYLE, "page-layout"))
            .filter_map(|l| Some((l.attr(STYLE, "name")?, l)))
            .collect();
        let master = sd
            .child(OFFICE, "master-styles")
            .and_then(|m| m.child(STYLE, "master-page"));
        if let Some(pl) = master
            .and_then(|m| m.attr(STYLE, "page-layout-name"))
            .and_then(|n| layouts.get(n))
            .and_then(|l| l.child(STYLE, "page-layout-properties"))
        {
            if let (Some(w), Some(h)) = (
                emu(pl.attr(FO, "page-width")),
                emu(pl.attr(FO, "page-height")),
            ) {
                deck.width = w;
                deck.height = h;
            }
        }
    }
    let pres = content
        .child(OFFICE, "body")
        .and_then(|b| b.child(OFFICE, "presentation"))
        .ok_or_else(|| OdfError::Missing("office:body/office:presentation".into()))?;
    let ctx = Ctx {
        repeats: std::cell::Cell::new(MAX_REPEATED),
        styles: &styles,
        pkg: &pkg,
    };
    // Only the masters in use, and of these the ones with something on them.
    let master_pages: HashMap<&str, &Element> = styles_doc
        .iter()
        .filter_map(|sd| sd.child(OFFICE, "master-styles"))
        .flat_map(|m| m.children_named(STYLE, "master-page"))
        .filter_map(|m| Some((m.attr(STYLE, "name")?, m)))
        .collect();
    let mut masters: HashMap<&str, Option<usize>> = HashMap::new();
    // §10.9.3.2 presentation:footer-decl and §10.9.3.4 presentation:date-time-decl.
    let declared = |decl: &str, name: Option<&str>| {
        pres.children_named(PRESENTATION, decl)
            .find(|d| name.is_some() && d.attr(PRESENTATION, "name") == name)
            .filter(|d| d.attr(PRESENTATION, "source") != Some("current-date"))
            .map(|d| {
                d.children
                    .iter()
                    .filter_map(|n| match n {
                        Node::Text(t) => Some(t.as_str()),
                        Node::Element(_) => None,
                    })
                    .collect::<String>()
            })
    };
    for (number, page) in (1..).zip(pres.children_named(DRAW, "page")) {
        let mut slide = OdpSlide {
            name: page.attr(DRAW, "name").unwrap_or_default().to_owned(),
            ..OdpSlide::default()
        };
        let bg = styles.resolve(page.attr(DRAW, "style-name"));
        slide.background_picture = ctx.fill_picture(&bg);
        if let Paint::Solid(c) = bg.fill {
            slide.background = Some(c);
        }
        slide.background_gradient = bg.gradient;
        slide.transition = bg.transition;
        slide.hidden = bg.page_hidden == Some(true);
        slide.hide_master_shapes = bg.master_shapes == Some(false);
        if let Some((name, m)) = page
            .attr(DRAW, "master-page-name")
            .and_then(|n| master_pages.get_key_value(n))
        {
            slide.master = *masters.entry(name).or_insert_with(|| {
                let m = ctx.master(m);
                (!m.shapes.is_empty() || m.background != OdpBackground::default()).then(|| {
                    deck.masters.push(m);
                    deck.masters.len() - 1
                })
            });
        }
        let mut ids = Vec::new();
        ctx.shapes_with_ids(page, &mut slide.shapes, &mut ids, 0);
        slide.animations = crate::odp_anim::read_animations(page, &ids);
        for c in slide.shapes.iter_mut().filter_map(|s| s.connector.as_mut()) {
            for (end, name) in c.ends.iter_mut().zip(&mut c.names) {
                let target = name.take().and_then(|n| ids.iter().find(|t| t.id == n));
                *end = target.and_then(|t| match t.shapes[..] {
                    [one] => Some(one),
                    _ => None,
                });
            }
        }
        slide.comments = page
            .elements()
            .filter(|e| e.name == "annotation" && (e.ns == OFFICE || e.ns == OFFICE_EXT))
            .take(MAX_SHAPES)
            .map(comment)
            .collect();
        // The date, footer and number of the master this page shows.
        let feet = ["date-time", "footer", "page-number"];
        let texts = [
            declared(
                "date-time-decl",
                page.attr(PRESENTATION, "use-date-time-name"),
            ),
            declared("footer-decl", page.attr(PRESENTATION, "use-footer-name")),
        ];
        let master = slide.master.and_then(|i| deck.masters.get(i));
        for (class, _) in feet.iter().zip(bg.feet).filter(|(_, on)| *on == Some(true)) {
            let of_master = master.iter().flat_map(|m| &m.shapes);
            slide.shapes.extend(
                of_master
                    .filter(|s| s.class.as_deref() == Some(class))
                    .cloned(),
            );
        }
        let runs = slide
            .shapes
            .iter_mut()
            .flat_map(|s| &mut s.paragraphs)
            .flat_map(|p| &mut p.runs);
        for r in runs {
            let text = match r.field {
                Some(OdpField::PageNumber) => {
                    r.text = number.to_string();
                    None
                }
                Some(OdpField::Date) => texts[0].clone(),
                Some(OdpField::Footer) => Some(texts[1].clone().unwrap_or_default()),
                None => None,
            };
            if let Some(t) = text {
                r.text = t;
                r.field = None;
            }
        }
        if let Some(notes) = page.child(PRESENTATION, "notes") {
            let mut shapes = Vec::new();
            ctx.shapes(notes, &mut shapes, 0);
            slide.notes = shapes
                .iter()
                .flat_map(|s| &s.paragraphs)
                .map(|p| p.runs.iter().map(|r| r.text.as_str()).collect())
                .collect();
        }
        deck.slides.push(slide);
    }
    Ok(deck)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Automatic styles shared by the generated decks.
    const STYLES: &str = r##"<style:style style:name="dp1" style:family="drawing-page"><style:drawing-page-properties draw:fill="solid" draw:fill-color="#eeeeee"/></style:style>
<style:style style:name="dp2" style:family="drawing-page"><style:drawing-page-properties draw:fill="solid" draw:fill-color="#fff2cc"/></style:style>
<style:style style:name="gr1" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#c00000" draw:stroke="solid" svg:stroke-color="#000000" svg:stroke-width="0.1cm" draw:textarea-vertical-align="middle"/></style:style>
<style:style style:name="gr2" style:family="graphic" style:parent-style-name="gr1"><style:graphic-properties draw:fill="none" draw:stroke="none"/></style:style>
<style:style style:name="gr3" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#2e75b6" draw:stroke="none" draw:textarea-vertical-align="middle"/></style:style>
<style:style style:name="gr4" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#70ad47" draw:stroke="solid" svg:stroke-color="#385723" svg:stroke-width="0.05cm"/></style:style>
<style:style style:name="P1" style:family="paragraph"><style:paragraph-properties fo:text-align="center"/></style:style>
<style:style style:name="P2" style:family="paragraph"><style:paragraph-properties fo:text-align="end"/></style:style>
<style:style style:name="T1" style:family="text"><style:text-properties fo:font-weight="bold" fo:font-size="24pt" fo:color="#ffffff" style:font-name="Lib"/></style:style>
<style:style style:name="T2" style:family="text"><style:text-properties fo:font-style="italic" style:text-underline-style="solid"/></style:style>
<style:style style:name="T3" style:family="text"><style:text-properties fo:color="#c00000" fo:font-size="32pt"/></style:style>"##;

    /// An `.odp` package with the shared styles, `pages` (`draw:page` elements)
    /// and the pictures `Pictures/<name>`.
    pub fn odp_package(pages: &str, pictures: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let content = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content {} xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.3"><office:font-face-decls><style:font-face style:name="Lib" svg:font-family="'Liberation Sans'"/></office:font-face-decls><office:automatic-styles>{STYLES}</office:automatic-styles><office:body><office:presentation>{pages}</office:presentation></office:body></office:document-content>"#,
            crate::odt_write::XMLNS
        );
        let styles = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><office:document-styles {} office:version="1.3"><office:automatic-styles><style:page-layout style:name="PM1"><style:page-layout-properties fo:page-width="25.4cm" fo:page-height="19.05cm"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Default" style:page-layout-name="PM1"/></office:master-styles></office:document-styles>"#,
            crate::odt_write::XMLNS
        );
        let mut files: Vec<(String, &str, Vec<u8>)> = vec![
            ("content.xml".into(), "text/xml", content.into_bytes()),
            ("styles.xml".into(), "text/xml", styles.into_bytes()),
        ];
        for (name, data) in pictures {
            files.push((format!("Pictures/{name}"), "image/png", data.clone()));
        }
        let refs: Vec<(&str, &str, Vec<u8>)> = files
            .iter()
            .map(|(n, t, d)| (n.as_str(), *t, d.clone()))
            .collect();
        OdfPackage::write(MIME_ODP, &refs).unwrap_or_default()
    }

    /// A PNG of `w × h` pixels (generated).
    fn png(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(png::ColorType::Rgb);
            if let Ok(mut wr) = enc.write_header() {
                let px: Vec<u8> = (0..w * h)
                    .flat_map(|i| [rgb[0], rgb[1] ^ u8::try_from(i % 200).unwrap_or(0), rgb[2]])
                    .collect();
                let _ = wr.write_image_data(&px);
            }
        }
        out
    }

    const PAGE1: &str = r#"<draw:page draw:name="Một" draw:style-name="dp1" draw:master-page-name="Default">
  <draw:frame presentation:class="title" svg:x="1cm" svg:y="1cm" svg:width="20cm" svg:height="2cm"><draw:text-box><text:p>Tiêu đề</text:p></draw:text-box></draw:frame>
  <draw:custom-shape draw:style-name="gr1" svg:x="2cm" svg:y="4cm" svg:width="6cm" svg:height="3cm"><text:p text:style-name="P1"><text:span text:style-name="T1">Đậm</text:span> và <text:span text:style-name="T2">nghiêng</text:span></text:p><draw:enhanced-geometry draw:type="ellipse"/></draw:custom-shape>
  <draw:rect draw:style-name="gr2" draw:transform="rotate (-1.5707963267949) translate (12cm 4cm)" svg:width="4cm" svg:height="2cm"/>
  <draw:line svg:x1="1cm" svg:y1="9cm" svg:x2="5cm" svg:y2="8cm"/>
  <draw:frame svg:x="15cm" svg:y="6cm" svg:width="3cm" svg:height="3cm"><draw:image xlink:href="Pictures/a.png"/></draw:frame>
  <draw:frame presentation:class="outline" svg:x="1cm" svg:y="10cm" svg:width="20cm" svg:height="4cm"><draw:text-box><text:list><text:list-item><text:p>Mục 1</text:p><text:list><text:list-item><text:p>Mục 1.1</text:p></text:list-item></text:list></text:list-item></text:list></draw:text-box></draw:frame>
  <presentation:notes><draw:page-thumbnail presentation:class="page"/><draw:frame presentation:class="notes"><draw:text-box><text:p>Ghi chú</text:p></draw:text-box></draw:frame></presentation:notes>
</draw:page>"#;

    /// A styled `.odp`: page size, background, shapes, rotation, image, text styles.
    pub fn styled_odp() -> Vec<u8> {
        odp_package(PAGE1, &[("a.png", png(24, 16, [0x2E, 0x75, 0xB6]))])
    }

    /// The `.odp` corpus (`tests/corpus/slide/odf-odp-*`): hand-written ODF 1.3 XML.
    pub fn odp_corpus() -> Vec<(&'static str, Vec<u8>)> {
        let text = r#"<draw:page draw:name="Chữ" draw:master-page-name="Default"><draw:frame presentation:class="title" svg:x="1cm" svg:y="0.8cm" svg:width="23cm" svg:height="2.5cm"><draw:text-box><text:p text:style-name="P1"><text:span text:style-name="T3">Định dạng chữ</text:span></text:p></draw:text-box></draw:frame><draw:frame presentation:class="outline" svg:x="1cm" svg:y="4cm" svg:width="23cm" svg:height="9cm"><draw:text-box><text:list><text:list-item><text:p>Cấp 1 <text:span text:style-name="T2">nghiêng gạch chân</text:span></text:p><text:list><text:list-item><text:p>Cấp 2</text:p></text:list-item></text:list></text:list-item><text:list-item><text:p text:style-name="P2">Căn phải</text:p></text:list-item></text:list></draw:text-box></draw:frame><presentation:notes><draw:page-thumbnail presentation:class="page"/><draw:frame presentation:class="notes"><draw:text-box><text:p>Ghi chú trang chữ</text:p></draw:text-box></draw:frame></presentation:notes></draw:page>
<draw:page draw:name="Hộp chữ" draw:style-name="dp2" draw:master-page-name="Default"><draw:frame svg:x="2cm" svg:y="2cm" svg:width="10cm" svg:height="3cm"><draw:text-box><text:p>Hộp chữ tự do<text:line-break/>dòng hai</text:p></draw:text-box></draw:frame><draw:custom-shape draw:style-name="gr3" svg:x="13cm" svg:y="2cm" svg:width="8cm" svg:height="4cm"><text:p text:style-name="P1"><text:span text:style-name="T1">Chữ trắng đậm</text:span></text:p><draw:enhanced-geometry draw:type="round-rectangle"/></draw:custom-shape></draw:page>"#;
        let pictures = r#"<draw:page draw:name="Ảnh" draw:style-name="dp1" draw:master-page-name="Default"><draw:frame presentation:class="title" svg:x="1cm" svg:y="0.8cm" svg:width="23cm" svg:height="2.5cm"><draw:text-box><text:p>Ảnh và hình xoay</text:p></draw:text-box></draw:frame><draw:frame svg:x="1cm" svg:y="4cm" svg:width="8cm" svg:height="6cm"><draw:image xlink:href="Pictures/p1.png"/></draw:frame><draw:frame svg:x="10cm" svg:y="4cm" svg:width="4cm" svg:height="4cm"><draw:image xlink:href="Pictures/p2.png"/></draw:frame><draw:custom-shape draw:style-name="gr4" draw:transform="rotate (-0.523598775598) translate (16cm 4cm)" svg:width="6cm" svg:height="3cm"><draw:enhanced-geometry draw:type="right-arrow"/></draw:custom-shape><draw:custom-shape draw:style-name="gr1" svg:x="16cm" svg:y="10cm" svg:width="4cm" svg:height="4cm"><draw:enhanced-geometry draw:type="star5"/></draw:custom-shape><presentation:notes><draw:page-thumbnail presentation:class="page"/><draw:frame presentation:class="notes"><draw:text-box><text:p>Ảnh tự sinh</text:p></draw:text-box></draw:frame></presentation:notes></draw:page>"#;
        vec![
            ("slide/odf-odp-01-shapes.odp", styled_odp()),
            ("slide/odf-odp-02-text-styles.odp", odp_package(text, &[])),
            (
                "slide/odf-odp-03-pictures-rotation.odp",
                odp_package(
                    pictures,
                    &[
                        ("p1.png", png(40, 30, [0xC0, 0x30, 0x10])),
                        ("p2.png", png(20, 20, [0x10, 0x90, 0x40])),
                    ],
                ),
            ),
        ]
    }

    /// `BO_WRITE_CORPUS=1 cargo test -p bo-odf odp_corpus` writes the files;
    /// otherwise the committed ones must read like the generator's output.
    #[test]
    fn odp_corpus_files() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus");
        for (name, bytes) in odp_corpus() {
            let path = dir.join(name);
            if std::env::var_os("BO_WRITE_CORPUS").is_some() {
                std::fs::write(&path, &bytes).unwrap();
                continue;
            }
            let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(
                read_odp_deck(&file).unwrap(),
                read_odp_deck(&bytes).unwrap(),
                "{name}"
            );
        }
    }

    #[test]
    fn reads_shapes_styles_and_pictures() {
        let d = read_odp_deck(&styled_odp()).unwrap();
        let cm = |v: f64| emu(Some(&format!("{v}cm"))).unwrap();
        assert_eq!((d.width, d.height), (9_144_000, 6_858_000));
        let s = &d.slides[0];
        assert_eq!(s.background.as_deref(), Some("EEEEEE"));
        assert_eq!(s.shapes.len(), 6);
        assert_eq!(s.shapes[0].class.as_deref(), Some("title"));
        let e = &s.shapes[1];
        assert_eq!(e.geometry, "ellipse");
        assert_eq!(e.fill, Paint::Solid("C00000".into()));
        assert_eq!(e.stroke, Paint::Solid("000000".into()));
        assert_eq!(e.stroke_width, Some(cm(0.1)));
        assert_eq!(e.anchor.as_deref(), Some("ctr"));
        let p = &e.paragraphs[0];
        assert_eq!(p.align.as_deref(), Some("ctr"));
        assert_eq!(p.runs[0].text, "Đậm");
        assert!(p.runs[0].bold);
        assert_eq!(p.runs[0].size, Some(2400));
        assert_eq!(p.runs[0].color.as_deref(), Some("FFFFFF"));
        assert_eq!(p.runs[0].font.as_deref(), Some("Liberation Sans"));
        assert_eq!(p.runs[1].text, " và ");
        assert!(p.runs[2].italic && p.runs[2].underline);
        // Rotated rect: inherits gr1 but switches fill/stroke off; 90° clockwise.
        let r = &s.shapes[2];
        assert_eq!(r.fill, Paint::None);
        assert_eq!(r.rotation, 90 * 60_000);
        assert_eq!((r.cx, r.cy), (cm(4.0), cm(2.0)));
        let l = &s.shapes[3];
        assert_eq!(l.geometry, "line");
        assert_eq!(
            (l.x, l.y, l.cx, l.cy),
            (cm(1.0), cm(8.0), cm(5.0) - cm(1.0), cm(9.0) - cm(8.0))
        );
        assert_eq!(
            s.shapes[4].image.as_ref().map(|i| i.1.as_str()),
            Some("png")
        );
        let o = &s.shapes[5];
        assert_eq!(o.paragraphs.len(), 2);
        assert!(o.paragraphs[0].bullet);
        assert_eq!(o.paragraphs[1].level, 1);
        assert_eq!(s.notes, vec!["Ghi chú"]);
    }

    #[test]
    fn plain_odp_still_reads() {
        let d = read_odp_deck(&crate::odp::tests::sample_bytes()).unwrap();
        assert_eq!(d.slides.len(), 2);
        assert_eq!(d.slides[0].notes, vec!["Ghi chú"]);
    }
}
