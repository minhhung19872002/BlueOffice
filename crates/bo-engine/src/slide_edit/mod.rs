//! BlueSlide editing (prompt §6 Phase 4) over the JSON bridge (ADR-0008).
//!
//! The presentation model stays the single source of truth inside the
//! engine. Hosts send a [`SlideCommand`] and receive a [`SlideEditResult`]:
//! the selection with its geometry and handles, ribbon state, the slides whose
//! display list changed and — for drag previews — the snapped boxes and smart
//! guide lines.
//!
//! Every change is a transaction of invertible [`ops::SlideOp`]s: undo/redo is
//! unlimited and exact. Edited shapes are regenerated from the model, which
//! keeps their unknown children (`Extra`) in place, so saving stays lossless for
//! everything that was not touched.

pub mod a11y;
pub mod a11y_check;
pub mod action;
pub mod album;
pub mod anim_build;
pub mod anim_text;
pub mod arrange;
mod autocorrect;
pub mod background;
pub mod background_styles;
pub mod build;
pub mod bullets;
pub mod chart;
pub(crate) mod chart_book;
pub mod chart_kinds;
pub mod chart_source;
pub mod clip;
mod clip_drawing;
pub mod clip_xfer;
pub mod collab;
mod comment_copy;
pub mod comments;
pub mod connect;
mod copy_timing;
mod cover;
pub mod defaults;
pub mod designer;
pub mod draw;
mod duplicate;
pub mod effects;
pub(crate) mod equation;
mod fill_placeholder;
pub(crate) mod fit;
mod font_scale;
pub mod freeform;
pub mod geom;
pub mod guides;
pub mod hf;
pub mod hit;
pub mod ink;
mod ink_convert;
pub mod ink_recognize;
mod inspect_cmd;
pub mod keep_source;
mod layout_look;
pub mod master;
pub mod master_elements;
pub mod math;
pub mod media;
pub mod media_playback;
pub mod model3d;
pub mod morph;
pub mod morph_outline;
pub mod ole;
pub mod ops;
pub mod outline;
pub mod page_master;
mod para_move;
pub mod picture;
mod picture_style;
pub mod present;
pub mod prompts;
pub mod record;
pub mod record_ink;
mod record_timing;
pub mod replace_fonts;
mod reset;
pub mod reuse;
pub mod rich;
pub mod sections;
pub mod shape_box;
mod shape_names;
pub mod shape_paint;
pub mod shape_props;
pub mod show;
pub mod smartart;
mod solid;
pub mod spell;
mod standard_layouts;
pub mod style_cmds;
pub mod table;
pub mod table_cmds;
pub mod tabs;
pub mod text;
pub mod text_fx;
pub mod textures;
mod theme_library;
mod theme_look;
mod theme_media;
mod theme_parts;
mod to_smartart;
mod turn;
mod typed_lang;
pub mod video;
pub mod view_props;
pub mod views;
pub mod zoom;
mod zoom_paste;
mod zoom_summary;

use crate::{DocInfo, Engine, EngineError};
use bo_model::slide::{Fill, Presentation, Rel, RunProps, ShapeNode, TextBody, TextRun, Xfrm};
use bo_pptx::inherit::{chain, clr_map_of, theme_of, Level, TextStyleStack};
use bo_pptx::own_parts::{is_frame_part, Copier};
use geom::{
    find, handles, hit_test, map_box, node_xfrm, place_slide, pointer_angle, resize_box, BoxR,
    Handle, HandleKind, Placed, Rect, EMU_PT,
};
use guides::{Edges, Guide};
use ops::{OpError, SlideOp, Tx};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use text::{Align, FormatState, TextFormat};

/// Hit-test tolerance in points (thin lines stay clickable).
const HIT_TOLERANCE: f64 = 3.0;

/// The selection: current slide and selected shape ids (`cNvPr@id`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlideSel {
    /// 0-based index of the current slide.
    pub slide: usize,
    /// Selected shape ids (`cNvPr@id`), in selection order.
    pub ids: Vec<u32>,
}

/// Interactive transform of the selection.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Transform {
    /// Move by (dx, dy) points.
    Move {
        /// Horizontal distance in points.
        dx: f64,
        /// Vertical distance in points.
        dy: f64,
    },
    /// Drag a resize handle by (dx, dy) points.
    Resize {
        /// Which handle is dragged.
        handle: HandleKind,
        /// Horizontal drag distance in points.
        dx: f64,
        /// Vertical drag distance in points.
        dy: f64,
        /// Keep the aspect ratio (Shift held).
        #[serde(default)]
        keep_aspect: bool,
    },
    /// Drag a resize handle with the centre of the selection staying in place (Ctrl held).
    ResizeCenter {
        /// Which handle is dragged.
        handle: HandleKind,
        /// Horizontal drag distance in points.
        dx: f64,
        /// Vertical drag distance in points.
        dy: f64,
        /// Keep the aspect ratio (Shift held).
        #[serde(default)]
        keep_aspect: bool,
    },
    /// Drag the rotation handle to slide point (x, y); `step` snaps to 15°.
    Rotate {
        /// Pointer x in slide points.
        x: f64,
        /// Pointer y in slide points.
        y: f64,
        /// Snap the angle to 15° steps (Shift held).
        #[serde(default)]
        step: bool,
    },
}

/// Z-order changes (§19.3.1.45 spTree: later siblings are drawn on top).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ZOrder {
    /// Bring to front (topmost).
    Front,
    /// Send to back (bottommost).
    Back,
    /// Bring forward one step.
    Forward,
    /// Send backward one step.
    Backward,
}

/// Alignment of shapes (to the slide for one shape, to the selection otherwise).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AlignTo {
    /// Align left edges.
    Left,
    /// Align horizontal centres.
    Center,
    /// Align right edges.
    Right,
    /// Align top edges.
    Top,
    /// Align vertical middles.
    Middle,
    /// Align bottom edges.
    Bottom,
}

/// Distribution axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Axis {
    /// Equal horizontal gaps.
    Horizontal,
    /// Equal vertical gaps.
    Vertical,
}

fn yes() -> bool {
    true
}
fn default_tolerance() -> f64 {
    4.0
}
fn default_site_tolerance() -> f64 {
    10.0
}

/// A slide editing command.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SlideCommand {
    /// Current state, nothing changes.
    State,
    /// Document properties of the File › Info page (CORE-UI-002) in `docProperties`.
    DocProperties,
    /// Set the editable document properties (written when the deck is next saved).
    SetDocProperties {
        /// Fields to change (absent: unchanged, empty: removed).
        props: crate::props::PropsEdit,
    },
    /// Check document (CORE-INSPECT-001): inspector, accessibility and
    /// compatibility report in `inspection`.
    Inspect,
    /// Remove what the inspector found in `categories` (slides, objects, notes:
    /// one undo step; package parts on the next save).
    InspectRemove {
        /// Inspector categories.
        categories: Vec<crate::inspect::Category>,
    },
    /// Cancel queued package-level removals.
    InspectKeep {
        /// Inspector categories.
        categories: Vec<crate::inspect::Category>,
    },
    /// Accessibility quick fix (alternative text, table header row); one undo step.
    InspectFix {
        /// The fix.
        fix: crate::inspect::Fix,
    },
    /// The current deck's theme (first master) as a `.thmx` file (`design.themeFile`,
    /// base64; CORE-FMT-001). Apply one with `applyTheme { file }`.
    SaveThemeFile,
    /// The open presentation in another file format (CORE-FMT-003) → `file`
    /// (base64): `xml` (Flat OPC of the `.pptx` package) or `odp` (ODF 1.3 presentation,
    /// the slides flattened to what they show; the organization's default format).
    ExportFile {
        /// `xml` or `odp`.
        format: String,
    },
    /// Package variant of the next saves by file extension (`pptx`, `pptm`, `potx`,
    /// `potm`, `ppsx`, `ppsm`; CORE-FMT-001). A macro-free variant drops the VBA
    /// project on save.
    SaveFormat {
        /// File extension without the dot.
        ext: String,
    },
    /// Password for the next `.pptx` saves ([MS-OFFCRYPTO] Agile Encryption);
    /// empty or absent removes it.
    SetSavePassword {
        /// The password; `None` or empty saves unencrypted.
        #[serde(default)]
        password: Option<String>,
    },
    /// Make `slide` current (clears the selection).
    GoTo {
        /// 0-based slide index.
        slide: usize,
    },
    /// Select shapes by id on the current slide (replaces the selection).
    Select {
        /// Shape ids (`cNvPr@id`).
        ids: Vec<u32>,
    },
    /// Select every top-level shape of the current slide.
    SelectAll,
    /// Marquee: select the top-level shapes lying entirely inside `rect`
    /// (`extend` adds them to the selection).
    SelectRect {
        /// Marquee rectangle in slide points.
        rect: Rect,
        /// Add to the current selection instead of replacing it.
        #[serde(default)]
        extend: bool,
    },
    /// Select the next (or previous) shape in z-order (Tab / Shift+Tab).
    SelectNext {
        /// Select the previous shape instead (Shift+Tab).
        #[serde(default)]
        back: bool,
    },
    /// Select the topmost shape at a slide point; `extend` (Shift) toggles it;
    /// `deep` selects inside groups.
    Click {
        /// Point x in slide points.
        x: f64,
        /// Point y in slide points.
        y: f64,
        /// Toggle the hit shape in the selection (Shift held).
        #[serde(default)]
        extend: bool,
        /// Select inside groups instead of the whole group.
        #[serde(default)]
        deep: bool,
    },
    /// Shapes at a point (topmost first), selection unchanged.
    HitTest {
        /// Point x in slide points.
        x: f64,
        /// Point y in slide points.
        y: f64,
        /// Hit shapes inside groups.
        #[serde(default)]
        deep: bool,
    },
    /// Move / resize / rotate the selection; `preview` only computes the
    /// result (boxes and smart guides) without changing the deck.
    Transform {
        /// Move, resize or rotate.
        transform: Transform,
        /// Snap to smart guides (other shapes, slide edges and centre).
        #[serde(default = "yes")]
        snap: bool,
        /// Snap distance in points.
        #[serde(default = "default_tolerance")]
        tolerance: f64,
        /// Only compute the preview; the deck is not changed.
        #[serde(default)]
        preview: bool,
    },
    /// Delete the selected shapes.
    Delete,
    /// Duplicate the selected shapes (offset by 12 points, or by as much as the copies made
    /// before were moved).
    Duplicate,
    /// Change the z-order of the selected shapes.
    ZOrder {
        /// Where the shapes move in the stacking order.
        to: ZOrder,
    },
    /// Group the selected shapes.
    Group,
    /// Ungroup the selected groups.
    Ungroup,
    /// Align the selected shapes.
    Align {
        /// Which edge or centre to align.
        to: AlignTo,
    },
    /// Distribute the selected shapes evenly.
    Distribute {
        /// Distribution direction.
        axis: Axis,
    },
    /// Preset shape (§20.1.10.56 ST_ShapeType, e.g. `rect`, `ellipse`, `rightArrow`).
    InsertShape {
        /// Preset geometry name.
        preset: String,
        /// Box in slide points; `None` = a default size centred on the slide.
        #[serde(default)]
        rect: Option<Rect>,
    },
    /// Insert a text box.
    InsertTextBox {
        /// Initial text.
        #[serde(default)]
        text: String,
        /// Box in slide points; `None` = a default size centred on the slide.
        #[serde(default)]
        rect: Option<Rect>,
    },
    /// Insert a table.
    InsertTable {
        /// Number of rows.
        rows: usize,
        /// Number of columns.
        cols: usize,
        /// Box in slide points; `None` = a default size centred on the slide.
        #[serde(default)]
        rect: Option<Rect>,
    },
    /// Replace the text of a shape (`\n` paragraphs, `\u{b}` line breaks).
    /// `merge` joins the change with the previous typing in the same shape
    /// (one undo step); `sel` is the text selection afterwards (UTF-16).
    SetText {
        /// Shape id; `None` = the selected shape.
        #[serde(default)]
        id: Option<u32>,
        /// New text in the editing format.
        text: String,
        /// Join with the previous typing in the same shape (one undo step).
        #[serde(default)]
        merge: bool,
        /// Text selection `[start, end]` afterwards, UTF-16 offsets.
        #[serde(default)]
        sel: Option<[usize; 2]>,
        /// Text of table cell `[row, col]` of table `id` instead of the shape's.
        #[serde(default)]
        cell: Option<[usize; 2]>,
        /// Input language of the keyboard (`en-US`), when the app knows it.
        #[serde(default)]
        lang: Option<String>,
    },
    /// Format the text selection (`range`, UTF-16, or the current text
    /// selection) or — outside text editing — the whole text of the selection.
    FormatText {
        /// Character / paragraph properties to set; absent fields are kept.
        format: TextFormat,
        /// `[start, end]` UTF-16 offsets; `None` = the current text selection.
        #[serde(default)]
        range: Option<[usize; 2]>,
    },
    /// Move the paragraphs of the text selection one place up or down (Alt+Shift+↑ / ↓).
    MoveParagraphs {
        /// Towards the first paragraph.
        up: bool,
    },
    /// Format painter, first half: remember the character formatting at the caret (or of the
    /// selected text) and, with a shape selected, its fill, outline and effects (§20.1.2.2.35
    /// spPr) and style (§19.3.1.46 style). Changes nothing.
    CopyFormat,
    /// Format painter, second half: apply what `copyFormat` took to the selected text (the
    /// word at a collapsed caret) or to the selected shapes and all their text.
    PasteFormat,
    /// Header and footer placeholders of slides (Insert › Header & Footer).
    HeaderFooter {
        /// What the slides show.
        spec: hf::HfSpec,
        /// Slides (0-based); absent = the current slide.
        #[serde(default)]
        slides: Option<Vec<usize>>,
        /// Every slide of the deck.
        #[serde(default)]
        all: bool,
    },
    /// The header and footer of the current slide (answer in `headerFooter`).
    HeaderFooterInfo,
    /// Boxes of the current slide's top-level shapes, bottom to top, each with the boxes a
    /// click hits (a group: its shapes): the editor hit-tests a click before the engine
    /// answers (answer in `shapeBoxes`). Changes nothing.
    ShapeBoxes,
    /// Start / move the text selection inside a shape (UTF-16 offsets).
    TextSelect {
        /// Shape id; `None` = the selected shape.
        #[serde(default)]
        id: Option<u32>,
        /// Selection anchor, UTF-16 offset into the shape text.
        start: usize,
        /// Selection focus, UTF-16 offset into the shape text.
        end: usize,
        /// Table cell `[row, col]` of table `id`.
        #[serde(default)]
        cell: Option<[usize; 2]>,
    },
    /// Place the caret at a slide point of the edited shape (`extend` = Shift).
    TextHit {
        /// Point x in slide points.
        x: f64,
        /// Point y in slide points.
        y: f64,
        /// Extend the text selection (Shift held).
        #[serde(default)]
        extend: bool,
    },
    /// Edit the text of the table cell at a slide point on the canvas (caret at the
    /// point; the table is the selected one).
    CellTextHit {
        /// Point x in slide points.
        x: f64,
        /// Point y in slide points.
        y: f64,
    },
    /// Edit the next (or previous, `back`) cell of the table whose cell text is edited,
    /// its text selected (Tab / Shift+Tab).
    CellNext {
        /// Go to the previous cell instead (Shift+Tab).
        #[serde(default)]
        back: bool,
    },
    /// Leave text editing.
    TextExit,
    /// Select cells `(r0, c0)..=(r1, c1)` of a table (default: the selected one).
    TableSelect {
        /// Table shape id; `None` = the selected table.
        #[serde(default)]
        id: Option<u32>,
        /// First row (0-based).
        r0: usize,
        /// First column (0-based).
        c0: usize,
        /// Last row (0-based, inclusive); `None` = `r0`.
        #[serde(default)]
        r1: Option<usize>,
        /// Last column (0-based, inclusive); `None` = `c0`.
        #[serde(default)]
        c1: Option<usize>,
    },
    /// Select the cell at a slide point (`extend` = Shift grows the range).
    TableHit {
        /// Point x in slide points.
        x: f64,
        /// Point y in slide points.
        y: f64,
        /// Grow the cell range (Shift held).
        #[serde(default)]
        extend: bool,
    },
    /// Text of a cell (default: the first selected cell); `merge` joins typing.
    SetCellText {
        /// 0-based row; `None` = the first selected cell's row.
        #[serde(default)]
        row: Option<usize>,
        /// 0-based column; `None` = the first selected cell's column.
        #[serde(default)]
        col: Option<usize>,
        /// New cell text.
        text: String,
        /// Join with the previous typing in the same cell (one undo step).
        #[serde(default)]
        merge: bool,
    },
    /// Insert a row above (or `below`) the selected cells.
    TableInsertRow {
        /// Insert below instead of above.
        #[serde(default)]
        below: bool,
    },
    /// Insert a column left (or `right`) of the selected cells.
    TableInsertCol {
        /// Insert to the right instead of the left.
        #[serde(default)]
        right: bool,
    },
    /// Delete the rows of the selected cells.
    TableDeleteRows,
    /// Delete the columns of the selected cells.
    TableDeleteCols,
    /// Merge the selected cells.
    TableMerge,
    /// Split the selected merged cell.
    TableSplit,
    /// Fill of the selected cells: `RRGGBB` or `None` (back to the style).
    TableFill {
        /// Fill colour `RRGGBB`; `None` uses the table style.
        color: Option<String>,
    },
    /// Table style options (§21.1.3.15 tblPr firstRow / bandRow).
    TableOptions {
        /// Emphasize the header row; `None` keeps it.
        #[serde(default)]
        first_row: Option<bool>,
        /// Banded rows; `None` keeps them.
        #[serde(default)]
        band_row: Option<bool>,
        /// Emphasize the total row; `None` keeps it.
        #[serde(default)]
        last_row: Option<bool>,
        /// Emphasize the first column; `None` keeps it.
        #[serde(default)]
        first_col: Option<bool>,
        /// Emphasize the last column; `None` keeps it.
        #[serde(default)]
        last_col: Option<bool>,
        /// Banded columns; `None` keeps them.
        #[serde(default)]
        band_col: Option<bool>,
    },
    /// Leave table cell selection.
    TableExit,
    /// Drag adjust handle `index` of the selected preset shape to slide point
    /// (x, y) (§20.1.9.5 avLst); `merge` joins the previous drag step.
    Adjust {
        /// 0-based adjust handle index.
        index: usize,
        /// Pointer x in slide points.
        x: f64,
        /// Pointer y in slide points.
        y: f64,
        /// Join with the previous drag step (one undo step).
        #[serde(default)]
        merge: bool,
    },
    /// Drag end `end` (0 = start, 1 = end) of the selected connector to (x, y):
    /// it attaches to the nearest connection site within `tolerance` points.
    ConnectorEnd {
        /// Which end: 0 = start, 1 = end.
        end: usize,
        /// Pointer x in slide points.
        x: f64,
        /// Pointer y in slide points.
        y: f64,
        /// Join with the previous drag step (one undo step).
        #[serde(default)]
        merge: bool,
        /// Snap distance to connection sites, in points.
        #[serde(default = "default_site_tolerance")]
        tolerance: f64,
    },
    /// Connect the two selected shapes with a connector between their
    /// nearest connection sites (`preset` default `straightConnector1`).
    InsertConnector {
        /// Connector preset (`straightConnector1`, `bentConnector3`, …).
        #[serde(default)]
        preset: Option<String>,
    },
    /// Edit points: turn the selected shape's outline into a freeform (custom
    /// geometry with literal coordinates, ECMA-376 Part 1, §20.1.9.8 custGeom).
    ConvertToFreeform,
    /// Edit a point or segment of the selected freeform (converted first when
    /// needed); `merge` joins the previous drag step (one undo step).
    EditPoint {
        /// The edit.
        edit: freeform::PointEdit,
        /// Join with the previous drag step (one undo step).
        #[serde(default)]
        merge: bool,
    },
    /// Merge the selected shapes (two or more) into freeforms.
    MergeShapes {
        /// Union, combine, fragment, intersect or subtract.
        op: freeform::MergeOp,
    },
    /// Shape effects and WordArt of the selected shapes (CORE-SHAPE-002): reflection, soft
    /// edges, 3-D rotation, text warp, text outline and fill; or the warp gallery previews.
    ShapeEffects {
        /// The edit.
        op: effects::EffectOp,
    },
    /// Copy the selected shapes to the internal clipboard (full shapes and
    /// the pictures they use); the result carries text and a PNG for the
    /// system clipboard.
    Copy,
    /// Copy, then delete the selection.
    Cut,
    /// Paste the clipboard: shapes onto the current slide (offset when pasted
    /// where they came from), slides after the current one.
    Paste {
        /// Shapes only: replace theme colours and fonts by the values they had
        /// on the source slide (keep source formatting) instead of taking the
        /// destination's theme.
        #[serde(default)]
        keep_source: bool,
    },
    /// Take the shapes of a drawing another program copied (base64 of the package office
    /// programs share) onto the internal clipboard, for `paste`; `noClip` when it holds none.
    TakeDrawing {
        /// The package, base64.
        drawing: String,
    },
    /// The copied slides as the presentation other programs take (`clipboard.slides`).
    ClipSlides,
    /// Take the slides of a presentation another program copied (base64) onto the internal
    /// clipboard, for `paste`; `noClip` when it holds none.
    TakeSlides {
        /// The package, base64.
        slides: String,
    },
    /// Copy slides (default: the current one).
    CopySlides {
        /// 0-based slide indices; `None` = the current slide.
        #[serde(default)]
        indices: Option<Vec<usize>>,
    },
    /// Cut slides (default: the current one): copy, then delete them.
    CutSlides {
        /// 0-based slide indices; `None` = the current slide.
        #[serde(default)]
        indices: Option<Vec<usize>>,
    },
    /// Insert slides of the deck read by `reuseOpen` after the current slide
    /// (SLIDE-ALBUM-001, see [`reuse`]).
    ReuseSlides {
        /// 0-based slide indices of the source deck, in insertion order.
        indices: Vec<usize>,
        /// Keep source formatting: the slides bring their own layout, master
        /// and theme instead of taking a matching layout of this deck.
        #[serde(default)]
        keep_source: bool,
    },
    /// `RRGGBB` or `None` for no fill.
    SetFill {
        /// Fill colour of the selected shapes.
        color: Option<String>,
    },
    /// `RRGGBB` or `None` for no line; width in points.
    SetLine {
        /// Line colour of the selected shapes.
        color: Option<String>,
        /// Line width in points; `None` keeps it.
        #[serde(default)]
        width: Option<f64>,
    },
    /// New slide after `after` (default: current) from `layout` (default: like the current one).
    AddSlide {
        /// 0-based slide index to insert after; `None` = the current slide.
        #[serde(default)]
        after: Option<usize>,
        /// 0-based layout index (see `layouts`); `None` = the current slide's layout.
        #[serde(default)]
        layout: Option<usize>,
    },
    /// Delete a slide (default: the current one).
    DeleteSlide {
        /// 0-based slide index; `None` = the current slide.
        #[serde(default)]
        index: Option<usize>,
    },
    /// Duplicate a slide (default: the current one) after it.
    DuplicateSlide {
        /// 0-based slide index; `None` = the current slide.
        #[serde(default)]
        index: Option<usize>,
    },
    /// Move a slide to another position.
    MoveSlide {
        /// 0-based index of the slide to move.
        from: usize,
        /// 0-based index it moves to.
        to: usize,
    },
    /// Replace the speaker notes of a slide.
    SetNotes {
        /// 0-based slide index; `None` = the current slide.
        #[serde(default)]
        slide: Option<usize>,
        /// Notes text in the editing format (`\n` paragraphs).
        text: String,
    },
    /// Transition of `slides` (default: the current one; `all`: every slide).
    SetTransition {
        /// 0-based slide indices; `None` = the current slide.
        #[serde(default)]
        slides: Option<Vec<usize>>,
        /// Apply to every slide of the presentation.
        #[serde(default)]
        all: bool,
        /// The transition to set (§19.3.1.50 transition).
        transition: show::TransitionSpec,
    },
    /// Add an effect for each selected shape (main sequence of the current slide).
    AddAnimation {
        /// Effect class, preset, timing and options of the new effect.
        #[serde(flatten)]
        spec: show::AnimSpec,
    },
    /// Change effect `index` of the current slide.
    SetAnimation {
        /// 0-based index of the effect in the main sequence.
        index: usize,
        /// New effect settings.
        #[serde(flatten)]
        spec: show::AnimSpec,
    },
    /// Remove effect `index` of the current slide.
    RemoveAnimation {
        /// 0-based index of the effect in the main sequence.
        index: usize,
    },
    /// Move effect `from` to position `to` of the sequence.
    MoveAnimation {
        /// Current 0-based position of the effect.
        from: usize,
        /// New 0-based position of the effect.
        to: usize,
    },
    /// Animation painter: give each selected shape the effects of shape `from` in place of its own.
    CopyAnimations {
        /// Shape id (`cNvPr@id`) whose effects are copied.
        from: u32,
        /// 0-based slide of that shape; `None` = the current one.
        #[serde(default)]
        slide: Option<usize>,
    },
    /// What the slide show needs to play `slide` (layers, effects, media); read-only.
    Show {
        /// 0-based slide index.
        slide: usize,
    },
    /// Create (`id` = `None`) or change a custom show (§19.2.1.6 custShow).
    SetCustomShow {
        /// Id of the show to change; `None` creates one.
        #[serde(default)]
        id: Option<u32>,
        /// Name of the show.
        name: String,
        /// 0-based slides in playing order.
        slides: Vec<usize>,
    },
    /// Delete a custom show.
    DeleteCustomShow {
        /// `custShow@id`.
        id: u32,
    },
    /// Change the show setup (§19.2.1.30 showPr).
    SetShowSetup {
        /// The new setup.
        setup: present::ShowSetup,
    },
    /// Rehearsed or typed timings (§19.3.1.50 transition@advTm), one undo step.
    SetTimings {
        /// Timing of each slide to change.
        timings: Vec<present::SlideTiming>,
        /// Also turn "use timings" on or off.
        #[serde(default)]
        use_timings: Option<bool>,
    },
    /// Hide slides from the show / show them again (§19.3.1.38 sld@show).
    HideSlides {
        /// Slides (0-based); absent = the current slide.
        #[serde(default)]
        slides: Option<Vec<usize>>,
        /// `true` hides, `false` shows; absent toggles.
        #[serde(default)]
        hidden: Option<bool>,
    },
    /// Hyperlink of the selected shapes in the show (§21.1.2.3.5 hlinkClick).
    SetShowLink {
        /// What clicking the shape does.
        action: present::LinkAction,
    },
    /// Keep the ink drawn in the show as freeform shapes.
    KeepInk {
        /// Strokes per slide.
        ink: Vec<present::InkSlide>,
        /// Base name of the new shapes.
        #[serde(default)]
        name: String,
    },
    /// Insert a chart (`column`, `bar`, `line`, `area`, `pie`, `doughnut`).
    InsertChart {
        /// Chart type (see above).
        kind: String,
        /// Series by series, the types of the kind `comboCustom`.
        #[serde(default)]
        combo: Option<Vec<chart_kinds::ComboSeries>>,
        /// Chart title; `None` = no title.
        #[serde(default)]
        title: Option<String>,
        /// Category/series grid; `None` = a sample grid.
        #[serde(default)]
        data: Option<chart::ChartData>,
        /// `r` | `l` | `t` | `b` | `tr` | `none` (default: bottom, right for pies).
        #[serde(default)]
        legend: Option<String>,
        /// Frame of the chart in points; `None` = a default frame on the slide.
        #[serde(default)]
        rect: Option<Rect>,
        /// Chart template to format the new chart with (CORE-CHART-007).
        #[serde(default)]
        template: Option<bo_sheet::chart_style::ChartTemplate>,
        /// Titles the template adds (localised by the UI).
        #[serde(default)]
        texts: bo_sheet::chart_style::LayoutTexts,
    },
    /// Chart Design gallery of chart `id` (default: the selected one): previews of the chart
    /// styles and quick layouts, colour variations from the theme, and the chart's template
    /// (in the result's `chartGallery`; read-only).
    ChartGallery {
        /// Shape id of the chart's graphic frame; `None` = the selected chart.
        #[serde(default)]
        id: Option<u32>,
        /// Preview width in points (default 96).
        #[serde(default)]
        width: Option<f64>,
        /// Preview height in points (default 64).
        #[serde(default)]
        height: Option<f64>,
    },
    /// Picture of the chart `insertChart` would insert (in the result's `chartPreview`; read-only).
    ChartPreview(chart::PreviewSpec),
    /// The equations of a box in the linear format and the templates of new ones (in the result's
    /// `equation`; read-only).
    Equation {
        /// Shape id (default: the selected one).
        #[serde(default)]
        id: Option<u32>,
    },
    /// Insert a box with an equation typed as UnicodeMath or LaTeX.
    InsertEquation {
        /// The equation text.
        text: String,
        /// LaTeX rather than UnicodeMath.
        #[serde(default)]
        latex: bool,
        /// Box in points. Default: in the text being edited or of the selected shape, else a box
        /// of its own near the middle of the slide.
        #[serde(default)]
        rect: Option<Rect>,
    },
    /// New content of an equation; its size and colour stay.
    SetEquation {
        /// Shape id (default: the selected one).
        #[serde(default)]
        id: Option<u32>,
        /// Which equation of the box, from 0.
        #[serde(default)]
        index: usize,
        /// The equation text.
        text: String,
        /// LaTeX rather than UnicodeMath.
        #[serde(default)]
        latex: bool,
    },
    /// The cells of the embedded workbook chart `id` (default: the selected one) plots, or would
    /// plot over `range` (in the result's `chartSource`; read-only).
    ChartSource {
        /// Shape id of the chart's graphic frame; `None` = the selected chart.
        #[serde(default)]
        id: Option<u32>,
        /// Range to read (`=Sheet1!$A$1:$D$5`); `None` = the chart's present data.
        #[serde(default)]
        range: Option<String>,
        /// Each row of the range is a series; `None` = as now.
        #[serde(default)]
        by_row: Option<bool>,
    },
    /// Plot other cells of the embedded workbook; with no field given, the values of the present
    /// ones are read again (Refresh Data).
    SetChartSource {
        /// Shape id of the chart's graphic frame; `None` = the selected chart.
        #[serde(default)]
        id: Option<u32>,
        /// The range, or the series and labels.
        #[serde(flatten)]
        spec: chart_source::SourceSpec,
    },
    /// Insert a SmartArt from the BlueOffice layout library (CORE-SMART-003).
    InsertSmartArt {
        /// Layout category: `list` | `process` | `cycle` | `hierarchy` | `matrix` | `pyramid` |
        /// `relationship`.
        layout: String,
        /// Text outline (one node per line, `level` 0 = top).
        items: Vec<smartart::SmartItem>,
        /// Colours: `colorful` (default) | `blue` | `green` | `orange` | `purple` | `gray`.
        #[serde(default)]
        colors: Option<String>,
        /// Look: `fill` (default) | `outline`.
        #[serde(default)]
        style: Option<String>,
        /// Frame in points; `None` = a default frame on the slide.
        #[serde(default)]
        rect: Option<Rect>,
    },
    /// Change the text outline and/or layout of SmartArt `id` (default: the selected one).
    SetSmartArt {
        /// Shape id of the frame; `None` = the selected SmartArt.
        #[serde(default)]
        id: Option<u32>,
        /// New layout category.
        #[serde(default)]
        layout: Option<String>,
        /// New text outline.
        #[serde(default)]
        items: Option<Vec<smartart::SmartItem>>,
        /// New colours.
        #[serde(default)]
        colors: Option<String>,
        /// New look.
        #[serde(default)]
        style: Option<String>,
        /// Lay out right to left (`None` keeps the direction).
        #[serde(default)]
        rtl: Option<bool>,
    },
    /// Replace SmartArt `id` (default: the selected one) by a group of ordinary shapes.
    SmartArtToShapes {
        /// Shape id of the frame; `None` = the selected SmartArt.
        #[serde(default)]
        id: Option<u32>,
    },
    /// Replace SmartArt `id` (default: the selected one) by a text box with its outline as a
    /// bulleted list.
    SmartArtToText {
        /// Shape id of the frame; `None` = the selected SmartArt.
        #[serde(default)]
        id: Option<u32>,
    },
    /// Change the text of one node of SmartArt `id` (default: the selected one): the edit of a
    /// node on the canvas, one undo step.
    SetSmartArtNodeText {
        /// Shape id of the frame; `None` = the selected SmartArt.
        #[serde(default)]
        id: Option<u32>,
        /// Index of the node in the text outline.
        node: usize,
        /// New text.
        text: String,
    },
    /// The node of SmartArt `id` (default: the selected one) at slide point (`x`, `y`), or node
    /// `node`: answers `smartartNode` (its index, text and the box showing it), nothing when the
    /// point is on no node.
    SmartArtNodeAt {
        /// Shape id of the frame; `None` = the selected SmartArt.
        #[serde(default)]
        id: Option<u32>,
        /// Slide point.
        #[serde(default)]
        x: Option<f64>,
        /// Slide point.
        #[serde(default)]
        y: Option<f64>,
        /// Index of the node in the text outline (instead of a point).
        #[serde(default)]
        node: Option<usize>,
    },
    /// Thumbnails of every layout of the library in `colors` / `style`: answers
    /// `smartartPreviews` (`[{ layout, svg }]`).
    SmartArtPreviews {
        /// Colours (default `colorful`).
        #[serde(default)]
        colors: Option<String>,
        /// Look (default `fill`).
        #[serde(default)]
        style: Option<String>,
        /// Thumbnail width in points (default 96).
        #[serde(default)]
        width: Option<f64>,
        /// Thumbnail height in points (default 64).
        #[serde(default)]
        height: Option<f64>,
        /// Draw this text outline instead of sample nodes (live preview of a layout).
        #[serde(default)]
        items: Option<Vec<smartart::SmartItem>>,
        /// Right to left.
        #[serde(default)]
        rtl: Option<bool>,
        /// Only this layout.
        #[serde(default)]
        layout: Option<String>,
        /// `colors` / `styles`: this layout in every colouring or look; `layout` of an answer is
        /// the name of the colouring or look then.
        #[serde(default)]
        of: Option<String>,
    },
    /// Change type, title, legend or data of chart `id` (default: the selected one).
    SetChart {
        /// Shape id of the chart's graphic frame; `None` = the selected chart.
        #[serde(default)]
        id: Option<u32>,
        /// Fields to change (absent = unchanged).
        #[serde(flatten)]
        spec: chart::ChartSpec,
    },
    /// New comment thread on the current slide, or a reply to thread `parent`
    /// ([MS-PPTX] modern comments).
    AddComment {
        /// Comment text.
        text: String,
        /// Author display name.
        #[serde(default)]
        author: String,
        /// Creation time (ISO 8601); now when omitted.
        #[serde(default)]
        date: Option<String>,
        /// Thread replied to.
        #[serde(default)]
        parent: Option<String>,
        /// @mentions in `text` (UTF-16 ranges; CORE-COMMENT-001).
        #[serde(default)]
        mentions: Vec<bo_model::mention::Mention>,
        /// Task assigned to a mentioned person.
        #[serde(default)]
        task: Option<bo_model::mention::CommentTask>,
    },
    /// Resolve (`done`) or reopen a thread of the current slide.
    ResolveComment {
        /// Thread id.
        id: String,
        /// Resolved.
        done: bool,
    },
    /// Delete a thread (with its replies) or one reply of the current slide.
    DeleteComment {
        /// Thread or reply id.
        id: String,
    },
    /// Delete every thread of the current slide, or of all slides (Review > Delete).
    DeleteComments {
        /// All slides.
        #[serde(default)]
        deck: bool,
    },
    /// A line or connector drawn from one point to another.
    InsertLine(draw::NewLine),
    /// An outline drawn point by point.
    InsertFreeform(draw::NewFreeform),
    /// The look of the selected object becomes the default of new shapes, text boxes or lines
    /// of this theme.
    SetShapeDefault,
    /// Query: the selected objects as a PNG (`clipboard.png`); the clipboard stays.
    SelectionPicture,
    /// Query: the threads of all slides, in order (Review > Next, in `commentList`).
    CommentList,
    /// Undo the last change.
    Undo,
    /// Redo the last undone change.
    Redo,
    /// Number of undo steps (in `history`; CORE-SCRIPT-001).
    HistoryLen,
    /// Join the undo steps after the first `since` into one (a BlueScript run is
    /// one undo step, CORE-SCRIPT-001); `history` = the length afterwards.
    MergeHistory {
        /// History length before the steps to join.
        since: usize,
    },
}

impl SlideCommand {
    /// Commands on the slide list, notes and timing do not apply to the
    /// masters and layouts shown by the master view.
    fn blocked_in_master_view(&self, clip: Option<&clip::Clip>) -> bool {
        match self {
            SlideCommand::AddSlide { .. }
            | SlideCommand::DeleteSlide { .. }
            | SlideCommand::DuplicateSlide { .. }
            | SlideCommand::MoveSlide { .. }
            | SlideCommand::CopySlides { .. }
            | SlideCommand::CutSlides { .. }
            | SlideCommand::ReuseSlides { .. }
            | SlideCommand::SetNotes { .. }
            | SlideCommand::SetTransition { .. }
            | SlideCommand::SetCustomShow { .. }
            | SlideCommand::SetTimings { .. }
            | SlideCommand::HideSlides { .. }
            | SlideCommand::HeaderFooter { .. }
            | SlideCommand::KeepInk { .. }
            | SlideCommand::AddAnimation { .. }
            | SlideCommand::AddComment { .. }
            | SlideCommand::DeleteComments { .. }
            | SlideCommand::SetShapeDefault
            | SlideCommand::InspectRemove { .. }
            | SlideCommand::InspectFix { .. } => true,
            SlideCommand::Paste { .. } => {
                matches!(clip.map(|c| &c.kind), Some(clip::ClipKind::Slides(_)))
            }
            _ => false,
        }
    }
    /// Commands that keep the caret in an equation.
    fn keeps_math(&self) -> bool {
        matches!(
            self,
            SlideCommand::State
                | SlideCommand::HistoryLen
                | SlideCommand::MergeHistory { .. }
                | SlideCommand::CommentList
                | SlideCommand::SelectionPicture
                | SlideCommand::ShapeBoxes
                | SlideCommand::Equation { .. }
                | SlideCommand::HeaderFooterInfo
                | SlideCommand::Undo
                | SlideCommand::Redo
        )
    }

    /// Commands that keep the text selection of the shape being edited.
    fn keeps_text_selection(&self) -> bool {
        matches!(
            self,
            SlideCommand::State
                | SlideCommand::HistoryLen
                | SlideCommand::MergeHistory { .. }
                | SlideCommand::SetText { .. }
                | SlideCommand::FormatText { .. }
                | SlideCommand::MoveParagraphs { .. }
                | SlideCommand::CopyFormat
                | SlideCommand::PasteFormat
                | SlideCommand::HeaderFooterInfo
                | SlideCommand::CommentList
                | SlideCommand::SelectionPicture
                | SlideCommand::ShapeBoxes
                | SlideCommand::Equation { .. }
                | SlideCommand::InsertEquation { .. }
                | SlideCommand::TextSelect { .. }
                | SlideCommand::TextHit { .. }
                | SlideCommand::CellTextHit { .. }
                | SlideCommand::CellNext { .. }
                | SlideCommand::Undo
                | SlideCommand::Redo
        )
    }

    /// Commands that keep the table cell selection.
    fn keeps_table_selection(&self) -> bool {
        matches!(
            self,
            SlideCommand::State
                | SlideCommand::HistoryLen
                | SlideCommand::MergeHistory { .. }
                | SlideCommand::TableSelect { .. }
                | SlideCommand::TableHit { .. }
                | SlideCommand::SetCellText { .. }
                | SlideCommand::TableInsertRow { .. }
                | SlideCommand::TableInsertCol { .. }
                | SlideCommand::TableDeleteRows
                | SlideCommand::TableDeleteCols
                | SlideCommand::TableMerge
                | SlideCommand::TableSplit
                | SlideCommand::TableFill { .. }
                | SlideCommand::TableOptions { .. }
                | SlideCommand::FormatText { .. }
                | SlideCommand::MoveParagraphs { .. }
                | SlideCommand::CopyFormat
                | SlideCommand::PasteFormat
                | SlideCommand::CommentList
                | SlideCommand::SelectionPicture
                | SlideCommand::HeaderFooterInfo
                | SlideCommand::ShapeBoxes
                | SlideCommand::SetText { .. }
                | SlideCommand::TextSelect { .. }
                | SlideCommand::TextHit { .. }
                | SlideCommand::CellTextHit { .. }
                | SlideCommand::CellNext { .. }
                | SlideCommand::TextExit
                | SlideCommand::Undo
                | SlideCommand::Redo
        )
    }
}

/// Add or replace the table styles part (ECMA-376 Part 1, §13.3.11).
fn ensure_part(tx: &mut Tx<'_>, part: bo_model::slide::RawPart) -> R<()> {
    ensure_part_as(tx, part, "tableStyles")
}

/// Add or replace a package part; a new one is also related from the presentation part by a
/// relationship of the type `rel`.
fn ensure_part_as(tx: &mut Tx<'_>, part: bo_model::slide::RawPart, rel: &str) -> R<()> {
    if let Some(i) = tx
        .pres
        .parts
        .iter()
        .position(|p| p.name.eq_ignore_ascii_case(&part.name))
    {
        let old = tx.pres.parts[i].clone();
        tx.op(SlideOp::Parts {
            index: i,
            remove: vec![old],
            insert: vec![part],
        })?;
        return Ok(());
    }
    let target = part.name.trim_start_matches("/ppt/").to_owned();
    let at = tx.pres.parts.len();
    tx.op(SlideOp::Parts {
        index: at,
        remove: vec![],
        insert: vec![part],
    })?;
    let before = ops::PresFields::of(tx.pres);
    if !before.rels.iter().any(|r| r.target == target) {
        let mut after = before.clone();
        let mut n = 1;
        let id = loop {
            let id = format!("rId{n}");
            let taken = tx.pres.info.rels.iter().any(|r| r.id == id)
                || tx.pres.slides.iter().any(|s| s.pres_rel_id == id)
                || tx.pres.masters.iter().any(|m| m.pres_rel_id == id);
            if !taken {
                break id;
            }
            n += 1;
        };
        after.rels.push(Rel {
            id,
            rel_type: format!("{}{rel}", bo_pptx::RELATIONSHIP_NS),
            target,
            external: false,
        });
        tx.op(SlideOp::Pres {
            before: Box::new(before),
            after: Box::new(after),
        })?;
    }
    Ok(())
}

/// Table of a graphic frame on a slide.
fn table_of(pres: &Presentation, slide: usize, id: u32) -> Option<bo_model::slide::Table> {
    let placed = place_slide(pres, slide);
    let p = find(&placed, id)?;
    match ops::node_at(pres, slide, &p.path)? {
        ShapeNode::Frame(f) => match &f.content {
            bo_model::slide::GraphicContent::Table(t) => Some(t.clone()),
            bo_model::slide::GraphicContent::Other(_) => None,
        },
        _ => None,
    }
}

/// Change the table of frame `id`; the frame keeps the grid's size.
fn edit_table(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    id: u32,
    f: impl FnOnce(&mut bo_model::slide::Table) -> bool,
) -> R<()> {
    let placed = place_slide(tx.pres, sel.slide);
    let p = find(&placed, id).ok_or(EditError::Refused("noTable"))?;
    let mut n = node_clone(tx.pres, sel.slide, &p.path)?;
    let ShapeNode::Frame(fr) = &mut n else {
        return refuse("noTable");
    };
    let bo_model::slide::GraphicContent::Table(t) = &mut fr.content else {
        return refuse("noTable");
    };
    if !f(t) {
        return refuse("tableEdit");
    }
    // §21.1.3.2 gridCol / §21.1.3.18 tr@h define the frame size.
    let (w, h) = table::size(t);
    fr.xfrm.ext = Some((w, h));
    tx.replace_node(sel.slide, &p.path, n)?;
    Ok(())
}

/// The only selected id.
fn single(ids: &[u32]) -> Option<u32> {
    match ids {
        [one] => Some(*one),
        _ => None,
    }
}

/// Text being edited: of the shape or of its table cell, in the editing format.
fn edit_text(pres: &Presentation, slide: usize, t: rich::TextSel) -> Option<String> {
    match t.cell {
        Some(rc) => cell_text(pres, slide, t.id, rc),
        None => shape_text(pres, slide, t.id),
    }
}

/// Text of a table cell in the editing format (§21.1.3.16 tc txBody).
fn cell_text(pres: &Presentation, slide: usize, id: u32, (r, c): (usize, usize)) -> Option<String> {
    let t = table_of(pres, slide, id)?;
    let cell = t.rows.get(r)?.cells.get(c)?;
    Some(cell.text.as_ref().map(text::body_text).unwrap_or_default())
}

/// A shape holding a cell's text (format state and formatting reuse the shape code).
fn cell_shape(t: &bo_model::slide::Table, (r, c): (usize, usize)) -> bo_model::slide::Shape {
    bo_model::slide::Shape {
        text: t
            .rows
            .get(r)
            .and_then(|row| row.cells.get(c))
            .and_then(|cell| cell.text.clone()),
        ..bo_model::slide::Shape::default()
    }
}

/// Caret geometry of a table cell's text and the cell's box on the slide.
fn cell_geometry(
    pres: &Presentation,
    slide: usize,
    frame: &BoxR,
    t: &bo_model::slide::Table,
    (r, c): (usize, usize),
    fonts: &mut bo_text::FontManager,
) -> Option<(bo_pptx::TextGeometry, BoxR)> {
    let (g, [x, y, w, h], turn) = bo_pptx::table_cell_text_geometry(pres, slide, t, r, c, fonts)?;
    let (cx, cy) = frame.to_slide(x + w / 2.0 - frame.w / 2.0, y + h / 2.0 - frame.h / 2.0);
    // Turned text is laid out in the box turned with it.
    let (w, h) = if turn == 0.0 { (w, h) } else { (h, w) };
    Some((
        g,
        BoxR {
            cx,
            cy,
            w,
            h,
            rot: frame.rot + turn,
        },
    ))
}

/// Text of a shape in the editing format.
fn shape_text(pres: &Presentation, slide: usize, id: u32) -> Option<String> {
    let placed = place_slide(pres, slide);
    let p = find(&placed, id)?;
    match ops::node_at(pres, slide, &p.path)? {
        ShapeNode::Shape(s) => Some(s.text.as_ref().map(text::body_text).unwrap_or_default()),
        _ => None,
    }
}

/// A selected shape as seen by the UI.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeInfo {
    /// Shape id (`cNvPr@id`).
    pub id: u32,
    /// Shape name (`cNvPr@name`).
    pub name: String,
    /// `shape` | `picture` | `group` | `connector` | `table` | `graphic`.
    pub kind: &'static str,
    /// Box in slide points.
    pub rect: BoxR,
    /// Text in the editing format (shapes only).
    pub text: Option<String>,
    /// Placeholder type (`title`, `body`, … ; `obj` when untyped).
    pub placeholder: Option<String>,
    /// Resize keeps the aspect ratio by default (pictures).
    pub lock_aspect: bool,
    /// Its text can be edited in place.
    pub editable_text: bool,
    /// It holds an equation (`a14:m`, [MS-ODRAWXML]) — CORE-UI-008.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub equation: bool,
    /// A line with two ends (§20.1.8.38 headEnd, §20.1.8.57 tailEnd are drawn on it).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub open_line: bool,
}

/// The shape's text holds an equation: an `a14:m` Office Math zone in a paragraph
/// ([MS-ODRAWXML]); of a table the cell that is edited.
fn has_equation(n: &ShapeNode, cell: Option<(usize, usize)>) -> bool {
    use bo_pptx::equation_shape::is_equation;
    match (n, cell) {
        (ShapeNode::Shape(s), _) => is_equation(s),
        (ShapeNode::Frame(f), Some(rc)) => match &f.content {
            bo_model::slide::GraphicContent::Table(t) => is_equation(&cell_shape(t, rc)),
            bo_model::slide::GraphicContent::Other(_) => false,
        },
        _ => false,
    }
}

/// A slide layout new slides can be based on.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LayoutInfo {
    /// 0-based layout index (for `addSlide`).
    pub index: usize,
    /// Layout name.
    pub name: String,
    /// Layout type (§19.7.15 `ST_SlideLayoutType`, e.g. `titleOnly`).
    pub kind: Option<String>,
}

/// Result of a transform preview.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    /// Snapped box of each selected shape.
    pub boxes: Vec<BoxR>,
    /// Box around all of them.
    pub bounds: Option<BoxR>,
    /// Smart guide lines to draw.
    pub guides: Vec<Guide>,
    /// Applied move delta after snapping.
    pub dx: f64,
    /// Applied vertical move delta after snapping.
    pub dy: f64,
    /// Rotation angle (rotate only), degrees.
    pub angle: Option<f64>,
}

/// Result of a slide command.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlideEditResult {
    /// Document summary (name, kind, slide count, …).
    pub info: DocInfo,
    /// Current slide.
    pub slide: usize,
    /// Selected shapes.
    pub selection: Vec<ShapeInfo>,
    /// Box around the selection (the shape's own box for one shape).
    pub bounds: Option<BoxR>,
    /// Resize and rotate handles of the selection.
    pub handles: Vec<Handle>,
    /// Empty placeholders of the current slide (drawn as dashed outlines); on a handout /
    /// notes master page every placeholder, the filled ones of kind `filled`.
    pub placeholders: Vec<BoxR>,
    /// The presentation has ink.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_ink: bool,
    /// Ink is left out of the slides (`hideInk`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_ink: bool,
    /// Type of each of [`SlideEditResult::placeholders`] (§19.7.10 ST_PlaceholderType:
    /// `title`, `ctrTitle`, `subTitle`, `body`, `obj`, …), for their prompt text.
    pub placeholder_kinds: Vec<String>,
    /// Custom prompt of each of [`SlideEditResult::placeholders`]: the text of the layout's
    /// placeholder when it has `hasCustomPrompt` (§19.3.1.36 ph), empty for the default prompt.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub placeholder_prompts: Vec<String>,
    /// How the prompt of each empty placeholder is written.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub placeholder_looks: Vec<prompts::PromptLook>,
    /// Shape id of each of them; `None` where another object lies over its middle, so nothing
    /// can be put into it with a click.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub placeholder_ids: Vec<Option<u32>>,
    /// Shape id of each of them, covered or not.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub placeholder_shapes: Vec<u32>,
    /// Slides whose display list changed.
    pub dirty: Vec<usize>,
    /// The slide list changed (count or order).
    pub slides_changed: bool,
    /// Changed since opened or last saved.
    pub modified: bool,
    /// Undo is available.
    pub can_undo: bool,
    /// Redo is available.
    pub can_redo: bool,
    /// Ribbon formatting state of the selection.
    pub format: FormatState,
    /// Notes of the current slide in the editing format.
    pub notes: String,
    /// Slide layouts of the deck (for `addSlide`).
    pub layouts: Vec<LayoutInfo>,
    /// Result of a `transform` preview.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<Preview>,
    /// Shape ids at the point of `hitTest`, topmost first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hits: Option<Vec<u32>>,
    /// Answer of `shapeBoxes`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape_boxes: Option<ShapeBoxes>,
    /// Answer of `headerFooterInfo`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header_footer: Option<hf::HfInfo>,
    /// Slide and id of every comment thread (`commentList`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment_list: Option<Vec<comments::ThreadAt>>,
    /// Undo history length (`historyLen`, `mergeHistory`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history: Option<usize>,
    /// Message of a command that could not be applied (the deck is unchanged).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Change to share and the selected object while collaborating.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collab: Option<collab::SlideCollabOut>,
    /// Text being edited inside a shape: selection, caret and highlight.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_edit: Option<rich::TextEditOut>,
    /// The caret inside an equation typed in place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub math: Option<math::SlideMath>,
    /// The gallery of `mathStructures`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub structures: Option<Vec<crate::edit::MathSection>>,
    /// Table being edited: cells and selection.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table: Option<table::TableOut>,
    /// Table Design and Table Layout of the selected table (its frame or cells of it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table_format: Option<table_cmds::TableFormat>,
    /// Grid and guides of the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view_props: Option<view_props::ViewProps>,
    /// `regroup` has something to do.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub can_regroup: bool,
    /// Table style gallery (`tableStyles`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table_styles: Option<Vec<table_cmds::TableStyleOut>>,
    /// Columns, rows and edges without a border of the tables of the slide.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub table_grids: Vec<table_cmds::TableGrid>,
    /// Adjust handles of the selected preset shape (slide points).
    pub adjust: Vec<connect::AdjustOut>,
    /// The selected connector's ends and attachment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connector: Option<connect::ConnectorOut>,
    /// Connection sites of the slide's shapes while a connector is selected.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sites: Vec<[f64; 2]>,
    /// The selected freeform's points and segments (edit points).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub freeform: Option<freeform::FreeformOut>,
    /// What the internal clipboard holds: `shapes` | `slides`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clip: Option<&'static str>,
    /// After copy / cut: content for the system clipboard.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clipboard: Option<ClipboardOut>,
    /// Transition of the current slide.
    pub transition: Option<show::TransitionOut>,
    /// Main animation sequence of the current slide.
    pub animations: Vec<show::AnimOut>,
    /// Top-level shapes of the current slide (id, name): what a trigger can be.
    pub objects: Vec<show::ObjectOut>,
    /// Video and audio clips of the current slide.
    pub media: Vec<show::MediaOut>,
    /// The selected chart (type, title, legend, data).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chart: Option<chart::ChartOut>,
    /// Result of `chartGallery`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chart_gallery: Option<serde_json::Value>,
    /// Result of `chartPreview`: an SVG picture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chart_preview: Option<String>,
    /// Result of `chartSource`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chart_source: Option<serde_json::Value>,
    /// Result of `equation`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equation: Option<serde_json::Value>,
    /// Text warp gallery thumbnails (`shapeEffects` / `warpPreviews`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warp_previews: Option<Vec<effects::WarpPreview>>,
    /// The selected SmartArt (layout and text outline).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub smartart: Option<smartart::SmartArtOut>,
    /// Answer of `smartArtNodeAt`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub smartart_node: Option<smartart::SmartNodeOut>,
    /// Answer of `smartArtPreviews`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub smartart_previews: Option<serde_json::Value>,
    /// Answer of the `show` command.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show: Option<show::ShowOut>,
    /// File bytes of `exportFile`, base64.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Custom shows, show setup, hidden slides and timings (Slide Show tab).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presenting: Option<present::PresentOut>,
    /// Comment threads of the current slide ([MS-PPTX] modern comments).
    pub comments: Vec<comments::ThreadOut>,
    /// Any slide has a comment.
    pub deck_comments: bool,
    /// Check document report (`inspect` and the inspector commands).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inspection: Option<Box<crate::inspect::Report>>,
    /// Document properties (`docProperties`, `setDocProperties`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doc_properties: Option<Box<crate::props::DocProperties>>,
    /// Protection state (security commands, CORE-SEC-001).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub security: Option<crate::security::SecurityInfo>,
    /// Slide size, theme and masters (Design tab, SLIDE-MASTER-001).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub design: Option<master::DesignOut>,
    /// The master view's pane, while it is open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub master_view: Option<master::MasterViewOut>,
    /// The selected picture (picture tools commands, CORE-PIC-001).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<Box<crate::picture_tools::PictureInfo>>,
    /// Sections of the deck in slide order (SLIDE-VIEW-001; empty without sections).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<sections::SectionOut>,
    /// The notes / handout master view's pane, while it is open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_master: Option<page_master::PageMasterOut>,
    /// Answer of `outline` / `applyOutline`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<Vec<outline::OutlineSlide>>,
    /// Answer of `notesPages`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes_pages: Option<Vec<page_master::NotesPageOut>>,
    /// Ink of the current slide (answer of `inkInfo` / `addInk` / `eraseInk`, CORE-INK-001).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ink: Option<ink::InkOut>,
    /// Recordings of the deck (answer of the recording commands, SLIDE-REC-001).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recording: Option<record::RecordingOut>,
    /// The selected 3D model (CORE-3DMODEL-001).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model3d: Option<model3d::Model3dOut>,
    /// Answer of `model3dMesh`: the model's geometry for the interactive viewer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model3d_mesh: Option<model3d::MeshOut>,
    /// Hyperlinks and actions of the selection (after an `action*` command).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<action::ActionInfoOut>,
    /// The selected zoom (SLIDE-ZOOM-001).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zoom: Option<zoom::ZoomOut>,
    /// Answer of `designIdeas` (CORE-DESIGN-001).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub design_ideas: Option<designer::DesignIdeasOut>,
    /// Answer of `styleGallery` and `themeEffects`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style_gallery: Option<Box<style_cmds::StyleGalleryOut>>,
    /// Answer of `fontsUsed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fonts_used: Option<Vec<String>>,
    /// Answer of `shapeFormat`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape_format: Option<Box<shape_box::ShapeFormat>>,
    /// Answer of `paintPalette`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paint_palette: Option<Box<shape_paint::PaintPalette>>,
    /// Answer of `layoutPreviews`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout_previews: Option<Vec<layout_look::LayoutPreview>>,
    /// Answer of `backgroundFormat`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_format: Option<Box<background::BackgroundFormat>>,
    /// Answer of `textures`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub textures: Vec<textures::Texture>,
    /// Answer of `autoCorrect`: the options in force.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autocorrect: Option<Box<bo_edit::AutoCorrectOptions>>,
    /// The AutoCorrect rule applied after the typed character (an undo step of its own).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corrected: Option<bo_edit::autocorrect::Rule>,
}

/// System clipboard content of a copy: plain text and a PNG (base64).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardOut {
    /// Plain text of the copied shapes.
    pub text: String,
    /// PNG image of the copied shapes, base64.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub png: Option<String>,
    /// The copied shapes as the drawing package office programs share, base64.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drawing: Option<String>,
    /// The copied slides as the presentation office programs share, base64; only the answer to
    /// `clipSlides`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slides: Option<String>,
}

/// Why a command was refused (codes the UI can translate).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    /// An operation failed.
    #[error(transparent)]
    Op(#[from] OpError),
    /// The command does not apply to the current selection (message code).
    #[error("{0}")]
    Refused(&'static str),
}

type R<T> = std::result::Result<T, EditError>;

fn refuse<T>(code: &'static str) -> R<T> {
    Err(EditError::Refused(code))
}

struct Txn {
    id: u64,
    ops: Vec<SlideOp>,
    before: SlideSel,
    after: SlideSel,
    /// Typing in (slide, shape): later typing there joins this transaction.
    typing: Option<(usize, u32, u8)>,
    /// A setting of the view: it can be undone but leaves the deck as saved as it was.
    view_only: bool,
}

/// A history state that is being written to a file.
struct SlidePoint {
    state: u64,
    view: u32,
}

/// Selection and history of the open presentation.
#[derive(Default)]
pub struct SlideEditor {
    sel: SlideSel,
    undo: Vec<Txn>,
    redo: Vec<Txn>,
    next_txn: u64,
    /// Text of edits up to here has the scale it needs.
    fit_seen: fit::Seen,
    saved: u64,
    /// The state being written to a file.
    saving: Option<SlidePoint>,
    /// Master views opened and closed so far: history states of one view mean nothing in another.
    views: u32,
    /// Text selection while a shape's text is edited.
    text: Option<rich::TextSel>,
    /// The caret inside an equation.
    math: Option<math::Caret>,
    /// Selected cells while a table is edited.
    table: Option<table::TableSel>,
    /// Hyperlinks followed in the running show ([`bo_pptx::link_key`]).
    followed: Vec<String>,
    /// The deck is open read-only (CORE-SEC-001): edits are refused.
    pub(crate) read_only: bool,
    /// The master view is open (SLIDE-MASTER-001).
    master: Option<master::MasterView>,
    /// The notes or handout master view is open (SLIDE-VIEW-001).
    page: Option<page_master::PageView>,
    /// What each zoom's target looked like when last seen (SLIDE-ZOOM-001): key → fingerprint.
    zoom_seen: std::collections::HashMap<String, u64>,
    /// What the format painter took (`copyFormat`).
    painter: Option<Painter>,
    /// The copies `duplicate` made last, while they stay selected.
    duplicated: Option<duplicate::Copies>,
    /// The shapes of the groups taken apart, the latest last (`regroup`).
    ungrouped: Vec<Vec<u32>>,
    /// Corrections made while typing.
    corrections: autocorrect::Corrections,
    /// Review > Hide Ink: ink content parts are left out of the slides, thumbnails and the
    /// show (a view setting, not saved).
    pub(crate) hide_ink: bool,
    /// Ids of the sections folded in the slide pane (`None`: as saved in the file). A view
    /// setting: no undo step, written when the deck is saved.
    pub(crate) collapsed: Option<std::collections::BTreeSet<String>>,
}

/// Formatting taken by the format painter.
#[derive(Debug, Clone)]
struct Painter {
    /// Character formatting (effective, inheritance resolved).
    run: Option<RunProps>,
    /// Fill, outline and effects of a shape, with its style reference.
    shape: Option<PaintedShape>,
}

/// Fill, outline, effects and style reference taken from a shape by the format painter.
type PaintedShape = (
    Option<Fill>,
    Option<bo_model::slide::Line>,
    Option<Vec<bo_model::slide::Effect>>,
    Option<bo_model::slide::ShapeStyle>,
);

/// Top-level shapes of a slide as a click hits them (`shapeBoxes`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShapeBoxes {
    /// Distance in points within which a click still hits a box.
    pub tolerance: f64,
    /// Bottom to top.
    pub shapes: Vec<HitBoxes>,
}

/// A top-level shape and the boxes a click hits.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HitBoxes {
    /// Shape id.
    pub id: u32,
    /// Its selection box.
    pub rect: BoxR,
    /// The boxes a click hits: its box, or the boxes of the shapes of a group.
    pub boxes: Vec<BoxR>,
    /// It cannot be turned (tables, charts).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub upright: bool,
    /// Where a click goes into its text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<BoxR>,
    /// Only its edge and its text are hit.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hollow: bool,
}

/// All cells of the one table that is selected.
fn whole_table(pres: &Presentation, sel: &SlideSel) -> Option<table::TableSel> {
    let id = single(&sel.ids)?;
    let (rows, cols) = table::dims(&table_of(pres, sel.slide, id)?);
    Some(table::TableSel {
        id,
        r0: 0,
        c0: 0,
        r1: rows.checked_sub(1)?,
        c1: cols.checked_sub(1)?,
    })
}

fn leaf_boxes(p: &Placed, out: &mut Vec<BoxR>) {
    if p.children.is_empty() {
        out.push(p.b);
    } else {
        for c in &p.children {
            leaf_boxes(c, out);
        }
    }
}

#[derive(Default)]
struct Outcome {
    touched: BTreeSet<usize>,
    all: bool,
    /// A preserved part changed (a diagram's or chart's parts: what the current slide shows may
    /// have changed although no shape did).
    parts: bool,
    /// The command only brought copies of shapes: their text keeps the scale it has.
    copies: bool,
    preview: Option<Preview>,
    hits: Option<Vec<u32>>,
    shape_boxes: Option<ShapeBoxes>,
    header_footer: Option<hf::HfInfo>,
    comment_list: Option<Vec<comments::ThreadAt>>,
    /// Undo history length asked for by `historyLen` / `mergeHistory`.
    history: Option<usize>,
    error: Option<String>,
    /// Shapes just copied: (slide, top-level ids, bounds, text) for the system clipboard.
    copied: Option<(usize, Vec<u32>, Rect, String)>,
    /// Slides just copied (text only).
    copied_text: Option<(usize, String)>,
    /// Slide asked for by the `show` command.
    show: Option<usize>,
    /// Data asked for by `chartSource`.
    chart_source: Option<serde_json::Value>,
    /// Equations asked for by `equation`.
    equation: Option<serde_json::Value>,
    /// Picture asked for by `chartPreview`.
    chart_preview: Option<String>,
    /// Gallery asked for by `chartGallery`.
    chart_gallery: Option<serde_json::Value>,
    /// Text warp previews asked for by `shapeEffects` / `warpPreviews`.
    warp_previews: Option<Vec<effects::WarpPreview>>,
    /// Node asked for by `smartArtNodeAt`.
    smartart_node: Option<smartart::SmartNodeOut>,
    /// Layout thumbnails asked for by `smartArtPreviews`.
    smartart_previews: Option<serde_json::Value>,
}

impl Outcome {
    fn note(&mut self, ops: &[SlideOp]) {
        for op in ops {
            match op {
                SlideOp::Slides { .. } => self.all = true,
                SlideOp::Parts { .. } => self.parts = true,
                // What every slide draws with: also when undone outside the master view.
                SlideOp::Pres { before, after } => {
                    self.all |= before.themes != after.themes
                        || before.masters != after.masters
                        || before.layouts != after.layouts
                        || before.slide_size != after.slide_size
                        || before.first_number != after.first_number
                        || before.default_text_style != after.default_text_style;
                }
                _ => {
                    if let Some(s) = op.touched_slide() {
                        self.touched.insert(s);
                    }
                }
            }
        }
    }
}

impl SlideEditor {
    fn state_id(&self) -> u64 {
        let last = self.undo.iter().rev().find(|t| !t.view_only);
        last.map_or(0, |t| t.id)
    }

    /// The steps after the first `depth` only set the view.
    fn mark_view_only(&mut self, depth: usize) {
        for t in self.undo.iter_mut().skip(depth) {
            t.view_only = true;
        }
    }

    /// Mark the current state as saved.
    pub fn mark_saved(&mut self) {
        self.begin_save();
        self.finish_save();
    }

    /// The current state goes into a file now; typing that follows is a step of its own.
    pub(crate) fn begin_save(&mut self) {
        self.saving = Some(SlidePoint {
            state: self.state_id(),
            view: self.views,
        });
    }

    /// The state of [`Self::begin_save`] is in the file. When a master view was opened or
    /// closed meanwhile the states cannot be compared: the deck stays modified.
    pub(crate) fn finish_save(&mut self) {
        let Some(at) = self.saving.take() else { return };
        if at.view != self.views {
            return;
        }
        self.saved = at.state;
        self.master_saved(at.state);
        self.page_saved(at.state);
    }

    /// Keep the selection valid for the deck.
    fn clamp(&mut self, pres: &Presentation) {
        let n = pres.slides.len();
        if self.sel.slide >= n {
            self.sel.slide = n.saturating_sub(1);
            self.sel.ids.clear();
        }
        let placed = place_slide(pres, self.sel.slide);
        self.sel.ids.retain(|id| find(&placed, *id).is_some());
        self.math_clamp(pres);
        if let Some(t) = self.text {
            self.text = edit_text(pres, self.sel.slide, t).map(|s| {
                let n = s.chars().count();
                rich::TextSel {
                    start: t.start.min(n),
                    end: t.end.min(n),
                    ..t
                }
            });
        }
    }

    /// Run a change as one undoable transaction.
    fn mutate(
        &mut self,
        pres: &mut Presentation,
        out: &mut Outcome,
        f: impl FnOnce(&mut Tx<'_>, &mut SlideSel) -> R<()>,
    ) {
        self.mutate_as(pres, out, None, f);
    }

    /// [`Self::mutate`]; typing (`Some(slide, shape)`) joins the previous
    /// typing transaction in the same shape when nothing happened in between.
    fn mutate_as(
        &mut self,
        pres: &mut Presentation,
        out: &mut Outcome,
        typing: Option<(usize, u32, u8)>,
        f: impl FnOnce(&mut Tx<'_>, &mut SlideSel) -> R<()>,
    ) {
        if self.read_only {
            out.error = Some(crate::security::READ_ONLY.into());
            return;
        }
        let before = self.sel.clone();
        let mut sel = self.sel.clone();
        let mut tx = Tx::new(pres);
        let res = f(&mut tx, &mut sel)
            .and_then(|()| reroute_connectors(&mut tx))
            .and_then(|()| show::keep_locked_paths(&mut tx));
        match res {
            Ok(()) => {
                let ops = std::mem::take(&mut tx.ops);
                out.note(&ops);
                if !ops.is_empty() {
                    let join = typing.is_some()
                        && self.redo.is_empty()
                        && self.state_id() != self.saved
                        && (self.saving.as_ref()).is_none_or(|s| s.state != self.state_id())
                        && self.undo.last().is_some_and(|t| t.typing == typing);
                    if let (true, Some(last)) = (join, self.undo.last_mut()) {
                        last.ops.extend(ops);
                        last.after = sel.clone();
                    } else {
                        self.next_txn += 1;
                        self.undo.push(Txn {
                            id: self.next_txn,
                            ops,
                            before,
                            after: sel.clone(),
                            typing,
                            view_only: false,
                        });
                    }
                    self.redo.clear();
                }
                self.sel = sel;
            }
            Err(e) => {
                tx.rollback();
                out.error = Some(e.to_string());
            }
        }
    }

    /// Join every transaction after the first `depth` into one undo step.
    fn merge_history_since(&mut self, depth: usize) -> usize {
        if self.undo.len() > depth + 1 {
            let mut tail = self.undo.split_off(depth);
            let mut first = tail.remove(0);
            for t in tail {
                first.ops.extend(t.ops);
                first.after = t.after;
                // The joined step keeps the newest id (saved-state tracking).
                first.id = t.id;
                first.view_only &= t.view_only;
            }
            first.typing = None;
            self.undo.push(first);
        }
        self.undo.len()
    }

    fn undo(&mut self, pres: &mut Presentation, out: &mut Outcome) {
        if self.read_only {
            out.error = Some(crate::security::READ_ONLY.into());
            return;
        }
        let Some(t) = self.undo.pop() else { return };
        let mut done = Vec::new();
        for op in t.ops.iter().rev() {
            let inv = op.inverse();
            if let Err(e) = inv.apply(pres) {
                // Should not happen: restore and report.
                for d in done.iter().rev() {
                    let _ = SlideOp::inverse(d).apply(pres);
                }
                out.error = Some(e.to_string());
                self.undo.push(t);
                return;
            }
            done.push(inv);
        }
        out.note(&t.ops);
        self.sel = t.before.clone();
        self.redo.push(t);
    }

    fn redo(&mut self, pres: &mut Presentation, out: &mut Outcome) {
        if self.read_only {
            out.error = Some(crate::security::READ_ONLY.into());
            return;
        }
        let Some(t) = self.redo.pop() else { return };
        let mut done: Vec<&SlideOp> = Vec::new();
        for op in &t.ops {
            if let Err(e) = op.apply(pres) {
                for d in done.iter().rev() {
                    let _ = d.inverse().apply(pres);
                }
                out.error = Some(e.to_string());
                self.redo.push(t);
                return;
            }
            done.push(op);
        }
        out.note(&t.ops);
        self.sel = t.after.clone();
        self.undo.push(t);
    }
}

// ---------------------------------------------------------------------------
// Helpers on the model
// ---------------------------------------------------------------------------

fn slide_size(pres: &Presentation) -> (f64, f64) {
    (
        pres.slide_size.cx as f64 / EMU_PT,
        pres.slide_size.cy as f64 / EMU_PT,
    )
}

fn kind_of(n: &ShapeNode) -> &'static str {
    match n {
        ShapeNode::Shape(_) => "shape",
        ShapeNode::Picture(_) => "picture",
        ShapeNode::Group(_) => "group",
        ShapeNode::Connector(_) => "connector",
        ShapeNode::Frame(f) if matches!(f.content, bo_model::slide::GraphicContent::Table(_)) => {
            "table"
        }
        n if model3d::is_model(n) => "model3d",
        n if zoom::is_zoom(n) => "zoom",
        n if chart::is_chart(n) => "chart",
        n if smartart::is_smartart(n) => "smartart",
        n if ole::is_ole(n) => "object",
        ShapeNode::Frame(_) | ShapeNode::Other(_) => "graphic",
    }
}

/// Tables and charts stay upright (§19.3.1.21 graphicFrame): no rotation handle.
fn is_upright(pres: &Presentation, slide: usize, p: &Placed) -> bool {
    ops::node_at(pres, slide, &p.path).is_some_and(|n| matches!(kind_of(n), "table" | "chart"))
}

/// Largest `cNvPr@id` in a slide + 1.
fn next_shape_id(pres: &Presentation, slide: usize) -> u32 {
    let Some(s) = pres.slides.get(slide) else {
        return 2;
    };
    let mut max = s.data.tree_nv.id;
    bo_pptx::visit(&s.data.shapes, &mut |n| {
        if let Some(nv) = n.nv() {
            max = max.max(nv.id);
        } else if let Some((id, _)) =
            bo_pptx::ink::node_content_part(n).and_then(bo_pptx::ink::content_part_nv)
        {
            // Ink objects ([MS-PPTX] p14:cNvPr) share the slide's id space.
            max = max.max(id);
        }
    });
    max + 1
}

/// Selected shapes, without descendants of other selected groups.
fn selected<'a>(placed: &'a [Placed], ids: &[u32]) -> Vec<&'a Placed> {
    let mut v: Vec<&Placed> = ids.iter().filter_map(|id| find(placed, *id)).collect();
    let paths: Vec<Vec<usize>> = v.iter().map(|p| p.path.clone()).collect();
    v.retain(|p| {
        !paths
            .iter()
            .any(|q| q.len() < p.path.len() && p.path.starts_with(q))
    });
    v.sort_by(|a, b| a.path.cmp(&b.path));
    v.dedup_by(|a, b| a.id == b.id);
    v
}

/// Placed shape at an index path (any depth).
fn placed_at<'a>(placed: &'a [Placed], path: &[usize]) -> Option<&'a Placed> {
    for p in placed {
        if p.path == path {
            return Some(p);
        }
        if path.starts_with(&p.path) {
            if let Some(c) = placed_at(&p.children, path) {
                return Some(c);
            }
        }
    }
    None
}

fn node_clone(pres: &Presentation, slide: usize, path: &[usize]) -> R<ShapeNode> {
    ops::node_at(pres, slide, path)
        .cloned()
        .ok_or(EditError::Op(OpError::Range))
}

/// Give a node (and a group's children) fresh ids.
fn renumber(n: &mut ShapeNode, next: &mut u32) {
    let set = |nv: &mut bo_model::slide::NonVisual, next: &mut u32| {
        nv.id = *next;
        *next += 1;
    };
    match n {
        ShapeNode::Shape(s) => set(&mut s.nv, next),
        ShapeNode::Picture(p) => set(&mut p.nv, next),
        ShapeNode::Connector(c) => set(&mut c.nv, next),
        ShapeNode::Frame(f) => set(&mut f.nv, next),
        ShapeNode::Group(g) => {
            set(&mut g.nv, next);
            for c in &mut g.children {
                renumber(c, next);
            }
        }
        ShapeNode::Other(_) => {}
    }
}

fn all_ids(n: &ShapeNode, out: &mut Vec<u32>) {
    if let Some(nv) = n.nv() {
        out.push(nv.id);
    }
    if let ShapeNode::Group(g) = n {
        for c in &g.children {
            all_ids(c, out);
        }
    }
}

/// Set the transform of a node from a new visual box.
fn apply_box(pres: &Presentation, slide: usize, node: &mut ShapeNode, p: &Placed, b: &BoxR) {
    let base = node_xfrm(pres, slide, node).unwrap_or_default();
    let mut x = p.frame.to_xfrm(b, &base);
    match node {
        ShapeNode::Shape(s) => s.props.xfrm = Some(x),
        ShapeNode::Picture(pic) => pic.props.xfrm = Some(x),
        ShapeNode::Connector(c) => c.props.xfrm = Some(x),
        ShapeNode::Group(g) => {
            // §20.1.7.5: without chOff/chExt the child space follows off/ext;
            // pin it so the children move and scale with the group.
            if x.ch_off.is_none() {
                x.ch_off = base.off;
            }
            if x.ch_ext.is_none() {
                x.ch_ext = base.ext;
            }
            g.props.xfrm = Some(x);
        }
        ShapeNode::Frame(f) => {
            // Tables are sized by their grid (§21.1.3.2 gridCol, §21.1.3.18 tr@h).
            if let (bo_model::slide::GraphicContent::Table(t), Some((ow, oh)), Some((nw, nh))) =
                (&mut f.content, base.ext, x.ext)
            {
                if ow > 0 && oh > 0 && (ow, oh) != (nw, nh) {
                    let kx = nw as f64 / ow as f64;
                    let ky = nh as f64 / oh as f64;
                    for c in &mut t.grid {
                        c.w = (c.w as f64 * kx).round() as i64;
                    }
                    for r in &mut t.rows {
                        r.h = (r.h as f64 * ky).round() as i64;
                    }
                }
            }
            f.xfrm = x;
        }
        ShapeNode::Other(_) => {}
    }
}

/// What the format painter takes from the edited text or the selected shape.
fn copy_format(pres: &Presentation, sel: &SlideSel, ts: Option<rich::TextSel>) -> Option<Painter> {
    let placed = place_slide(pres, sel.slide);
    if let Some(ts) = ts {
        let shape = match ts.cell {
            Some(rc) => cell_shape(&table_of(pres, sel.slide, ts.id)?, rc),
            None => match ops::node_at(pres, sel.slide, &find(&placed, ts.id)?.path)? {
                ShapeNode::Shape(s) => (**s).clone(),
                _ => return None,
            },
        };
        let run = run_props_at(pres, sel.slide, &shape, Some((ts.start, ts.end)));
        return Some(Painter { run, shape: None });
    }
    let first = selected(&placed, &sel.ids).into_iter().next()?;
    match ops::node_at(pres, sel.slide, &first.path)? {
        ShapeNode::Shape(s) => Some(Painter {
            run: run_props_at(pres, sel.slide, s, None),
            shape: Some((
                s.props.fill.clone(),
                s.props.line.clone(),
                s.props.effects.clone(),
                s.style.clone(),
            )),
        }),
        ShapeNode::Picture(p) => Some(Painter {
            run: None,
            shape: Some((
                None,
                p.props.line.clone(),
                p.props.effects.clone(),
                p.style.clone(),
            )),
        }),
        _ => None,
    }
}

/// Apply the format painter's formatting to the edited text or to the selected shapes.
fn paste_format(
    tx: &mut Tx<'_>,
    sel: &mut SlideSel,
    p: &Painter,
    ts: Option<rich::TextSel>,
) -> R<()> {
    let paint = p.run.clone().map(|r| TextFormat::Paint(Box::new(r)));
    if ts.is_some() {
        let Some(f) = paint else {
            return refuse("noFormat");
        };
        return cmd_format(tx, sel, &f, ts);
    }
    let placed = place_slide(tx.pres, sel.slide);
    let paths: Vec<Vec<usize>> = selected(&placed, &sel.ids)
        .iter()
        .map(|x| x.path.clone())
        .collect();
    if paths.is_empty() {
        return refuse("noSelection");
    }
    for path in paths {
        let mut n = node_clone(tx.pres, sel.slide, &path)?;
        match (&mut n, &p.shape) {
            (ShapeNode::Shape(s), Some((fill, line, effects, style))) => {
                // §20.1.2.2.35 spPr: fill, ln and effectLst; geometry and position stay.
                s.props.fill.clone_from(fill);
                s.props.line.clone_from(line);
                s.props.effects.clone_from(effects);
                s.style.clone_from(style);
            }
            (ShapeNode::Picture(pic), Some((_, line, effects, style))) => {
                pic.props.line.clone_from(line);
                pic.props.effects.clone_from(effects);
                pic.style.clone_from(style);
            }
            _ => {}
        }
        if let (ShapeNode::Shape(s), Some(f)) = (&mut n, &paint) {
            if let Some(tb) = &mut s.text {
                text::apply_format(tb, f, &FormatState::default(), 18.0);
            }
        }
        tx.replace_node(sel.slide, &path, n)?;
    }
    Ok(())
}

/// Default box for a new object: centred, `w × h` points (or as requested).
fn place_new(pres: &Presentation, rect: Option<Rect>, w: f64, h: f64) -> Rect {
    if let Some(r) = rect.filter(|r| r.w > 0.0 && r.h > 0.0) {
        return r;
    }
    let (sw, sh) = slide_size(pres);
    Rect {
        x: (sw - w) / 2.0,
        y: (sh - h) / 2.0,
        w,
        h,
    }
}

/// Effective text formatting at the start of a shape's text.
fn format_state(pres: &Presentation, slide: usize, s: &bo_model::slide::Shape) -> FormatState {
    format_state_at(pres, slide, s, None)
}

/// Effective text formatting at a text selection `(start, end)` (character
/// offsets) or, without one, at the start of the text.
fn format_state_at(
    pres: &Presentation,
    slide: usize,
    s: &bo_model::slide::Shape,
    at: Option<(usize, usize)>,
) -> FormatState {
    let Some(tb) = &s.text else {
        return FormatState::default();
    };
    let ch = chain(pres, Level::Slide(slide), s);
    let stack = TextStyleStack::new(pres, Level::Slide(slide), &ch);
    let empty = bo_model::slide::Paragraph::default();
    let (p, rpr) = if let Some((a, b)) = at {
        let (pi, rpr) = text::props_at_offset(tb, a.min(b), a != b);
        (tb.paragraphs.get(pi).unwrap_or(&empty), rpr)
    } else {
        let p = tb.paragraphs.first().unwrap_or(&empty);
        let rpr = p
            .runs
            .iter()
            .find_map(|r| match r {
                TextRun::Run { props, .. } => Some(props.clone()),
                _ => None,
            })
            .or_else(|| p.end_props.clone())
            .unwrap_or_default();
        (p, rpr)
    };
    let ppr = stack.paragraph(p);
    let r = TextStyleStack::run(&ppr, &rpr);
    let map = clr_map_of(pres, Level::Slide(slide));
    let ctx = bo_drawingml::ColorContext {
        theme: theme_of(pres, Level::Slide(slide)),
        clr_map: &map,
        ph_clr: None,
    };
    let hex = |c: &bo_model::slide::Color| {
        format!(
            "{:06X}",
            bo_drawingml::resolve_color(c, &ctx).to_hex() & 0x00FF_FFFF
        )
    };
    let color = match &r.fill {
        Some(Fill::Solid(c)) => Some(hex(c)),
        _ => None,
    };
    let font = r.latin.as_ref().map(|f| {
        bo_drawingml::theme::resolve_typeface(theme_of(pres, Level::Slide(slide)), &f.typeface)
            .to_owned()
    });
    FormatState {
        has_text: true,
        bold: r.b == Some(true),
        italic: r.i == Some(true),
        underline: r.u.as_deref().is_some_and(|u| u != "none"),
        strike: r.strike.as_deref().is_some_and(|v| v != "noStrike"),
        size: r.sz.map(|s| f64::from(s) / 100.0),
        color,
        highlight: r.highlight.as_ref().map(hex),
        font: font.filter(|f| !f.is_empty()),
        align: Some(Align::of(ppr.algn.as_deref())),
        bullets: matches!(
            ppr.bullet,
            Some(bo_model::slide::Bullet::Char(_) | bo_model::slide::Bullet::Blip(_))
        ),
        numbering: matches!(ppr.bullet, Some(bo_model::slide::Bullet::AutoNum { .. })),
        bullet: Some(bullets::read(&ppr, &ctx)),
        level: ppr.lvl.unwrap_or(0),
        line_spacing: match ppr.ln_spc {
            Some(bo_model::slide::Spacing::Percent(p)) => Some(f64::from(p) / 100_000.0),
            _ => None,
        },
        baseline: r.baseline.unwrap_or(0),
        caps: r.cap.clone().filter(|c| c != "none"),
        spacing: r.spc.map(|s| f64::from(s) / 100.0),
        double_strike: r.strike.as_deref() == Some("dblStrike"),
        // Effects are not merged by the style stack: the run's own properties.
        shadow: text::has_shadow(&rpr),
        paragraph: Some(para_values(&ppr)),
        tabs: Some(tabs::TabValues::of(&ppr)),
    }
}

/// Effective fill and outline of the first run of a shape's text.
fn text_fill_line(
    pres: &Presentation,
    slide: usize,
    s: &bo_model::slide::Shape,
) -> (Option<Fill>, Option<bo_model::slide::Line>) {
    let Some(p) = s.text.as_ref().and_then(|t| t.paragraphs.first()) else {
        return (None, None);
    };
    let level = Level::Slide(slide);
    let ch = chain(pres, level, s);
    let stack = TextStyleStack::new(pres, level, &ch);
    let own = p
        .runs
        .iter()
        .find_map(|r| match r {
            TextRun::Run { props, .. } => Some(props.clone()),
            _ => None,
        })
        .or_else(|| p.end_props.clone())
        .unwrap_or_default();
    let r = TextStyleStack::run(&stack.paragraph(p), &own);
    (r.fill, r.line)
}

/// Effective indents and spacing of a paragraph in points (Paragraph dialog).
fn para_values(ppr: &bo_model::slide::ParaProps) -> text::ParaValues {
    use bo_model::slide::Spacing;
    let pts = |s: Option<Spacing>| match s {
        Some(Spacing::Points(v)) => Some(f64::from(v) / 100.0),
        Some(Spacing::Percent(_)) => None,
        None => Some(0.0),
    };
    text::ParaValues {
        before_text: ppr.mar_l.unwrap_or(0) as f64 / 12_700.0,
        first_line: ppr.indent.unwrap_or(0) as f64 / 12_700.0,
        space_before: pts(ppr.spc_bef),
        space_after: pts(ppr.spc_aft),
        line_exact: match ppr.ln_spc {
            Some(Spacing::Points(v)) => Some(f64::from(v) / 100.0),
            _ => None,
        },
    }
}

/// Effective character formatting at the caret / selection start of the edited text (or at
/// the start of a shape's text): what the format painter picks up.
fn run_props_at(
    pres: &Presentation,
    slide: usize,
    s: &bo_model::slide::Shape,
    at: Option<(usize, usize)>,
) -> Option<RunProps> {
    let tb = s.text.as_ref()?;
    let ch = chain(pres, Level::Slide(slide), s);
    let stack = TextStyleStack::new(pres, Level::Slide(slide), &ch);
    let empty = bo_model::slide::Paragraph::default();
    let (pi, rpr) = if let Some((a, b)) = at {
        text::props_at_offset(tb, a.min(b), a != b)
    } else {
        let p = tb.paragraphs.first().unwrap_or(&empty);
        let rpr = p
            .runs
            .iter()
            .find_map(|r| match r {
                TextRun::Run { props, .. } => Some(props.clone()),
                _ => None,
            })
            .or_else(|| p.end_props.clone())
            .unwrap_or_default();
        (0, rpr)
    };
    let ppr = stack.paragraph(tb.paragraphs.get(pi).unwrap_or(&empty));
    Some(TextStyleStack::run(&ppr, &rpr))
}

/// Path of the notes body placeholder (§19.3.1.36 ph type="body").
fn notes_body_index(n: &bo_model::slide::Notes) -> Option<usize> {
    n.data.shapes.iter().position(|s| match s {
        ShapeNode::Shape(sh) => sh
            .nv
            .placeholder
            .as_ref()
            .is_some_and(|p| p.kind.as_deref() == Some("body")),
        _ => false,
    })
}

fn notes_text(pres: &Presentation, slide: usize) -> String {
    let Some(n) = pres.slides.get(slide).and_then(|s| s.notes.as_ref()) else {
        return String::new();
    };
    match notes_body_index(n).and_then(|i| n.data.shapes.get(i)) {
        Some(ShapeNode::Shape(s)) => s.text.as_ref().map(text::body_text).unwrap_or_default(),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------------------
// Transform planning (shared by preview and commit)
// ---------------------------------------------------------------------------

fn edges(sign: f64) -> Edges {
    if sign < 0.0 {
        Edges::Start
    } else if sign > 0.0 {
        Edges::End
    } else {
        Edges::None
    }
}

fn is_axis_aligned(rot: f64) -> bool {
    let r = rot.rem_euclid(90.0);
    !(0.01..=89.99).contains(&r)
}

/// New boxes of the selected shapes for a transform.
fn plan(
    pres: &Presentation,
    placed: &[Placed],
    items: &[&Placed],
    t: Transform,
    snap: bool,
    tol: f64,
) -> Preview {
    let slide = slide_size(pres);
    let ids: Vec<u32> = items.iter().map(|p| p.id).collect();
    let others: Vec<Rect> = placed
        .iter()
        .filter(|p| !ids.contains(&p.id) && !items.iter().any(|i| i.path.starts_with(&p.path)))
        .map(|p| p.b.bounds())
        .collect();
    let union = Rect::union_all(items.iter().map(|p| p.b.bounds())).unwrap_or_default();
    let mut pv = Preview::default();
    match t {
        Transform::Move { dx, dy } => {
            let mut dx = dx;
            let mut dy = dy;
            if snap {
                let moved = Rect {
                    x: union.x + dx,
                    y: union.y + dy,
                    ..union
                };
                let s = guides::snap(&moved, &others, slide, tol, Edges::All, Edges::All);
                dx += s.dx;
                dy += s.dy;
                pv.guides = s.guides;
            }
            pv.dx = dx;
            pv.dy = dy;
            pv.boxes = items.iter().map(|p| p.b.translated(dx, dy)).collect();
        }
        Transform::Resize {
            handle,
            dx,
            dy,
            keep_aspect,
        }
        | Transform::ResizeCenter {
            handle,
            dx,
            dy,
            keep_aspect,
        } => {
            let resize_box = if matches!(t, Transform::ResizeCenter { .. }) {
                geom::resize_box_centered
            } else {
                resize_box
            };
            let base = if items.len() == 1 {
                items[0].b
            } else {
                BoxR::from_rect(union)
            };
            let mut nb = resize_box(&base, handle, dx, dy, keep_aspect);
            if snap && is_axis_aligned(nb.rot) && nb.rot.abs() < 0.01 {
                let (sx, sy) = handle.signs();
                let s = guides::snap(&nb.bounds(), &others, slide, tol, edges(sx), edges(sy));
                if s.dx != 0.0 || s.dy != 0.0 {
                    nb = resize_box(&base, handle, dx + s.dx, dy + s.dy, keep_aspect);
                }
                pv.guides =
                    guides::snap(&nb.bounds(), &others, slide, 0.01, edges(sx), edges(sy)).guides;
            }
            pv.boxes = if items.len() == 1 {
                vec![nb]
            } else {
                let to = nb.bounds();
                items.iter().map(|p| map_box(&p.b, &union, &to)).collect()
            };
        }
        Transform::Rotate { x, y, step } => {
            let (cx, cy) = if items.len() == 1 {
                (items[0].b.cx, items[0].b.cy)
            } else {
                (union.x + union.w / 2.0, union.y + union.h / 2.0)
            };
            let mut angle = pointer_angle(cx, cy, x, y);
            if step {
                angle = geom::normalize_deg((angle / 15.0).round() * 15.0);
            }
            pv.angle = Some(angle);
            pv.boxes = if items.len() == 1 {
                vec![BoxR {
                    rot: angle,
                    ..items[0].b
                }]
            } else {
                let (s, c) = angle.to_radians().sin_cos();
                items
                    .iter()
                    .map(|p| {
                        let (ox, oy) = (p.b.cx - cx, p.b.cy - cy);
                        BoxR {
                            cx: cx + ox * c - oy * s,
                            cy: cy + ox * s + oy * c,
                            rot: geom::normalize_deg(p.b.rot + angle),
                            ..p.b
                        }
                    })
                    .collect()
            };
        }
    }
    pv.bounds = if pv.boxes.len() == 1 {
        pv.boxes.first().copied()
    } else {
        Rect::union_all(pv.boxes.iter().map(BoxR::bounds)).map(BoxR::from_rect)
    };
    pv
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

fn cmd_transform(tx: &mut Tx<'_>, sel: &SlideSel, t: Transform, snap: bool, tol: f64) -> R<()> {
    let placed = place_slide(tx.pres, sel.slide);
    let items = selected(&placed, &sel.ids);
    if items.is_empty() {
        return refuse("noSelection");
    }
    let pv = plan(tx.pres, &placed, &items, t, snap, tol);
    for (p, b) in items.iter().zip(&pv.boxes) {
        let mut n = node_clone(tx.pres, sel.slide, &p.path)?;
        apply_box(tx.pres, sel.slide, &mut n, p, b);
        tx.replace_node(sel.slide, &p.path, n)?;
    }
    Ok(())
}

fn remove_animations(tx: &mut Tx<'_>, slide: usize, ids: &[u32]) -> R<()> {
    tx.fields(slide, |f| {
        if let Some(t) = &mut f.timing {
            t.animations.retain(|a| !ids.contains(&a.shape_id));
            media_playback::forget_clips(t, ids);
        }
    })?;
    Ok(())
}

fn cmd_delete(tx: &mut Tx<'_>, sel: &mut SlideSel) -> R<()> {
    let placed = place_slide(tx.pres, sel.slide);
    let mut paths: Vec<Vec<usize>> = selected(&placed, &sel.ids)
        .iter()
        .map(|p| p.path.clone())
        .collect();
    if paths.is_empty() {
        return refuse("noSelection");
    }
    paths.sort();
    let mut removed = Vec::new();
    for path in paths.iter().rev() {
        let n = tx.remove_node(sel.slide, path)?;
        all_ids(&n, &mut removed);
        // A group left without children goes too.
        if path.len() > 1 {
            let parent = &path[..path.len() - 1];
            if ops::container(tx.pres, sel.slide, parent).is_some_and(Vec::is_empty) {
                let g = tx.remove_node(sel.slide, parent)?;
                all_ids(&g, &mut removed);
            }
        }
    }
    let has_timing = tx
        .pres
        .slides
        .get(sel.slide)
        .is_some_and(|s| s.timing.as_ref().is_some_and(|t| !t.animations.is_empty()));
    if has_timing {
        remove_animations(tx, sel.slide, &removed)?;
    }
    sel.ids.clear();
    Ok(())
}

/// `n`, a copy of a shape of the same slide, with chart and diagram parts of its own.
fn with_own_parts(tx: &mut Tx<'_>, slide: usize, n: ShapeNode) -> R<ShapeNode> {
    let s = tx.pres.slides.get(slide).ok_or(OpError::NoSlide(slide))?;
    let from = &s.info.rels;
    if !from.iter().any(is_frame_part) {
        return Ok(n);
    }
    let owner = s.info.part_name.as_str();
    let mut rels = from.clone();
    let mut taken = Vec::new();
    let mut copier = Copier {
        parts: &tx.pres.parts,
        name: &mut |old| clip::part_like(tx.pres, &mut taken, old),
        new: Vec::new(),
    };
    let map = copier.frames(&clip::rel_ids(&n), (owner, from), owner, &mut rels);
    let new = copier.new;
    if map.is_empty() {
        return Ok(n);
    }
    add_parts(tx, new)?;
    tx.fields(slide, |f| f.rels = rels)?;
    Ok(clip::remap_rels(&n, &map))
}

/// Adds parts to the package.
fn add_parts(tx: &mut Tx<'_>, insert: Vec<bo_model::slide::RawPart>) -> R<()> {
    if insert.is_empty() {
        return Ok(());
    }
    tx.op(SlideOp::Parts {
        index: tx.pres.parts.len(),
        remove: vec![],
        insert,
    })?;
    Ok(())
}

/// A copy of slide `s` of this deck, with chart and diagram parts of its own.
fn copied_slide(tx: &mut Tx<'_>, s: &bo_model::slide::Slide) -> R<bo_model::slide::Slide> {
    let mut copy = build::duplicate_slide(tx.pres, s);
    let mut taken = Vec::new();
    let mut copier = Copier {
        parts: &tx.pres.parts,
        name: &mut |old| clip::part_like(tx.pres, &mut taken, old),
        new: Vec::new(),
    };
    copier.slide(&s.info.part_name, &mut copy.info.rels);
    let mut new = copier.new;
    comment_copy::give_ids(tx.pres, std::slice::from_mut(&mut copy), &[]);
    comment_copy::name_slide(&copy, s.slide_id, &mut new);
    add_parts(tx, new)?;
    Ok(copy)
}

fn cmd_duplicate(tx: &mut Tx<'_>, sel: &mut SlideSel, (dx, dy): (f64, f64)) -> R<()> {
    let placed = place_slide(tx.pres, sel.slide);
    let items: Vec<Placed> = selected(&placed, &sel.ids).into_iter().cloned().collect();
    if items.is_empty() {
        return refuse("noSelection");
    }
    let mut next = next_shape_id(tx.pres, sel.slide);
    let mut new_ids = Vec::new();
    // What they do in the show goes with the copies.
    let all: Vec<_> = (items.iter().rev())
        .map(|p| node_clone(tx.pres, sel.slide, &p.path))
        .collect::<Result<_, _>>()?;
    let timing = copy_timing::take(tx.pres, sel.slide, &all);
    let mut ids = Vec::new();
    for p in items.iter().rev() {
        let n = node_clone(tx.pres, sel.slide, &p.path)?;
        let mut n = with_own_parts(tx, sel.slide, n)?;
        apply_box(tx.pres, sel.slide, &mut n, p, &p.b.translated(dx, dy));
        renumber(&mut n, &mut next);
        ids.extend(copy_timing::ids_of(std::slice::from_ref(&n)));
        if let Some(nv) = n.nv() {
            new_ids.push(nv.id);
        }
        let (last, parent) = p.path.split_last().ok_or(OpError::NoContainer)?;
        tx.insert_nodes(sel.slide, parent, last + 1, vec![n])?;
    }
    let ids: Vec<_> = copy_timing::ids_of(&all).into_iter().zip(ids).collect();
    copy_timing::give(tx, sel.slide, &timing, &ids, &[])?;
    new_ids.reverse();
    sel.ids = new_ids;
    Ok(())
}

fn cmd_zorder(tx: &mut Tx<'_>, sel: &SlideSel, to: ZOrder) -> R<()> {
    let placed = place_slide(tx.pres, sel.slide);
    let items = selected(&placed, &sel.ids);
    if items.is_empty() {
        return refuse("noSelection");
    }
    let mut parents: Vec<Vec<usize>> = items
        .iter()
        .map(|p| p.path[..p.path.len() - 1].to_vec())
        .collect();
    parents.sort();
    parents.dedup();
    for parent in parents {
        let old = ops::container(tx.pres, sel.slide, &parent)
            .cloned()
            .ok_or(OpError::NoContainer)?;
        let chosen: Vec<bool> = (0..old.len())
            .map(|i| {
                items.iter().any(|p| {
                    p.path.len() == parent.len() + 1
                        && p.path.starts_with(&parent)
                        && p.path[parent.len()] == i
                })
            })
            .collect();
        let mut idx: Vec<usize> = (0..old.len()).collect();
        match to {
            ZOrder::Front => idx.sort_by_key(|&i| chosen[i]),
            ZOrder::Back => idx.sort_by_key(|&i| !chosen[i]),
            ZOrder::Forward => {
                for i in (0..idx.len().saturating_sub(1)).rev() {
                    if chosen[idx[i]] && !chosen[idx[i + 1]] {
                        idx.swap(i, i + 1);
                    }
                }
            }
            ZOrder::Backward => {
                for i in 1..idx.len() {
                    if chosen[idx[i]] && !chosen[idx[i - 1]] {
                        idx.swap(i, i - 1);
                    }
                }
            }
        }
        let new: Vec<ShapeNode> = idx.iter().map(|&i| old[i].clone()).collect();
        let Some(first) = (0..old.len()).find(|&i| old[i] != new[i]) else {
            continue;
        };
        let last = (0..old.len())
            .rev()
            .find(|&i| old[i] != new[i])
            .unwrap_or(first);
        tx.op(SlideOp::Nodes {
            slide: sel.slide,
            parent,
            index: first,
            remove: old[first..=last].to_vec(),
            insert: new[first..=last].to_vec(),
        })?;
    }
    Ok(())
}

/// Bounding box (EMU) of a child transform, rotation included.
fn xfrm_bounds(x: &Xfrm) -> Option<(f64, f64, f64, f64)> {
    let (ox, oy) = x.off?;
    let (cx, cy) = x.ext?;
    let b = BoxR {
        cx: ox as f64 + cx as f64 / 2.0,
        cy: oy as f64 + cy as f64 / 2.0,
        w: cx as f64,
        h: cy as f64,
        rot: f64::from(x.rot.unwrap_or(0)) / 60_000.0,
    }
    .bounds();
    Some((b.x, b.y, b.right(), b.bottom()))
}

fn cmd_group(tx: &mut Tx<'_>, sel: &mut SlideSel) -> R<()> {
    let placed = place_slide(tx.pres, sel.slide);
    let items: Vec<Placed> = selected(&placed, &sel.ids).into_iter().cloned().collect();
    if items.len() < 2 {
        return refuse("groupNeedsTwo");
    }
    let parent = items[0].path[..items[0].path.len() - 1].to_vec();
    if items
        .iter()
        .any(|p| p.path.len() != parent.len() + 1 || !p.path.starts_with(&parent))
    {
        return refuse("groupSameLevel");
    }
    let mut children = Vec::new();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in &items {
        let mut n = node_clone(tx.pres, sel.slide, &p.path)?;
        if let ShapeNode::Shape(s) = &n {
            if s.nv.placeholder.is_some() {
                return refuse("groupPlaceholder");
            }
        }
        // Pin inherited transforms before the shape moves into the group.
        apply_box(tx.pres, sel.slide, &mut n, p, &p.b);
        let x = node_xfrm(tx.pres, sel.slide, &n).ok_or(EditError::Refused("noTransform"))?;
        let (a, b, c, d) = xfrm_bounds(&x).ok_or(EditError::Refused("noTransform"))?;
        x0 = x0.min(a);
        y0 = y0.min(b);
        x1 = x1.max(c);
        y1 = y1.max(d);
        children.push(n);
    }
    let id = next_shape_id(tx.pres, sel.slide);
    let off = (x0.round() as i64, y0.round() as i64);
    let ext = ((x1 - x0).round() as i64, (y1 - y0).round() as i64);
    let group = build::group(id, off, ext, children).ok_or(EditError::Refused("build"))?;
    let indices: Vec<usize> = items.iter().map(|p| p.path[parent.len()]).collect();
    for p in items.iter().rev() {
        tx.remove_node(sel.slide, &p.path)?;
    }
    let max = indices.iter().copied().max().unwrap_or(0);
    let at = max + 1 - indices.len();
    tx.insert_nodes(sel.slide, &parent, at, vec![group])?;
    sel.ids = vec![id];
    Ok(())
}

/// `parts`: the shapes each group had, for `regroup`.
fn cmd_ungroup(tx: &mut Tx<'_>, sel: &mut SlideSel, parts: &mut Vec<Vec<u32>>) -> R<()> {
    let placed = place_slide(tx.pres, sel.slide);
    let groups: Vec<Placed> = selected(&placed, &sel.ids)
        .into_iter()
        .filter(|p| {
            matches!(
                ops::node_at(tx.pres, sel.slide, &p.path),
                Some(ShapeNode::Group(_))
            )
        })
        .cloned()
        .collect();
    if groups.is_empty() {
        return refuse("noGroup");
    }
    let mut new_sel = Vec::new();
    for g in groups.iter().rev() {
        let Some(ShapeNode::Group(node)) = ops::node_at(tx.pres, sel.slide, &g.path).cloned()
        else {
            continue;
        };
        // The group's flips move onto its children (§20.1.7.6 xfrm flipH/flipV).
        let gx = node.props.xfrm.clone().unwrap_or_default();
        let (fh, fv) = (gx.flip_h.unwrap_or(false), gx.flip_v.unwrap_or(false));
        let first = new_sel.len();
        let mut kids = Vec::new();
        for (i, mut c) in node.children.into_iter().enumerate() {
            if fh || fv {
                toggle_flips(&mut c, fh, fv);
            }
            // Re-express each child in the group's parent space.
            if let Some(cp) = g.children.iter().find(|p| p.path.last() == Some(&i)) {
                let as_parent = Placed {
                    frame: g.frame,
                    ..cp.clone()
                };
                apply_box(tx.pres, sel.slide, &mut c, &as_parent, &cp.b);
            }
            if let Some(nv) = c.nv() {
                new_sel.push(nv.id);
            }
            kids.push(c);
        }
        parts.push(new_sel[first..].to_vec());
        let (last, parent) = g.path.split_last().ok_or(OpError::NoContainer)?;
        tx.remove_node(sel.slide, &g.path)?;
        tx.insert_nodes(sel.slide, parent, *last, kids)?;
    }
    sel.ids = new_sel;
    Ok(())
}

/// Toggle the flips of a node's own transform.
fn toggle_flips(n: &mut ShapeNode, fh: bool, fv: bool) {
    let x = match n {
        ShapeNode::Shape(s) => s.props.xfrm.as_mut(),
        ShapeNode::Picture(p) => p.props.xfrm.as_mut(),
        ShapeNode::Connector(c) => c.props.xfrm.as_mut(),
        ShapeNode::Group(g) => g.props.xfrm.as_mut(),
        ShapeNode::Frame(f) => Some(&mut f.xfrm),
        ShapeNode::Other(_) => None,
    };
    if let Some(x) = x {
        let t = |v: Option<bool>, on: bool| {
            let r = v.unwrap_or(false) ^ on;
            r.then_some(true)
        };
        x.flip_h = t(x.flip_h, fh);
        x.flip_v = t(x.flip_v, fv);
    }
}

fn move_items(tx: &mut Tx<'_>, slide: usize, moves: &[(Placed, f64, f64)]) -> R<()> {
    for (p, dx, dy) in moves {
        if dx.abs() < 1e-9 && dy.abs() < 1e-9 {
            continue;
        }
        let mut n = node_clone(tx.pres, slide, &p.path)?;
        apply_box(tx.pres, slide, &mut n, p, &p.b.translated(*dx, *dy));
        tx.replace_node(slide, &p.path, n)?;
    }
    Ok(())
}

/// `on_slide`: several shapes too go by the slide, not by the box around them.
fn cmd_align(tx: &mut Tx<'_>, sel: &SlideSel, to: AlignTo, on_slide: bool) -> R<()> {
    let placed = place_slide(tx.pres, sel.slide);
    let items: Vec<Placed> = selected(&placed, &sel.ids).into_iter().cloned().collect();
    if items.is_empty() {
        return refuse("noSelection");
    }
    let (sw, sh) = slide_size(tx.pres);
    let target = if on_slide || items.len() == 1 {
        Rect {
            x: 0.0,
            y: 0.0,
            w: sw,
            h: sh,
        }
    } else {
        Rect::union_all(items.iter().map(|p| p.b.bounds())).unwrap_or_default()
    };
    let moves: Vec<(Placed, f64, f64)> = items
        .into_iter()
        .map(|p| {
            let r = p.b.bounds();
            let (dx, dy) = match to {
                AlignTo::Left => (target.x - r.x, 0.0),
                AlignTo::Center => (target.x + target.w / 2.0 - (r.x + r.w / 2.0), 0.0),
                AlignTo::Right => (target.right() - r.right(), 0.0),
                AlignTo::Top => (0.0, target.y - r.y),
                AlignTo::Middle => (0.0, target.y + target.h / 2.0 - (r.y + r.h / 2.0)),
                AlignTo::Bottom => (0.0, target.bottom() - r.bottom()),
            };
            (p, dx, dy)
        })
        .collect();
    move_items(tx, sel.slide, &moves)
}

fn cmd_distribute(tx: &mut Tx<'_>, sel: &SlideSel, axis: Axis, on_slide: bool) -> R<()> {
    let placed = place_slide(tx.pres, sel.slide);
    let mut items: Vec<(Placed, Rect)> = selected(&placed, &sel.ids)
        .into_iter()
        .map(|p| (p.clone(), p.b.bounds()))
        .collect();
    if items.is_empty() {
        return refuse("noSelection");
    }
    let (sw, sh) = slide_size(tx.pres);
    let horizontal = axis == Axis::Horizontal;
    let key = |r: &Rect| if horizontal { r.x } else { r.y };
    let size = |r: &Rect| if horizontal { r.w } else { r.h };
    items.sort_by(|a, b| key(&a.1).total_cmp(&key(&b.1)));
    // Three or more shapes spread between the outer ones; fewer across the slide.
    let (start, end) = if items.len() >= 3 && !on_slide {
        let u = Rect::union_all(items.iter().map(|i| i.1)).unwrap_or_default();
        if horizontal {
            (u.x, u.right())
        } else {
            (u.y, u.bottom())
        }
    } else if horizontal {
        (0.0, sw)
    } else {
        (0.0, sh)
    };
    let total: f64 = items.iter().map(|i| size(&i.1)).sum();
    let n = items.len();
    let gap = if n > 1 {
        (end - start - total) / (n - 1) as f64
    } else {
        0.0
    };
    let mut pos = if n == 1 {
        start + (end - start - total) / 2.0
    } else {
        start
    };
    let mut moves = Vec::new();
    for (p, r) in items {
        let d = pos - key(&r);
        pos += size(&r) + gap;
        moves.push(if horizontal { (p, d, 0.0) } else { (p, 0.0, d) });
    }
    move_items(tx, sel.slide, &moves)
}

fn insert_top(tx: &mut Tx<'_>, sel: &mut SlideSel, node: Option<ShapeNode>) -> R<()> {
    let mut node = node.ok_or(EditError::Refused("build"))?;
    typed_lang::adopt(&mut node, &typed_lang::deck_lang(tx.pres));
    let id = node.nv().map_or(0, |nv| nv.id);
    let len = tx
        .pres
        .slides
        .get(sel.slide)
        .ok_or(OpError::NoSlide(sel.slide))?
        .data
        .shapes
        .len();
    tx.insert_nodes(sel.slide, &[], len, vec![node])?;
    sel.ids = vec![id];
    Ok(())
}

fn text_target(tx: &Tx<'_>, sel: &SlideSel, id: Option<u32>) -> R<Vec<usize>> {
    let placed = place_slide(tx.pres, sel.slide);
    let id = match id {
        Some(i) => i,
        None => match sel.ids.as_slice() {
            [one] => *one,
            _ => return refuse("noSelection"),
        },
    };
    find(&placed, id)
        .map(|p| p.path.clone())
        .ok_or(EditError::Refused("noShape"))
}

fn cmd_set_text(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    id: Option<u32>,
    value: &str,
    keyboard: Option<&str>,
    fonts: &mut bo_text::FontManager,
) -> R<()> {
    let path = text_target(tx, sel, id)?;
    let placed = place_slide(tx.pres, sel.slide);
    let p = placed_at(&placed, &path).cloned();
    let mut n = node_clone(tx.pres, sel.slide, &path)?;
    let ShapeNode::Shape(s) = &mut n else {
        return refuse("noText");
    };
    let tb = s.text.get_or_insert_with(|| TextBody {
        list_style: Some(bo_model::slide::ListStyle::default()),
        ..TextBody::default()
    });
    typed_lang::set_text(tb, value, keyboard);
    // §21.1.2.1.2 spAutoFit while typing.
    let fitted = p
        .as_ref()
        .and_then(|p| rich::autofit(tx.pres, sel.slide, s, &p.b, fonts));
    if let (Some(p), Some(b)) = (p.as_ref(), fitted) {
        apply_box(tx.pres, sel.slide, &mut n, p, &b);
    }
    tx.replace_node(sel.slide, &path, n)?;
    Ok(())
}

/// Prompt text of an empty slide placeholder whose layout placeholder has a custom prompt
/// (§19.3.1.36 ph@hasCustomPrompt: the layout shape's own text is the prompt); empty when
/// the default prompt applies.
fn custom_prompt(pres: &Presentation, slide: usize, ph: &bo_model::slide::Placeholder) -> String {
    let Some(layout) = pres
        .slides
        .get(slide)
        .and_then(|s| pres.layouts.get(s.layout))
    else {
        return String::new();
    };
    match bo_pptx::inherit::find_placeholder(&layout.data.shapes, ph, false) {
        Some(l)
            if l.nv
                .placeholder
                .as_ref()
                .and_then(|p| p.has_custom_prompt)
                .unwrap_or(false) =>
        {
            l.text.as_ref().map(TextBody::text).unwrap_or_default()
        }
        _ => String::new(),
    }
}

/// Fit the text of shapes `ids` again after their box or text format changed, as the
/// reference app does on resize and on a new font size: `spAutoFit` (§21.1.2.1.2) snaps the
/// height to the text ([`fit`] stores the new font scale of `normAutofit`, §21.1.2.1.3).
fn refit_shapes(
    tx: &mut Tx<'_>,
    slide: usize,
    ids: &[u32],
    fonts: &mut bo_text::FontManager,
) -> R<()> {
    let placed = place_slide(tx.pres, slide);
    for p in selected(&placed, ids) {
        let n0 = node_clone(tx.pres, slide, &p.path)?;
        let mut n = n0.clone();
        let ShapeNode::Shape(s) = &mut n else {
            continue;
        };
        if s.text.is_none() {
            continue;
        }
        if let Some(b) = rich::autofit(tx.pres, slide, s, &p.b, fonts) {
            apply_box(tx.pres, slide, &mut n, p, &b);
        }
        if n != n0 {
            tx.replace_node(slide, &p.path, n)?;
        }
    }
    Ok(())
}

/// [`cmd_format`] in the master view: the format also goes into the text style
/// the slides inherit — the master's title / body style (§19.3.1.49 titleStyle,
/// §19.3.1.5 bodyStyle) for its title and body placeholders, the placeholder's
/// own list style (§21.1.2.4.12 lstStyle) on a layout or for the master's other
/// placeholders — at the list levels of the formatted paragraphs (every level
/// the style defines when whole placeholders are selected).
fn cmd_format_master(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    f: &TextFormat,
    text_sel: Option<rich::TextSel>,
) -> R<()> {
    let placed = place_slide(tx.pres, sel.slide);
    // Shapes, the list levels formatted in each (`None`: whole shape) and the
    // formatting state the toggles start from — all read before the change.
    let mut targets: Vec<(Vec<usize>, Option<Vec<u8>>, FormatState)> = Vec::new();
    match text_sel {
        Some(ts) if ts.cell.is_some() => {}
        Some(ts) => {
            if let Some(p) = find(&placed, ts.id) {
                if let Some(ShapeNode::Shape(s)) = ops::node_at(tx.pres, sel.slide, &p.path) {
                    if let Some(tb) = &s.text {
                        let (mut a, mut b) = (ts.start.min(ts.end), ts.start.max(ts.end));
                        if a == b && !f.is_paragraph() {
                            (a, b) = text::word_at(&text::body_text(tb), a);
                        }
                        let levels: Vec<u8> = text::para_ranges(tb)
                            .iter()
                            .zip(&tb.paragraphs)
                            .filter(|((s0, e0), _)| *s0 <= b && a <= *e0)
                            .map(|(_, p)| p.props.as_ref().and_then(|pp| pp.lvl).unwrap_or(0))
                            .collect();
                        let state =
                            format_state_at(tx.pres, sel.slide, s, Some((ts.start, ts.end)));
                        targets.push((p.path.clone(), Some(levels), state));
                    }
                }
            }
        }
        None => {
            for p in selected(&placed, &sel.ids) {
                if let Some(ShapeNode::Shape(s)) = ops::node_at(tx.pres, sel.slide, &p.path) {
                    if s.text.is_some() {
                        let state = format_state(tx.pres, sel.slide, s);
                        targets.push((p.path.clone(), None, state));
                    }
                }
            }
        }
    }
    cmd_format(tx, sel, f, text_sel)?;
    for (path, levels, state) in targets {
        master::format_style(tx, sel, &path, levels.as_deref(), f, &state)?;
    }
    Ok(())
}

fn cmd_format(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    f: &TextFormat,
    text_sel: Option<rich::TextSel>,
) -> R<()> {
    let placed = place_slide(tx.pres, sel.slide);
    if let Some((ts, rc)) = text_sel.and_then(|t| Some((t, t.cell?))) {
        // Inside a table cell's text: same as a shape's, on the cell's text body.
        let tbl = table_of(tx.pres, sel.slide, ts.id).ok_or(EditError::Refused("noTable"))?;
        let state = format_state_at(
            tx.pres,
            sel.slide,
            &cell_shape(&tbl, rc),
            Some((ts.start, ts.end)),
        );
        if matches!(f, TextFormat::Body { .. }) {
            let cell = table::TableSel {
                id: ts.id,
                r0: rc.0,
                c0: rc.1,
                r1: rc.0,
                c1: rc.1,
            };
            return table_cmds::format_cells(tx, sel, cell, f);
        }
        return edit_table(tx, sel, ts.id, |t| {
            let Some(cell) = t.rows.get_mut(rc.0).and_then(|row| row.cells.get_mut(rc.1)) else {
                return false;
            };
            let tb = cell.text.get_or_insert_with(TextBody::default);
            let (mut a, mut b) = (ts.start.min(ts.end), ts.start.max(ts.end));
            if a == b && !f.is_paragraph() {
                (a, b) = text::word_at(&text::body_text(tb), a);
            }
            let default_size = state.size.unwrap_or(18.0);
            text::apply_format_range(tb, f, &state, default_size, a, b);
            true
        });
    }
    if let Some(ts) = text_sel {
        // Inside the text: format the selected characters / paragraphs.
        let path = find(&placed, ts.id)
            .map(|p| p.path.clone())
            .ok_or(EditError::Refused("noShape"))?;
        let mut n = node_clone(tx.pres, sel.slide, &path)?;
        let state = match &n {
            ShapeNode::Shape(s) => format_state_at(tx.pres, sel.slide, s, Some((ts.start, ts.end))),
            _ => return refuse("noText"),
        };
        let ShapeNode::Shape(s) = &mut n else {
            return refuse("noText");
        };
        let Some(tb) = &mut s.text else {
            return refuse("noText");
        };
        let (mut a, mut b) = (ts.start.min(ts.end), ts.start.max(ts.end));
        if a == b && !f.is_paragraph() {
            // A collapsed caret formats the word around it.
            (a, b) = text::word_at(&text::body_text(tb), a);
        }
        let default_size = state.size.unwrap_or(18.0);
        text::apply_format_range(tb, f, &state, default_size, a, b);
        tx.replace_node(sel.slide, &path, n)?;
        return Ok(());
    }
    let paths: Vec<Vec<usize>> = selected(&placed, &sel.ids)
        .iter()
        .map(|p| p.path.clone())
        .collect();
    // Toggle state comes from the first shape with text.
    let mut state = None;
    for p in &paths {
        if let Some(ShapeNode::Shape(s)) = ops::node_at(tx.pres, sel.slide, p) {
            if s.text.is_some() {
                state = Some(format_state(tx.pres, sel.slide, s));
                break;
            }
        }
    }
    let Some(state) = state else {
        return refuse("noText");
    };
    let default_size = state.size.unwrap_or(18.0);
    for p in paths {
        let mut n = node_clone(tx.pres, sel.slide, &p)?;
        if let ShapeNode::Shape(s) = &mut n {
            if let Some(tb) = &mut s.text {
                text::apply_format(tb, f, &state, default_size);
                tx.replace_node(sel.slide, &p, n)?;
            }
        }
    }
    Ok(())
}

fn fill_of(hex: Option<&str>) -> R<Fill> {
    match hex {
        None => Ok(Fill::None),
        Some(h) => text::parse_hex(h)
            .map(|v| Fill::Solid(bo_model::slide::Color::srgb(v)))
            .ok_or(EditError::Refused("badColor")),
    }
}

fn cmd_fill(tx: &mut Tx<'_>, sel: &SlideSel, hex: Option<&str>) -> R<()> {
    let fill = fill_of(hex)?;
    let placed = place_slide(tx.pres, sel.slide);
    let paths: Vec<Vec<usize>> = selected(&placed, &sel.ids)
        .iter()
        .map(|p| p.path.clone())
        .collect();
    if paths.is_empty() {
        return refuse("noSelection");
    }
    for p in paths {
        let mut n = node_clone(tx.pres, sel.slide, &p)?;
        // §20.1.8 fill of spPr.
        if let ShapeNode::Shape(s) = &mut n {
            s.props.fill = Some(fill.clone());
            tx.replace_node(sel.slide, &p, n)?;
        }
    }
    Ok(())
}

fn cmd_line(tx: &mut Tx<'_>, sel: &SlideSel, hex: Option<&str>, width: Option<f64>) -> R<()> {
    let fill = fill_of(hex)?;
    let placed = place_slide(tx.pres, sel.slide);
    let paths: Vec<Vec<usize>> = selected(&placed, &sel.ids)
        .iter()
        .map(|p| p.path.clone())
        .collect();
    if paths.is_empty() {
        return refuse("noSelection");
    }
    for p in paths {
        let mut n = node_clone(tx.pres, sel.slide, &p)?;
        let props = match &mut n {
            ShapeNode::Shape(s) => &mut s.props,
            ShapeNode::Picture(pic) => &mut pic.props,
            ShapeNode::Connector(c) => &mut c.props,
            _ => continue,
        };
        // §20.1.2.2.24 ln: explicit line overrides the style's lnRef.
        let line = props.line.get_or_insert_with(Default::default);
        line.fill = Some(fill.clone());
        if let Some(w) = width {
            line.w = Some((w.clamp(0.0, 1584.0) * EMU_PT).round() as i64);
        }
        tx.replace_node(sel.slide, &p, n)?;
    }
    Ok(())
}

/// Layout for a new slide after the current one: the same layout, or the
/// master's content layout when the current slide is a title slide.
fn layout_for_new(pres: &Presentation, after: usize) -> Option<usize> {
    let cur = pres
        .slides
        .get(after)
        .map(|s| s.layout)
        .or(if pres.layouts.is_empty() {
            None
        } else {
            Some(0)
        })?;
    let l = pres.layouts.get(cur)?;
    if l.kind.as_deref() == Some("title") {
        if let Some(i) = pres
            .layouts
            .iter()
            .position(|o| o.master == l.master && o.kind.as_deref() == Some("obj"))
        {
            return Some(i);
        }
    }
    Some(cur)
}

fn cmd_add_slide(
    tx: &mut Tx<'_>,
    sel: &mut SlideSel,
    after: Option<usize>,
    layout: Option<usize>,
) -> R<()> {
    let n = tx.pres.slides.len();
    let after = after.unwrap_or(sel.slide).min(n.saturating_sub(1));
    let layout = match layout {
        Some(l) if l < tx.pres.layouts.len() => l,
        Some(_) => return refuse("noLayout"),
        None => layout_for_new(tx.pres, after).ok_or(EditError::Refused("noLayout"))?,
    };
    let slide = build::slide_from_layout(tx.pres, layout);
    let at = if n == 0 { 0 } else { after + 1 };
    tx.op(SlideOp::Slides {
        index: at,
        remove: vec![],
        insert: vec![slide],
    })?;
    *sel = SlideSel {
        slide: at,
        ids: vec![],
    };
    Ok(())
}

fn cmd_delete_slide(tx: &mut Tx<'_>, sel: &mut SlideSel, index: Option<usize>) -> R<()> {
    let i = index.unwrap_or(sel.slide);
    // Links of other slides to this one go with it (§21.1.2.3.5, `hlinksldjump`).
    action::drop_links_to(tx, i)?;
    let s = tx.pres.slides.get(i).cloned().ok_or(OpError::NoSlide(i))?;
    tx.op(SlideOp::Slides {
        index: i,
        remove: vec![s],
        insert: vec![],
    })?;
    let n = tx.pres.slides.len();
    *sel = SlideSel {
        slide: if i >= n { n.saturating_sub(1) } else { i },
        ids: vec![],
    };
    Ok(())
}

fn cmd_duplicate_slide(tx: &mut Tx<'_>, sel: &mut SlideSel, index: Option<usize>) -> R<()> {
    let i = index.unwrap_or(sel.slide);
    let s = (tx.pres.slides.get(i).cloned()).ok_or(OpError::NoSlide(i))?;
    let copy = copied_slide(tx, &s)?;
    tx.op(SlideOp::Slides {
        index: i + 1,
        remove: vec![],
        insert: vec![copy],
    })?;
    *sel = SlideSel {
        slide: i + 1,
        ids: vec![],
    };
    Ok(())
}

fn cmd_move_slide(tx: &mut Tx<'_>, sel: &mut SlideSel, from: usize, to: usize) -> R<()> {
    let n = tx.pres.slides.len();
    if from >= n || to >= n {
        return refuse("noSlide");
    }
    if from == to {
        return Ok(());
    }
    let s = tx.pres.slides[from].clone();
    tx.op(SlideOp::Slides {
        index: from,
        remove: vec![s.clone()],
        insert: vec![],
    })?;
    tx.op(SlideOp::Slides {
        index: to,
        remove: vec![],
        insert: vec![s],
    })?;
    *sel = SlideSel {
        slide: to,
        ids: vec![],
    };
    Ok(())
}

/// The part of the notes master (§19.3.1.27); a deck without one gets one.
fn notes_master(tx: &mut Tx<'_>) -> R<String> {
    if let Some(m) = build::notes_master(tx.pres) {
        return Ok(m);
    }
    let nm = build::new_notes_master(tx.pres).ok_or(EditError::Refused("build"))?;
    let at = tx.pres.parts.len();
    tx.op(SlideOp::Parts {
        index: at,
        remove: vec![],
        insert: nm.parts,
    })?;
    let before = ops::PresFields::of(tx.pres);
    let mut after = before.clone();
    after.rels.push(nm.rel);
    after.extra.push(bo_pptx::presentation_extra(nm.id_list));
    tx.op(SlideOp::Pres {
        before: Box::new(before),
        after: Box::new(after),
    })?;
    Ok(nm.master)
}

fn cmd_set_notes(tx: &mut Tx<'_>, slide: usize, value: &str) -> R<()> {
    let s = tx.pres.slides.get(slide).ok_or(OpError::NoSlide(slide))?;
    if let Some(notes) = &s.notes {
        let mut notes = notes.clone();
        if let Some(i) = notes_body_index(&notes) {
            if let Some(ShapeNode::Shape(sh)) = notes.data.shapes.get_mut(i) {
                let tb = sh.text.get_or_insert_with(TextBody::default);
                typed_lang::set_text(tb, value, None);
            }
        } else {
            // No body placeholder: add one (§19.3.1.36 ph type="body").
            let fresh = build::notes(tx.pres, "/ppt/notesMasters/notesMaster1.xml", value)
                .ok_or(EditError::Refused("build"))?;
            if let Some(body) = fresh.data.shapes.into_iter().nth(1) {
                notes.data.shapes.push(body);
            }
        }
        tx.fields(slide, |f| f.notes = Some(notes))?;
        return Ok(());
    }
    if value.is_empty() {
        return Ok(());
    }
    let master = notes_master(tx)?;
    let notes = build::notes(tx.pres, &master, value).ok_or(EditError::Refused("build"))?;
    tx.fields(slide, |f| f.notes = Some(notes))?;
    Ok(())
}

/// Insert a picture part + relationship + `p:pic` (sized at 96 dpi, fitted to 80 % of the slide).
fn cmd_picture(tx: &mut Tx<'_>, sel: &mut SlideSel, bytes: Vec<u8>, name: &str) -> R<()> {
    let (pw, ph) = crate::edit::image_size(&bytes).ok_or(EditError::Refused("badImage"))?;
    let (ext, mime) = match bo_render::image::sniff(&bytes) {
        bo_render::image::Format::Jpeg => ("jpeg", "image/jpeg"),
        _ => ("png", "image/png"),
    };
    let (sw, sh) = slide_size(tx.pres);
    let mut w = f64::from(pw) * 0.75;
    let mut h = f64::from(ph) * 0.75;
    let k = (sw * 0.8 / w).min(sh * 0.8 / h).min(1.0);
    w *= k;
    h *= k;
    let slide = sel.slide;
    let s = tx.pres.slides.get(slide).ok_or(OpError::NoSlide(slide))?;
    let rid = (1..=s.info.rels.len() + 1)
        .map(|n| format!("rId{n}"))
        .find(|id| s.info.rels.iter().all(|r| &r.id != id))
        .unwrap_or_default();
    let part = build::unique_part(tx.pres, "/ppt/media/image", ext);
    let target = format!("../media/{}", part.rsplit('/').next().unwrap_or_default());
    let id = next_shape_id(tx.pres, slide);
    let node = build::picture(id, &rid, name, (sw - w) / 2.0, (sh - h) / 2.0, w, h);
    let at = tx.pres.parts.len();
    tx.op(SlideOp::Parts {
        index: at,
        remove: vec![],
        insert: vec![bo_model::slide::RawPart {
            name: part,
            content_type: Some(mime.into()),
            data: bytes,
        }],
    })?;
    tx.fields(slide, |f| {
        f.rels.push(Rel {
            id: rid.clone(),
            rel_type: format!("{}image", bo_pptx::RELATIONSHIP_NS),
            target,
            external: false,
        });
    })?;
    insert_top(tx, sel, node)
}

// ---------------------------------------------------------------------------
// Adjust handles and connectors
// ---------------------------------------------------------------------------

/// Re-route the attached connectors of every slide the transaction changed
/// (a connector follows the connection sites of the shapes it joins).
fn reroute_connectors(tx: &mut Tx<'_>) -> R<()> {
    // Shapes changed by the transaction, per slide.
    let mut changed: Vec<(usize, Vec<u32>)> = Vec::new();
    for op in &tx.ops {
        if let SlideOp::Nodes { slide, insert, .. } = op {
            let mut ids = Vec::new();
            for n in insert {
                all_ids(n, &mut ids);
            }
            match changed.iter_mut().find(|(s, _)| s == slide) {
                Some((_, v)) => v.extend(ids),
                None => changed.push((*slide, ids)),
            }
        }
    }
    for (slide, ids) in changed {
        let placed = place_slide(tx.pres, slide);
        let mut changes = Vec::new();
        // Connectors at any depth (inside groups too).
        let mut all: Vec<&Placed> = Vec::new();
        connect::walk(&placed, &mut |p| all.push(p));
        for p in all {
            if let Some(ShapeNode::Connector(c)) = ops::node_at(tx.pres, slide, &p.path) {
                let joins_changed = [0, 1]
                    .iter()
                    .any(|&e| connect::cxn_ref(c, e).is_some_and(|(id, _)| ids.contains(&id)));
                if !joins_changed {
                    continue;
                }
                if let Some(n) = connect::reroute(tx.pres, slide, &placed, p, c) {
                    changes.push((p.path.clone(), ShapeNode::Connector(Box::new(n))));
                }
            }
        }
        for (path, n) in changes {
            tx.replace_node(slide, &path, n)?;
        }
    }
    Ok(())
}

/// Connectors glued to the shapes `from` are glued again to the nearest connection site of
/// the shapes `to`, by where their end is now (CORE-SHAPE-001: after an outline change — edit
/// points, merge — the sites move or the shape is replaced; the connector keeps its place and
/// is routed to the new site when the transaction ends, see [`reroute_connectors`]).
pub(super) fn reglue(tx: &mut Tx<'_>, slide: usize, from: &[u32], to: &[u32]) -> R<()> {
    let placed = place_slide(tx.pres, slide);
    let mut targets: Vec<(u32, (f64, f64))> = Vec::new();
    for &id in to {
        if let Some(p) = find(&placed, id) {
            if let Some(n) = ops::node_at(tx.pres, slide, &p.path) {
                targets.extend(
                    connect::sites(tx.pres, slide, p, n)
                        .into_iter()
                        .map(|s| (id, s)),
                );
            }
        }
    }
    let mut all: Vec<&Placed> = Vec::new();
    connect::walk(&placed, &mut |p| all.push(p));
    let mut changes = Vec::new();
    for p in all {
        let Some(ShapeNode::Connector(c)) = ops::node_at(tx.pres, slide, &p.path) else {
            continue;
        };
        let Some(x) = c.props.xfrm.as_ref() else {
            continue;
        };
        let ends = connect::ends(p, x);
        let mut nc = (**c).clone();
        let mut changed = false;
        for (e, at) in ends.iter().enumerate() {
            if !connect::cxn_ref(c, e).is_some_and(|(id, _)| from.contains(&id)) {
                continue;
            }
            // Site index within its shape.
            let best = targets
                .iter()
                .enumerate()
                .min_by(|a, b| {
                    let d = |s: &(f64, f64)| (s.0 - at.0).hypot(s.1 - at.1);
                    d(&a.1 .1).total_cmp(&d(&b.1 .1))
                })
                .map(|(i, (id, _))| {
                    let first = targets.iter().position(|t| t.0 == *id).unwrap_or(i);
                    (*id, (i - first) as u32)
                });
            connect::set_cxn_ref(&mut nc, e, best);
            changed = true;
        }
        if changed {
            changes.push((p.path.clone(), ShapeNode::Connector(Box::new(nc))));
        }
    }
    for (path, n) in changes {
        tx.replace_node(slide, &path, n)?;
    }
    Ok(())
}

fn the_one(tx: &Tx<'_>, sel: &SlideSel) -> R<(Placed, ShapeNode)> {
    let placed = place_slide(tx.pres, sel.slide);
    let [id] = sel.ids.as_slice() else {
        return refuse("noSelection");
    };
    let p = find(&placed, *id)
        .cloned()
        .ok_or(EditError::Refused("noShape"))?;
    let n = node_clone(tx.pres, sel.slide, &p.path)?;
    Ok((p, n))
}

fn cmd_adjust(tx: &mut Tx<'_>, sel: &SlideSel, index: usize, x: f64, y: f64) -> R<()> {
    let (p, n) = the_one(tx, sel)?;
    let new = connect::adjust(tx.pres, sel.slide, &p, &n, index, x, y)
        .ok_or(EditError::Refused("noHandle"))?;
    tx.replace_node(sel.slide, &p.path, new)?;
    Ok(())
}

fn cmd_connector_end(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    end: usize,
    x: f64,
    y: f64,
    tol: f64,
) -> R<()> {
    let (p, n) = the_one(tx, sel)?;
    let ShapeNode::Connector(mut c) = n else {
        return refuse("noConnector");
    };
    if end > 1 {
        return refuse("noConnector");
    }
    let placed = place_slide(tx.pres, sel.slide);
    let x0 = c
        .props
        .xfrm
        .clone()
        .ok_or(EditError::Refused("noTransform"))?;
    let [a, b] = connect::ends(&p, &x0);
    let hit = connect::nearest_site(tx.pres, sel.slide, &placed, x, y, tol, c.nv.id);
    let to = hit.map_or((x, y), |h| h.2);
    connect::set_cxn_ref(&mut c, end, hit.map(|h| (h.0, h.1)));
    let (a, b) = if end == 0 { (to, b) } else { (a, to) };
    let routed = connect::route(&p, &c, a, b);
    tx.replace_node(sel.slide, &p.path, ShapeNode::Connector(Box::new(routed)))?;
    Ok(())
}

fn cmd_insert_connector(tx: &mut Tx<'_>, sel: &mut SlideSel, preset: Option<&str>) -> R<()> {
    let placed = place_slide(tx.pres, sel.slide);
    let items = selected(&placed, &sel.ids);
    let [p0, p1] = items.as_slice() else {
        return refuse("connectNeedsTwo");
    };
    let node = |p: &Placed| ops::node_at(tx.pres, sel.slide, &p.path);
    let (Some(n0), Some(n1)) = (node(p0), node(p1)) else {
        return refuse("noShape");
    };
    let s0 = connect::sites(tx.pres, sel.slide, p0, n0);
    let s1 = connect::sites(tx.pres, sel.slide, p1, n1);
    let mut best: Option<(usize, usize, f64)> = None;
    for (i, a) in s0.iter().enumerate() {
        for (j, b) in s1.iter().enumerate() {
            let d = (a.0 - b.0).hypot(a.1 - b.1);
            if best.is_none_or(|x| d < x.2) {
                best = Some((i, j, d));
            }
        }
    }
    let Some((i, j, _)) = best else {
        return refuse("noSites");
    };
    let id = next_shape_id(tx.pres, sel.slide);
    let Some(ShapeNode::Connector(mut c)) =
        build::connector(id, preset.unwrap_or("straightConnector1")).map(|mut n| {
            defaults::apply(tx.pres, sel.slide, &mut n);
            n
        })
    else {
        return refuse("build");
    };
    connect::set_cxn_ref(&mut c, 0, Some((p0.id, i as u32)));
    connect::set_cxn_ref(&mut c, 1, Some((p1.id, j as u32)));
    let base = c.props.xfrm.clone().unwrap_or_default();
    c.props.xfrm = Some(connect::xfrm_between(&base, s0[i], s1[j]));
    // Elbow and curved connectors leave a site along its outward direction
    // (§20.1.9.9 cxn@ang): a vertical start turns the connector by 90°, so its
    // first segment (along the local x axis) runs vertically.
    let bent = matches!(
        c.props.geometry,
        Some(bo_model::slide::Geometry::Preset { ref name, .. })
            if name.starts_with("bentConnector") || name.starts_with("curvedConnector")
    );
    let vertical = connect::site_angles(tx.pres, sel.slide, p0, n0)
        .get(i)
        .is_some_and(|a| (a.rem_euclid(180.0) - 90.0).abs() < 45.0);
    if bent && vertical {
        let at = Placed {
            id,
            path: Vec::new(),
            b: BoxR {
                rot: 90.0,
                ..BoxR::default()
            },
            frame: geom::Frame::root(),
            children: Vec::new(),
        };
        let mut routed = connect::route(&at, &c, s0[i], s1[j]);
        // A new connector keeps its default bends (adjust values, §20.1.9.5).
        routed.props.geometry = c.props.geometry.clone();
        *c = routed;
    }
    insert_top(tx, sel, Some(ShapeNode::Connector(c)))
}

// ---------------------------------------------------------------------------
// Clipboard
// ---------------------------------------------------------------------------

/// Copy the selected shapes (top-level space, inherited transforms pinned).
fn copy_shapes(pres: &Presentation, sel: &SlideSel, deck: u64) -> R<(clip::Clip, Vec<u32>)> {
    let placed = place_slide(pres, sel.slide);
    let items: Vec<Placed> = selected(&placed, &sel.ids).into_iter().cloned().collect();
    if items.is_empty() {
        return refuse("noSelection");
    }
    let mut nodes = Vec::new();
    let mut boxes = Vec::new();
    let mut top = Vec::new();
    for p in &items {
        let mut n = node_clone(pres, sel.slide, &p.path)?;
        let as_root = Placed {
            frame: geom::Frame::root(),
            ..p.clone()
        };
        apply_box(pres, sel.slide, &mut n, &as_root, &p.b);
        boxes.push(p.b);
        top.push(p.path[0]);
        nodes.push(n);
    }
    let timing = copy_timing::take(pres, sel.slide, &nodes);
    let (rels, frame_parts) = clip::collect_rels(pres, sel.slide, &nodes);
    // Top-level shapes to draw for the clipboard picture.
    top.sort_unstable();
    top.dedup();
    let ids = top
        .iter()
        .filter_map(|&i| {
            pres.slides
                .get(sel.slide)
                .and_then(|s| s.data.shapes.get(i))
                .and_then(ShapeNode::nv)
                .map(|nv| nv.id)
        })
        .collect();
    Ok((
        clip::Clip {
            deck,
            source: None,
            look: Some(keep_source::source_look(pres, sel.slide)),
            kind: clip::ClipKind::Shapes {
                slide: sel.slide,
                nodes,
                rels,
                timing: Box::new(timing),
                frame_parts,
                bounds: clip::bounds_of(&boxes),
            },
            pastes: 0,
        },
        ids,
    ))
}

/// Paste clipboard shapes onto the current slide.
fn paste_shapes(tx: &mut Tx<'_>, sel: &mut SlideSel, c: &mut clip::Clip, deck: u64) -> R<()> {
    let clip::ClipKind::Shapes {
        slide: from,
        nodes,
        rels,
        timing,
        frame_parts,
        ..
    } = &c.kind
    else {
        return refuse("noClip");
    };
    let slide = sel.slide;
    let s = tx.pres.slides.get(slide).ok_or(OpError::NoSlide(slide))?;
    let part_name = s.info.part_name.clone();
    let mut slide_rels = s.info.rels.clone();
    // A pasted chart or diagram has parts of its own.
    let source: Vec<Rel> = rels.iter().map(|c| c.rel.clone()).collect();
    let ids: Vec<String> = nodes.iter().flat_map(clip::rel_ids).collect();
    let mut taken = Vec::new();
    let mut copier = Copier {
        parts: frame_parts,
        name: &mut |old| clip::part_like(tx.pres, &mut taken, old),
        new: Vec::new(),
    };
    let mut map = copier.frames(&ids, (&part_name, &source), &part_name, &mut slide_rels);
    let mut new_parts = copier.new;
    let mut dropped = Vec::new();
    for cr in rels {
        if is_frame_part(&cr.rel) {
            continue;
        }
        let mut rel = cr.rel.clone();
        if !rel.external {
            let same_deck = c.deck == deck;
            let exists = clip::rel_part(&part_name, &rel).is_some_and(|name| {
                let parts = tx.pres.parts.iter().map(|p| &p.name);
                let slides = tx.pres.slides.iter().map(|s| &s.info.part_name);
                parts.chain(slides).any(|n| n.eq_ignore_ascii_case(&name))
            });
            if !(same_deck && exists) {
                // A link to a slide (§21.1.2.3.5 hlinkClick) the deck does not have is left
                // out, as for whole slides; a zoom is nothing without its slide.
                let links_only = nodes.iter().all(|n| bo_pptx::zoom::node_zoom(n).is_none());
                if rel.rel_type.ends_with("/slide") && links_only {
                    dropped.push(rel.id);
                    continue;
                }
                // Another deck: bring the part along under a new name.
                let Some(part) = &cr.part else {
                    return refuse("clipMissingPart");
                };
                let ext = part.name.rsplit('.').next().unwrap_or("bin");
                let stem = part
                    .name
                    .rsplit('/')
                    .next()
                    .and_then(|f| f.split('.').next())
                    .unwrap_or("part")
                    .trim_end_matches(|ch: char| ch.is_ascii_digit());
                let dir = part.name.rsplit_once('/').map_or("/ppt/media", |(d, _)| d);
                let mut name = build::unique_part(tx.pres, &format!("{dir}/{stem}"), ext);
                while new_parts
                    .iter()
                    .any(|p: &bo_model::slide::RawPart| p.name == name)
                {
                    name = format!("{name}1");
                }
                let rel_dir = dir.trim_start_matches("/ppt/");
                rel.target = format!("../{rel_dir}/{}", name.rsplit('/').next().unwrap_or(""));
                new_parts.push(bo_model::slide::RawPart {
                    name,
                    content_type: part.content_type.clone(),
                    data: part.data.clone(),
                });
            }
        }
        // Reuse an equal relationship of the target slide, else add one.
        let id = if let Some(r) = slide_rels.iter().find(|r| {
            r.rel_type == rel.rel_type && r.target == rel.target && r.external == rel.external
        }) {
            r.id.clone()
        } else {
            let id = clip::free_rel_id(&slide_rels);
            slide_rels.push(Rel {
                id: id.clone(),
                ..rel.clone()
            });
            id
        };
        map.push((cr.rel.id.clone(), id));
    }
    add_parts(tx, new_parts)?;
    tx.fields(slide, |f| f.rels = slide_rels)?;
    // Pasted where they came from: offset so the copies are visible.
    let offset = if c.deck == deck && *from == slide {
        c.pastes += 1;
        duplicate::OFFSET * c.pastes as f64
    } else {
        0.0
    };
    let mut next = next_shape_id(tx.pres, slide);
    let mut ids = Vec::new();
    let mut out = Vec::new();
    for n in nodes {
        let mut n = clip::remap_rels(&clip::strip_rel_refs(n, &dropped), &map);
        if let Some(look) = &c.look {
            n = keep_source::apply_look(&n, look);
        }
        clip::shift(&mut n, offset, offset);
        renumber(&mut n, &mut next);
        if let Some(nv) = n.nv() {
            ids.push(nv.id);
        }
        out.push(n);
    }
    let len = tx
        .pres
        .slides
        .get(slide)
        .ok_or(OpError::NoSlide(slide))?
        .data
        .shapes
        .len();
    let new = copy_timing::ids_of(&out);
    tx.insert_nodes(slide, &[], len, out)?;
    let named: Vec<_> = copy_timing::ids_of(nodes).into_iter().zip(new).collect();
    copy_timing::give(tx, slide, timing, &named, &map)?;
    sel.ids = ids;
    Ok(())
}

fn slide_indices(pres: &Presentation, sel: &SlideSel, indices: Option<Vec<usize>>) -> Vec<usize> {
    let mut v = indices.unwrap_or_else(|| vec![sel.slide]);
    v.retain(|&i| i < pres.slides.len());
    v.sort_unstable();
    v.dedup();
    v
}

/// Paste clipboard slides after the current slide (same deck only: their
/// layouts and media belong to it).
fn paste_slides(
    tx: &mut Tx<'_>,
    sel: &mut SlideSel,
    c: &clip::Clip,
    deck: u64,
    keep: bool,
) -> R<()> {
    let clip::ClipKind::Slides(slides) = &c.kind else {
        return refuse("noClip");
    };
    if c.deck != deck {
        let src = c
            .source
            .as_deref()
            .ok_or(EditError::Refused("clipOtherDeck"))?;
        return paste_slides_from(tx, sel, slides, src, keep);
    }
    let first = if tx.pres.slides.is_empty() {
        0
    } else {
        sel.slide + 1
    };
    for (at, s) in (first..).zip(slides) {
        if s.layout >= tx.pres.layouts.len() {
            return refuse("noLayout");
        }
        let copy = copied_slide(tx, s)?;
        tx.op(SlideOp::Slides {
            index: at,
            remove: vec![],
            insert: vec![copy],
        })?;
    }
    *sel = SlideSel {
        slide: first,
        ids: vec![],
    };
    Ok(())
}

/// Placeholder types of shapes (§19.3.1.36 ph@type; absent = `obj`), `body` and
/// `obj` counted as one.
fn ph_types(nodes: &[ShapeNode]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    bo_pptx::visit(nodes, &mut |n| {
        let nv = match n {
            ShapeNode::Shape(s) => Some(&s.nv),
            ShapeNode::Picture(p) => Some(&p.nv),
            ShapeNode::Frame(f) => Some(&f.nv),
            _ => None,
        };
        if let Some(ph) = nv.and_then(|nv| nv.placeholder.as_ref()) {
            let k = match ph.kind.as_deref() {
                None | Some("obj" | "body") => "body",
                Some("ctrTitle" | "title") => "title",
                Some("subTitle") => "subTitle",
                Some(o) => o,
            };
            if !v.iter().any(|x| x == k) {
                v.push(k.to_owned());
            }
        }
    });
    v
}

/// Layout of the target deck for a slide pasted from another deck (§19.3.1.39):
/// the layout with the same name, else the one whose placeholder types cover the
/// slide's best; `None` when none covers them (the source layout is imported).
fn match_layout(
    pres: &Presentation,
    src_layout: &bo_model::slide::SlideLayout,
    slide: &bo_model::slide::Slide,
) -> Option<usize> {
    if let Some(name) = src_layout.data.name.as_deref().filter(|n| !n.is_empty()) {
        if let Some(i) = pres.layouts.iter().position(|l| {
            l.data
                .name
                .as_deref()
                .is_some_and(|m| m.eq_ignore_ascii_case(name))
        }) {
            return Some(i);
        }
    }
    let need = ph_types(&slide.data.shapes);
    let want = ph_types(&src_layout.data.shapes);
    let mut best: Option<(usize, i64)> = None;
    for (i, l) in pres.layouts.iter().enumerate() {
        let have = ph_types(&l.data.shapes);
        if !need.iter().all(|t| have.contains(t)) {
            continue;
        }
        // Same kind first, then the most shared placeholder types, the fewest extra.
        let same_kind = i64::from(l.kind.is_some() && l.kind == src_layout.kind);
        let shared = want.iter().filter(|t| have.contains(t)).count() as i64;
        let extra = have.iter().filter(|t| !want.contains(t)).count() as i64;
        let score = same_kind * 1000 + shared * 10 - extra;
        if best.is_none_or(|b| score > b.1) {
            best = Some((i, score));
        }
    }
    best.map(|b| b.0)
}

/// Layout of the target deck with the same design as source layout `sl` (keep
/// source formatting): equal layout, master and theme content, as left by an
/// earlier import of it or by a deck made from the same design.
fn same_design(
    pres: &Presentation,
    src: &clip::SlideSource,
    sl: &bo_model::slide::SlideLayout,
    fit: &SizeFit,
) -> Option<usize> {
    let sm = src.masters.get(sl.master)?;
    let st = src.themes.get(sm.theme)?;
    // Compared as they would be imported (fitted to the target slide size).
    let mut want_layout = sl.data.shapes.clone();
    fit.apply(&mut want_layout);
    let mut want_master = sm.data.shapes.clone();
    fit.apply(&mut want_master);
    pres.layouts.iter().position(|l| {
        let Some(m) = pres.masters.get(l.master) else {
            return false;
        };
        let Some(t) = pres.themes.get(m.theme) else {
            return false;
        };
        l.kind == sl.kind
            && l.data.name == sl.data.name
            && l.data.background == sl.data.background
            && l.data.shapes == want_layout
            && l.clr_map_ovr == sl.clr_map_ovr
            && m.data.background == sm.data.background
            && m.data.shapes == want_master
            && m.clr_map == sm.clr_map
            && m.text_styles == sm.text_styles
            && t.colors == st.colors
            && t.fonts == st.fonts
            && t.formats == st.formats
    })
}

/// Copies parts targeted by the relationships of imported parts under new names.
struct PartCarrier<'a> {
    src: &'a clip::SlideSource,
    /// Source part name → new part name.
    map: Vec<(String, String)>,
    taken: Vec<String>,
    new_parts: Vec<bo_model::slide::RawPart>,
}

impl PartCarrier<'_> {
    fn unique(&mut self, pres: &Presentation, name: &str) -> String {
        clip::part_like(pres, &mut self.taken, name)
    }

    /// Copy source part `old` under a new name (once), with the parts its own
    /// relationships target — a chart's embedded workbook, colour and style
    /// parts — and a `.rels` part pointing at the copies (ECMA-376 Part 2, §9.3).
    fn copy_part(&mut self, pres: &Presentation, old: &str) -> Option<String> {
        if let Some((_, n)) = self.map.iter().find(|(o, _)| o.eq_ignore_ascii_case(old)) {
            return Some(n.clone());
        }
        let p = self
            .src
            .parts
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(old))
            .cloned()?;
        let n = self.unique(pres, &p.name);
        self.map.push((old.to_owned(), n.clone()));
        self.new_parts.push(bo_model::slide::RawPart {
            name: n.clone(),
            ..p
        });
        let rels_name = bo_opc::rels_part_name(old);
        if let Some(rp) = self
            .src
            .parts
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(&rels_name))
            .cloned()
        {
            let mut out = Vec::new();
            for (id, t, target, ext) in clip::rels_of(&rp.data) {
                if ext {
                    out.push((id, t, target, ext));
                    continue;
                }
                let child = bo_opc::resolve_target(old, &target);
                if let Some(cn) = self.copy_part(pres, &child) {
                    out.push((id, t, clip::relative_target(&n, &cn), false));
                }
            }
            self.new_parts.push(bo_model::slide::RawPart {
                name: bo_opc::rels_part_name(&n),
                content_type: rp.content_type.clone(),
                data: clip::rels_xml(&out),
            });
        }
        Some(n)
    }

    /// Relationships of a part moved from `old_owner` to `new_owner`: structural ones
    /// are kept (the writer re-targets them), the others get a copy of their part;
    /// relationships to parts the source does not have are dropped.
    fn rels(
        &mut self,
        pres: &Presentation,
        old_owner: &str,
        new_owner: &str,
        rels: &[Rel],
    ) -> Vec<Rel> {
        let mut out = Vec::new();
        for r in rels {
            if r.external || clip::is_structural(&r.rel_type) {
                out.push(r.clone());
                continue;
            }
            let Some(old) = clip::rel_part(old_owner, r) else {
                continue;
            };
            let Some(new) = self.copy_part(pres, &old) else {
                continue;
            };
            out.push(Rel {
                target: clip::relative_target(new_owner, &new),
                ..r.clone()
            });
        }
        out
    }
}

/// Fitting slides of one size into a deck of another (document approach, as
/// when the slide size changes, §19.2.1.39 sldSz): positions and sizes scale
/// uniformly by the smaller ratio and the content is centred; text sizes,
/// line widths and child coordinates of groups are kept.
struct SizeFit {
    scale: f64,
    dx: f64,
    dy: f64,
}

impl SizeFit {
    fn new(from: &bo_model::slide::SlideSize, to: &bo_model::slide::SlideSize) -> SizeFit {
        if from.cx <= 0 || from.cy <= 0 || (from.cx == to.cx && from.cy == to.cy) {
            return SizeFit {
                scale: 1.0,
                dx: 0.0,
                dy: 0.0,
            };
        }
        let (fx, fy) = (from.cx as f64, from.cy as f64);
        let (tx, ty) = (to.cx as f64, to.cy as f64);
        let scale = (tx / fx).min(ty / fy);
        SizeFit {
            scale,
            dx: (tx - fx * scale) / 2.0,
            dy: (ty - fy * scale) / 2.0,
        }
    }

    /// Scale the transforms of top-level shapes (§20.1.7.6 xfrm off / ext).
    fn apply(&self, nodes: &mut [ShapeNode]) {
        if (self.scale - 1.0).abs() < 1e-12 && self.dx == 0.0 && self.dy == 0.0 {
            return;
        }
        let r = |v: f64| v.round() as i64;
        for n in nodes {
            let x = match n {
                ShapeNode::Shape(s) => s.props.xfrm.as_mut(),
                ShapeNode::Picture(p) => p.props.xfrm.as_mut(),
                ShapeNode::Connector(c) => c.props.xfrm.as_mut(),
                ShapeNode::Group(g) => g.props.xfrm.as_mut(),
                ShapeNode::Frame(f) => Some(&mut f.xfrm),
                ShapeNode::Other(_) => None,
            };
            let Some(x) = x else { continue };
            if let Some((ox, oy)) = x.off {
                x.off = Some((
                    r(ox as f64 * self.scale + self.dx),
                    r(oy as f64 * self.scale + self.dy),
                ));
            }
            if let Some((cx, cy)) = x.ext {
                x.ext = Some((r(cx as f64 * self.scale), r(cy as f64 * self.scale)));
            }
        }
    }
}

/// Paste slides copied from another deck: each slide gets the target deck's
/// layout of the same name, else the closest by placeholder types, else its own
/// layout imported with its master and theme (§19.3.1.39, §19.3.1.42, §20.1.6.9);
/// pictures and media come along; relationships stay valid. `keep` (keep source
/// formatting): a slide only takes a layout of the target deck that is the same
/// design as its own, otherwise its layout, master and theme are imported.
fn paste_slides_from(
    tx: &mut Tx<'_>,
    sel: &mut SlideSel,
    slides: &[bo_model::slide::Slide],
    src: &clip::SlideSource,
    keep: bool,
) -> R<()> {
    if slides.is_empty() {
        return refuse("noSlide");
    }
    // Speaker notes go with their slide.
    let notes_master = if slides.iter().any(|s| s.notes.is_some()) {
        Some(notes_master(tx)?)
    } else {
        None
    };
    let before = ops::PresFields::of(tx.pres);
    let mut after = before.clone();
    let mut carrier = PartCarrier {
        src,
        map: Vec::new(),
        taken: Vec::new(),
        new_parts: Vec::new(),
    };
    // Source index → target index of imported layouts / masters / themes.
    let mut layouts: Vec<(usize, usize)> = Vec::new();
    let mut masters: Vec<(usize, usize)> = Vec::new();
    let mut themes: Vec<(usize, usize)> = Vec::new();
    // New part names of the pasted slides (slide → slide hyperlinks among them).
    let slide_names: Vec<(String, String)> = slides
        .iter()
        .map(|s| {
            (
                s.info.part_name.clone(),
                carrier.unique(tx.pres, "/ppt/slides/slide1.xml"),
            )
        })
        .collect();
    let fit = SizeFit::new(&src.slide_size, &tx.pres.slide_size);
    let mut out_slides = Vec::new();
    for (k, s) in slides.iter().enumerate() {
        let sl = src
            .layouts
            .get(s.layout)
            .ok_or(EditError::Refused("noLayout"))?;
        let layout = if let Some(&(_, t)) = layouts.iter().find(|(o, _)| *o == s.layout) {
            t
        } else if let Some(t) = if keep {
            same_design(tx.pres, src, sl, &fit)
        } else {
            match_layout(tx.pres, sl, s)
        } {
            t
        } else {
            // Import the layout, its master and the master's theme.
            let sm = src
                .masters
                .get(sl.master)
                .ok_or(EditError::Refused("noMaster"))?;
            let master = if let Some(&(_, t)) = masters.iter().find(|(o, _)| *o == sl.master) {
                t
            } else {
                let theme = if let Some(&(_, t)) = themes.iter().find(|(o, _)| *o == sm.theme) {
                    t
                } else {
                    let st = src
                        .themes
                        .get(sm.theme)
                        .ok_or(EditError::Refused("noTheme"))?;
                    let mut t = st.clone();
                    let name = carrier.unique(tx.pres, "/ppt/theme/theme1.xml");
                    t.info.rels = carrier.rels(tx.pres, &st.info.part_name, &name, &st.info.rels);
                    t.info.part_name = name;
                    after.themes.push(t);
                    themes.push((sm.theme, after.themes.len() - 1));
                    after.themes.len() - 1
                };
                let mut m = sm.clone();
                fit.apply(&mut m.data.shapes);
                let name = carrier.unique(tx.pres, "/ppt/slideMasters/slideMaster1.xml");
                m.info.rels = carrier.rels(tx.pres, &sm.info.part_name, &name, &sm.info.rels);
                m.info.part_name = name;
                m.theme = theme;
                // The writer lists the layouts pointing to it (§19.3.1.41 sldLayoutId).
                m.layouts = Vec::new();
                m.master_id = 0;
                m.pres_rel_id = String::new();
                after.masters.push(m);
                masters.push((sl.master, after.masters.len() - 1));
                after.masters.len() - 1
            };
            let mut l = sl.clone();
            fit.apply(&mut l.data.shapes);
            let name = carrier.unique(tx.pres, "/ppt/slideLayouts/slideLayout1.xml");
            l.info.rels = carrier.rels(tx.pres, &sl.info.part_name, &name, &sl.info.rels);
            l.info.part_name = name;
            l.master = master;
            after.layouts.push(l);
            after.layouts.len() - 1
        };
        layouts.push((s.layout, layout));
        let mut d = s.clone();
        let name = slide_names[k].1.clone();
        d.info.rels = carrier.rels(tx.pres, &s.info.part_name, &name, &s.info.rels);
        // Slide → slide hyperlinks (§21.1.2.3.5 hlinkClick, `ppaction://hlinksldjump`):
        // to a slide pasted along → its copy; to any other → the link is removed.
        let mut dropped: Vec<String> = Vec::new();
        d.info.rels.retain_mut(|r| {
            if r.external || !r.rel_type.ends_with("/slide") {
                return true;
            }
            let old = bo_opc::resolve_target(&s.info.part_name, &r.target);
            if let Some((_, n)) = slide_names
                .iter()
                .find(|(o, _)| !o.is_empty() && o.eq_ignore_ascii_case(&old))
            {
                r.target = clip::relative_target(&name, n);
                true
            } else {
                dropped.push(r.id.clone());
                false
            }
        });
        if !dropped.is_empty() {
            d.data.shapes = d
                .data
                .shapes
                .iter()
                .map(|n| clip::strip_rel_refs(n, &dropped))
                .collect();
        }
        fit.apply(&mut d.data.shapes);
        d.info.part_name = name;
        d.layout = layout;
        d.slide_id = 0;
        d.pres_rel_id = String::new();
        // Notes (§19.3.1.26) are linked to the notes master of this deck.
        d.notes = match (&d.notes, &notes_master) {
            (Some(n), Some(nm)) => {
                let mut n = n.clone();
                let nn = carrier.unique(tx.pres, "/ppt/notesSlides/notesSlide1.xml");
                n.info.rels = n
                    .info
                    .rels
                    .iter()
                    .filter(|r| clip::is_structural(&r.rel_type))
                    .map(|r| {
                        if r.rel_type.ends_with("/notesMaster") {
                            Rel {
                                target: clip::relative_target(&nn, nm),
                                ..r.clone()
                            }
                        } else {
                            r.clone()
                        }
                    })
                    .collect();
                n.info.part_name = nn;
                Some(n)
            }
            _ => None,
        };
        out_slides.push(d);
    }
    comment_copy::give_ids(tx.pres, &mut out_slides, &zoom_paste::targets(slides));
    zoom_paste::follow_copies(slides, &mut out_slides);
    for (s, old) in out_slides.iter().zip(slides) {
        comment_copy::name_slide(s, old.slide_id, &mut carrier.new_parts);
    }
    if after != before {
        tx.op(SlideOp::Pres {
            before: Box::new(before),
            after: Box::new(after),
        })?;
    }
    comment_copy::bring_people(tx, &src.people, &out_slides, &mut carrier.new_parts)?;
    if !carrier.new_parts.is_empty() {
        let at = tx.pres.parts.len();
        tx.op(SlideOp::Parts {
            index: at,
            remove: vec![],
            insert: std::mem::take(&mut carrier.new_parts),
        })?;
    }
    let first = if tx.pres.slides.is_empty() {
        0
    } else {
        sel.slide + 1
    };
    tx.op(SlideOp::Slides {
        index: first,
        remove: vec![],
        insert: out_slides,
    })?;
    *sel = SlideSel {
        slide: first,
        ids: vec![],
    };
    Ok(())
}

fn slides_text(pres: &Presentation, indices: &[usize]) -> String {
    indices
        .iter()
        .filter_map(|&i| pres.slides.get(i))
        .map(|s| clip::plain_text(&s.data.shapes))
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

// ---------------------------------------------------------------------------
// Engine entry points
// ---------------------------------------------------------------------------

impl Engine {
    /// Run a JSON [`SlideCommand`]; returns the [`SlideEditResult`] as JSON.
    pub fn slide_command_json(&mut self, json: &str) -> crate::Result<String> {
        if let Some(sc) = spell::SlideSpellCommand::parse(json) {
            return self.slide_spell(sc);
        }
        if let Some(r) = self.slide_math_json(json) {
            return r;
        }
        if let Some(r) = self.slide_autocorrect_json(json) {
            return r;
        }
        if let Some(r) = self.slide_covers_json(json) {
            return r;
        }
        if let Some(r) = self.compare_deck_json(json) {
            return r;
        }
        if let Some(r) = self.reuse_json(json) {
            return r;
        }
        if let Some(r) = Self::new_deck_json(json) {
            return r;
        }
        // Accessible structure of slides (screen-reader mirror; never changes anything).
        if let Some(ac) = serde_json::from_str::<serde_json::Value>(json)
            .ok()
            .and_then(|v| a11y::A11yCommand::parse(&v))
        {
            return self.slide_a11y_command(&ac);
        }
        // Macro source, read-only (CORE-VBA-002).
        if serde_json::from_str::<serde_json::Value>(json)
            .is_ok_and(|v| crate::vba_view::is_command(&v))
        {
            self.pres.as_ref().ok_or(EngineError::NoDocument)?;
            return Ok(crate::vba_view::answer(self.vba.as_deref()));
        }
        if let Some(sc) = serde_json::from_str::<serde_json::Value>(json)
            .ok()
            .and_then(|v| crate::security::SecurityCommand::parse(&v))
        {
            let r = self.slide_security(sc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // The language of generated chart texts: only the slides are drawn again.
        if let Some(tag) = serde_json::from_str::<serde_json::Value>(json)
            .ok()
            .as_ref()
            .and_then(crate::ui_language::asked)
        {
            let all = crate::ui_language::switch(tag);
            let r = self.finish_slide_command(Outcome {
                all,
                ..Outcome::default()
            })?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        let is_master = serde_json::from_str::<serde_json::Value>(json)
            .ok()
            .and_then(|v| v.get("cmd").and_then(|c| c.as_str()).map(str::to_owned))
            .is_some_and(|c| master::COMMANDS.contains(&c.as_str()));
        if is_master {
            let cmd: master::MasterCommand =
                serde_json::from_str(json).map_err(|e| EngineError::BadCommand(e.to_string()))?;
            let r = self.slide_master_command(cmd)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        if let Some(mc) = serde_json::from_str::<serde_json::Value>(json)
            .ok()
            .and_then(|v| media_playback::MediaCommand::parse(&v))
        {
            let r = self.slide_media_command(mc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        if let Some(mc) = serde_json::from_str::<serde_json::Value>(json)
            .ok()
            .and_then(|v| model3d::Model3dCommand::parse(&v))
        {
            let r = self.slide_model3d_command(mc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Selection Pane, Alt Text and table styles (N6 round 5).
        if let Some(pc) = serde_json::from_str::<serde_json::Value>(json)
            .ok()
            .and_then(|v| shape_props::ShapePropsCommand::parse(&v))
        {
            let r = self.slide_props_command(pc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Table Design and Table Layout.
        if let Some(tc) = table_cmds::TableCommand::parse(json) {
            let r = self.slide_table_command(&tc?)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Text effects and ready-made looks of shapes.
        if let Some(tc) = text_fx::TextFxCommand::parse(json) {
            let r = self.slide_text_fx_command(&tc?)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Grid and guides.
        if let Some(ac) = arrange::ArrangeCommand::parse(json) {
            let r = self.slide_arrange_command(ac?)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        if let Some(vc) = view_props::SetViewProps::parse(json) {
            let r = self.slide_view_props_command(&vc?)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Quick styles, WordArt, theme effects, reset, text to SmartArt.
        if let Some(sc) = style_cmds::StyleCommand::parse(json) {
            let r = self.slide_style_command(sc?)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Hyperlinks and actions (SLIDE-ACTION-001).
        if let Some(ac) = serde_json::from_str::<serde_json::Value>(json)
            .ok()
            .and_then(|v| action::ActionCommand::parse(&v))
        {
            let r = self.slide_action_command(ac?)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        if let Some(zc) = serde_json::from_str::<serde_json::Value>(json)
            .ok()
            .and_then(|v| zoom::ZoomCommand::parse(&v))
        {
            let r = self.slide_zoom_command(&zc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        if let Some(ic) = serde_json::from_str::<serde_json::Value>(json)
            .ok()
            .and_then(|v| ink::InkCommand::parse(&v))
        {
            let r = self.slide_ink_command(ic)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Recorded slide shows (SLIDE-REC-001).
        if let Some(rc) = serde_json::from_str::<serde_json::Value>(json)
            .ok()
            .and_then(|v| record::RecordCommand::parse(&v))
        {
            let r = self.slide_record_command(rc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Embedded and linked workbooks (CORE-EMBED-001).
        if let Some(oc) = serde_json::from_str::<serde_json::Value>(json)
            .ok()
            .and_then(|v| crate::ole::OleCommand::parse(&v))
        {
            let r = self.slide_ole_command(oc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Design suggestions (CORE-DESIGN-001).
        if let Some(dc) = serde_json::from_str::<serde_json::Value>(json)
            .ok()
            .and_then(|v| designer::DesignCommand::parse(&v))
        {
            let r = self.slide_design_command(dc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        // Picture styles and artistic effects.
        if let Some(pc) = serde_json::from_str::<serde_json::Value>(json)
            .ok()
            .and_then(|v| crate::doc_picstyle::PicStyleCommand::parse(&v))
        {
            let r = self.slide_picture_style(&pc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        if let Some(pc) = serde_json::from_str::<serde_json::Value>(json)
            .ok()
            .and_then(|v| picture::PictureCommand::parse(&v))
        {
            let r = self.slide_picture_command(pc)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        let is_view = serde_json::from_str::<serde_json::Value>(json)
            .ok()
            .and_then(|v| v.get("cmd").and_then(|c| c.as_str()).map(views::handles))
            .unwrap_or(false);
        if is_view {
            let r = self.slide_view_command_json(json)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        let cmd: SlideCommand =
            serde_json::from_str(json).map_err(|e| EngineError::BadCommand(e.to_string()))?;
        let r = self.slide_command(cmd)?;
        Ok(serde_json::to_string(&r).unwrap_or_default())
    }

    /// Run a slide editing command.
    pub fn slide_command(&mut self, cmd: SlideCommand) -> crate::Result<SlideEditResult> {
        if let SlideCommand::SetSavePassword { password } = &cmd {
            self.set_save_password(password.as_deref());
            return self.slide_command(SlideCommand::State);
        }
        if let SlideCommand::SaveThemeFile = &cmd {
            use base64::Engine as _;
            let file = self.theme_file();
            let mut r = self.slide_command(SlideCommand::State)?;
            match file {
                Ok(b) => {
                    let pres = self.pres.as_ref().ok_or(EngineError::NoDocument)?;
                    let mut d = master::design_out(pres, &self.slides);
                    d.theme_file = Some(base64::engine::general_purpose::STANDARD.encode(b));
                    r.design = Some(d);
                }
                Err(_) => r.error = Some("noTheme".into()),
            }
            return Ok(r);
        }
        if let SlideCommand::ExportFile { format } = &cmd {
            use base64::Engine as _;
            let out = if format == "odp" {
                // Charts drawn as pictures (needs the fonts).
                self.export_odp()
            } else {
                self.export_as(format)
            };
            let mut r = self.slide_command(SlideCommand::State)?;
            match out {
                Ok(b) => r.file = Some(base64::engine::general_purpose::STANDARD.encode(b)),
                Err(e) => r.error = Some(e.to_string()),
            }
            return Ok(r);
        }
        if let SlideCommand::SaveFormat { ext } = &cmd {
            let failed = self.set_save_format(ext).is_err();
            let mut r = self.slide_command(SlideCommand::State)?;
            if failed {
                r.error = Some("saveFormat".into());
            }
            return Ok(r);
        }
        if let Some(r) = self.slide_inspect_command(&cmd)? {
            return Ok(r);
        }
        if let SlideCommand::TakeDrawing { drawing } = &cmd {
            return self.take_drawing(drawing);
        }
        if let SlideCommand::TakeSlides { slides } = &cmd {
            return self.take_slides(slides);
        }
        if matches!(cmd, SlideCommand::ClipSlides) {
            return self.clip_slides();
        }
        // What is cut is drawn while it is still there.
        let before_cut = match &cmd {
            SlideCommand::Cut => self.slide_command(SlideCommand::Copy)?.clipboard,
            SlideCommand::CutSlides { indices } => {
                let indices = indices.clone();
                self.slide_command(SlideCommand::CopySlides { indices })?
                    .clipboard
            }
            _ => None,
        };
        let is_copy = matches!(cmd, SlideCommand::Copy);
        if let SlideCommand::SetDocProperties { props } = &cmd {
            self.props.set(props);
        }
        if matches!(
            cmd,
            SlideCommand::DocProperties | SlideCommand::SetDocProperties { .. }
        ) {
            let mut r = self.slide_command(SlideCommand::State)?;
            r.doc_properties = Some(Box::new(self.props.get().clone()));
            return Ok(r);
        }
        // New part names of a collaborating replica never clash with another's.
        let _salt = build::salt_names(
            self.slide_collab
                .as_ref()
                .map(|c| build::salt_of(c.client_id())),
        );
        let mut out = Outcome::default();
        {
            let pres = self.pres.as_mut().ok_or(EngineError::NoDocument)?;
            let ed = &mut self.slides;
            let fonts = &mut self.fonts;
            let clipboard = &mut self.slide_clip;
            let reuse_src = self.slide_reuse.as_deref();
            let deck = self.deck_seq;
            ed.clamp(pres);
            duplicate::keep(ed);
            let history = matches!(
                cmd,
                SlideCommand::Undo | SlideCommand::Redo | SlideCommand::MergeHistory { .. }
            );
            let mark = ed.history_mark();
            out.copies = matches!(
                cmd,
                SlideCommand::Paste { .. }
                    | SlideCommand::Duplicate
                    | SlideCommand::DuplicateSlide { .. }
                    | SlideCommand::ReuseSlides { .. }
            );
            let cmd = if ed.in_any_master_view() && cmd.blocked_in_master_view(clipboard.as_ref()) {
                out.error = Some("masterView".into());
                SlideCommand::State
            } else {
                cmd
            };
            if !cmd.keeps_math() {
                ed.math_leave(pres, &mut out, fonts);
            }
            if !cmd.keeps_text_selection() {
                ed.text = None;
            }
            if !cmd.keeps_table_selection() {
                ed.table = None;
            }
            match cmd {
                SlideCommand::State
                | SlideCommand::SetSavePassword { .. }
                | SlideCommand::SaveFormat { .. }
                | SlideCommand::ExportFile { .. }
                | SlideCommand::TakeDrawing { .. }
                | SlideCommand::TakeSlides { .. }
                | SlideCommand::ClipSlides
                | SlideCommand::SaveThemeFile
                | SlideCommand::Inspect
                | SlideCommand::DocProperties
                | SlideCommand::SetDocProperties { .. }
                | SlideCommand::InspectRemove { .. }
                | SlideCommand::InspectKeep { .. }
                | SlideCommand::InspectFix { .. } => {}
                SlideCommand::GoTo { slide } => {
                    if slide < pres.slides.len() {
                        ed.sel = SlideSel { slide, ids: vec![] };
                    } else {
                        out.error = Some("noSlide".into());
                    }
                }
                SlideCommand::Select { ids } => {
                    let placed = place_slide(pres, ed.sel.slide);
                    ed.sel.ids = ids
                        .into_iter()
                        .filter(|i| find(&placed, *i).is_some())
                        .collect();
                }
                SlideCommand::SelectAll => {
                    ed.sel.ids = place_slide(pres, ed.sel.slide)
                        .iter()
                        .map(|p| p.id)
                        .collect();
                }
                SlideCommand::SelectRect { rect, extend } => {
                    let placed = place_slide(pres, ed.sel.slide);
                    let inside: Vec<u32> = placed
                        .iter()
                        .filter(|p| {
                            let b = p.b.bounds();
                            b.x >= rect.x - 0.01
                                && b.y >= rect.y - 0.01
                                && b.right() <= rect.right() + 0.01
                                && b.bottom() <= rect.bottom() + 0.01
                        })
                        .map(|p| p.id)
                        .collect();
                    if extend {
                        for id in inside {
                            if !ed.sel.ids.contains(&id) {
                                ed.sel.ids.push(id);
                            }
                        }
                    } else {
                        ed.sel.ids = inside;
                    }
                }
                SlideCommand::SelectNext { back } => {
                    let placed = place_slide(pres, ed.sel.slide);
                    let n = placed.len();
                    if n > 0 {
                        let cur = ed
                            .sel
                            .ids
                            .last()
                            .and_then(|id| placed.iter().position(|p| p.id == *id));
                        let i = match (cur, back) {
                            (None, false) => 0,
                            (None, true) => n - 1,
                            (Some(i), false) => (i + 1) % n,
                            (Some(i), true) => (i + n - 1) % n,
                        };
                        ed.sel.ids = vec![placed[i].id];
                    }
                }
                SlideCommand::Click { x, y, extend, deep } => {
                    let placed = place_slide(pres, ed.sel.slide);
                    let hit = hit_test(&placed, x, y, HIT_TOLERANCE, deep);
                    match (hit, extend) {
                        (Some(id), true) => {
                            if let Some(i) = ed.sel.ids.iter().position(|v| *v == id) {
                                ed.sel.ids.remove(i);
                            } else {
                                ed.sel.ids.push(id);
                            }
                        }
                        (Some(id), false) => {
                            if !ed.sel.ids.contains(&id) {
                                ed.sel.ids = vec![id];
                            }
                        }
                        (None, true) => {}
                        (None, false) => ed.sel.ids.clear(),
                    }
                }
                SlideCommand::ShapeBoxes => {
                    let placed = place_slide(pres, ed.sel.slide);
                    out.shape_boxes = Some(ShapeBoxes {
                        tolerance: HIT_TOLERANCE,
                        shapes: placed
                            .iter()
                            .map(|p| {
                                let mut boxes = Vec::new();
                                leaf_boxes(p, &mut boxes);
                                let zones = hit::zones(pres, ed.sel.slide, p, fonts);
                                HitBoxes {
                                    id: p.id,
                                    rect: p.b,
                                    boxes,
                                    upright: is_upright(pres, ed.sel.slide, p),
                                    text: zones.text,
                                    hollow: zones.hollow,
                                }
                            })
                            .collect(),
                    });
                }
                SlideCommand::HeaderFooterInfo => {
                    out.header_footer = Some(hf::info(pres, ed.sel.slide));
                }
                SlideCommand::HeaderFooter { spec, slides, all } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        hf::cmd_header_footer(tx, sel, &spec, slides, all)
                    });
                }
                SlideCommand::CopyFormat => match copy_format(pres, &ed.sel, ed.text) {
                    Some(p) => ed.painter = Some(p),
                    None => out.error = Some("noSelection".into()),
                },
                SlideCommand::PasteFormat => {
                    if let Some(p) = ed.painter.clone() {
                        let ts = ed.text;
                        ed.mutate(pres, &mut out, |tx, sel| paste_format(tx, sel, &p, ts));
                    } else {
                        out.error = Some("noFormat".into());
                    }
                }
                SlideCommand::HitTest { x, y, deep } => {
                    let placed = place_slide(pres, ed.sel.slide);
                    out.hits = Some(
                        hit_test(&placed, x, y, HIT_TOLERANCE, deep)
                            .into_iter()
                            .collect(),
                    );
                }
                SlideCommand::Transform {
                    transform,
                    snap,
                    tolerance,
                    preview,
                } => {
                    if preview {
                        let placed = place_slide(pres, ed.sel.slide);
                        let items = selected(&placed, &ed.sel.ids);
                        if items.is_empty() {
                            out.error = Some("noSelection".into());
                        } else {
                            out.preview =
                                Some(plan(pres, &placed, &items, transform, snap, tolerance));
                        }
                    } else {
                        let resize = matches!(
                            transform,
                            Transform::Resize { .. } | Transform::ResizeCenter { .. }
                        );
                        ed.mutate(pres, &mut out, |tx, sel| {
                            cmd_transform(tx, sel, transform, snap, tolerance)?;
                            if resize {
                                refit_shapes(tx, sel.slide, &sel.ids, fonts)?;
                            }
                            // A resized 3D model gets a picture of its new shape.
                            model3d::refresh_resized(tx, sel)
                        });
                    }
                }
                SlideCommand::Delete => ed.mutate(pres, &mut out, cmd_delete),
                SlideCommand::Duplicate => duplicate::run(ed, pres, &mut out),
                SlideCommand::ZOrder { to } => {
                    ed.mutate(pres, &mut out, |tx, sel| cmd_zorder(tx, sel, to));
                }
                SlideCommand::Group => ed.mutate(pres, &mut out, cmd_group),
                SlideCommand::Ungroup => {
                    let mut parts = Vec::new();
                    ed.mutate(pres, &mut out, |tx, sel| cmd_ungroup(tx, sel, &mut parts));
                    ed.ungrouped.extend(parts);
                }
                SlideCommand::Align { to } => {
                    ed.mutate(pres, &mut out, |tx, sel| cmd_align(tx, sel, to, false));
                }
                SlideCommand::Distribute { axis } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        cmd_distribute(tx, sel, axis, false)
                    });
                }
                SlideCommand::InsertShape { preset, rect } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        if bo_drawingml::preset(&preset).is_none() {
                            return refuse("unknownPreset");
                        }
                        let (sw, sh) = slide_size(tx.pres);
                        let r = place_new(tx.pres, rect, sw * 0.25, sh * 0.25);
                        let id = next_shape_id(tx.pres, sel.slide);
                        let mut n = build::preset_shape(id, &preset, r.x, r.y, r.w, r.h);
                        if let Some(n) = &mut n {
                            defaults::apply(tx.pres, sel.slide, n);
                        }
                        insert_top(tx, sel, n)
                    });
                }
                SlideCommand::InsertTextBox { text, rect } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        let (sw, _) = slide_size(tx.pres);
                        let r = place_new(tx.pres, rect, sw * 0.4, 40.0);
                        let id = next_shape_id(tx.pres, sel.slide);
                        let mut n = build::text_box(id, &text, r.x, r.y, r.w, r.h);
                        if let Some(n) = &mut n {
                            defaults::apply(tx.pres, sel.slide, n);
                        }
                        insert_top(tx, sel, n)
                    });
                }
                SlideCommand::InsertTable { rows, cols, rect } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        let (sw, _) = slide_size(tx.pres);
                        let r = place_new(tx.pres, rect, sw * 0.6, 120.0);
                        let id = next_shape_id(tx.pres, sel.slide);
                        // Its style goes into the deck's table styles part.
                        let style = bo_pptx::table_style::default_id(tx.pres);
                        if let Some(part) = build::table_style_part(tx.pres, &style)? {
                            ensure_part(tx, part)?;
                        }
                        let n = build::table(id, rows, cols, r.x, r.y, r.w, &style);
                        insert_top(tx, sel, n)
                    });
                }
                SlideCommand::SetText {
                    id,
                    text,
                    merge,
                    sel: text_sel,
                    cell: Some([r, c]),
                    lang,
                } => {
                    // Text of a table cell edited on the canvas (formatting kept).
                    let target = id.or(ed.text.map(|t| t.id)).or(single(&ed.sel.ids));
                    match target {
                        Some(tid) => {
                            let key = merge.then_some((ed.sel.slide, tid, 4));
                            ed.mutate_as(pres, &mut out, key, |tx, sel| {
                                edit_table(tx, sel, tid, |t| {
                                    let Some(cell) =
                                        t.rows.get_mut(r).and_then(|row| row.cells.get_mut(c))
                                    else {
                                        return false;
                                    };
                                    let tb = cell.text.get_or_insert_with(TextBody::default);
                                    typed_lang::set_text(tb, &text, lang.as_deref());
                                    true
                                })?;
                                table_cmds::fit_rows(tx, sel.slide, tid, fonts)
                            });
                            if out.error.is_none() {
                                let plain = text.replace("\r\n", "\n").replace('\r', "\n");
                                let [a, b] = text_sel.unwrap_or([0, 0]);
                                ed.text = Some(rich::TextSel {
                                    id: tid,
                                    start: text::char_offset(&plain, a),
                                    end: text::char_offset(&plain, b),
                                    cell: Some((r, c)),
                                });
                                ed.table = Some(table::TableSel {
                                    id: tid,
                                    r0: r,
                                    c0: c,
                                    r1: r,
                                    c1: c,
                                });
                            }
                        }
                        None => out.error = Some("noTable".into()),
                    }
                }
                SlideCommand::SetText {
                    id,
                    text,
                    merge,
                    sel: text_sel,
                    cell: None,
                    lang,
                } => {
                    let target = id.or(single(&ed.sel.ids));

                    let typing = if merge {
                        target.map(|t| (ed.sel.slide, t, 0))
                    } else {
                        None
                    };
                    ed.mutate_as(pres, &mut out, typing, |tx, sel| {
                        cmd_set_text(tx, sel, id, &text, lang.as_deref(), fonts)
                    });
                    if let (Some(t), Some([a, b]), None) = (target, text_sel, &out.error) {
                        let plain = text.replace("\r\n", "\n").replace('\r', "\n");
                        ed.text = Some(rich::TextSel {
                            id: t,
                            start: text::char_offset(&plain, a),
                            end: text::char_offset(&plain, b),
                            cell: None,
                        });
                    }
                }
                SlideCommand::FormatText { format, range } => {
                    let ts = match (range, ed.text) {
                        (Some([a, b]), cur) => {
                            let id = cur.map(|t| t.id).or(single(&ed.sel.ids));

                            id.and_then(|id| {
                                let cell = cur.filter(|t| t.id == id).and_then(|t| t.cell);
                                let probe = rich::TextSel {
                                    id,
                                    start: 0,
                                    end: 0,
                                    cell,
                                };
                                let s = edit_text(pres, ed.sel.slide, probe)?;
                                Some(rich::TextSel {
                                    start: text::char_offset(&s, a),
                                    end: text::char_offset(&s, b),
                                    ..probe
                                })
                            })
                        }
                        (None, cur) => cur,
                    };
                    let view = ed.in_master_view();
                    // Cells selected without a caret in one of them, or a table's frame.
                    let cells = match ts {
                        None => ed.table.or_else(|| whole_table(pres, &ed.sel)),
                        Some(_) => None,
                    };
                    ed.mutate(pres, &mut out, |tx, sel| {
                        let format = bullets::with_picture(tx, sel, &format, view)?;
                        if let Some(s) = cells {
                            table_cmds::format_cells(tx, sel, s, &format)?;
                            table_cmds::fit_rows(tx, sel.slide, s.id, fonts)
                        } else if view {
                            cmd_format_master(tx, sel, &format, ts)
                        } else {
                            cmd_format(tx, sel, &format, ts)?;
                            // A new size, font or spacing changes how much room the text
                            // takes: fit the box (or the shrink) again.
                            let mut ids = sel.ids.clone();
                            if let Some(t) = ts {
                                if t.cell.is_some() {
                                    table_cmds::fit_rows(tx, sel.slide, t.id, fonts)?;
                                } else {
                                    ids.push(t.id);
                                }
                            }
                            refit_shapes(tx, sel.slide, &ids, fonts)
                        }
                    });
                }
                SlideCommand::MoveParagraphs { up } => match ed.text {
                    Some(ts) if !ed.in_master_view() => {
                        let mut moved = ts;
                        ed.mutate(pres, &mut out, |tx, sel| {
                            moved = para_move::run(tx, sel, ts, up)?;
                            Ok(())
                        });
                        if out.error.is_none() {
                            ed.text = Some(moved);
                        }
                    }
                    _ => out.error = Some("noText".into()),
                },
                SlideCommand::TextSelect {
                    id,
                    start,
                    end,
                    cell,
                } => {
                    let id = id.or(single(&ed.sel.ids));
                    let cell = cell.map(|[r, c]| (r, c));
                    let probe = id.map(|id| rich::TextSel {
                        id,
                        start: 0,
                        end: 0,
                        cell,
                    });
                    match probe.and_then(|t| Some((t, edit_text(pres, ed.sel.slide, t)?))) {
                        Some((t, s)) => {
                            if !ed.sel.ids.contains(&t.id) {
                                ed.sel.ids = vec![t.id];
                            }
                            ed.text = Some(rich::TextSel {
                                start: text::char_offset(&s, start),
                                end: text::char_offset(&s, end),
                                ..t
                            });
                            if let Some((r, c)) = cell {
                                ed.table = Some(table::TableSel {
                                    id: t.id,
                                    r0: r,
                                    c0: c,
                                    r1: r,
                                    c1: c,
                                });
                            }
                        }
                        None => out.error = Some("noText".into()),
                    }
                }
                SlideCommand::CellTextHit { x, y } => {
                    let placed = place_slide(pres, ed.sel.slide);
                    let id = ed.table.map(|t| t.id).or(single(&ed.sel.ids));
                    let hit = id.and_then(|id| {
                        let p = find(&placed, id)?;
                        let t = table_of(pres, ed.sel.slide, id)?;
                        let (lx, ly) = p.b.to_local(x, y);
                        let (r, c) = table::cell_at(&t, lx + p.b.w / 2.0, ly + p.b.h / 2.0)?;
                        let (r, c) = table::anchor_of(&t, r, c);
                        let (g, b) = cell_geometry(pres, ed.sel.slide, &p.b, &t, (r, c), fonts)?;
                        Some((id, r, c, rich::offset_at(&g, &b, x, y)))
                    });
                    match hit {
                        Some((id, r, c, off)) => {
                            ed.sel.ids = vec![id];
                            ed.table = Some(table::TableSel {
                                id,
                                r0: r,
                                c0: c,
                                r1: r,
                                c1: c,
                            });
                            ed.text = Some(rich::TextSel {
                                id,
                                start: off,
                                end: off,
                                cell: Some((r, c)),
                            });
                        }
                        None => out.error = Some("noCell".into()),
                    }
                }
                SlideCommand::CellNext { back } => {
                    let cur = ed.text.filter(|t| t.cell.is_some());
                    let next = cur.and_then(|t| {
                        let tbl = table_of(pres, ed.sel.slide, t.id)?;
                        let mut order: Vec<(usize, usize)> = table::anchors(&tbl)
                            .into_iter()
                            .map(|(r, c, _, _)| (r, c))
                            .collect();
                        order.sort_unstable();
                        let i = order.iter().position(|&rc| Some(rc) == t.cell)?;
                        let n = order.len();
                        let j = if back { (i + n - 1) % n } else { (i + 1) % n };
                        let rc = order[j];
                        let len = cell_text(pres, ed.sel.slide, t.id, rc)?.chars().count();
                        Some((t.id, rc, len))
                    });
                    match next {
                        Some((id, (r, c), len)) => {
                            ed.table = Some(table::TableSel {
                                id,
                                r0: r,
                                c0: c,
                                r1: r,
                                c1: c,
                            });
                            ed.text = Some(rich::TextSel {
                                id,
                                start: 0,
                                end: len,
                                cell: Some((r, c)),
                            });
                        }
                        None => out.error = Some("noCell".into()),
                    }
                }
                SlideCommand::TextHit { x, y, extend } => {
                    let placed = place_slide(pres, ed.sel.slide);
                    let hit = ed.text.and_then(|t| {
                        let p = find(&placed, t.id)?;
                        if let Some(rc) = t.cell {
                            let tbl = table_of(pres, ed.sel.slide, t.id)?;
                            let (g, b) = cell_geometry(pres, ed.sel.slide, &p.b, &tbl, rc, fonts)?;
                            return Some((t, rich::offset_at(&g, &b, x, y)));
                        }
                        let Some(ShapeNode::Shape(s)) = ops::node_at(pres, ed.sel.slide, &p.path)
                        else {
                            return None;
                        };
                        let n = ShapeNode::Shape(s.clone());
                        let b = rich::text_box(pres, ed.sel.slide, p, &n);
                        let g = rich::geometry(pres, ed.sel.slide, s, &b, fonts)?;
                        Some((t, rich::offset_at(&g, &b, x, y)))
                    });
                    match hit {
                        Some((t, off)) => {
                            ed.text = Some(rich::TextSel {
                                id: t.id,
                                start: if extend { t.start } else { off },
                                end: off,
                                cell: t.cell,
                            });
                        }
                        None => out.error = Some("noText".into()),
                    }
                }
                SlideCommand::TextExit => ed.text = None,
                SlideCommand::TableExit => ed.table = None,
                SlideCommand::TableSelect { id, r0, c0, r1, c1 } => {
                    let id = id.or(single(&ed.sel.ids)).or(ed.table.map(|t| t.id));
                    match id.and_then(|id| Some((id, table_of(pres, ed.sel.slide, id)?))) {
                        Some((id, t)) => {
                            let (rows, cols) = table::dims(&t);
                            if r0 >= rows || c0 >= cols {
                                out.error = Some("noCell".into());
                            } else {
                                ed.sel.ids = vec![id];
                                let s = table::TableSel {
                                    id,
                                    r0,
                                    c0,
                                    r1: r1.unwrap_or(r0).min(rows - 1),
                                    c1: c1.unwrap_or(c0).min(cols - 1),
                                };
                                ed.table = Some(table::expand(&t, s));
                            }
                        }
                        None => out.error = Some("noTable".into()),
                    }
                }
                SlideCommand::TableHit { x, y, extend } => {
                    let placed = place_slide(pres, ed.sel.slide);
                    let id = ed.table.map(|t| t.id).or(single(&ed.sel.ids));
                    let hit = id.and_then(|id| {
                        let p = find(&placed, id)?;
                        let t = table_of(pres, ed.sel.slide, id)?;
                        let (lx, ly) = p.b.to_local(x, y);
                        let (r, c) = table::cell_at(&t, lx + p.b.w / 2.0, ly + p.b.h / 2.0)?;
                        Some((id, t, r, c))
                    });
                    match hit {
                        Some((id, t, r, c)) => {
                            let s = match ed.table {
                                Some(cur) if extend && cur.id == id => table::TableSel {
                                    r1: r,
                                    c1: c,
                                    ..cur
                                },
                                _ => table::TableSel {
                                    id,
                                    r0: r,
                                    c0: c,
                                    r1: r,
                                    c1: c,
                                },
                            };
                            ed.sel.ids = vec![id];
                            ed.table = Some(table::expand(&t, s));
                        }
                        None => out.error = Some("noCell".into()),
                    }
                }
                SlideCommand::SetCellText {
                    row,
                    col,
                    ref text,
                    merge,
                } => match ed.table {
                    Some(ts) => {
                        let (r, c) = (row.unwrap_or(ts.r0), col.unwrap_or(ts.c0));
                        let key = merge.then_some((ed.sel.slide, ts.id, 3));
                        ed.mutate_as(pres, &mut out, key, |tx, sel| {
                            edit_table(tx, sel, ts.id, |t| table::set_cell_text(t, r, c, text))
                        });
                    }
                    None => out.error = Some("noTable".into()),
                },
                SlideCommand::TableInsertRow { .. }
                | SlideCommand::TableInsertCol { .. }
                | SlideCommand::TableDeleteRows
                | SlideCommand::TableDeleteCols
                | SlideCommand::TableMerge
                | SlideCommand::TableSplit
                | SlideCommand::TableFill { .. }
                | SlideCommand::TableOptions { .. } => match ed
                    .table
                    .or_else(|| whole_table(pres, &ed.sel))
                    .map(table::TableSel::norm)
                {
                    Some(ts) => {
                        let framed = ed.table.is_none();
                        let fill = match &cmd {
                            SlideCommand::TableFill { color } => {
                                match color.as_deref().map(|h| fill_of(Some(h))) {
                                    Some(Ok(f)) => Some(Some(f)),
                                    Some(Err(_)) => None,
                                    None => Some(None),
                                }
                            }
                            _ => Some(None),
                        };
                        let mut next = ts;
                        ed.mutate(pres, &mut out, |tx, sel| {
                            edit_table(tx, sel, ts.id, |t| match &cmd {
                                SlideCommand::TableInsertRow { below } => {
                                    let at = if *below { ts.r1 + 1 } else { ts.r0 };
                                    table::insert_row(t, at);
                                    next = table::TableSel {
                                        r0: at,
                                        r1: at,
                                        ..ts
                                    };
                                    true
                                }
                                SlideCommand::TableInsertCol { right } => {
                                    let at = if *right { ts.c1 + 1 } else { ts.c0 };
                                    table::insert_col(t, at);
                                    next = table::TableSel {
                                        c0: at,
                                        c1: at,
                                        ..ts
                                    };
                                    true
                                }
                                SlideCommand::TableDeleteRows => {
                                    let ok = table::delete_rows(t, ts.r0, ts.r1);
                                    let r = ts.r0.min(t.rows.len().saturating_sub(1));
                                    next = table::TableSel { r0: r, r1: r, ..ts };
                                    ok
                                }
                                SlideCommand::TableDeleteCols => {
                                    let ok = table::delete_cols(t, ts.c0, ts.c1);
                                    let c = ts.c0.min(t.grid.len().saturating_sub(1));
                                    next = table::TableSel { c0: c, c1: c, ..ts };
                                    ok
                                }
                                SlideCommand::TableMerge => table::merge(t, ts),
                                SlideCommand::TableSplit => table::split(t, ts),
                                SlideCommand::TableFill { .. } => match &fill {
                                    Some(f) => {
                                        table::set_fill(t, ts, f.as_ref());
                                        true
                                    }
                                    None => false,
                                },
                                SlideCommand::TableOptions {
                                    first_row,
                                    band_row,
                                    last_row,
                                    first_col,
                                    last_col,
                                    band_col,
                                } => {
                                    for (name, v) in [
                                        ("firstRow", first_row),
                                        ("bandRow", band_row),
                                        ("lastRow", last_row),
                                        ("firstCol", first_col),
                                        ("lastCol", last_col),
                                        ("bandCol", band_col),
                                    ] {
                                        if let Some(v) = v {
                                            table::set_flag(t, name, *v);
                                        }
                                    }
                                    true
                                }
                                _ => false,
                            })
                        });
                        if out.error.is_none() {
                            ed.table = Some(next);
                            if let Some(t) = table_of(pres, ed.sel.slide, ts.id) {
                                let (rows, cols) = table::dims(&t);
                                let n = next.norm();
                                ed.table = Some(table::expand(
                                    &t,
                                    table::TableSel {
                                        r0: n.r0.min(rows - 1),
                                        r1: n.r1.min(rows - 1),
                                        c0: n.c0.min(cols - 1),
                                        c1: n.c1.min(cols - 1),
                                        ..n
                                    },
                                ));
                            }
                            if framed {
                                // The table itself stays selected, not cells of it.
                                ed.table = None;
                            }
                        }
                    }
                    None => out.error = Some("noTable".into()),
                },
                SlideCommand::Adjust { index, x, y, merge } => {
                    let key = single(&ed.sel.ids)
                        .filter(|_| merge)
                        .map(|id| (ed.sel.slide, id, 1));
                    ed.mutate_as(pres, &mut out, key, |tx, sel| {
                        cmd_adjust(tx, sel, index, x, y)
                    });
                }
                SlideCommand::ConnectorEnd {
                    end,
                    x,
                    y,
                    merge,
                    tolerance,
                } => {
                    let key = single(&ed.sel.ids)
                        .filter(|_| merge)
                        .map(|id| (ed.sel.slide, id, 2));
                    ed.mutate_as(pres, &mut out, key, |tx, sel| {
                        cmd_connector_end(tx, sel, end, x, y, tolerance)
                    });
                }
                SlideCommand::ConvertToFreeform => {
                    ed.mutate(pres, &mut out, |tx, sel| freeform::cmd_convert(tx, sel));
                }
                SlideCommand::EditPoint { ref edit, merge } => {
                    let key = single(&ed.sel.ids)
                        .filter(|_| merge)
                        .map(|id| (ed.sel.slide, id, 3));
                    let edit = edit.clone();
                    ed.mutate_as(pres, &mut out, key, |tx, sel| {
                        freeform::cmd_point_edit(tx, sel, &edit)
                    });
                }
                SlideCommand::MergeShapes { op } => {
                    ed.mutate(pres, &mut out, |tx, sel| freeform::cmd_merge(tx, sel, op));
                }
                SlideCommand::ShapeEffects {
                    op: effects::EffectOp::WarpPreviews,
                } => out.warp_previews = Some(effects::warp_previews()),
                SlideCommand::ShapeEffects { ref op } => {
                    let op = op.clone();
                    ed.mutate(pres, &mut out, |tx, sel| effects::cmd_effects(tx, sel, &op));
                }
                SlideCommand::InsertConnector { ref preset } => {
                    let preset = preset.clone();
                    ed.mutate(pres, &mut out, |tx, sel| {
                        cmd_insert_connector(tx, sel, preset.as_deref())
                    });
                }
                SlideCommand::Copy | SlideCommand::Cut => match copy_shapes(pres, &ed.sel, deck) {
                    Ok((c, ids)) => {
                        if let clip::ClipKind::Shapes { nodes, bounds, .. } = &c.kind {
                            out.copied =
                                Some((ed.sel.slide, ids, *bounds, clip::plain_text(nodes)));
                        }
                        *clipboard = Some(c);
                        if matches!(cmd, SlideCommand::Cut) {
                            ed.mutate(pres, &mut out, cmd_delete);
                        }
                    }
                    Err(e) => out.error = Some(e.to_string()),
                },
                SlideCommand::Paste { keep_source } => match clipboard.as_mut() {
                    Some(c) if matches!(c.kind, clip::ClipKind::Slides(_)) => {
                        let c = c.clone();
                        ed.mutate(pres, &mut out, |tx, sel| {
                            paste_slides(tx, sel, &c, deck, keep_source)
                        });
                    }
                    Some(c) => {
                        let mut work = c.clone();
                        if !keep_source {
                            work.look = None;
                        }
                        ed.mutate(pres, &mut out, |tx, sel| {
                            paste_shapes(tx, sel, &mut work, deck)
                        });
                        work.look.clone_from(&c.look);
                        if out.error.is_none() {
                            *c = work;
                        }
                    }
                    None => out.error = Some("noClip".into()),
                },
                SlideCommand::ReuseSlides {
                    ref indices,
                    keep_source,
                } => match reuse_src {
                    Some(src) => {
                        let (slides, source) = reuse::pick(src, indices);
                        ed.mutate(pres, &mut out, |tx, sel| {
                            paste_slides_from(tx, sel, &slides, &source, keep_source)
                        });
                    }
                    None => out.error = Some("noReuseSource".into()),
                },
                SlideCommand::CopySlides { ref indices }
                | SlideCommand::CutSlides { ref indices } => {
                    let v = slide_indices(pres, &ed.sel, indices.clone());
                    if v.is_empty() {
                        out.error = Some("noSlide".into());
                    } else {
                        out.copied_text = Some((v[0], slides_text(pres, &v)));
                        *clipboard = Some(clip::Clip {
                            deck,
                            kind: clip::ClipKind::Slides(
                                v.iter().map(|&i| pres.slides[i].clone()).collect(),
                            ),
                            pastes: 0,
                            source: Some(Box::new(clip::slide_source(pres, &v))),
                            look: None,
                        });
                        if matches!(cmd, SlideCommand::CutSlides { .. }) {
                            ed.mutate(pres, &mut out, |tx, sel| {
                                for &i in v.iter().rev() {
                                    if tx.pres.slides.len() <= 1 {
                                        return refuse("lastSlide");
                                    }
                                    cmd_delete_slide(tx, sel, Some(i))?;
                                }
                                Ok(())
                            });
                        }
                    }
                }
                SlideCommand::SetFill { color } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        cmd_fill(tx, sel, color.as_deref())
                    });
                }
                SlideCommand::SetLine { color, width } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        cmd_line(tx, sel, color.as_deref(), width)
                    });
                }
                SlideCommand::AddSlide { after, layout } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        cmd_add_slide(tx, sel, after, layout)
                    });
                }
                SlideCommand::DeleteSlide { index } => {
                    ed.mutate(pres, &mut out, |tx, sel| cmd_delete_slide(tx, sel, index));
                }
                SlideCommand::DuplicateSlide { index } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        cmd_duplicate_slide(tx, sel, index)
                    });
                }
                SlideCommand::MoveSlide { from, to } => {
                    ed.mutate(pres, &mut out, |tx, sel| cmd_move_slide(tx, sel, from, to));
                }
                SlideCommand::SetNotes { slide, text } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        cmd_set_notes(tx, slide.unwrap_or(sel.slide), &text)
                    });
                }
                SlideCommand::SetTransition {
                    slides,
                    all,
                    transition,
                } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        show::cmd_set_transition(tx, sel, slides, all, &transition)
                    });
                }
                SlideCommand::AddAnimation { spec } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        show::cmd_add_animation(tx, sel, &spec)
                    });
                }
                SlideCommand::SetAnimation { index, spec } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        show::cmd_set_animation(tx, sel, index, &spec)
                    });
                }
                SlideCommand::RemoveAnimation { index } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        show::cmd_remove_animation(tx, sel, index)
                    });
                }
                SlideCommand::MoveAnimation { from, to } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        show::cmd_move_animation(tx, sel, from, to)
                    });
                }
                SlideCommand::CopyAnimations { from, slide } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        show::cmd_copy_animations(tx, sel, from, slide)
                    });
                }
                SlideCommand::Show { slide } => {
                    if slide < pres.slides.len() {
                        out.show = Some(slide);
                    } else {
                        out.error = Some("noSlide".into());
                    }
                }
                SlideCommand::SetCustomShow { id, name, slides } => {
                    ed.mutate(pres, &mut out, |tx, _| {
                        present::cmd_set_custom_show(tx, id, &name, &slides)
                    });
                }
                SlideCommand::DeleteCustomShow { id } => {
                    ed.mutate(pres, &mut out, |tx, _| {
                        present::cmd_delete_custom_show(tx, id)
                    });
                }
                SlideCommand::SetShowSetup { setup } => {
                    ed.mutate(pres, &mut out, |tx, _| {
                        present::cmd_set_show_setup(tx, &setup)
                    });
                }
                SlideCommand::SetTimings {
                    timings,
                    use_timings,
                } => {
                    ed.mutate(pres, &mut out, |tx, _| {
                        present::cmd_set_timings(tx, &timings, use_timings)
                    });
                }
                SlideCommand::HideSlides { slides, hidden } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        present::cmd_hide_slides(tx, sel, slides, hidden)
                    });
                }
                SlideCommand::SetShowLink { action } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        present::cmd_set_show_link(tx, sel, &action)
                    });
                }
                SlideCommand::KeepInk { ink, name } => {
                    ed.mutate(pres, &mut out, |tx, _| {
                        present::cmd_keep_ink(tx, &ink, &name)
                    });
                }
                SlideCommand::InsertChart {
                    kind,
                    combo,
                    title,
                    data,
                    legend,
                    rect,
                    template,
                    texts,
                } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        let spec = chart::NewChart {
                            kind: &kind,
                            combo,
                            title,
                            data,
                            legend,
                            rect,
                            template,
                            texts,
                        };
                        chart::cmd_insert_chart(tx, sel, spec)
                    });
                }
                SlideCommand::ChartPreview(spec) => {
                    match chart::preview(spec, &chart::theme_accents(pres), chart::first_look) {
                        Ok(svg) => out.chart_preview = Some(svg),
                        Err(e) => out.error = Some(e.to_string()),
                    }
                }
                SlideCommand::ChartGallery { id, width, height } => {
                    let id = id.or(match ed.sel.ids.as_slice() {
                        [one] => Some(*one),
                        _ => None,
                    });
                    match id.and_then(|id| {
                        chart::chart_gallery(
                            pres,
                            ed.sel.slide,
                            id,
                            width.unwrap_or(96.0),
                            height.unwrap_or(64.0),
                        )
                    }) {
                        Some(g) => out.chart_gallery = Some(g),
                        None => out.error = Some("noChart".into()),
                    }
                }
                SlideCommand::AddComment {
                    text,
                    author,
                    date,
                    parent,
                    mentions,
                    task,
                } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        comments::cmd_add_with(
                            tx,
                            sel.slide,
                            &text,
                            &author,
                            date.as_deref(),
                            parent.as_deref(),
                            &mentions,
                            task.clone(),
                        )?;
                        // A new thread on one selected shape is anchored to it.
                        match (parent.as_deref(), &sel.ids[..]) {
                            (None, [id]) => comments::anchor_last(tx, sel.slide, *id),
                            _ => Ok(()),
                        }
                    });
                }
                SlideCommand::ResolveComment { id, done } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        comments::cmd_resolve(tx, sel.slide, &id, done)
                    });
                }
                SlideCommand::DeleteComment { id } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        comments::cmd_delete(tx, sel.slide, &id)
                    });
                }
                SlideCommand::DeleteComments { deck } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        comments::cmd_delete_all(tx, (!deck).then_some(sel.slide))
                    });
                }
                SlideCommand::InsertLine(ref l) => {
                    ed.mutate(pres, &mut out, |tx, sel| draw::cmd_line(tx, sel, l));
                }
                SlideCommand::InsertFreeform(ref f) => {
                    ed.mutate(pres, &mut out, |tx, sel| draw::cmd_freeform(tx, sel, f));
                }
                SlideCommand::SetShapeDefault => {
                    ed.mutate(pres, &mut out, |tx, sel| defaults::cmd_set(tx, sel));
                }
                SlideCommand::SelectionPicture => match copy_shapes(pres, &ed.sel, deck) {
                    Ok((c, ids)) => {
                        if let clip::ClipKind::Shapes { bounds, .. } = &c.kind {
                            out.copied = Some((ed.sel.slide, ids, *bounds, String::new()));
                        }
                    }
                    Err(e) => out.error = Some(e.to_string()),
                },
                SlideCommand::CommentList => {
                    out.comment_list = Some(comments::list(pres));
                }
                SlideCommand::InsertSmartArt {
                    layout,
                    items,
                    colors,
                    style,
                    rect,
                } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        smartart::cmd_insert_smartart(
                            tx,
                            sel,
                            &layout,
                            &items,
                            (colors.as_deref(), style.as_deref()),
                            rect,
                        )
                    });
                }
                SlideCommand::SetSmartArt {
                    id,
                    layout,
                    items,
                    colors,
                    style,
                    rtl,
                } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        smartart::cmd_set_smartart(
                            tx,
                            sel,
                            id,
                            layout.as_deref(),
                            items.as_deref(),
                            (colors.as_deref(), style.as_deref(), rtl),
                        )
                    });
                }
                SlideCommand::SmartArtToShapes { id } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        smartart::cmd_smartart_to_shapes(tx, sel, id)
                    });
                }
                SlideCommand::SmartArtToText { id } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        smartart::cmd_smartart_to_text(tx, sel, id)
                    });
                }
                SlideCommand::SetSmartArtNodeText { id, node, text } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        smartart::cmd_set_smartart_node_text(tx, sel, id, node, &text)
                    });
                }
                SlideCommand::SmartArtNodeAt { id, x, y, node } => {
                    out.smartart_node =
                        smartart::smartart_node_at(pres, &ed.sel, id, x.zip(y), node);
                }
                SlideCommand::SmartArtPreviews {
                    colors,
                    style,
                    width,
                    height,
                    items,
                    rtl,
                    layout,
                    of,
                } => {
                    match smartart::look(
                        bo_pptx::diagram_layout::Look::default(),
                        colors.as_deref(),
                        style.as_deref(),
                    ) {
                        Ok(mut look) => {
                            look.rtl = rtl.unwrap_or(false);
                            let theme = master::current_master(pres, &ed.sel, ed.in_master_view())
                                .and_then(|m| pres.masters.get(m))
                                .and_then(|m| pres.themes.get(m.theme));
                            let what = crate::smartart::PreviewSpec {
                                items: items.as_deref(),
                                layout: layout.as_deref(),
                                of: of.as_deref(),
                                size: (width.unwrap_or(96.0), height.unwrap_or(64.0)),
                                theme,
                            };
                            match crate::smartart::layout_previews_of(look, &what, fonts) {
                                Ok(v) => out.smartart_previews = Some(v),
                                Err(code) => out.error = Some(code.into()),
                            }
                        }
                        Err(code) => out.error = Some(code.into()),
                    }
                }
                SlideCommand::Equation { id } => {
                    let at = math::target(ed, id);
                    let placed = place_slide(pres, ed.sel.slide);
                    let s = at.and_then(|at| math::text_at(pres, ed.sel.slide, &placed, at));
                    out.equation = Some(equation::describe(at.map(|a| a.id), s.as_deref(), fonts));
                }
                SlideCommand::InsertEquation { text, latex, rect } => {
                    let content = equation::Content::Text(&text, latex);
                    math::insert((&mut *ed, &mut *pres, &mut out, &mut *fonts), content, rect);
                }
                SlideCommand::SetEquation {
                    id,
                    index,
                    text,
                    latex,
                } => {
                    let target = math::target(ed, id);
                    ed.mutate(pres, &mut out, |tx, sel| {
                        let at = target.ok_or(EditError::Refused("noSelection"))?;
                        equation::cmd_set(tx, sel, at, index, &text, latex)?;
                        math::fit(tx, sel.slide, at, fonts)
                    });
                }
                SlideCommand::ChartSource { id, range, by_row } => {
                    let id = id.or(match ed.sel.ids.as_slice() {
                        [one] => Some(*one),
                        _ => None,
                    });
                    let slide = ed.sel.slide;
                    match id.ok_or("noChart").and_then(|id| {
                        chart_source::chart_source(pres, slide, id, range.as_deref(), by_row)
                    }) {
                        Ok(v) => out.chart_source = Some(v),
                        Err(e) => out.error = Some(e.into()),
                    }
                }
                SlideCommand::SetChartSource { id, spec } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        chart_source::cmd_set_chart_source(tx, sel, id, &spec)
                    });
                }
                SlideCommand::SetChart { id, spec } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        chart::cmd_set_chart(tx, sel, id, &spec)
                    });
                }
                SlideCommand::Undo => ed.undo(pres, &mut out),
                SlideCommand::Redo => ed.redo(pres, &mut out),
                SlideCommand::HistoryLen => out.history = Some(ed.undo.len()),
                SlideCommand::MergeHistory { since } => {
                    out.history = Some(ed.merge_history_since(since));
                }
            }
            if history {
                ed.fit_seen_now();
            }
            ed.fit_sync(pres, &mut out, fonts);
            ed.master_sync(pres, &mut out, mark, history);
            ed.sections_sync(pres, mark, history);
            ed.zoom_sync(pres, &mut out, mark, history, fonts);
            ed.clamp(pres);
        }
        let copied = out.copied.take();
        let copied_text = out.copied_text.take();
        let show_slide = out.show.take();
        let mut r = self.finish_slide_command(out)?;
        if let Some(i) = show_slide {
            r.show = self.slide_show(i);
        }
        r.clipboard = match (copied, copied_text) {
            (Some(_), _) | (_, Some(_)) if before_cut.is_some() => before_cut,
            (Some((slide, ids, bounds, text)), _) => Some(ClipboardOut {
                text,
                png: self.selection_png(slide, Some(ids), bounds),
                slides: None,
                drawing: (if is_copy {
                    self.slide_clip_drawing()
                } else {
                    None
                })
                .map(|b| {
                    use base64::Engine as _;
                    base64::engine::general_purpose::STANDARD.encode(b)
                }),
            }),
            (None, Some((slide, text))) => Some(ClipboardOut {
                text,
                png: self.slide_png(slide),
                drawing: None,
                slides: None,
            }),
            _ => None,
        };
        r.collab = self.slide_collab_after_edit();
        Ok(r)
    }

    /// A whole slide as [`Self::selection_png`] draws a part of it.
    fn slide_png(&mut self, slide: usize) -> Option<String> {
        let size = &self.pres.as_ref()?.slide_size;
        let page = Rect {
            x: 0.0,
            y: 0.0,
            w: size.cx as f64 / geom::EMU_PT,
            h: size.cy as f64 / geom::EMU_PT,
        };
        self.selection_png(slide, None, page)
    }

    /// PNG (base64) of some top-level shapes of a slide (`None`: all of it), cropped to
    /// `bounds`, at 2 px per point (system clipboard picture).
    fn selection_png(
        &mut self,
        slide: usize,
        ids: Option<Vec<u32>>,
        bounds: Rect,
    ) -> Option<String> {
        use base64::Engine as _;
        const SCALE: f64 = 2.0;
        let pres = self.pres.as_ref()?;
        let (w, h) = (bounds.w.max(1.0), bounds.h.max(1.0));
        if w * SCALE > 4096.0 || h * SCALE > 4096.0 {
            return None;
        }
        let opts = bo_pptx::RenderOptions {
            only: ids,
            ..bo_pptx::RenderOptions::default()
        };
        let page =
            bo_pptx::render_with(pres, slide, &mut self.fonts, &mut self.images, &opts).ok()?;
        let mut commands = Vec::with_capacity(page.commands.len() + 2);
        commands.push(bo_render::Command::PushTransform {
            m: [1.0, 0.0, 0.0, 1.0, -bounds.x as f32, -bounds.y as f32],
        });
        commands.extend(page.commands);
        commands.push(bo_render::Command::PopTransform);
        let cropped = bo_render::PageList {
            width: w as f32,
            height: h as f32,
            commands,
        };
        let png =
            bo_raster::render_page_png_with(&cropped, &self.fonts, SCALE as f32, &self.images)
                .ok()?;
        Some(base64::engine::general_purpose::STANDARD.encode(png))
    }

    /// Slide `slide` drawn without its top-level shapes `ids` (`cNvPr@id`): what lies under
    /// a shape being resized, for the see-through outline of its new size the editor draws
    /// over it. `None` without a presentation or such a slide.
    pub fn slide_without_shapes(
        &mut self,
        slide: usize,
        ids: &[u32],
    ) -> Option<bo_render::PageList> {
        if self.slides.in_any_master_view() {
            return None;
        }
        let pres = self.pres.as_mut()?;
        let s = pres.slides.get_mut(slide)?;
        let kept: Vec<ShapeNode> = s
            .data
            .shapes
            .iter()
            .filter(|n| !n.nv().is_some_and(|nv| ids.contains(&nv.id)))
            .cloned()
            .collect();
        let all = std::mem::replace(&mut s.data.shapes, kept);
        let page = bo_pptx::render_with(
            pres,
            slide,
            &mut self.fonts,
            &mut self.images,
            &bo_pptx::RenderOptions::default(),
        );
        pres.slides[slide].data.shapes = all;
        page.ok()
    }

    /// Insert a PNG/JPEG picture on the current slide.
    pub fn slide_insert_picture(
        &mut self,
        bytes: Vec<u8>,
        name: &str,
    ) -> crate::Result<SlideEditResult> {
        let mut out = Outcome::default();
        {
            let pres = self.pres.as_mut().ok_or(EngineError::NoDocument)?;
            let ed = &mut self.slides;
            ed.clamp(pres);
            ed.text = None;
            let mark = ed.history_mark();
            if bo_model3d::is_model_name(name) || bytes.starts_with(b"glTF") {
                ed.mutate(pres, &mut out, |tx, sel| {
                    model3d::cmd_insert_model(tx, sel, &bytes, name)
                });
            } else if let Some((kind, _)) = media::media_kind(name) {
                let poster =
                    bo_raster::render_page_png(&media::poster_page(kind), &self.fonts, 2.0)
                        .unwrap_or_default();
                ed.mutate(pres, &mut out, |tx, sel| {
                    media::cmd_insert_media(tx, sel, bytes, name, poster)
                });
            } else {
                ed.mutate(pres, &mut out, |tx, sel| cmd_picture(tx, sel, bytes, name));
            }
            ed.master_sync(pres, &mut out, mark, false);
        }
        let mut r = self.finish_slide_command(out)?;
        r.collab = self.slide_collab_after_edit();
        Ok(r)
    }

    /// Layers, effects and clips of a slide for the slide show.
    fn slide_show(&mut self, slide: usize) -> Option<show::ShowOut> {
        let pres = self.pres.as_ref()?;
        let ranges = show::layers(pres, slide);
        let mut layers = Vec::with_capacity(ranges.len());
        for r in &ranges {
            let opts = bo_pptx::RenderOptions {
                layer: Some(*r),
                followed: self.slides.followed.clone(),
                hide_ink: self.slides.hide_ink,
                ..bo_pptx::RenderOptions::default()
            };
            let page =
                bo_pptx::render_with(pres, slide, &mut self.fonts, &mut self.images, &opts).ok()?;
            layers.push(show::LayerOut {
                ids: show::layer_ids(pres, slide, *r),
                backdrop: r.backdrop,
                page,
                text: None,
                parts: None,
                ink: None,
            });
        }
        let mut animations = show::animations_out(pres, slide);
        for a in &mut animations {
            a.layer = show::layer_of(pres, slide, &ranges, a.shape_id);
        }
        // Recorded ink is drawn again point by point (SLIDE-REC-001).
        if !self.slides.hide_ink {
            record_ink::replay(pres, slide, &mut layers, &mut animations);
        }
        // Layers of effects run word by word / letter by letter: their letters (§19.5 iterate).
        for (li, l) in layers.iter_mut().enumerate() {
            if animations
                .iter()
                .any(|a| a.layer == Some(li) && a.text_by.is_some())
            {
                l.text = anim_text::split_text(&l.page);
            }
        }
        // Effects on parts of shapes (§19.5 txEl / bg / graphicEl): their layers in pieces.
        let plans = self.split_layers(slide, &ranges, &mut layers, &mut animations);
        self.tint_animations(slide, &ranges, &mut animations, &plans);
        let pres = self.pres.as_ref()?;
        let (width, height) = slide_size(pres);
        Some(show::ShowOut {
            slide,
            width: width as f32,
            height: height as f32,
            transition: show::transition_out(pres, slide),
            clicks: pres
                .slides
                .get(slide)
                .and_then(|s| s.timing.as_ref())
                .map_or(0, bo_model::slide::Timing::click_count),
            layers,
            animations,
            triggers: show::triggers_out(pres, slide),
            links: {
                let mut links = action::links_out(pres, slide, &mut self.fonts);
                // Zooms are hot areas too (SLIDE-ZOOM-001), above the hyperlinks.
                links.extend(zoom::show_links(
                    pres,
                    slide,
                    &geom::place_slide(pres, slide),
                ));
                links
            },
            media: media::media_out(pres, slide),
            morph: self.morph_out(slide),
        })
    }

    /// The colour changes of the effects (§19.5.2 animClr with an sRGB target): each effect's
    /// layer drawn in the colours it ends on, after the changes of the effects before it on the
    /// same shape.
    /// Draw the layer of `range` with shape `id` masked to the atoms `shown` of `plan` (its text,
    /// chart points or SmartArt shapes); `node` replaces the shape's top-level node when given.
    fn draw_masked(
        &mut self,
        slide: usize,
        range: bo_pptx::ShapeRange,
        plan: &anim_build::PartsPlan,
        shown: &[anim_build::Atom],
        node: Option<&ShapeNode>,
    ) -> Option<bo_render::PageList> {
        let pres = self.pres.as_mut()?;
        let id = plan.shape_id;
        let ti = show::top_index(pres, slide, id)?;
        let orig = pres.slides.get(slide)?.data.shapes.get(ti)?.clone();
        let mut opts = bo_pptx::RenderOptions {
            layer: Some(range),
            followed: self.slides.followed.clone(),
            hide_ink: self.slides.hide_ink,
            ..bo_pptx::RenderOptions::default()
        };
        let mut drawn = node.cloned().unwrap_or_else(|| orig.clone());
        match &plan.kind {
            anim_build::Kind::Text(_) => {
                let paras: Vec<usize> = shown.iter().map(|a| a.0).collect();
                anim_build::mask_text(&mut drawn, id, &paras);
            }
            anim_build::Kind::Chart { .. } => {
                opts.element_mask = Some((id, bo_pptx::ElementMask::ChartPoints(shown.to_vec())));
            }
            anim_build::Kind::Diagram(_) => {
                opts.element_mask = Some((
                    id,
                    bo_pptx::ElementMask::DiagramShapes(shown.iter().map(|a| a.0).collect()),
                ));
            }
        }
        pres.slides[slide].data.shapes[ti] = drawn;
        let page = bo_pptx::render_with(pres, slide, &mut self.fonts, &mut self.images, &opts);
        pres.slides[slide].data.shapes[ti] = orig;
        let mut page = page.ok()?;
        anim_build::strip_clear(&mut page);
        Some(page)
    }

    /// Cut the layers of shapes whose effects target parts of them (paragraphs, chart elements,
    /// SmartArt nodes) into their body and pieces; each effect then plays on its pieces, from
    /// their box.
    fn split_layers(
        &mut self,
        slide: usize,
        ranges: &[bo_pptx::ShapeRange],
        layers: &mut [show::LayerOut],
        animations: &mut [show::AnimOut],
    ) -> Vec<(usize, anim_build::PartsPlan)> {
        let mut out = Vec::new();
        let Some(pres) = self.pres.as_ref() else {
            return out;
        };
        let Some(t) = pres.slides.get(slide).and_then(|s| s.timing.clone()) else {
            return out;
        };
        let mut ids: Vec<u32> = Vec::new();
        for a in &t.animations {
            if a.opts.target.is_some() && !ids.contains(&a.shape_id) {
                ids.push(a.shape_id);
            }
        }
        let (sw, sh) = slide_size(pres);
        for id in ids {
            let Some(pres) = self.pres.as_ref() else {
                break;
            };
            let Some(plan) = anim_build::plan(pres, slide, &t, id) else {
                continue;
            };
            let Some(li) = show::layer_of(pres, slide, ranges, id) else {
                continue;
            };
            let range = ranges[li];
            let Some(base) = self.draw_masked(slide, range, &plan, &plan.atoms[0], None) else {
                continue;
            };
            let mut pages = vec![base.clone()];
            let mut ok = true;
            for atoms in plan.atoms.iter().skip(1) {
                let mut shown = plan.atoms[0].clone();
                shown.extend(atoms.iter().copied());
                let piece = self
                    .draw_masked(slide, range, &plan, &shown, None)
                    .and_then(|full| anim_build::subtract(&full, &base));
                if let Some(p) = piece {
                    pages.push(p);
                } else {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
            let rects: Vec<Option<[f64; 4]>> = pages.iter().map(anim_build::bounds).collect();
            for (ai, parts) in &plan.effects {
                let Some(a) = animations.get_mut(*ai) else {
                    continue;
                };
                a.parts.clone_from(parts);
                a.layer = Some(li);
                // The effect moves, turns and clips its pieces in their own box.
                let mut b: Option<[f64; 4]> = None;
                for r in parts
                    .iter()
                    .filter_map(|k| rects.get(*k).copied().flatten())
                {
                    b = Some(match b {
                        None => r,
                        Some(o) => {
                            let (x0, y0) = (o[0].min(r[0]), o[1].min(r[1]));
                            let (x1, y1) = (
                                (o[0] + o[2]).max(r[0] + r[2]),
                                (o[1] + o[3]).max(r[1] + r[3]),
                            );
                            [x0, y0, x1 - x0, y1 - y0]
                        }
                    });
                }
                if let (Some(r), Some(anim)) = (b, t.animations.get(*ai)) {
                    a.rect = Some(r);
                    a.play = bo_pptx::anim_play::effect_play(
                        &bo_pptx::anim::effect_xml(anim),
                        &bo_pptx::anim_play::ShapeBase {
                            x: (r[0] + r[2] / 2.0) / sw.max(1.0),
                            y: (r[1] + r[3] / 2.0) / sh.max(1.0),
                            w: r[2] / sw.max(1.0),
                            h: r[3] / sh.max(1.0),
                        },
                    );
                }
            }
            if let Some(l) = layers.get_mut(li) {
                l.text = None;
                l.parts = Some(show::LayerParts { pages, rects });
            }
            out.push((li, plan));
        }
        out
    }

    fn tint_animations(
        &mut self,
        slide: usize,
        ranges: &[bo_pptx::ShapeRange],
        animations: &mut [show::AnimOut],
        plans: &[(usize, anim_build::PartsPlan)],
    ) {
        use bo_pptx::anim_play::TrackKind;
        // Colour changes so far, by shape.
        let mut so_far: Vec<(u32, String, u32)> = Vec::new();
        for a in animations.iter_mut() {
            let own: Vec<(String, u32)> = a
                .play
                .tracks
                .iter()
                .filter_map(|t| match &t.kind {
                    TrackKind::Color { attr, to: Some(c) } => Some((attr.clone(), *c)),
                    _ => None,
                })
                .collect();
            if own.is_empty() {
                continue;
            }
            for (attr, c) in &own {
                so_far.push((a.shape_id, attr.clone(), *c));
            }
            let (Some(layer), Some(pres)) = (a.layer, self.pres.as_mut()) else {
                continue;
            };
            let (Some(range), Some(ti)) = (
                ranges.get(layer).copied(),
                show::top_index(pres, slide, a.shape_id),
            ) else {
                continue;
            };
            let Some(orig) = pres
                .slides
                .get(slide)
                .and_then(|s| s.data.shapes.get(ti))
                .cloned()
            else {
                continue;
            };
            let mut node = orig.clone();
            for (id, attr, c) in &so_far {
                anim_text::tint_id(&mut node, *id, attr, *c);
            }
            // An effect on pieces of the shape: its pieces drawn in the new colours over the body.
            if !a.parts.is_empty() {
                let plan = plans
                    .iter()
                    .find(|(li, p)| *li == layer && p.shape_id == a.shape_id)
                    .map(|(_, p)| p.clone());
                a.tint = plan.and_then(|plan| {
                    let base = self.draw_masked(slide, range, &plan, &plan.atoms[0], None)?;
                    let mut shown = plan.atoms[0].clone();
                    for k in a.parts.iter().filter(|k| **k > 0) {
                        shown.extend(plan.atoms.get(*k)?.iter().copied());
                    }
                    let full = self.draw_masked(slide, range, &plan, &shown, Some(&node))?;
                    anim_build::subtract(&full, &base)
                });
                continue;
            }
            // Drawn with the shape swapped for its tinted copy, then put back.
            pres.slides[slide].data.shapes[ti] = node;
            let opts = bo_pptx::RenderOptions {
                layer: Some(range),
                followed: self.slides.followed.clone(),
                hide_ink: self.slides.hide_ink,
                ..bo_pptx::RenderOptions::default()
            };
            a.tint =
                bo_pptx::render_with(pres, slide, &mut self.fonts, &mut self.images, &opts).ok();
            pres.slides[slide].data.shapes[ti] = orig;
        }
    }

    /// Morph into `slide` from the slide before it: matched shapes drawn on both slides, the
    /// others and both backdrops ([MS-PPTX] p159:morph).
    fn morph_out(&mut self, slide: usize) -> Option<morph::MorphOut> {
        let pres = self.pres.as_ref()?;
        let t = show::transition_out(pres, slide)?;
        if t.kind != "morph" || slide == 0 {
            return None;
        }
        let prev = slide - 1;
        let (a, b) = (morph::states(pres, prev), morph::states(pres, slide));
        let pairs = morph::match_shapes(&a, &b);
        let mut draw = |s: usize, range: bo_pptx::ShapeRange| {
            let opts = bo_pptx::RenderOptions {
                layer: Some(range),
                ..bo_pptx::RenderOptions::default()
            };
            bo_pptx::render_with(pres, s, &mut self.fonts, &mut self.images, &opts).ok()
        };
        let one = |i: usize| bo_pptx::ShapeRange {
            start: i,
            end: i + 1,
            backdrop: false,
        };
        let backdrop = bo_pptx::ShapeRange {
            start: 0,
            end: 0,
            backdrop: true,
        };
        let mut out = morph::MorphOut {
            from_backdrop: draw(prev, backdrop)?,
            to_backdrop: draw(slide, backdrop)?,
            pairs: Vec::new(),
            gone: Vec::new(),
            new: Vec::new(),
            gone_text: Vec::new(),
            new_text: Vec::new(),
            option: t.dir.unwrap_or_else(|| "byObject".into()),
        };
        // By word / by character: the shapes' text moves piece by piece ([MS-PPTX] morph@option).
        let by = match out.option.as_str() {
            "byWord" => Some(true),
            "byChar" => Some(false),
            _ => None,
        };
        for &(i, j) in &pairs {
            let from_page = draw(prev, one(a[i].index))?;
            let to_page = draw(slide, one(b[j].index))?;
            let split = by.and_then(|w| {
                Some((
                    w,
                    anim_text::split_text(&from_page)?,
                    anim_text::split_text(&to_page)?,
                ))
            });
            // Plain outlines change shape point by point; the rest (text) moves with the box.
            // A shape that only turns keeps turning as a drawing (its points would cut across).
            let reshaped = a[i].look != b[j].look || (a[i].b.rot - b[j].b.rot).abs() < 0.5;
            let pair = |from_page: bo_render::PageList, to_page: bo_render::PageList| match reshaped
                .then(|| morph_outline::morph_outline(&from_page, &to_page))
                .flatten()
            {
                Some((o, fp, tp)) => morph::MorphPair {
                    from: morph::box5(&a[i].b),
                    to: morph::box5(&b[j].b),
                    from_page: fp,
                    to_page: tp,
                    clip: None,
                    outline: Some(o),
                },
                None => morph::MorphPair {
                    from: morph::box5(&a[i].b),
                    to: morph::box5(&b[j].b),
                    from_page,
                    to_page,
                    clip: None,
                    outline: None,
                },
            };
            let Some((by_word, sa, sb)) = split else {
                out.pairs.push(pair(from_page, to_page));
                continue;
            };
            // The shape without its text morphs as an object; its words / letters on their own.
            out.pairs.push(pair(sa.body.clone(), sb.body.clone()));
            let moved = morph::text_pairs(
                &anim_text::grouped(&sa, by_word),
                &anim_text::grouped(&sb, by_word),
                &mut out.gone_text,
                &mut out.new_text,
            );
            out.pairs.extend(moved);
        }
        let count = |s: usize| pres.slides.get(s).map_or(0, |x| x.data.shapes.len());
        for k in 0..count(prev) {
            if !pairs.iter().any(|p| a[p.0].index == k) {
                out.gone.push(draw(prev, one(k))?);
            }
        }
        for k in 0..count(slide) {
            if !pairs.iter().any(|p| b[p.1].index == k) {
                out.new.push(draw(slide, one(k))?);
            }
        }
        Some(out)
    }

    /// Re-render every slide (after the slide list changed).
    fn rerender_slides(&mut self) -> crate::Result<()> {
        let pres = self.pres.as_ref().ok_or(EngineError::NoDocument)?;
        let in_view = self.slides.in_master_view();
        let mut pages = Vec::with_capacity(pres.slides.len());
        for i in 0..pres.slides.len() {
            pages.push(master::render_page(
                pres,
                (in_view, self.slides.hide_ink),
                i,
                &mut self.fonts,
                &mut self.images,
            )?);
        }
        self.display = Some(bo_render::DisplayList { pages });
        self.refresh_slide_links(None);
        Ok(())
    }

    fn finish_slide_command(&mut self, mut out: Outcome) -> crate::Result<SlideEditResult> {
        if let Some(pres) = self.pres.as_mut() {
            self.slides.fit_sync(pres, &mut out, &mut self.fonts);
        }
        let count = self.slide_count();
        let dirty: Vec<usize> = if out.all {
            self.rerender_slides()?;
            (0..count).collect()
        } else {
            let mut touched = out.touched.clone();
            if out.parts {
                // Parts are edited for an object of the current slide (also when undone / redone:
                // the selection goes back to that slide).
                touched.insert(self.slides.sel.slide);
            }
            let d: Vec<usize> = touched.iter().copied().filter(|&i| i < count).collect();
            for &i in &d {
                self.refresh_slide(i)?;
            }
            d
        };
        let pres = self.pres.as_ref().ok_or(EngineError::NoDocument)?;
        let ed = &self.slides;
        let slide = ed.sel.slide;
        let placed = place_slide(pres, slide);
        let items = selected(&placed, &ed.sel.ids);
        let mut selection = Vec::new();
        let mut format = None;
        let mut text_edit = None;
        let math = math::state(ed, pres, &mut self.fonts);
        if let Some((t, rc)) = ed.text.and_then(|t| Some((t, t.cell?))) {
            if let (Some(p), Some(tbl)) = (find(&placed, t.id), table_of(pres, slide, t.id)) {
                let s = cell_shape(&tbl, rc);
                format = Some(format_state_at(pres, slide, &s, Some((t.start, t.end))));
                let body = s.text.as_ref().map(text::body_text).unwrap_or_default();
                if let Some((g, b)) = cell_geometry(pres, slide, &p.b, &tbl, rc, &mut self.fonts) {
                    let (caret, rects) = rich::selection_shapes(&g, &b, t.start, t.end);
                    let (start, end) = rich::to_utf16(&body, t);
                    text_edit = Some(rich::TextEditOut {
                        id: t.id,
                        start,
                        end,
                        caret,
                        rects,
                        rect: b,
                        lines: rich::text_lines(&g, &body),
                        rev: ed.corrections.rev(),
                        text: body,
                        cell: Some([rc.0, rc.1]),
                    });
                }
            }
        } else if let Some(t) = ed.text {
            if let Some(p) = find(&placed, t.id) {
                if let Some(ShapeNode::Shape(s)) = ops::node_at(pres, slide, &p.path) {
                    format = Some(format_state_at(pres, slide, s, Some((t.start, t.end))));
                    let n = ShapeNode::Shape(s.clone());
                    let b = rich::text_box(pres, slide, p, &n);
                    let body = s.text.as_ref().map(text::body_text).unwrap_or_default();
                    let g = rich::geometry(pres, slide, s, &b, &mut self.fonts);
                    let (caret, rects) = g
                        .as_ref()
                        .map(|g| rich::selection_shapes(g, &b, t.start, t.end))
                        .unwrap_or_default();
                    let lines = g.map(|g| rich::text_lines(&g, &body)).unwrap_or_default();
                    let (start, end) = rich::to_utf16(&body, t);
                    text_edit = Some(rich::TextEditOut {
                        id: t.id,
                        start,
                        end,
                        caret,
                        rects,
                        rect: p.b,
                        lines,
                        rev: ed.corrections.rev(),
                        text: body,
                        cell: None,
                    });
                }
            }
        }
        for p in &items {
            let Some(n) = ops::node_at(pres, slide, &p.path) else {
                continue;
            };
            let nv = n.nv().cloned().unwrap_or_default();
            let (text, editable) = match n {
                ShapeNode::Shape(s) => {
                    if format.is_none() && s.text.is_some() {
                        format = Some(format_state(pres, slide, s));
                    }
                    (s.text.as_ref().map(text::body_text), true)
                }
                _ => (None, false),
            };
            selection.push(ShapeInfo {
                id: nv.id,
                name: nv.name.clone(),
                kind: kind_of(n),
                rect: p.b,
                text,
                placeholder: nv
                    .placeholder
                    .as_ref()
                    .map(|ph| ph.kind.clone().unwrap_or_else(|| "obj".into())),
                lock_aspect: shape_box::aspect_locked(n),
                editable_text: editable,
                equation: has_equation(n, math::target(ed, Some(p.id)).and_then(|t| t.cell)),
                open_line: arrange::is_open_line(n),
            });
        }
        let table_format = table_cmds::table_format(pres, &ed.sel, ed.table);
        if let (None, Some(ts)) = (&format, ed.table.or_else(|| whole_table(pres, &ed.sel))) {
            // Cells without a caret: the first one speaks for them.
            let ts = ts.norm();
            format = table_of(pres, slide, ts.id)
                .map(|t| format_state_at(pres, slide, &cell_shape(&t, (ts.r0, ts.c0)), None));
        }
        let table_state = ed.table.and_then(|ts| {
            let p = find(&placed, ts.id)?;
            match ops::node_at(pres, slide, &p.path)? {
                ShapeNode::Frame(f) => match &f.content {
                    bo_model::slide::GraphicContent::Table(t) => {
                        Some(table::table_out(t, &p.b, ts))
                    }
                    bo_model::slide::GraphicContent::Other(_) => None,
                },
                _ => None,
            }
        });
        let table_grids = table_cmds::table_grids(pres, slide, &placed);
        let mut adjust = Vec::new();
        let mut connector = None;
        let mut sites = Vec::new();
        let mut freeform_state = None;
        if let [one] = items.as_slice() {
            if let Some(n) = ops::node_at(pres, slide, &one.path) {
                adjust = connect::adjust_handles(pres, slide, one, n);
                freeform_state = freeform::freeform_out(pres, slide, one, n);
                if let ShapeNode::Connector(c) = n {
                    if let Some(x) = &c.props.xfrm {
                        let [a, b] = connect::ends(one, x);
                        connector = Some(connect::ConnectorOut {
                            id: one.id,
                            ends: [[a.0, a.1], [b.0, b.1]],
                            attached: [
                                connect::cxn_ref(c, 0).is_some(),
                                connect::cxn_ref(c, 1).is_some(),
                            ],
                        });
                        let mut flat = Vec::new();
                        connect::walk(&placed, &mut |p| flat.push(p));
                        for p in flat.into_iter().filter(|p| p.id != one.id) {
                            if let Some(pn) = ops::node_at(pres, slide, &p.path) {
                                sites.extend(
                                    connect::sites(pres, slide, p, pn)
                                        .into_iter()
                                        .map(|(x, y)| [x, y]),
                                );
                            }
                        }
                    }
                }
            }
        }
        let bounds = match items.as_slice() {
            [] => None,
            [one] => Some(one.b),
            many => Rect::union_all(many.iter().map(|p| p.b.bounds())).map(BoxR::from_rect),
        };
        let upright = matches!(items.as_slice(), [one] if is_upright(pres, slide, one));
        let mut placeholder_prompts = Vec::new();
        let mut placeholder_looks = Vec::new();
        let mut placeholder_ids = Vec::new();
        let mut placeholder_shapes = Vec::new();
        // A handout / notes master page outlines every placeholder, filled or not
        // (reference: the date and page number boxes are dashed too).
        let all_outlined = ed.page.is_some();
        let (placeholders, placeholder_kinds): (Vec<BoxR>, Vec<String>) = placed
            .iter()
            .filter_map(|p| match ops::node_at(pres, slide, &p.path) {
                Some(ShapeNode::Shape(s))
                    if all_outlined
                        || s.text.as_ref().is_none_or(|t| t.text().trim().is_empty()) =>
                {
                    let empty = s.text.as_ref().is_none_or(|t| t.text().trim().is_empty());
                    s.nv.placeholder.as_ref().map(|ph| {
                        placeholder_prompts.push(custom_prompt(pres, slide, ph));
                        placeholder_looks.push(prompts::look(pres, slide, s));
                        placeholder_shapes.push(p.id);
                        placeholder_ids
                            .push(prompts::is_open(pres, slide, &placed, p).then_some(p.id));
                        // A filled one (master page only) gets no prompt: kind "filled".
                        let kind = if empty {
                            ph.kind.clone().unwrap_or_else(|| "obj".to_owned())
                        } else {
                            "filled".to_owned()
                        };
                        (p.b, kind)
                    })
                }
                _ => None,
            })
            .unzip();
        if placeholder_prompts.iter().all(String::is_empty) {
            placeholder_prompts.clear();
        }
        Ok(SlideEditResult {
            info: self.info()?,
            slide,
            handles: bounds
                .as_ref()
                .map(|b| {
                    let mut all = handles(b);
                    if upright {
                        all.retain(|h| h.kind != geom::HandleKind::Rot);
                    }
                    all
                })
                .unwrap_or_default(),
            bounds,
            selection,
            placeholders,
            has_ink: self.slide_has_ink(),
            hide_ink: ed.hide_ink,
            placeholder_kinds,
            placeholder_prompts,
            placeholder_looks,
            placeholder_ids,
            placeholder_shapes,
            dirty,
            slides_changed: out.all,
            modified: ed.is_modified() || self.sec.dirty(),
            can_undo: !ed.undo.is_empty(),
            can_redo: !ed.redo.is_empty(),
            format: format.unwrap_or_default(),
            notes: notes_text(pres, slide),
            layouts: pres
                .layouts
                .iter()
                .enumerate()
                .map(|(i, l)| LayoutInfo {
                    index: i,
                    name: l.data.name.clone().unwrap_or_default(),
                    kind: l.kind.clone(),
                })
                .collect(),
            preview: out.preview,
            hits: out.hits,
            shape_boxes: out.shape_boxes,
            header_footer: out.header_footer,
            comment_list: out.comment_list,
            history: out.history,
            error: out.error,
            collab: None,
            text_edit,
            math,
            structures: None,
            table: table_state,
            table_format,
            view_props: view_props::read(pres),
            can_regroup: arrange::regroupable(pres, &ed.sel, &ed.ungrouped).is_some(),
            table_styles: None,
            table_grids,
            adjust,
            connector,
            sites,
            freeform: freeform_state,
            clip: match self.slide_clip.as_ref().map(|c| &c.kind) {
                Some(clip::ClipKind::Shapes { .. }) => Some("shapes"),
                Some(clip::ClipKind::Slides(_)) => Some("slides"),
                None => None,
            },
            clipboard: None,
            transition: show::transition_out(pres, slide),
            animations: show::animations_out(pres, slide),
            objects: show::objects_out(pres, slide),
            media: media::media_out(pres, slide),
            chart: match items.as_slice() {
                [one] => chart::chart_out(pres, slide, one.id),
                _ => None,
            },
            chart_gallery: out.chart_gallery,
            chart_preview: out.chart_preview,
            chart_source: out.chart_source,
            equation: out.equation,
            warp_previews: out.warp_previews,
            smartart: match items.as_slice() {
                [one] => smartart::smartart_out(pres, slide, one.id),
                _ => None,
            },
            smartart_node: out.smartart_node,
            smartart_previews: out.smartart_previews,
            show: None,
            file: None,
            presenting: Some(present::present_out(pres)),
            comments: comments::comments_out(pres, slide),
            deck_comments: comments::any(pres),
            inspection: None,
            doc_properties: None,
            security: None,
            design: Some(master::design_out(pres, ed)),
            master_view: master::view_out(pres, ed),
            picture: None,
            sections: if ed.in_any_master_view() {
                Vec::new()
            } else {
                sections::sections_view(pres, ed.collapsed.as_ref())
            },
            page_master: page_master::view_out(pres, ed),
            outline: None,
            notes_pages: None,
            ink: None,
            recording: None,
            model3d: match items.as_slice() {
                [one] => model3d::model_out(pres, slide, one.id),
                _ => None,
            },
            model3d_mesh: None,
            action: None,
            zoom: match items.as_slice() {
                [one] => zoom::zoom_out(pres, slide, one.id),
                _ => None,
            },
            design_ideas: None,
            style_gallery: None,
            fonts_used: None,
            shape_format: None,
            paint_palette: None,
            layout_previews: None,
            background_format: None,
            textures: Vec::new(),
            autocorrect: None,
            corrected: None,
        })
    }
}
