//! BlueSheet grid (ADR-0018, plan N6): column letters and row numbers, the cells drawn by the
//! in-process [`SheetEngine`] into one grid image, the selection and the in-cell editor.
//!
//! Colours and sizes were measured black-box on a desktop spreadsheet at 125 % display scale
//! (docs/ui/REPORT-sheet.md): grey #D4D4D4 gridlines, #E6E6E6 headers with #999999 edges,
//! #D2D2D2 headers of the selection with green labels, a two-pixel green frame around the
//! selection straddling the cell's gridlines, and a fill handle at its bottom-right corner.
use crate::{CutEnd, CutLink, CutPlace, Font, Input, Key, Mods, Painter, TextMeasure};
use bo_engine::sheet::SheetCommand;
use bo_engine::SheetEngine;
use bo_model::sheet::{col_to_letters, CellRange, CellRef, MAX_COLS, MAX_ROWS};
use bo_render::{PageList, PathSeg, Rgba};
use bo_sheet::viewport::{PaneKind, Viewport};
use serde_json::{json, Value};

#[path = "sheet_areas.rs"]
mod areas_impl;
#[path = "sheet_pages.rs"]
mod pages_impl;

/// First row, first column, last row, last column.
pub type Bounds = (u32, u32, u32, u32);

/// Keeps the grid image drawn from the engine's display list (a GPU bitmap on Windows).
pub trait GridStore {
    /// Draw `list` (points) at `scale` device pixels per point as the new grid image; the
    /// glyph runs refer to `engine`'s fonts.
    fn update(&mut self, list: &PageList, engine: &SheetEngine, scale: f32) -> Result<(), String>;

    /// The view scrolled by whole device pixels: keep the still-visible part of the last
    /// image by applying moves (old image to new image), then draw list into ands
    /// only (left, top, width, height in device pixels). Stores that cannot move pixels
    /// redraw the whole image.
    fn scroll(
        &mut self,
        list: &PageList,
        engine: &SheetEngine,
        scale: f32,
        moves: &[GridMove],
        bands: &[[u32; 4]],
    ) -> Result<(), String> {
        let _ = (moves, bands);
        self.update(list, engine, scale)
    }

    /// The view scrolled by whole device pixels with nothing frozen along that axis: a store
    /// keeping its image as a ring ([`GridRing`]) turns it by `shift` (the new image at
    /// (x, y) is the old one at (x + dx, y + dy)) and draws only `bands`, without copying the
    /// kept pixels. `Ok(false)`: not supported, [`GridStore::scroll`] is used instead.
    fn turn(
        &mut self,
        list: &PageList,
        engine: &SheetEngine,
        scale: f32,
        shift: [i64; 2],
        bands: &[[u32; 4]],
    ) -> Result<bool, String> {
        let _ = (list, engine, scale, shift, bands);
        Ok(false)
    }

    /// [`GridStore::turn`] with a display list laid out for each newly exposed band only
    /// (round 27: the rest of the viewport is not laid out again). `size` is the whole
    /// image's size in device pixels. `Ok(false)`: not supported (the caller lays out the
    /// whole viewport and uses [`GridStore::turn`]).
    fn turn_bands(
        &mut self,
        engine: &SheetEngine,
        scale: f32,
        shift: [i64; 2],
        bands: &[GridBand],
        size: (u32, u32),
    ) -> Result<bool, String> {
        let _ = (engine, scale, shift, bands, size);
        Ok(false)
    }
}

/// A newly exposed band of the grid image with its own display list.
#[derive(Debug, Clone)]
pub struct GridBand {
    /// The band in image pixels (left, top, width, height).
    pub rect: [u32; 4],
    /// Image pixel of the list's origin (the list covers the band and a small margin).
    pub origin: [u32; 2],
    /// Display list of the band (points, origin at `origin`).
    pub list: PageList,
}

/// A grid image kept as a ring: image pixel (x, y) is stored at ((x + px) mod w,
/// (y + py) mod h), so scrolling only changes the phase (px, py) and draws the newly
/// exposed band, and showing the image takes up to four pieces.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GridRing {
    phase: [u32; 2],
    size: [u32; 2],
}

impl GridRing {
    /// A ring of `width` × `height` pixels at phase zero (a freshly drawn image).
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            phase: [0, 0],
            size: [width, height],
        }
    }

    /// Where image pixel (0, 0) is stored.
    pub fn phase(&self) -> [u32; 2] {
        self.phase
    }

    /// Scroll: the new image at (x, y) is the old one at (x + dx, y + dy).
    pub fn turn(&mut self, shift: [i64; 2]) {
        for (i, d) in shift.iter().enumerate() {
            if self.size[i] > 0 {
                let n = i64::from(self.size[i]);
                self.phase[i] = (i64::from(self.phase[i]) + d).rem_euclid(n) as u32;
            }
        }
    }

    /// The pieces of image rectangle `r` (left, top, width, height): each is the image
    /// rectangle and the top-left corner where the ring stores it.
    pub fn split(&self, r: [u32; 4]) -> Vec<([u32; 4], [u32; 2])> {
        let axis = |a: u32, len: u32, p: u32, n: u32| -> Vec<(u32, u32, u32)> {
            let a = a.min(n);
            let len = len.min(n - a);
            if len == 0 {
                return Vec::new();
            }
            let s = (a + p) % n;
            let first = len.min(n - s);
            let mut v = vec![(a, first, s)];
            if first < len {
                v.push((a + first, len - first, 0));
            }
            v
        };
        let xs = axis(r[0], r[2], self.phase[0], self.size[0]);
        let ys = axis(r[1], r[3], self.phase[1], self.size[1]);
        let mut out = Vec::with_capacity(4);
        for &(ly, lh, py) in &ys {
            for &(lx, lw, px) in &xs {
                out.push(([lx, ly, lw, lh], [px, py]));
            }
        }
        out
    }

    /// The pieces of the whole image (to show it).
    pub fn pieces(&self) -> Vec<([u32; 4], [u32; 2])> {
        self.split([0, 0, self.size[0], self.size[1]])
    }
}

/// Scroll position, extent and visible size of both axes (vertical first).
type BarFigures = [(f64, f64, f64); 2];

/// What the cached scroll bar figures were computed for.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BarKey {
    scroll: (f64, f64),
    frame: [f32; 4],
    sheet: usize,
    zoom: f32,
    scale: f32,
    content_gen: u64,
}

/// A rectangle of the previous grid image kept at a new place when scrolling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridMove {
    /// Left, top, width, height in the previous image (device pixels).
    pub src: [u32; 4],
    /// Top-left corner in the new image.
    pub dst: [u32; 2],
}

/// Gridlines.
pub const GRID_LINE: Rgba = Rgba(0xd4, 0xd4, 0xd4, 255);
/// Header background.
const HDR_BG: Rgba = Rgba(0xe6, 0xe6, 0xe6, 255);
/// Header background of selected rows / columns.
const HDR_SEL_BG: Rgba = Rgba(0xd2, 0xd2, 0xd2, 255);
/// Lines between column headers, row headers, and next to a selected header.
const HDR_COL_LINE: Rgba = Rgba(0xc9, 0xc9, 0xc9, 255);
const HDR_ROW_LINE: Rgba = Rgba(0xd0, 0xd0, 0xd0, 255);
const HDR_SEL_LINE: Rgba = Rgba(0xb6, 0xb6, 0xb6, 255);
/// Edge between the headers and the cells.
const HDR_EDGE: Rgba = Rgba(0x99, 0x99, 0x99, 255);
/// Header labels.
const HDR_TEXT: Rgba = Rgba(0x00, 0x00, 0x00, 255);
/// Selection frame, labels of selected headers.
pub const SEL_GREEN: Rgba = Rgba(0x21, 0x73, 0x46, 255);
/// Tint over the selected cells other than the active one (white #FFFFFF shows as #C6C6C6,
/// gridlines #A5A5A5, as measured); a one-pixel ring inside the frame stays untinted.
const SEL_TINT: Rgba = Rgba(0x00, 0x00, 0x00, 57);
/// Select-all triangle in the corner.
const CORNER_MARK: Rgba = Rgba(0xb4, 0xb4, 0xb4, 255);
/// Line under frozen rows / right of frozen columns.
const FREEZE_LINE: Rgba = Rgba(0x9b, 0x9b, 0x9b, 255);

/// Formatting of the active cell, as the ribbon shows it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CellFormat {
    /// Font family.
    pub font: String,
    /// Font size in points.
    pub size: f64,
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// Underlined.
    pub underline: bool,
    /// Struck through.
    pub strike: bool,
    /// Font colour `RRGGBB` (empty: automatic).
    pub color: String,
    /// Horizontal alignment (empty: general).
    pub h_align: String,
    /// Vertical alignment (empty: bottom).
    pub v_align: String,
    /// Wrap text.
    pub wrap: bool,
    /// Number format code.
    pub num_fmt: String,
}

/// The in-cell editor.
#[derive(Debug, Clone, PartialEq)]
struct Editor {
    text: String,
    /// Caret as a byte offset into `text`.
    caret: usize,
    /// Entered by typing over the cell ("Enter" mode: arrows commit and move); `false` after
    /// F2 or a double click ("Edit" mode: arrows move the caret).
    typed: bool,
    /// Width of the text before the caret, in device pixels.
    caret_x: f32,
    /// Width of the whole text.
    text_w: f32,
    /// Text being composed by an input method.
    preedit: String,
    /// The reference inserted by pointing at cells (byte range in `text`).
    point: Option<std::ops::Range<usize>>,
    /// Cells of the pointed reference: anchor and moving end (arrow keys move the end).
    point_cells: Option<((u32, u32), (u32, u32))>,
    /// Pieces of a formula's text, references in their frame colour (`None`: the cell's
    /// colour): x offset from the text start, byte range of `text`, colour.
    runs: Vec<(f32, std::ops::Range<usize>, Option<Rgba>)>,
    /// AutoComplete: the text from this byte offset is the suggested rest of an entry of the
    /// column (shown selected; typing replaces it, Backspace removes it, Enter keeps it).
    auto: Option<usize>,
    /// The entry suggested (its letter case is kept when the suggestion is accepted).
    auto_entry: String,
    /// Width of the text before the suggestion.
    auto_x: f32,
}

/// Placed column or row: index, first pixel (window), pixel of its closing gridline.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Span {
    index: u32,
    start: f32,
    line: f32,
}

/// What a pointer drag does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    Cells,
    Cols,
    Rows,
    /// Resizing column / row `index` from the edge at window pixel `origin`.
    ColEdge(u32, f32),
    RowEdge(u32, f32),
    /// Dragging the fill handle of the selection (its bounds when the drag began).
    Fill(u32, u32, u32, u32),
    /// Moving the selection by its border (grabbed at a cell): the cells go where the grey
    /// frame (`fill_to`) is on release, as the reference's drag-and-drop.
    Move(u32, u32),
    /// Pointing at cells for a formula being typed: the cell the drag began on.
    Point(u32, u32),
    /// Dragging a page break in Page Break Preview: (print area, rows, its position).
    Break(usize, bool, u32),
}

/// Colours of the reference frames drawn around the cells a formula refers to while it is
/// edited, in the order the references appear (measured on the reference spreadsheet, which
/// repeats its seven colours; the reference text in the cell editor takes the same colour).
pub const REF_COLORS: [Rgba; 7] = [
    Rgba(0x32, 0x6a, 0xc7, 255),
    Rgba(0xc0, 0x35, 0x3e, 255),
    Rgba(0x81, 0x57, 0xb7, 255),
    Rgba(0x00, 0x7c, 0x20, 255),
    Rgba(0xb0, 0x3e, 0x84, 255),
    Rgba(0xb6, 0x49, 0x00, 255),
    Rgba(0x26, 0x73, 0x92, 255),
];

/// Opacity of the tint inside a reference frame (10 % of its colour over white, measured).
const REF_TINT_ALPHA: u8 = 26;

/// A reference of a formula: byte range in the text and cell bounds (first row, first column,
/// last row, last column).
pub type FormulaRef = (std::ops::Range<usize>, (u32, u32, u32, u32));

/// A1 references in a formula (`=A1+SUM(B2:C3)`): byte range and cell bounds
/// (first row, first column, last row, last column), outside string literals.
pub fn formula_refs(text: &str) -> Vec<FormulaRef> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    if b.first() != Some(&b'=') {
        return out;
    }
    // One cell reference at `i`: ($)letters($)digits → (end, row, col).
    let cell = |mut i: usize| -> Option<(usize, u32, u32)> {
        if b.get(i) == Some(&b'$') {
            i += 1;
        }
        let ls = i;
        while i < b.len() && b[i].is_ascii_alphabetic() {
            i += 1;
        }
        if i == ls || i - ls > 3 {
            return None;
        }
        let letters = &text[ls..i];
        if b.get(i) == Some(&b'$') {
            i += 1;
        }
        let ds = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == ds || i - ds > 7 {
            return None;
        }
        let row: u32 = text[ds..i].parse().ok()?;
        let col = letters.bytes().try_fold(0_u32, |a, c| {
            Some(a * 26 + u32::from(c.to_ascii_uppercase() - b'A') + 1)
        })?;
        ((1..=MAX_ROWS).contains(&row) && (1..=MAX_COLS).contains(&col)).then_some((
            i,
            row - 1,
            col - 1,
        ))
    };
    let mut i = 1;
    let mut quoted = false;
    while i < b.len() {
        let c = b[i];
        if c == b'"' {
            quoted = !quoted;
            i += 1;
            continue;
        }
        let starts = !quoted
            && (c == b'$' || c.is_ascii_alphabetic())
            && !b[i - 1].is_ascii_alphanumeric()
            && !matches!(b[i - 1], b'_' | b'.' | b'!' | b'\'' | b'$');
        if starts {
            if let Some((end, r, col)) = cell(i) {
                // A name or function continues with letters, digits, `(` or `_`.
                let next = b.get(end).copied();
                if !next.is_some_and(|n| n.is_ascii_alphanumeric() || n == b'(' || n == b'_') {
                    let (mut stop, mut bounds) = (end, (r, col, r, col));
                    if next == Some(b':') {
                        if let Some((e2, r2, c2)) = cell(end + 1) {
                            stop = e2;
                            bounds = (r.min(r2), col.min(c2), r.max(r2), col.max(c2));
                        }
                    }
                    out.push((i..stop, bounds));
                    i = stop;
                    continue;
                }
            }
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'.') {
                i += 1;
            }
            continue;
        }
        i += 1;
    }
    out
}

/// Statistics of the selection for the status bar.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Stats {
    /// Sum of the numbers.
    pub sum: f64,
    /// Non-empty cells.
    pub count: u64,
    /// Numbers.
    pub numbers: u64,
    /// Average of the numbers.
    pub average: Option<f64>,
    /// Smallest number.
    pub min: Option<f64>,
    /// Largest number.
    pub max: Option<f64>,
}

/// The grid of one workbook window.
pub struct SheetView {
    engine: SheetEngine,
    /// A drawing (chart) is selected: the cell selection is not drawn.
    object_selected: bool,
    sheet: usize,
    /// Window rectangle of the grid with its headers.
    frame: [f32; 4],
    scale: f32,
    zoom: f32,
    /// Scroll of the main pane from the first unfrozen row / column, in points.
    scroll: (f64, f64),
    anchor: (u32, u32),
    extent: (u32, u32),
    active: (u32, u32),
    /// The other selected ranges (Ctrl + press), the oldest first.
    areas: Vec<Bounds>,
    /// Their frames on screen.
    area_rects: Vec<[f32; 4]>,
    edit: Option<Editor>,
    grid_dirty: bool,
    /// The grid image must be drawn whole (cells, size or scale changed), not only scrolled.
    full_redraw: bool,
    /// Scrolling lays out only the exposed rows (set_band_lists).
    band_lists: bool,
    /// Scroll bar figures of both axes and what they were computed for: the sheet's content
    /// size scans every cell, so it is only redone after edits, not per scroll step.
    bar_cache: Option<(BarKey, BarFigures)>,
    /// The sheet's content size (points) for (sheet, content generation): scanning every
    /// cell is the costly part of the scroll bars, and scrolling does not change it.
    content_cache: Option<((usize, u64), (f64, f64))>,
    /// Rows below are not fitted to their text yet.
    content_more: bool,
    /// Counts edits that may change the content size or row / column geometry.
    content_gen: u64,
    /// Scroll of the last drawn grid image.
    drawn: Option<(f64, f64)>,
    drag: Option<Drag>,
    /// Last pointer place of the drag: repeated by the timer while it is past an edge.
    drag_at: Option<(f32, f32)>,
    cols: Vec<Span>,
    rows: Vec<Span>,
    /// Frozen boundary lines (window pixels) when panes are frozen.
    freeze: (Option<f32>, Option<f32>),
    /// Last placed (grid) pixel position in each direction: cells beyond are not shown.
    content_end: (f32, f32),
    /// Selection and active cell rectangles (outer frame: left, top, right, bottom pixels of
    /// the gridlines around them), when visible.
    sel_rect: Option<[f32; 4]>,
    active_rect: Option<[f32; 4]>,
    /// Header font (the workbook's default font).
    header_font: (String, f64),
    format: CellFormat,
    details: (String, String),
    stats: Stats,
    modified: bool,
    /// Copied range (dashed frame) while the clipboard holds it.
    copied: Option<(usize, CellRange)>,
    /// The other copied ranges.
    copied_areas: Vec<CellRange>,
    /// The engine's copied cells are those of another window or program.
    foreign: bool,
    /// The way to the other windows for cut cells.
    cut_link: Option<Box<dyn CutLink>>,
    /// Name of the cells cut here.
    cut_name: Option<String>,
    /// Name of the cells cut in another window that are the engine's copied ones.
    foreign_cut: Option<String>,
    /// What became of the ones pasted last.
    cut_end: Option<CutEnd>,
    /// What the own copy put on the clipboard for other windows.
    own_cells: Option<u64>,
    /// The last copy failed: the clipboard still has the text of the one before.
    copy_failed: bool,
    /// Text clipboard form of the last copy (recognises our own data when pasting).
    clip_text: String,
    error: Option<String>,
    /// Measured header label widths at `label_size` pixels.
    label_widths: std::collections::HashMap<String, f32>,
    label_size: f32,
    /// View settings: gridlines, row / column headings.
    show_grid: bool,
    /// Formulas are shown in their cells instead of their results (Formulas tab).
    show_formulas: bool,
    show_headings: bool,
    /// Cells the fill handle drag would fill (bounds), while dragging.
    fill_to: Option<(u32, u32, u32, u32)>,
    /// Where Enter moves the active cell (the reference's "After pressing Enter, move
    /// selection", down by default); `None` stays.
    enter_move: Option<(i64, i64)>,
    /// R1C1 reference style (File › Options › Formulas): numbered column headers, R1C1
    /// addresses in the name box and formulas shown / typed in R1C1 notation.
    r1c1: bool,
    /// Column the last run of Tab presses started on: Enter goes back to it on the next row
    /// (as the reference).
    tab_start: Option<u32>,
    /// Ctrl held when the mouse button is released (set by the host).
    mouse_ctrl: bool,
    /// The marked cells leave the selection when the button is released.
    taking: bool,
    /// Page layout view (pages instead of the grid), when shown.
    layout: Option<pages_impl::PageLayoutView>,
    /// Page Break Preview: print areas and breaks, when shown.
    breaks: Option<Vec<pages_impl::BreakArea>>,
    /// "Page {n}" (Page Break Preview) and "Add header" (page layout view) in the UI language.
    page_labels: (String, String),
    /// What is said when a command does not work with several ranges.
    refused: String,
}

fn rgba_hex(s: &str) -> Option<Rgba> {
    let v = |i: usize| u8::from_str_radix(s.get(i..i + 2)?, 16).ok();
    (s.len() == 6).then_some(())?;
    Some(Rgba(v(0)?, v(2)?, v(4)?, 255))
}

fn prev_char(s: &str, i: usize) -> usize {
    s[..i].char_indices().next_back().map_or(0, |(j, _)| j)
}

fn next_char(s: &str, i: usize) -> usize {
    s[i..].chars().next().map_or(i, |c| i + c.len_utf8())
}

fn fingerprint(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

impl SheetView {
    /// A view of `engine`'s workbook (one must be open), first sheet, cell A1 selected.
    pub fn new(engine: SheetEngine) -> Self {
        let header_font = engine
            .workbook()
            .and_then(|w| w.styles.fonts.first())
            .map_or(("Calibri".to_owned(), 11.0), |f| {
                (
                    f.name.clone().unwrap_or_else(|| "Calibri".into()),
                    f.size.unwrap_or(11.0),
                )
            });
        let mut v = Self {
            engine,
            object_selected: false,
            sheet: 0,
            frame: [0.0, 0.0, 800.0, 600.0],
            scale: 1.0,
            zoom: 1.0,
            scroll: (0.0, 0.0),
            anchor: (0, 0),
            extent: (0, 0),
            areas: Vec::new(),
            area_rects: Vec::new(),
            active: (0, 0),
            edit: None,
            grid_dirty: true,
            full_redraw: true,
            band_lists: true,
            bar_cache: None,
            content_cache: None,
            content_more: false,
            content_gen: 0,
            drawn: None,
            drag: None,
            drag_at: None,
            cols: Vec::new(),
            rows: Vec::new(),
            freeze: (None, None),
            content_end: (0.0, 0.0),
            sel_rect: None,
            active_rect: None,
            header_font,
            format: CellFormat::default(),
            details: (String::new(), String::new()),
            stats: Stats::default(),
            modified: false,
            copied: None,
            copied_areas: Vec::new(),
            foreign: false,
            cut_link: None,
            cut_name: None,
            foreign_cut: None,
            cut_end: None,
            own_cells: None,
            copy_failed: false,
            clip_text: String::new(),
            error: None,
            label_widths: std::collections::HashMap::new(),
            label_size: 0.0,
            show_grid: true,
            show_formulas: false,
            show_headings: true,
            fill_to: None,
            enter_move: Some((1, 0)),
            r1c1: false,
            tab_start: None,
            mouse_ctrl: false,
            taking: false,
            layout: None,
            breaks: None,
            page_labels: ("Page {n}".into(), "Add header".into()),
            refused: String::new(),
        };
        // Start on the sheet the workbook was saved on, at its first unfrozen cell.
        let active = v
            .engine
            .workbook()
            .and_then(|w| {
                w.sheets
                    .iter()
                    .position(|s| s.views.first().is_some_and(|v| v.tab_selected))
            })
            .unwrap_or(0);
        v.sheet = active;
        v.refresh();
        v
    }

    /// The engine (saving, statistics).
    pub fn engine(&self) -> &SheetEngine {
        &self.engine
    }

    /// The engine, for commands of the window.
    pub fn engine_mut(&mut self) -> &mut SheetEngine {
        &mut self.engine
    }

    /// Current sheet index.
    pub fn sheet(&self) -> usize {
        self.sheet
    }

    /// Unsaved changes.
    pub fn modified(&self) -> bool {
        self.modified
    }

    /// The workbook was saved.
    pub fn mark_saved(&mut self) {
        self.modified = false;
    }

    /// Zoom factor (1.0 = 100 %).
    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// Formatting of the active cell.
    pub fn format(&self) -> &CellFormat {
        &self.format
    }

    /// Statistics of the selection.
    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// Last error of an edit (shown by the window), taken.
    pub fn take_error(&mut self) -> Option<String> {
        let e = self.error.take()?;
        Some(self.in_words(e))
    }

    /// Whether a cell is being edited.
    pub fn editing(&self) -> bool {
        self.edit.is_some()
    }

    /// Address of the active cell, or the size of the selection while dragging (name box).
    pub fn name_box(&self) -> String {
        if self.drag == Some(Drag::Cells) && self.anchor != self.extent {
            let (r0, c0, r1, c1) = self.range_bounds();
            return format!("{}R x {}C", r1 - r0 + 1, c1 - c0 + 1);
        }
        self.details.0.clone()
    }

    /// Formula bar text: the editor's text while editing, else the active cell's input.
    pub fn formula_text(&self) -> &str {
        self.edit.as_ref().map_or(&self.details.1, |e| &e.text)
    }

    /// Caret byte offset in the formula bar text while editing.
    pub fn formula_caret(&self) -> Option<usize> {
        self.edit.as_ref().map(|e| e.caret)
    }

    /// Device pixels per point of the grid.
    fn k(&self) -> f32 {
        self.zoom * self.scale * 4.0 / 3.0
    }

    /// Height of the column header band (24 px at 125 %, as measured).
    fn hdr_h(&self) -> f32 {
        if !self.show_headings {
            return 0.0;
        }
        (19.2 * self.scale * self.zoom).round()
    }

    /// Width of the row header band: room for the largest row number shown (34 px at
    /// 125 % for up to two digits, as measured), its last pixel being the edge line.
    fn hdr_w(&self) -> f32 {
        if !self.show_headings {
            return 0.0;
        }
        let last = self.rows.last().map_or(1, |r| r.index + 1);
        let digits = last.to_string().len().max(2) as f32;
        ((digits * 7.0 + 13.0) * self.scale * self.zoom).round()
    }

    /// Window x / y of the grid image's top-left corner.
    fn grid_origin(&self) -> (f32, f32) {
        let side = if self.rtl() { 0.0 } else { self.hdr_w() };
        (self.frame[0] + side, self.frame[1] + self.hdr_h())
    }

    /// Window x where the cells end on the right: the row headers of a right-to-left sheet
    /// stand there.
    fn grid_right(&self) -> f32 {
        let side = if self.rtl() { self.hdr_w() } else { 0.0 };
        self.frame[0] + self.frame[2] - side
    }

    /// Whether the shown sheet runs from right to left (§18.3.1.87 sheetView/@rightToLeft).
    pub(crate) fn rtl(&self) -> bool {
        let wb = self.engine.workbook();
        wb.and_then(|wb| wb.sheets.get(self.sheet))
            .is_some_and(bo_sheet::viewport::right_to_left)
    }

    /// Whether a window x is over the band of the row headers.
    fn in_row_headers(&self, x: f32) -> bool {
        if self.rtl() {
            x >= self.grid_right()
        } else {
            x < self.grid_origin().0
        }
    }

    /// A window point brought onto the cells.
    fn on_cells(&self, x: f32, y: f32) -> (f32, f32) {
        let (gx, gy) = self.grid_origin();
        let x = if self.rtl() {
            x.min(self.grid_right() - 1.0)
        } else {
            x
        };
        (x.max(gx), y.max(gy))
    }

    /// The outer pixels of the gridlines left and right of the columns `c0` to `c1`; the edge
    /// of the grid for a side out of sight.
    pub(super) fn x_span(&self, c0: u32, c1: u32) -> (f32, f32) {
        let at = |c: u32| self.cols.iter().find(|s| s.index == c);
        let (l, r) = if self.rtl() { (c1, c0) } else { (c0, c1) };
        (
            at(l).map_or(self.grid_origin().0 - 1.0, |s| s.start - 1.0),
            at(r).map_or(self.grid_right(), |s| s.line),
        )
    }

    /// [`Self::x_span`] for the rows `r0` to `r1`: top and bottom.
    fn y_span(&self, r0: u32, r1: u32) -> (f32, f32) {
        let at = |r: u32| self.rows.iter().find(|s| s.index == r);
        (
            at(r0).map_or(self.grid_origin().1 - 1.0, |s| s.start - 1.0),
            at(r1).map_or(self.frame[1] + self.frame[3], |s| s.line),
        )
    }

    /// Whether a window x is on a button `size` pixels wide at the end of a cell's text line:
    /// its right side, the left one on a right-to-left sheet.
    pub(crate) fn at_cell_end(&self, x: f32, cell: [f32; 4], size: f32) -> bool {
        if self.rtl() {
            x <= cell[0] + size + 2.0
        } else {
            x >= cell[2] - size - 2.0
        }
    }

    /// Place the grid in the window (x, y, width, height in device pixels).
    pub fn set_frame(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let f = [x.round(), y.round(), w.round().max(1.0), h.round().max(1.0)];
        if f != self.frame {
            self.frame = f;
            self.redraw_all();
            self.refresh();
        }
    }

    /// Display scale (device pixels per logical pixel).
    pub fn set_scale(&mut self, scale: f32) {
        if scale > 0.0 && scale != self.scale {
            self.scale = scale;
            // The pages' row heights follow the screen scale.
            self.reload_breaks();
            self.reload_layout();
            self.redraw_all();
            self.refresh();
        }
    }

    /// Set the zoom (0.1–4.0); `true` when it changed.
    pub fn set_zoom(&mut self, zoom: f32) -> bool {
        let z = zoom.clamp(0.1, 4.0);
        if (z - self.zoom).abs() < 1e-4 {
            return false;
        }
        self.zoom = z;
        self.redraw_all();
        self.refresh();
        true
    }

    /// Viewport of the grid image, in points (no headers: the window draws them).
    pub(crate) fn viewport(&self) -> Viewport {
        let k = f64::from(self.k());
        let (gx, gy) = self.grid_origin();
        let w = f64::from((self.grid_right() - gx).max(1.0));
        let h = f64::from((self.frame[1] + self.frame[3] - gy).max(1.0));
        Viewport {
            scroll_x: self.scroll.0,
            scroll_y: self.scroll.1,
            width: w / k,
            height: h / k,
            header_width: 0.0,
            header_height: 0.0,
        }
    }

    /// Lay out the visible headers, selection rectangles and the active cell's details.
    fn refresh(&mut self) {
        self.refresh_with(true);
    }

    /// [`Self::refresh`]; scrolling (`details` false) keeps the active cell's details, whose
    /// reading costs more than the layout (1.3 ms of a 1.5 ms wheel notch on a 10 000-row
    /// sheet, round 27).
    fn refresh_with(&mut self, details: bool) {
        // Row heights in whole pixels at this scale, as the reference shows them.
        self.engine.set_display_scale(Some(f64::from(self.k())));
        self.sync_print_scale();
        let vp = self.viewport();
        let (gx, gy) = self.grid_origin();
        let k = self.k();
        let sheet = self.sheet;
        let range = self.range();
        let (ar, ac) = self.active;
        // Pixel of the gridline the engine draws for a boundary at screen point `pt`: it
        // centres a 0.75 pt line just before the boundary, snapped to whole pixels. "Before" is
        // to the right on a right-to-left sheet.
        let snap = |c: f32| -> f32 {
            let w = (0.75 * k).round().max(1.0);
            if w % 2.0 == 1.0 {
                (c - 0.5).round()
            } else {
                (c - w / 2.0).round()
            }
        };
        let line_px = |pt: f64| snap((pt as f32 - 0.375) * k);
        let rtl = self.rtl();
        let col_px = |pt: f64| {
            if rtl {
                snap((pt as f32 + 0.375) * k)
            } else {
                line_px(pt)
            }
        };
        let Ok((layout, geom)) = self.engine.view_layout(sheet, &vp) else {
            return;
        };
        let mut cols = Vec::new();
        let mut rows = Vec::new();
        for kind in [PaneKind::Left, PaneKind::Main] {
            if let Some(p) = layout.panes.iter().find(|p| p.kind == kind) {
                for c in p.cols.clone() {
                    if geom.col_width(c) <= 0.0 {
                        continue;
                    }
                    let a = p.to_screen_x(geom.col_x(c));
                    let b = p.to_screen_x(geom.col_x(c + 1));
                    if a.min(b) >= p.screen.x + p.screen.w || a.max(b) <= p.screen.x {
                        continue;
                    }
                    cols.push(Span {
                        index: c,
                        start: gx + col_px(a.min(b)) + 1.0,
                        line: gx + col_px(a.max(b)),
                    });
                }
            }
        }
        for kind in [PaneKind::Top, PaneKind::Main] {
            if let Some(p) = layout.panes.iter().find(|p| p.kind == kind) {
                for r in p.rows.clone() {
                    if geom.row_height(r) <= 0.0 {
                        continue;
                    }
                    let a = p.to_screen_y(geom.row_y(r));
                    let b = p.to_screen_y(geom.row_y(r + 1));
                    if a >= p.screen.y + p.screen.h {
                        continue;
                    }
                    rows.push(Span {
                        index: r,
                        start: gy + line_px(a) + 1.0,
                        line: gy + line_px(b),
                    });
                }
            }
        }
        let freeze = (
            (layout.frozen_cols > 0).then(|| {
                let at = geom.col_x(layout.frozen_cols);
                gx + col_px(if rtl { vp.width - at } else { at })
            }),
            (layout.frozen_rows > 0).then(|| gy + line_px(geom.row_y(layout.frozen_rows))),
        );
        // Outer frame of a range on screen: the pixels of the gridlines around it.
        let rect_of = |r: CellRange| -> Option<[f32; 4]> {
            let a = layout.cell_screen_rect(geom, r.first.row, r.first.col)?;
            let b = layout.cell_screen_rect(geom, r.last.row, r.last.col)?;
            let (x0, y0) = (a.x.min(b.x), a.y.min(b.y));
            let (x1, y1) = ((a.x + a.w).max(b.x + b.w), (a.y + a.h).max(b.y + b.h));
            Some([
                gx + col_px(x0),
                gy + line_px(y0),
                gx + col_px(x1),
                gy + line_px(y1),
            ])
        };
        let single = |r: u32, c: u32| {
            let at = CellRef::new(r, c);
            geom.merge_at(at).unwrap_or(CellRange::single(at))
        };
        // Whole rows / columns reach far off-screen; drawing clips them.
        let sel = rect_of(range);
        let act = rect_of(single(ar, ac));
        let areas = (self.areas.iter())
            .filter_map(|&a| rect_of(areas_impl::cells_of(a)))
            .collect();
        self.cols = cols;
        self.rows = rows;
        self.freeze = freeze;
        self.content_end = (
            self.cols
                .last()
                .map_or(gx, |c| if rtl { c.start - 1.0 } else { c.line }),
            self.rows.last().map_or(gy, |r| r.line),
        );
        self.sel_rect = sel;
        self.area_rects = areas;
        self.active_rect = act;
        if details {
            self.load_details();
        }
    }

    fn load_details(&mut self) {
        let (r, c) = self.active;
        let d = self.engine.cell(self.sheet, r, c).ok();
        self.details = d.map_or_else(
            || (CellRef::new(r, c).to_string(), String::new()),
            |d| (d.address, d.input),
        );
        if self.r1c1 {
            self.details.0 = format!("R{}C{}", r + 1, c + 1);
            self.details.1 = convert_refs(&self.details.1, (r, c), true);
        }
        let st = self
            .engine
            .exec(SheetCommand::FormatState {
                sheet: self.sheet,
                row: r,
                col: c,
            })
            .unwrap_or(Value::Null);
        let s = |k: &str| st.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        let b = |k: &str| st.get(k).and_then(Value::as_bool).unwrap_or(false);
        self.format = CellFormat {
            font: s("fontName"),
            size: st.get("fontSize").and_then(Value::as_f64).unwrap_or(11.0),
            bold: b("bold"),
            italic: b("italic"),
            underline: !matches!(s("underline").as_str(), "" | "none"),
            strike: b("strike"),
            color: s("fontColor"),
            h_align: s("hAlign"),
            v_align: s("vAlign"),
            wrap: b("wrap"),
            num_fmt: s("numFmt"),
        };
        if self.format.font.is_empty() {
            self.format.font.clone_from(&self.header_font.0);
        }
        self.stats = self.compute_stats();
    }

    fn compute_stats(&mut self) -> Stats {
        let all = self.all_ranges();
        if let [(r0, c0, r1, c1)] = all[..] {
            if r0 == r1 && c0 == c1 {
                return Stats::default();
            }
        }
        // Only the used part of whole rows / columns is visited.
        let (lr, lc) = self
            .engine
            .workbook()
            .and_then(|w| w.sheets.get(self.sheet))
            .map_or((0, 0), |ws| {
                (
                    ws.cells.keys().next_back().map_or(0, |k| k.0),
                    ws.cells.keys().map(|k| k.1).max().unwrap_or(0),
                )
            });
        let ranges: Vec<Value> = all
            .into_iter()
            .map(|(r0, c0, r1, c1)| (r0, c0, r1.min(lr), c1.min(lc)))
            .filter(|(r0, c0, r1, c1)| r0 <= r1 && c0 <= c1)
            .map(|(r0, c0, r1, c1)| json!({ "r0": r0, "c0": c0, "r1": r1, "c1": c1 }))
            .collect();
        if ranges.is_empty() {
            return Stats::default();
        }
        let v = self
            .engine
            .exec(
                serde_json::from_value(json!({
                    "cmd": "rangeStats", "sheet": self.sheet,
                    "ranges": ranges,
                }))
                .unwrap_or(SheetCommand::Presets),
            )
            .unwrap_or(Value::Null);
        Stats {
            sum: v.get("sum").and_then(Value::as_f64).unwrap_or(0.0),
            count: v.get("count").and_then(Value::as_u64).unwrap_or(0),
            numbers: v.get("numbers").and_then(Value::as_u64).unwrap_or(0),
            average: v.get("average").and_then(Value::as_f64),
            min: v.get("min").and_then(Value::as_f64),
            max: v.get("max").and_then(Value::as_f64),
        }
    }

    /// The selected range (any corner order normalised).
    fn range(&self) -> CellRange {
        let (r0, c0, r1, c1) = self.range_bounds();
        CellRange::new(CellRef::new(r0, c0), CellRef::new(r1, c1))
    }

    /// First row, first column, last row, last column of the selection.
    pub fn range_bounds(&self) -> (u32, u32, u32, u32) {
        let (a, e) = (self.anchor, self.extent);
        (a.0.min(e.0), a.1.min(e.1), a.0.max(e.0), a.1.max(e.1))
    }

    /// The selection as an engine range.
    pub fn rng(&self) -> Value {
        let (r0, c0, r1, c1) = self.range_bounds();
        json!({ "r0": r0, "c0": c0, "r1": r1, "c1": c1 })
    }

    /// Run a sheet command given as JSON (`sheet` is filled in); `true` when it ran.
    pub fn run(&mut self, mut cmd: Value) -> bool {
        if let Some(o) = cmd.as_object_mut() {
            o.entry("sheet").or_insert(json!(self.sheet));
        }
        let cmd = match self.on_ranges(cmd) {
            Ok(cmd) => cmd,
            Err(e) => {
                self.error = Some(e);
                return false;
            }
        };
        self.run_as_is(cmd)
    }

    /// [`Self::run`] for what the command names, whatever is selected.
    pub(crate) fn run_as_is(&mut self, cmd: Value) -> bool {
        let parsed: Result<SheetCommand, _> = serde_json::from_value(cmd);
        match parsed {
            Ok(c) => self.exec(c),
            Err(e) => {
                self.error = Some(e.to_string());
                false
            }
        }
    }

    /// Run any engine command given as JSON (`sheet` filled in when absent) and return its
    /// result; nothing is marked as changed (queries, plans).
    pub fn query(&mut self, mut cmd: Value) -> Option<Value> {
        if let Some(o) = cmd.as_object_mut() {
            o.entry("sheet").or_insert(json!(self.sheet));
        }
        match self.engine.exec_json(&cmd.to_string()) {
            Ok(out) => serde_json::from_str(&out).ok().or(Some(Value::Null)),
            Err(e) => {
                self.error = Some(e.to_string());
                None
            }
        }
    }

    /// Open the cell editor on the active cell with `text` (caret at the end), in Enter
    /// mode (AutoSum, Insert Function).
    pub fn edit_with(&mut self, text: &str, m: &dyn TextMeasure) {
        self.begin_edit(text.to_owned(), true, m);
    }

    /// The cells with content in the selected ranges, for clearing: `(row, col, "")`.
    fn filled_cells(&self) -> Vec<(u32, u32, String)> {
        let sheets = self.engine.workbook().map(|w| &w.sheets);
        let Some(ws) = sheets.and_then(|s| s.get(self.sheet)) else {
            return Vec::new();
        };
        let last = ws.cells.keys().next_back().map_or(0, |k| k.0);
        let mut cells = std::collections::BTreeSet::new();
        for (r0, c0, r1, c1) in self.all_ranges() {
            for row in r0..=r1.min(last) {
                cells.extend(ws.cells.range((row, c0)..=(row, c1)).map(|(&at, _)| at));
            }
        }
        cells
            .into_iter()
            .map(|(r, c)| (r, c, String::new()))
            .collect()
    }

    /// Clear the selection's contents and / or formats as one undo step.
    pub fn clear(&mut self, contents: bool, formats: bool) -> bool {
        let mut cmds = Vec::new();
        if formats {
            cmds.push(json!({ "cmd": "clearFormats", "sheet": self.sheet, "range": self.rng() }));
        }
        if contents {
            let cells = self.filled_cells();
            if !cells.is_empty() {
                cmds.push(json!({ "cmd": "setInputs", "sheet": self.sheet, "cells": cells }));
            }
        }
        if cmds.is_empty() {
            return false;
        }
        self.run(json!({ "cmd": "batch", "cmds": cmds }))
    }

    /// Active cell (row, column).
    pub fn active(&self) -> (u32, u32) {
        self.active
    }

    /// First row and column shown in the main pane (frozen rows / columns included).
    pub fn top_left(&self) -> (u32, u32) {
        (
            self.rows.first().map_or(0, |r| r.index),
            self.cols.first().map_or(0, |c| c.index),
        )
    }

    /// Size of the selection in points (zoom to selection).
    pub fn selection_size_pt(&mut self) -> Option<(f64, f64)> {
        let vp = self.viewport();
        let (r0, c0, r1, c1) = self.range_bounds();
        let (_, geom) = self.engine.view_layout(self.sheet, &vp).ok()?;
        let w = geom.col_x(c1.min(MAX_COLS - 1) + 1) - geom.col_x(c0);
        let h = geom.row_y(r1.min(MAX_ROWS - 1) + 1) - geom.row_y(r0);
        Some((w, h))
    }

    /// Size of the grid area in points at 100 % zoom.
    pub fn view_size_pt(&self) -> (f64, f64) {
        let vp = self.viewport();
        let z = f64::from(self.zoom);
        (vp.width * z, vp.height * z)
    }

    /// Scroll so that cell (`r`, `c`) is the first one shown in the main pane.
    pub fn scroll_to_cell(&mut self, r: u32, c: u32) {
        let vp = self.viewport();
        let Ok((layout, geom)) = self.engine.view_layout(self.sheet, &vp) else {
            return;
        };
        let (fr, fc) = (layout.frozen_rows, layout.frozen_cols);
        let s = (
            (geom.col_x(c.max(fc)) - geom.col_x(fc)).max(0.0),
            (geom.row_y(r.max(fr)) - geom.row_y(fr)).max(0.0),
        );
        if s != self.scroll {
            self.scroll = s;
            self.grid_dirty = true;
        }
        self.refresh();
    }

    /// Lay out again after the engine changed outside a command (recalculation).
    pub fn reload(&mut self) {
        self.redraw_all();
        self.refresh();
    }

    /// Show formulas in their cells instead of their results (Formulas tab).
    pub fn set_show_formulas(&mut self, on: bool) {
        if self.show_formulas != on {
            self.show_formulas = on;
            self.redraw_all();
        }
    }

    /// Formulas shown in cells.
    pub fn show_formulas(&self) -> bool {
        self.show_formulas
    }

    /// Window rectangle of cell (`r`, `c`) when its row and column are on screen.
    pub(crate) fn cell_rect(&self, r: u32, c: u32) -> Option<[f32; 4]> {
        let row = self.rows.iter().find(|s| s.index == r)?;
        let col = self.cols.iter().find(|s| s.index == c)?;
        Some([
            col.start,
            row.start,
            col.line - col.start,
            row.line - row.start,
        ])
    }

    /// The cell under window point (x, y) when it is over the cells.
    pub(crate) fn cell_under(&self, x: f32, y: f32) -> Option<(u32, u32)> {
        let (gx, gy) = self.grid_origin();
        let [fx, fy, fw, fh] = self.frame;
        if self.page_layout() {
            return self.layout_cell_under(x, y);
        }
        (x >= gx && y >= gy && x < fx + fw && y < fy + fh && !self.in_row_headers(x))
            .then(|| self.cell_at(x, y))
    }

    /// The grid's rectangle in the window (cells and headers).
    pub(crate) fn grid_frame(&self) -> [f32; 4] {
        self.frame
    }

    /// Show or hide the gridlines (view setting).
    pub fn set_gridlines(&mut self, on: bool) {
        if self.show_grid != on {
            self.show_grid = on;
            self.redraw_all();
        }
    }

    /// A drawing (chart) is selected instead of cells: the cell selection is not drawn.
    pub fn set_object_selected(&mut self, on: bool) {
        self.object_selected = on;
    }

    /// Gridlines shown.
    pub fn gridlines(&self) -> bool {
        self.show_grid
    }

    /// Show or hide the row and column headings (view setting).
    pub fn set_headings(&mut self, on: bool) {
        if self.show_headings != on {
            self.show_headings = on;
            self.redraw_all();
            self.refresh();
        }
    }

    /// Row and column headings shown.
    pub fn headings(&self) -> bool {
        self.show_headings
    }

    /// Run a typed sheet command; `true` when it ran (the grid is redrawn).
    pub fn exec(&mut self, cmd: SheetCommand) -> bool {
        match self.engine.exec(cmd) {
            Ok(_) => {
                self.changed();
                true
            }
            Err(e) => {
                self.error = Some(e.to_string());
                false
            }
        }
    }

    /// The workbook changed: redraw the grid and reload the active cell.
    pub fn changed(&mut self) {
        self.modified = true;
        self.reload_breaks();
        self.reload_layout();
        self.redraw_all();
        self.refresh();
    }

    /// Undo the last edit.
    pub fn undo(&mut self) -> bool {
        self.edit = None;
        let done = self.engine.undo().unwrap_or(false);
        if done {
            self.changed();
        }
        done
    }

    /// Redo the last undone edit.
    pub fn redo(&mut self) -> bool {
        let done = self.engine.redo().unwrap_or(false);
        if done {
            self.changed();
        }
        done
    }

    /// Show sheet `index`.
    pub fn set_sheet(&mut self, index: usize) -> bool {
        let n = self.engine.workbook().map_or(0, |w| w.sheets.len());
        if index >= n || index == self.sheet {
            return false;
        }
        self.commit();
        self.sheet = index;
        self.scroll = (0.0, 0.0);
        self.areas.clear();
        self.anchor = (0, 0);
        self.extent = (0, 0);
        self.active = (0, 0);
        if let Some(pl) = self.layout.as_mut() {
            pl.scroll = (0.0, 0.0);
        }
        self.reload_breaks();
        self.reload_layout();
        self.redraw_all();
        self.refresh();
        true
    }

    /// Show sheet `index` even when it is the current index (after a sheet was deleted
    /// or hidden).
    pub fn set_sheet_index(&mut self, index: usize) {
        if index == self.sheet {
            self.sheet = usize::MAX;
        }
        if !self.set_sheet(index) {
            self.sheet = index.min(
                self.engine
                    .workbook()
                    .map_or(0, |w| w.sheets.len().saturating_sub(1)),
            );
            self.redraw_all();
            self.refresh();
        }
    }

    /// Sheet names, in tab order (hidden sheets as `None`).
    pub fn sheet_names(&self) -> Vec<Option<String>> {
        self.engine.workbook().map_or_else(Vec::new, |w| {
            w.sheets
                .iter()
                .map(|s| {
                    matches!(s.state, bo_model::sheet::SheetState::Visible).then(|| s.name.clone())
                })
                .collect()
        })
    }

    /// Add a sheet after the others and show it.
    pub fn add_sheet(&mut self) -> bool {
        match self.engine.add_sheet(None) {
            Ok(i) => {
                self.modified = true;
                self.set_sheet(i);
                true
            }
            Err(e) => {
                self.error = Some(e.to_string());
                false
            }
        }
    }

    /// Select a range with `active` as the active cell and bring it into view.
    pub fn select(&mut self, anchor: (u32, u32), extent: (u32, u32), active: (u32, u32)) {
        self.areas.clear();
        self.reach(anchor, extent, active);
    }

    /// [`Self::select`] for the active range only: the others stay (Shift + arrows).
    fn reach(&mut self, anchor: (u32, u32), extent: (u32, u32), active: (u32, u32)) {
        let clamp = |(r, c): (u32, u32)| (r.min(MAX_ROWS - 1), c.min(MAX_COLS - 1));
        self.anchor = clamp(anchor);
        self.extent = clamp(extent);
        self.active = clamp(active);
        // Any other move ends a run of Tab presses.
        self.tab_start = None;
        self.reveal(self.extent);
        self.refresh();
    }

    /// Scroll so that cell (`r`, `c`) is in the main pane (whole rows / columns, as the
    /// reference does).
    fn reveal(&mut self, (r, c): (u32, u32)) {
        let vp = self.viewport();
        let Ok((layout, geom)) = self.engine.view_layout(self.sheet, &vp) else {
            return;
        };
        let (fr, fc) = (layout.frozen_rows, layout.frozen_cols);
        let Some(main) = layout.panes.iter().find(|p| p.kind == PaneKind::Main) else {
            return;
        };
        let (base_x, base_y) = (geom.col_x(fc), geom.row_y(fr));
        let (mut sx, mut sy) = self.scroll;
        if r >= fr {
            let top = geom.row_y(r) - base_y;
            let bottom = geom.row_y(r + 1) - base_y;
            if top < sy {
                sy = top;
            } else if bottom > sy + main.screen.h {
                // The first row whose top lets the cell's bottom fit.
                let want = bottom - main.screen.h;
                let i = geom.rows.index_at(want + base_y);
                let at = geom.row_y(i) - base_y;
                sy = if at < want {
                    geom.row_y(i + 1) - base_y
                } else {
                    at
                };
            }
        }
        if c >= fc {
            let left = geom.col_x(c) - base_x;
            let right = geom.col_x(c + 1) - base_x;
            if left < sx {
                sx = left;
            } else if right > sx + main.screen.w {
                let want = right - main.screen.w;
                let i = geom.cols.index_at(want + base_x);
                let at = geom.col_x(i) - base_x;
                sx = if at < want {
                    geom.col_x(i + 1) - base_x
                } else {
                    at
                };
                sx = sx.min(left);
            }
        }
        if (sx, sy) != self.scroll {
            self.scroll = (sx.max(0.0), sy.max(0.0));
            self.grid_dirty = true;
        }
    }

    /// Scroll by whole rows (positive: down).
    pub fn scroll_rows(&mut self, rows: i64) -> bool {
        self.scroll_by(rows, 0)
    }

    /// Scroll by whole columns (positive: right).
    pub fn scroll_cols(&mut self, cols: i64) -> bool {
        self.scroll_by(0, if self.rtl() { -cols } else { cols })
    }

    fn scroll_by(&mut self, rows: i64, cols: i64) -> bool {
        let vp = self.viewport();
        let Ok((layout, geom)) = self.engine.view_layout(self.sheet, &vp) else {
            return false;
        };
        let (fr, fc) = (layout.frozen_rows, layout.frozen_cols);
        let (base_x, base_y) = (geom.col_x(fc), geom.row_y(fr));
        let step = |axis: &bo_sheet::geometry::Axis, base: f64, at: f64, n: i64, first: u32| {
            let mut i = i64::from(axis.index_at(at + base).max(first));
            let mut left = n;
            while left != 0 {
                i = (i + left.signum()).clamp(i64::from(first), i64::from(axis.count()) - 1);
                if axis.size(i as u32) > 0.0 || i == i64::from(first) {
                    left -= left.signum();
                }
                if i == i64::from(first) && left < 0 {
                    break;
                }
            }
            axis.offset(i as u32) - base
        };
        let sy = if rows == 0 {
            self.scroll.1
        } else {
            step(&geom.rows, base_y, self.scroll.1, rows, fr)
        };
        let sx = if cols == 0 {
            self.scroll.0
        } else {
            step(&geom.cols, base_x, self.scroll.0, cols, fc)
        };
        let s = (sx.max(0.0), sy.max(0.0));
        if s == self.scroll {
            return false;
        }
        self.scroll = s;
        self.grid_dirty = true;
        self.refresh_with(false);
        true
    }

    /// Scroll position, scrollable extent and visible size of the main pane, in points
    /// (`vertical` or horizontal), for scroll bars.
    pub fn scroll_info(&mut self, vertical: bool) -> (f64, f64, f64) {
        if self.layout.is_some() {
            return self.layout_scroll_info(vertical);
        }
        let key = BarKey {
            scroll: self.scroll,
            frame: self.frame,
            sheet: self.sheet,
            zoom: self.zoom,
            scale: self.scale,
            content_gen: self.content_gen,
        };
        if let Some((k, v)) = &self.bar_cache {
            if *k == key {
                return v[usize::from(!vertical)];
            }
        }
        let mut both = [self.scroll_info_now(true), self.scroll_info_now(false)];
        if self.rtl() {
            // Column A stands on the right: the bar starts there.
            let (pos, content, view) = both[1];
            both[1].0 = (content - view - pos).max(0.0);
        }
        self.bar_cache = Some((key, both));
        both[usize::from(!vertical)]
    }

    /// Fits some more rows below the window to their text while nothing else is to do; `true`
    /// when the scroll bar has to be drawn again.
    pub(crate) fn fit_idle(&mut self) -> bool {
        if !self.content_more {
            return false;
        }
        self.content_cache = None;
        self.bar_cache = None;
        true
    }

    fn scroll_info_now(&mut self, vertical: bool) -> (f64, f64, f64) {
        let vp = self.viewport();
        let key = (self.sheet, self.content_gen);
        let (content_w, content_h) = match self.content_cache {
            Some((k, v)) if k == key => v,
            _ => {
                let step = self.engine.content_step(self.sheet);
                let (w, h, more) = step.unwrap_or((0.0, 0.0, false));
                self.content_more = more;
                self.content_cache = Some((key, (w, h)));
                (w, h)
            }
        };
        let Ok((layout, geom)) = self.engine.view_layout(self.sheet, &vp) else {
            return (0.0, 1.0, 1.0);
        };
        let main = layout.panes.iter().find(|p| p.kind == PaneKind::Main);
        let (fr, fc) = (layout.frozen_rows, layout.frozen_cols);
        if vertical {
            let view = main.map_or(1.0, |p| p.screen.h);
            let content = (content_h - geom.row_y(fr)).max(self.scroll.1 + view);
            (self.scroll.1, content, view)
        } else {
            let view = main.map_or(1.0, |p| p.screen.w);
            let content = (content_w - geom.col_x(fc)).max(self.scroll.0 + view);
            (self.scroll.0, content, view)
        }
    }

    /// Scroll the main pane to `pos` points (snapped to a row / column start).
    pub fn scroll_to(&mut self, vertical: bool, pos: f64) -> bool {
        if self.layout.is_some() {
            return self.layout_scroll_to(vertical, pos);
        }
        let pos = if !vertical && self.rtl() {
            let (_, content, view) = self.scroll_info(false);
            content - view - pos
        } else {
            pos
        };
        let vp = self.viewport();
        let Ok((layout, geom)) = self.engine.view_layout(self.sheet, &vp) else {
            return false;
        };
        let (fr, fc) = (layout.frozen_rows, layout.frozen_cols);
        let mut s = self.scroll;
        if vertical {
            let base = geom.row_y(fr);
            let i = geom.rows.index_at(pos.max(0.0) + base).max(fr);
            s.1 = geom.row_y(i) - base;
        } else {
            let base = geom.col_x(fc);
            let i = geom.cols.index_at(pos.max(0.0) + base).max(fc);
            s.0 = geom.col_x(i) - base;
        }
        if s == self.scroll {
            return false;
        }
        self.scroll = s;
        self.grid_dirty = true;
        self.refresh_with(false);
        true
    }

    // ------------------------------------------------------------------ editing

    fn begin_edit(&mut self, text: String, typed: bool, m: &dyn TextMeasure) {
        let caret = text.len();
        self.edit = Some(Editor {
            text,
            caret,
            typed,
            caret_x: 0.0,
            text_w: 0.0,
            preedit: String::new(),
            point: None,
            point_cells: None,
            runs: Vec::new(),
            auto: None,
            auto_entry: String::new(),
            auto_x: 0.0,
        });
        self.measure_edit(m);
    }

    /// The first digit typed over a cell with a percent format brings the sign, the caret
    /// stays before it; a sign typed there takes the place of that one.
    fn percent_entry(&mut self, typed: &str, m: &dyn TextMeasure) {
        let (row, col) = self.active();
        let Some(e) = self.edit.as_mut().filter(|e| e.typed) else {
            return;
        };
        if typed == "%" && e.text.get(e.caret..) == Some("%") {
            e.text.pop();
        } else {
            let digits = e.text.strip_prefix(['-', '+']).unwrap_or(&e.text);
            let first = digits.len() == 1 && digits.as_bytes()[0].is_ascii_digit();
            if !first || e.caret != e.text.len() || !self.engine.is_percent(self.sheet, row, col) {
                return;
            }
            e.text.push('%');
        }
        self.measure_edit(m);
    }

    /// Whether a click on a cell now inserts its reference in the formula being typed (the
    /// caret follows an operator, a parenthesis or a separator, or a pointed reference).
    fn pointing(&self) -> bool {
        let Some(e) = self.edit.as_ref() else {
            return false;
        };
        if !e.text.starts_with('=') || !e.preedit.is_empty() {
            return false;
        }
        if e.point.as_ref().is_some_and(|p| p.end == e.caret) {
            return true;
        }
        e.text[..e.caret]
            .trim_end()
            .chars()
            .next_back()
            .is_some_and(|c| "=+-*/^&(,;:<>".contains(c))
    }

    /// Put the reference of cells `a`..`b` at the caret (replacing the pointed one).
    fn point_ref(&mut self, a: (u32, u32), b: (u32, u32), m: &dyn TextMeasure) {
        let r = if a == b {
            CellRef::new(a.0, a.1).to_string()
        } else {
            let (r0, c0, r1, c1) = (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1));
            format!("{}:{}", CellRef::new(r0, c0), CellRef::new(r1, c1))
        };
        if let Some(e) = self.edit.as_mut() {
            let at = match e.point.take() {
                Some(p) if p.end == e.caret => {
                    e.text.replace_range(p.clone(), "");
                    p.start
                }
                _ => e.caret,
            };
            e.text.insert_str(at, &r);
            e.caret = at + r.len();
            e.point = Some(at..e.caret);
            e.point_cells = Some((a, b));
        }
        self.measure_edit(m);
    }

    /// Arrow key `k` while typing a formula where a reference may go ("Point" mode): the
    /// first arrow points at the cell next to the active one, later arrows move the pointed
    /// cell, Shift extends it to a range (as the reference spreadsheet does).
    fn point_key(&mut self, k: Key, mods: Mods, m: &dyn TextMeasure) -> bool {
        let (dr, dc) = match k {
            Key::Up => (-1, 0),
            Key::Down => (1, 0),
            Key::Left => (0, -self.right()),
            _ => (0, self.right()),
        };
        let Some(e) = self.edit.as_ref() else {
            return false;
        };
        let (anchor, end) = match (&e.point, e.point_cells) {
            (Some(p), Some(cells)) if p.end == e.caret => cells,
            _ => (self.active, self.active),
        };
        let step =
            |v: u32, d: i64, max: u32| (i64::from(v) + d).clamp(0, i64::from(max) - 1) as u32;
        let next = (step(end.0, dr, MAX_ROWS), step(end.1, dc, MAX_COLS));
        let next = self.skip_hidden(next.0, next.1, dr, dc);
        let anchor = if mods.shift { anchor } else { next };
        self.point_ref(anchor, next, m);
        self.reveal(next);
        true
    }

    /// Mode of the cell editor for the status bar: `"point"` (a reference was just pointed
    /// at), `"enter"` (typing over a cell) or `"edit"` (F2 / double click); `None` when not
    /// editing.
    pub fn edit_mode(&self) -> Option<&'static str> {
        let e = self.edit.as_ref()?;
        Some(if e.point.as_ref().is_some_and(|p| p.end == e.caret) {
            "point"
        } else if e.typed {
            "enter"
        } else {
            "edit"
        })
    }

    /// Reference frames of the formula being edited: colour and window rectangle (the
    /// outer pixels of the gridlines around the cells), for references on screen.
    fn ref_frames(&self) -> Vec<(Rgba, [f32; 4])> {
        let Some(e) = self.edit.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (n, (_, (r0, c0, r1, c1))) in formula_refs(&e.text).into_iter().enumerate() {
            let color = REF_COLORS[n % REF_COLORS.len()];
            let visible = |spans: &[Span], lo: u32, hi: u32| {
                spans.iter().any(|s| s.index >= lo && s.index <= hi)
            };
            if !visible(&self.cols, c0, c1) || !visible(&self.rows, r0, r1) {
                continue;
            }
            let ((l, r), (t, b)) = (self.x_span(c0, c1), self.y_span(r0, r1));
            out.push((color, [l, t, r, b]));
        }
        out
    }

    /// Start editing the active cell with its content, caret at the end (F2).
    pub fn edit_cell(&mut self, m: &dyn TextMeasure) {
        let t = self.editable_text().to_owned();
        self.begin_edit(t, false, m);
    }

    /// Text the editor starts with: an array formula is shown in braces and edited without
    /// them (Ctrl+Shift+Enter puts them back).
    fn editable_text(&self) -> &str {
        let t = self.details.1.as_str();
        t.strip_prefix("{=")
            .and_then(|_| t.get(1..t.len() - 1))
            .filter(|_| t.ends_with('}'))
            .unwrap_or(t)
    }

    fn edit_font(&self) -> Font<'_> {
        Font {
            family: &self.format.font,
            size: (self.format.size as f32 * self.k()).max(1.0),
            weight: if self.format.bold { 700 } else { 400 },
            italic: self.format.italic,
            underline: false,
        }
    }

    fn measure_edit(&mut self, m: &dyn TextMeasure) {
        let family = self.format.font.clone();
        let font = Font {
            family: &family,
            ..self.edit_font()
        };
        if let Some(e) = self.edit.as_ref() {
            let shown = format!("{}{}{}", &e.text[..e.caret], e.preedit, &e.text[e.caret..]);
            let before = format!("{}{}", &e.text[..e.caret], e.preedit);
            let caret_x = m.measure_font(&before, &font).0;
            let text_w = m.measure_font(&shown, &font).0;
            // A formula's references in their frame colours (not while composing).
            let mut runs = Vec::new();
            if e.preedit.is_empty() {
                let mut at = 0;
                for (n, (range, _)) in formula_refs(&e.text).into_iter().enumerate() {
                    if range.start > at {
                        let x = m.measure_font(&e.text[..at], &font).0;
                        runs.push((x, at..range.start, None));
                    }
                    let x = m.measure_font(&e.text[..range.start], &font).0;
                    at = range.end;
                    runs.push((x, range, Some(REF_COLORS[n % REF_COLORS.len()])));
                }
                if !runs.is_empty() && at < e.text.len() {
                    let x = m.measure_font(&e.text[..at], &font).0;
                    runs.push((x, at..e.text.len(), None));
                }
            }
            let auto_x = e
                .auto
                .and_then(|a| e.text.get(..a))
                .map_or(0.0, |s| m.measure_font(s, &font).0);
            if let Some(e) = self.edit.as_mut() {
                e.caret_x = caret_x;
                e.text_w = text_w;
                e.runs = runs;
                e.auto_x = auto_x;
            }
        }
    }

    /// AutoComplete as the reference: when the typed text (not a formula or a number) starts
    /// exactly one longer text entry of the column's block of data, the rest of that entry is
    /// suggested after the caret.
    fn autocomplete(&mut self, m: &dyn TextMeasure) {
        let Some(e) = self.edit.as_ref() else { return };
        if !e.typed
            || e.caret != e.text.len()
            || e.text.is_empty()
            || e.text.starts_with('=')
            || e.text.contains('\n')
            || e.text.trim().parse::<f64>().is_ok()
        {
            return;
        }
        let typed = e.text.to_lowercase();
        let (row, col) = self.active;
        let Some(ws) = self
            .engine
            .workbook()
            .and_then(|w| w.sheets.get(self.sheet))
        else {
            return;
        };
        let text_at = |r: u32| -> Option<String> {
            let c = ws.cell(r, col)?;
            match &c.value {
                bo_model::sheet::CellValue::Text(s) => Some(s.clone()),
                bo_model::sheet::CellValue::Empty => None,
                other => Some(other.as_text().unwrap_or_default()),
            }
        };
        // The column's contiguous entries above and below the active cell.
        let mut entries = Vec::new();
        let mut r = row;
        while r > 0 {
            r -= 1;
            match text_at(r) {
                Some(t) => entries.push(t),
                None => break,
            }
        }
        let mut r = row + 1;
        while let Some(t) = text_at(r) {
            entries.push(t);
            r += 1;
            if entries.len() > 10_000 {
                break;
            }
        }
        let mut found: Option<String> = None;
        for t in entries {
            let low = t.to_lowercase();
            if low.len() > typed.len() && low.starts_with(&typed) {
                match &found {
                    Some(f) if f.to_lowercase() != low => return,
                    Some(_) => {}
                    None => found = Some(t),
                }
            }
        }
        let Some(full) = found else { return };
        // The typed text, then the rest of the entry (accepted in the entry's letter case).
        let Some(rest) = full
            .char_indices()
            .nth(e.text.chars().count())
            .map(|(i, _)| full[i..].to_owned())
        else {
            return;
        };
        if let Some(e) = self.edit.as_mut() {
            let a = e.text.len();
            e.text.push_str(&rest);
            e.auto = Some(a);
            e.auto_entry = full;
            e.caret = a;
        }
        self.measure_edit(m);
    }

    /// Commit the editor's text to the active cell; `true` when something was written.
    pub fn commit(&mut self) -> bool {
        let Some(mut e) = self.edit.take() else {
            return false;
        };
        // An accepted AutoComplete suggestion enters the entry as the column has it.
        if e.auto.is_some() && !e.auto_entry.is_empty() {
            e.text = std::mem::take(&mut e.auto_entry);
        }
        let (r, c) = self.active;
        if e.text == self.editable_text() && !e.typed {
            return false;
        }
        if self.r1c1 {
            e.text = convert_refs(&e.text, (r, c), false);
        }
        let entered = if e.typed {
            self.engine.set_input(self.sheet, r, c, &e.text)
        } else {
            self.engine.edit_input(self.sheet, r, c, &e.text)
        };
        match entered {
            Ok(()) => {
                self.changed();
                true
            }
            Err(err) => {
                self.error = Some(err.to_string());
                self.refresh();
                false
            }
        }
    }

    /// [`Self::commit`] before saving or closing: `false` only when the cell refused the text.
    pub fn commit_entry(&mut self) -> bool {
        let typed = self.edit.clone();
        self.error = None;
        let entered = self.commit() || self.error.is_none();
        if !entered {
            // The text stays to be corrected.
            self.edit = typed;
        }
        entered
    }

    /// Enters the editor's formula once for the selected cells (an array formula).
    fn commit_array(&mut self) {
        let Some(mut e) = self.edit.take() else {
            return;
        };
        if self.r1c1 {
            e.text = convert_refs(&e.text, self.active, false);
        }
        let (r0, c0, r1, c1) = self.range_bounds();
        self.run(json!({
            "cmd": "setArrayFormula", "formula": e.text,
            "range": { "r0": r0, "c0": c0, "r1": r1, "c1": c1 },
        }));
    }

    /// Drop the editor's text.
    pub fn cancel_edit(&mut self) -> bool {
        self.edit.take().is_some()
    }

    /// Insert text in the editor (the formula bar types here too).
    pub fn edit_insert(&mut self, s: &str, m: &dyn TextMeasure) {
        if let Some(e) = self.edit.as_mut() {
            e.text.insert_str(e.caret, s);
            e.caret += s.len();
            e.point = None;
        }
        self.measure_edit(m);
    }

    /// Clear the contents (not formats) of the selection, as one undo step.
    pub fn clear_contents(&mut self) -> bool {
        let cells = self.filled_cells();
        if cells.is_empty() {
            return false;
        }
        match self.engine.set_inputs(self.sheet, &cells) {
            Ok(()) => {
                self.changed();
                true
            }
            Err(e) => {
                self.error = Some(e.to_string());
                false
            }
        }
    }

    /// Copy (or cut) the selection: engine clipboard plus the text form for other
    /// applications (tab-separated displayed values), returned; empty when it failed.
    pub fn copy(&mut self, cut: bool) -> String {
        let sheet = self.sheet;
        let mut cmd = json!({ "cmd": "copy", "sheet": sheet, "range": self.rng(), "cut": cut });
        let areas: Vec<Value> = (self.all_ranges()[1..].iter())
            .map(|(r0, c0, r1, c1)| json!({ "r0": r0, "c0": c0, "r1": r1, "c1": c1 }))
            .collect();
        if !areas.is_empty() {
            cmd["areas"] = Value::Array(areas);
        }
        let copied = match self.engine.exec_json(&cmd.to_string()) {
            Ok(out) => serde_json::from_str::<Value>(&out).unwrap_or_default(),
            Err(e) => {
                // `error` says why; the next paste brings nothing instead of the copy before.
                self.error = Some(e.to_string());
                self.forget_copy();
                return String::new();
            }
        };
        self.copy_failed = false;
        self.foreign = false;
        self.foreign_cut = None;
        self.cut_name = (self.cut_link.as_ref().filter(|_| cut)).map(|l| l.name());
        self.copied = Some((sheet, self.range()));
        self.copied_areas = (self.all_ranges()[1..].iter())
            .map(|&a| areas_impl::cells_of(a))
            .collect();
        let mut out = copied["text"].as_str().unwrap_or_default().to_owned();
        out.push_str("\r\n");
        // Copying is not a change of the workbook; cutting is.
        if cut {
            self.modified = true;
        }
        self.clip_text.clone_from(&out);
        out
    }

    /// Nothing is copied any more: the next paste of the own text brings nothing.
    pub(crate) fn forget_copy(&mut self) {
        self.copied = None;
        self.copy_failed = true;
        self.foreign = false;
        self.foreign_cut = None;
        self.cut_name = None;
        self.clip_text.clear();
        self.redraw_all();
    }

    /// Copies or cuts the charts `charts` of the sheet: the form for other windows and the text;
    /// `None` when it failed, and nothing is copied then.
    pub(crate) fn copy_charts(
        &mut self,
        charts: &[usize],
        cut: bool,
        name: &str,
    ) -> Option<(String, String)> {
        let sheet = self.sheet;
        let cmd = json!({ "cmd": "copyShapes", "sheet": sheet, "charts": charts, "cut": cut,
            "name": name });
        self.forget_copy();
        let out: Value = match self.engine.exec_json(&cmd.to_string()) {
            Ok(out) => serde_json::from_str(&out).ok()?,
            Err(e) => {
                self.error = Some(e.to_string());
                return None;
            }
        };
        let of = |k: &str| out[k].as_str().unwrap_or_default().to_owned();
        let data = of("data");
        self.own_cells = Some(fingerprint(&data));
        if cut {
            self.changed();
        }
        Some((data, of("text")))
    }

    /// Whether `form` holds copied objects, not cells.
    pub(crate) fn is_objects(form: &str) -> bool {
        form.starts_with("{\"shapes\"")
    }

    /// Pastes copied objects: at the active cell, or `beside` where they were. The places of the
    /// charts among them in the list of the sheet; `None`: nothing was pasted.
    pub(crate) fn paste_objects(&mut self, form: &str, beside: bool) -> Option<Vec<usize>> {
        let foreign = self.own_cells != Some(fingerprint(form));
        let mut cmd = json!({ "cmd": "pasteShapes", "data": form, "foreign": foreign });
        if !beside {
            cmd["at"] = json!([self.active.0, self.active.1]);
        }
        let out = self.query(cmd).filter(|o| !o.is_null())?;
        self.changed();
        let charts = out["charts"].as_array().cloned().unwrap_or_default();
        let index = |v: &Value| v.as_u64().and_then(|v| usize::try_from(v).ok());
        Some(charts.iter().filter_map(index).collect())
    }

    /// The cells just copied for other windows and as a table, and whether they are all there.
    pub fn copied_forms(&mut self, name: &str) -> (String, String, bool) {
        let cmd = json!({ "cmd": "clipData", "name": name, "cut": self.cut_name });
        let out = (self.engine.exec_json(&cmd.to_string()).ok())
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .unwrap_or_default();
        let of = |k: &str| out[k].as_str().unwrap_or_default().to_owned();
        let data = of("data");
        self.own_cells = Some(fingerprint(&data));
        (data, of("html"), out["left"] != true)
    }

    /// The way to the other windows, for cells cut here and pasted there.
    pub fn set_cut_link(&mut self, link: Box<dyn CutLink>) {
        self.cut_link = Some(link);
    }

    /// Whether the cells cut as `name` are still marked here to be moved.
    pub fn cut_held(&self, name: &str) -> bool {
        self.edit.is_none() && self.copied.is_some() && self.cut_name.as_deref() == Some(name)
    }

    /// The cells cut as `name` are in another workbook: whether they left this one.
    pub fn cut_taken(&mut self, name: &str, place: &CutPlace) -> bool {
        if !self.cut_held(name) {
            return false;
        }
        let CutPlace { book, to, row, col } = place;
        let cmd = json!({ "cmd": "cutTaken", "book": book, "to": to, "row": row, "col": col });
        let out = self.engine.exec_json(&cmd.to_string());
        let left = out
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .is_some_and(|v| v["removed"] == true);
        self.cut_name = None;
        self.copied = None;
        if left {
            self.changed();
        } else {
            self.redraw_all();
        }
        left
    }

    /// What became of the cells another window cut, once after their paste.
    pub fn take_cut_end(&mut self) -> Option<CutEnd> {
        self.cut_end.take()
    }

    /// Pastes the cells another window cut, then has them leave it.
    fn paste_cut(&mut self, name: &str, book: &str) -> bool {
        let (r, c) = self.active;
        let cmd = json!({ "cmd": "paste", "row": r, "col": c, "range": self.rng() });
        let Some(out) = self.query(cmd).filter(|o| !o.is_null()) else {
            return false;
        };
        self.changed();
        let at = |k: &str, or: u32| {
            (out["range"][k].as_u64())
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(or)
        };
        let place = CutPlace {
            book: book.to_owned(),
            to: (self.engine.workbook())
                .and_then(|w| w.sheets.get(self.sheet))
                .map(|s| s.name.clone())
                .unwrap_or_default(),
            row: at("r0", r),
            col: at("c0", c),
        };
        let left = (self.cut_link.as_ref()).is_some_and(|l| l.taken(name, &place));
        self.cut_end = Some(if left { CutEnd::Moved } else { CutEnd::Kept });
        // They move once.
        self.foreign_cut = None;
        self.foreign = false;
        self.clip_text.clear();
        true
    }

    /// Takes the cells of another window or program as the copied ones, the best form that can
    /// be read; not when the clipboard still has the own copy (its text is pasted when the
    /// moving border is gone).
    pub fn take_forms(
        &mut self,
        cells: Option<&str>,
        xml: Option<&[u8]>,
        html: Option<&str>,
        text: Option<&str>,
    ) {
        let same = |a: &str, b: &str| a.replace("\r\n", "\n") == b.replace("\r\n", "\n");
        let ours = match cells {
            Some(c) => self.own_cells == Some(fingerprint(c)),
            None => !self.foreign && text.is_none_or(|t| same(t, &self.clip_text)),
        };
        if ours {
            return;
        }
        let xml = xml.map(String::from_utf8_lossy);
        let forms = [
            cells.map(|t| ("data", t)),
            xml.as_deref().map(|t| ("xml", t)),
            html.map(|t| ("html", t)),
        ];
        for (form, content) in forms.into_iter().flatten() {
            let mut cmd = json!({ "cmd": "takeClip", form: content });
            let mut take = || {
                let out = self.engine.exec_json(&cmd.to_string()).ok()?;
                let out: Value = serde_json::from_str(&out).ok()?;
                let cut = out["cut"].as_str().map(str::to_owned);
                (out["taken"] == true).then_some(cut)
            };
            if let Some(mut cut) = take() {
                self.cut_end = None;
                if let Some(name) = &cut {
                    if !self.cut_link.as_ref().is_some_and(|l| l.held(name)) {
                        cmd["copy"] = json!(true);
                        let out = self.engine.exec_json(&cmd.to_string());
                        if out.is_err() {
                            continue;
                        }
                        cut = None;
                        self.cut_end = Some(CutEnd::Copied);
                    }
                }
                self.foreign_cut = cut;
                self.cut_name = None;
                self.foreign = true;
                self.copied = None;
                self.copy_failed = false;
                self.clip_text = text.unwrap_or_default().to_owned();
                return;
            }
        }
    }

    /// Paste: the engine's own copy when the system clipboard still holds its text, else the
    /// clipboard text (tab-separated rows) as typed input from the active cell.
    pub fn paste(&mut self, text: Option<String>, book: &str) -> bool {
        let (r, c) = self.active;
        let ours = text
            .as_deref()
            .is_none_or(|t| t.replace("\r\n", "\n") == self.clip_text.replace("\r\n", "\n"));
        if ours && self.copy_failed {
            return false;
        }
        let own = (self.copied.is_some() || self.foreign) && ours;
        if let Some(name) = self.foreign_cut.clone().filter(|_| own) {
            return self.paste_cut(&name, book);
        }
        if own {
            let ok = self.run(json!({ "cmd": "paste", "row": r, "col": c, "range": self.rng() }));
            if ok {
                // A cut moves once.
                if !self.foreign && self.engine.clipboard().is_none() {
                    self.copied = None;
                }
            }
            return ok;
        }
        let Some(t) = text.filter(|t| !t.is_empty()) else {
            return false;
        };
        let t = t.replace("\r\n", "\n");
        let t = t.strip_suffix('\n').unwrap_or(&t);
        let mut cells = Vec::new();
        let mut rows = 0;
        let mut cols = 0;
        for (i, line) in t.split('\n').enumerate() {
            for (j, v) in line.split('\t').enumerate() {
                cells.push((r + i as u32, c + j as u32, v.to_owned()));
                cols = cols.max(j as u32 + 1);
            }
            rows = i as u32 + 1;
        }
        if cells.is_empty() {
            return false;
        }
        match self.engine.set_inputs(self.sheet, &cells) {
            Ok(()) => {
                self.areas.clear();
                self.anchor = (r, c);
                self.extent = (r + rows.max(1) - 1, c + cols.max(1) - 1);
                self.changed();
                true
            }
            Err(e) => {
                self.error = Some(e.to_string());
                false
            }
        }
    }

    // ------------------------------------------------------------------ input

    /// Columns the cell to the right of another one is away from it: -1 on a right-to-left sheet.
    fn right(&self) -> i64 {
        if self.rtl() {
            -1
        } else {
            1
        }
    }

    fn move_active(&mut self, dr: i64, dc: i64, extend: bool) {
        let (r, c) = if extend { self.extent } else { self.active };
        let nr = (i64::from(r) + dr).clamp(0, i64::from(MAX_ROWS) - 1) as u32;
        let nc = (i64::from(c) + dc).clamp(0, i64::from(MAX_COLS) - 1) as u32;
        // Skip hidden rows / columns.
        let (nr, nc) = self.skip_hidden(nr, nc, dr.signum(), dc.signum());
        if extend {
            self.reach(self.anchor, (nr, nc), self.active);
        } else {
            self.select((nr, nc), (nr, nc), (nr, nc));
        }
    }

    fn skip_hidden(&mut self, mut r: u32, mut c: u32, dr: i64, dc: i64) -> (u32, u32) {
        let vp = self.viewport();
        if let Ok((_, geom)) = self.engine.view_layout(self.sheet, &vp) {
            while dr != 0 && geom.row_height(r) <= 0.0 && r > 0 && r < MAX_ROWS - 1 {
                r = (i64::from(r) + dr) as u32;
            }
            while dc != 0 && geom.col_width(c) <= 0.0 && c > 0 && c < MAX_COLS - 1 {
                c = (i64::from(c) + dc) as u32;
            }
        }
        (r, c)
    }

    /// Ctrl+arrow: to the edge of the data block (the engine's rule).
    fn jump(&mut self, dir: &str, extend: bool) {
        let (r, c) = if extend { self.extent } else { self.active };
        let v = self
            .engine
            .exec(SheetCommand::DataEdge {
                sheet: self.sheet,
                row: r,
                col: c,
                dir: dir.to_owned(),
            })
            .unwrap_or(Value::Null);
        let to = (
            v.get("row").and_then(Value::as_u64).unwrap_or(u64::from(r)) as u32,
            v.get("col").and_then(Value::as_u64).unwrap_or(u64::from(c)) as u32,
        );
        if extend {
            self.reach(self.anchor, to, self.active);
        } else {
            self.select(to, to, to);
        }
    }

    /// Rows of the main pane that are fully visible (Page Up / Page Down step).
    fn page_rows(&self) -> i64 {
        let n = self
            .rows
            .iter()
            .filter(|r| r.line < self.frame[1] + self.frame[3])
            .count();
        (n as i64 - 1).max(1)
    }

    fn last_used(&self) -> (u32, u32) {
        self.engine
            .workbook()
            .and_then(|w| w.sheets.get(self.sheet))
            .map_or((0, 0), |ws| {
                (
                    ws.cells.keys().next_back().map_or(0, |k| k.0),
                    ws.cells.keys().map(|k| k.1).max().unwrap_or(0),
                )
            })
    }

    /// Key while the editor is open; `None` lets the key through (commit + navigate).
    fn edit_key(&mut self, k: Key, mods: Mods, m: &dyn TextMeasure) -> Option<bool> {
        let typed = self.edit.as_ref()?.typed;
        let pointing = self.pointing();
        let e = self.edit.as_mut()?;
        // Backspace removes an AutoComplete suggestion; Enter / Tab accept it (commit);
        // other keys keep it as typed text.
        if let Some(a) = e.auto {
            if k == Key::Backspace {
                e.auto = None;
                e.text.truncate(a);
                e.caret = a;
                self.measure_edit(m);
                return Some(true);
            }
            if !matches!(k, Key::Enter | Key::Tab) {
                e.auto = None;
                e.caret = e.text.len();
            }
        }
        match k {
            Key::Escape => {
                self.edit = None;
                Some(true)
            }
            Key::Backspace => {
                if e.caret > 0 {
                    let p = prev_char(&e.text, e.caret);
                    e.text.replace_range(p..e.caret, "");
                    e.caret = p;
                }
                self.measure_edit(m);
                Some(true)
            }
            Key::Delete => {
                if e.caret < e.text.len() {
                    let n = next_char(&e.text, e.caret);
                    e.text.replace_range(e.caret..n, "");
                }
                self.measure_edit(m);
                Some(true)
            }
            Key::Left | Key::Right if !typed => {
                e.caret = if k == Key::Left {
                    prev_char(&e.text, e.caret)
                } else {
                    next_char(&e.text, e.caret)
                };
                self.measure_edit(m);
                Some(true)
            }
            Key::Home if !typed || !mods.ctrl => {
                e.caret = 0;
                self.measure_edit(m);
                Some(true)
            }
            Key::End if !typed || !mods.ctrl => {
                e.caret = e.text.len();
                self.measure_edit(m);
                Some(true)
            }
            Key::Up | Key::Down if !typed => Some(false),
            Key::Up | Key::Down | Key::Left | Key::Right if typed && !mods.ctrl && pointing => {
                Some(self.point_key(k, mods, m))
            }
            // F4 cycles the reference at the caret: $A$1 → A$1 → $A1 → A1 (the reference's
            // order); the caret goes after it.
            Key::F(4) if e.text.starts_with('=') => {
                if let Some((text, caret)) = cycle_reference(&e.text, e.caret) {
                    e.text = text;
                    e.caret = caret;
                    self.measure_edit(m);
                }
                Some(true)
            }
            // Ctrl+Shift+Enter: an array formula over the selected cells (§18.17.2.4).
            Key::Enter if mods.ctrl && mods.shift && e.text.starts_with('=') => {
                self.commit_array();
                Some(true)
            }
            Key::Enter if mods.alt => {
                e.text.insert(e.caret, '\n');
                e.caret += 1;
                self.measure_edit(m);
                Some(true)
            }
            Key::Letter(_) if mods.ctrl => Some(false),
            _ => None,
        }
    }

    /// Handle an input event over the grid; `true` when a new frame is needed.
    pub fn handle(&mut self, input: Input, m: &dyn TextMeasure) -> bool {
        match input {
            Input::Text(s) => {
                if self.edit.is_none() {
                    self.begin_edit(String::new(), true, m);
                }
                if let Some(e) = self.edit.as_mut() {
                    e.preedit.clear();
                    // Typing replaces the suggested rest of an entry.
                    if let Some(a) = e.auto.take() {
                        e.text.truncate(a);
                        e.caret = a;
                    }
                }
                self.edit_insert(&s, m);
                self.percent_entry(&s, m);
                self.autocomplete(m);
                true
            }
            Input::Preedit(s) => {
                if self.edit.is_none() {
                    if s.is_empty() {
                        return false;
                    }
                    self.begin_edit(String::new(), true, m);
                }
                if let Some(e) = self.edit.as_mut() {
                    e.preedit = s;
                }
                self.measure_edit(m);
                true
            }
            Input::Key(k, mods) => {
                let done = self.key(k, mods, m);
                if self.layout.is_some() {
                    self.layout_reveal();
                }
                done
            }
            Input::Wheel(px) if self.layout.is_some() => {
                let (pos, _, _) = self.layout_scroll_info(true);
                self.layout_scroll_to(true, pos + f64::from(px / self.k()))
            }
            Input::Press { x, y, shift, .. } if self.layout.is_some() => {
                self.layout_press(x, y, shift)
            }
            Input::Drag { .. } if self.layout.is_some() => false,
            Input::Press {
                x,
                y,
                count: 1,
                shift: false,
            } if self.breaks.is_some() && self.edit.is_none() => {
                if let Some((a, rows, at)) = self.break_at(x, y) {
                    self.drag = Some(Drag::Break(a, rows, at));
                    true
                } else {
                    self.press(x, y, 1, false, m)
                }
            }
            Input::Wheel(px) => {
                // Three rows per notch (the host sends ~20 logical px per wheel line).
                let lines = (px / (20.0 * self.scale)).round() as i64;
                let n = if lines == 0 {
                    px.signum() as i64
                } else {
                    lines
                };
                self.scroll_rows(n)
            }
            Input::Press { x, y, count, shift } => self.press(x, y, count, shift, m),
            Input::Drag { x, y } => {
                self.drag_at = Some((x, y));
                self.drag_to(x, y, m)
            }
            Input::Release { x, y } => {
                self.drag_at = None;
                self.take_out();
                let d = self.drag.take();
                match d {
                    Some(Drag::ColEdge(c, origin)) => self.resize_edge(false, c, origin, x),
                    Some(Drag::RowEdge(r, origin)) => self.resize_edge(true, r, origin, y),
                    Some(Drag::Fill(r0, c0, r1, c1)) => self.finish_fill((r0, c0, r1, c1)),
                    Some(Drag::Move(..)) => self.finish_move(),
                    Some(Drag::Break(a, rows, at)) => self.drop_break(a, rows, at, x, y),
                    Some(Drag::Point(..)) => {
                        self.measure_edit(m);
                        true
                    }
                    Some(_) => {
                        self.load_details();
                        true
                    }
                    None => false,
                }
            }
            Input::Scale(s) => {
                self.set_scale(s);
                true
            }
            _ => false,
        }
    }

    fn key(&mut self, k: Key, mods: Mods, m: &dyn TextMeasure) -> bool {
        if self.edit.is_some() {
            if let Some(r) = self.edit_key(k, mods, m) {
                return r;
            }
            // Keys that end editing: commit, then move as without the editor.
            if matches!(
                k,
                Key::Enter | Key::Tab | Key::Up | Key::Down | Key::Left | Key::Right
            ) {
                self.commit();
            } else {
                return false;
            }
        }
        let ext = mods.shift;
        match k {
            Key::Up if mods.ctrl => self.jump("up", ext),
            Key::Down if mods.ctrl => self.jump("down", ext),
            Key::Left if mods.ctrl => self.jump(if self.rtl() { "right" } else { "left" }, ext),
            Key::Right if mods.ctrl => self.jump(if self.rtl() { "left" } else { "right" }, ext),
            Key::Up => self.move_active(-1, 0, ext),
            Key::Down => self.move_active(1, 0, ext),
            Key::Left => self.move_active(0, -self.right(), ext),
            Key::Right => self.move_active(0, self.right(), ext),
            Key::Enter | Key::Tab => {
                let Some(down) = (if k == Key::Enter {
                    self.enter_move
                } else {
                    Some((0, 1))
                }) else {
                    return true;
                };
                let (dr, dc) = if mods.shift { (-down.0, -down.1) } else { down };
                let (r0, c0, r1, c1) = self.range_bounds();
                let last = dr + dc > 0 && self.active.0 >= r1 && self.active.1 >= c1;
                if last && self.go_to_next_range() {
                    self.refresh();
                } else if (r0, c0) == (r1, c1) {
                    let start = self.tab_start.take();
                    let col = self.active.1;
                    match start {
                        // Tab, Tab, Enter: the next row of the column the Tabs began on.
                        Some(c) if k == Key::Enter && (dr, dc) == (1, 0) => {
                            let r = (self.active.0 + 1).min(MAX_ROWS - 1);
                            self.select((r, c), (r, c), (r, c));
                        }
                        _ => self.move_active(dr, dc, false),
                    }
                    if k == Key::Tab {
                        self.tab_start = Some(start.unwrap_or(col));
                    }
                } else {
                    // Inside a selected range the active cell cycles through it.
                    let (mut r, mut c) = self.active;
                    if dr == 0 {
                        c = (i64::from(c) + dc) as u32;
                        if c > c1 || c < c0 || c == u32::MAX {
                            c = if dc > 0 { c0 } else { c1 };
                            r = if r >= r1 { r0 } else { r + 1 };
                        }
                    } else {
                        r = (i64::from(r) + dr) as u32;
                        if r > r1 || (dr < 0 && r < r0) || r == u32::MAX {
                            r = if dr > 0 { r0 } else { r1 };
                            c = if c >= c1 { c0 } else { c + 1 };
                        }
                    }
                    self.active = (r, c);
                    self.refresh();
                }
            }
            Key::Home if mods.ctrl => self.select((0, 0), (0, 0), (0, 0)),
            Key::Home => {
                let r = self.active.0;
                self.select((r, 0), (r, 0), (r, 0));
            }
            Key::End if mods.ctrl => {
                let to = self.last_used();
                self.select(to, to, to);
            }
            Key::PageDown | Key::PageUp => {
                let n = self.page_rows() * if k == Key::PageDown { 1 } else { -1 };
                self.scroll_rows(n);
                self.move_active(n, 0, ext);
            }
            Key::Delete => return self.clear_contents(),
            Key::Backspace => {
                self.begin_edit(String::new(), true, m);
            }
            Key::F(2) => self.edit_cell(m),
            Key::Letter('a') if mods.ctrl => {
                self.select((0, 0), (MAX_ROWS - 1, MAX_COLS - 1), self.active);
            }
            Key::Letter('z') if mods.ctrl => return self.undo(),
            Key::Letter('y') if mods.ctrl => return self.redo(),
            Key::Escape => {
                let had = self.copied.take().is_some();
                return had;
            }
            _ => return false,
        }
        true
    }

    /// Cell, column or row under a window point (clamped to the visible grid).
    fn cell_at(&self, x: f32, y: f32) -> (u32, u32) {
        let pick = |spans: &[Span], v: f32| -> u32 {
            spans
                .iter()
                .find(|s| v <= s.line)
                .or(spans.last())
                .map_or(0, |s| s.index)
        };
        let r = pick(&self.rows, y);
        let c = if self.rtl() {
            let at = self.cols.iter().find(|s| x > s.start - 1.0);
            at.or(self.cols.last()).map_or(0, |s| s.index)
        } else {
            pick(&self.cols, x)
        };
        (r, c)
    }

    /// Edge of a column / row header within 3 px of the point: (column or row, edge pixel).
    fn header_edge(&self, x: f32, y: f32) -> Option<(bool, u32, f32)> {
        let (gx, gy) = self.grid_origin();
        let near = (3.0 * self.scale).round();
        let beside = self.in_row_headers(x);
        if y >= self.frame[1] && y < gy && x >= gx && !beside {
            let rtl = self.rtl();
            return self
                .cols
                .iter()
                .map(|c| (c.index, if rtl { c.start - 1.0 } else { c.line }))
                .find(|(_, line)| (x - line).abs() <= near)
                .map(|(c, line)| (false, c, line));
        }
        if x >= self.frame[0] && beside && y >= gy {
            return self
                .rows
                .iter()
                .find(|r| (y - r.line).abs() <= near)
                .map(|r| (true, r.index, r.line));
        }
        None
    }

    /// Whether a window point is on the fill handle of the selection.
    fn on_fill_handle(&self, x: f32, y: f32) -> bool {
        let Some([l, _, r, b]) = self.sel_rect.filter(|_| self.areas.is_empty()) else {
            return false;
        };
        let r = if self.rtl() { l } else { r };
        let (r0, c0, r1, c1) = self.range_bounds();
        if (r0 == 0 && r1 == MAX_ROWS - 1) || (c0 == 0 && c1 == MAX_COLS - 1) {
            return false;
        }
        let near = (4.0 * self.scale).round();
        (x - r).abs() <= near && (y - b).abs() <= near
    }

    /// Within a few pixels of the selection's border (not its fill handle).
    fn on_sel_border(&self, x: f32, y: f32) -> bool {
        let Some([l, t, r, b]) = self.sel_rect.filter(|_| self.areas.is_empty()) else {
            return false;
        };
        if self.object_selected || self.on_fill_handle(x, y) || self.whole_lines().is_some() {
            return false;
        }
        let near = (3.0 * self.scale / 1.25).round().max(2.0);
        let inside_x = x >= l - near && x <= r + near;
        let inside_y = y >= t - near && y <= b + near;
        let on_v = inside_y && ((x - l).abs() <= near || (x - r).abs() <= near);
        let on_h = inside_x && ((y - t).abs() <= near || (y - b).abs() <= near);
        on_v || on_h
    }

    /// Drag-and-drop of the selection ended: move the cells to the grey frame (cut and
    /// paste: references to them follow).
    fn finish_move(&mut self) -> bool {
        let Some(to) = self.fill_to.take() else {
            return false;
        };
        let from = self.range_bounds();
        if to == from {
            return true;
        }
        let rng = self.rng();
        if !self.run(json!({ "cmd": "copy", "range": rng, "cut": true })) {
            return false;
        }
        let ok = self.run(json!({ "cmd": "paste", "row": to.0, "col": to.1 }));
        if ok {
            let off = (
                i64::from(to.0) - i64::from(from.0),
                i64::from(to.1) - i64::from(from.1),
            );
            let mv = |v: u32, d: i64| (i64::from(v) + d).max(0) as u32;
            self.anchor = (to.0, to.1);
            self.extent = (to.2, to.3);
            self.active = (mv(self.active.0, off.0), mv(self.active.1, off.1));
            self.copied = None;
            self.refresh();
        }
        ok
    }

    /// Double click on the fill handle: AutoFill down to the last row of the data in the
    /// column left of the selection (else right of it), as the reference does.
    fn fill_to_neighbour(&mut self) -> bool {
        let (r0, c0, r1, c1) = self.range_bounds();
        let end = {
            let Some(ws) = self
                .engine
                .workbook()
                .and_then(|w| w.sheets.get(self.sheet))
            else {
                return false;
            };
            let filled = |r: u32, c: u32| {
                ws.cell(r, c)
                    .is_some_and(|x| !matches!(x.value, bo_model::sheet::CellValue::Empty))
            };
            let end_of = |c: u32| {
                let mut r = r1;
                while r + 1 < MAX_ROWS && filled(r + 1, c) {
                    r += 1;
                }
                r
            };
            if c0 > 0 && filled(r1 + 1, c0 - 1) {
                end_of(c0 - 1)
            } else if c1 + 1 < MAX_COLS && filled(r1 + 1, c1 + 1) {
                end_of(c1 + 1)
            } else {
                r1
            }
        };
        if end == r1 {
            return false;
        }
        self.fill_to = Some((r0, c0, end, c1));
        self.finish_fill((r0, c0, r1, c1))
    }

    /// The fill handle drag ended over `to`: AutoFill the selection into it.
    fn finish_fill(&mut self, from: (u32, u32, u32, u32)) -> bool {
        let Some(to) = self.fill_to.take() else {
            return false;
        };
        if to == from {
            return true;
        }
        let rng = |(r0, c0, r1, c1): (u32, u32, u32, u32)| json!({ "r0": r0, "c0": c0, "r1": r1, "c1": c1 });
        // Ctrl while dragging toggles between copying and a series, as the reference.
        let mode = if self.mouse_ctrl { "toggle" } else { "auto" };
        let ok = self.run(
            json!({ "cmd": "autofill", "source": rng(from), "target": rng(to), "mode": mode }),
        );
        if ok {
            self.anchor = (to.0, to.1);
            self.extent = (to.2, to.3);
            self.refresh();
        }
        ok
    }

    /// The cell under a window point, selected unless it is already in the selection (a
    /// right click before the context menu); `false` outside the cells.
    pub fn context_at(&mut self, x: f32, y: f32) -> Option<bool> {
        let gy = self.grid_origin().1;
        let [fx, fy, fw, fh] = self.frame;
        if x < fx || y < fy || x >= fx + fw || y >= fy + fh {
            return None;
        }
        self.commit();
        let at = self.on_cells(x, y);
        let (r, c) = self.cell_at(at.0, at.1);
        let (r0, c0, r1, c1) = self.range_bounds();
        let beside = self.in_row_headers(x);
        if self.in_areas(r, c) && !beside && y >= gy {
            return Some(true);
        }
        let header_col = y < gy && !beside;
        let header_row = beside && y >= gy;
        if header_col {
            if !(c >= c0 && c <= c1 && r0 == 0 && r1 == MAX_ROWS - 1) {
                self.areas.clear();
                self.anchor = (0, c);
                self.extent = (MAX_ROWS - 1, c);
                self.active = (self.rows.first().map_or(0, |s| s.index), c);
                self.refresh();
            }
            return Some(false);
        }
        if header_row {
            if !(r >= r0 && r <= r1 && c0 == 0 && c1 == MAX_COLS - 1) {
                self.areas.clear();
                self.anchor = (r, 0);
                self.extent = (r, MAX_COLS - 1);
                self.active = (r, self.cols.first().map_or(0, |s| s.index));
                self.refresh();
            }
            return Some(true);
        }
        if !(r >= r0 && r <= r1 && c >= c0 && c <= c1) {
            self.select((r, c), (r, c), (r, c));
        }
        Some(true)
    }

    /// Whole rows or whole columns are selected: `Some(true)` rows, `Some(false)` columns.
    pub fn whole_lines(&self) -> Option<bool> {
        let (r0, c0, r1, c1) = self.range_bounds();
        if c0 == 0 && c1 == MAX_COLS - 1 {
            Some(true)
        } else if r0 == 0 && r1 == MAX_ROWS - 1 {
            Some(false)
        } else {
            None
        }
    }

    /// Pointer cursor kind at a window point: `0` cell cross, `1` column resize, `2` row resize,
    /// `3` arrow (headers).
    pub fn cursor_at(&self, x: f32, y: f32) -> u8 {
        match self.header_edge(x, y) {
            Some((false, ..)) => 1,
            Some((true, ..)) => 2,
            // The selection's border moves it (four-way arrow).
            None if self.edit.is_none() && self.on_sel_border(x, y) => 6,
            None => u8::from(self.in_row_headers(x) || y < self.grid_origin().1) * 3,
        }
    }

    fn press(&mut self, x: f32, y: f32, count: u8, shift: bool, m: &dyn TextMeasure) -> bool {
        let gy = self.grid_origin().1;
        let [fx, fy, fw, fh] = self.frame;
        if x < fx || y < fy || x >= fx + fw || y >= fy + fh {
            return false;
        }
        // Pointing at a cell while typing a formula inserts its reference.
        let beside = self.in_row_headers(x);
        if !beside && y >= gy && self.pointing() {
            let at = self.cell_at(x, y);
            self.point_ref(at, at, m);
            self.drag = Some(Drag::Point(at.0, at.1));
            return true;
        }
        if self.edit.is_some() {
            self.commit();
        }
        // The fill handle drags a series / copy of the selection; a double click fills down
        // as far as the column beside it has data.
        if !shift && self.on_fill_handle(x, y) {
            let (r0, c0, r1, c1) = self.range_bounds();
            if count >= 2 {
                self.drag = None;
                return self.fill_to_neighbour();
            }
            self.drag = Some(Drag::Fill(r0, c0, r1, c1));
            self.fill_to = Some((r0, c0, r1, c1));
            return true;
        }
        if let Some((rows, index, line)) = self.header_edge(x, y) {
            // A double click on the edge fits the column / row to its contents.
            if count >= 2 {
                self.drag = None;
                return self.run_at_edge(rows, index, json!({ "cmd": "autofit" }));
            }
            self.drag = Some(if rows {
                Drag::RowEdge(index, line)
            } else {
                Drag::ColEdge(index, line)
            });
            return true;
        }
        // The selection's border drags the cells somewhere else.
        if !shift && self.on_sel_border(x, y) {
            let (r0, c0, r1, c1) = self.range_bounds();
            let at = self.on_cells(x, y);
            let at = self.cell_at(at.0, at.1);
            self.drag = Some(Drag::Move(at.0, at.1));
            self.fill_to = Some((r0, c0, r1, c1));
            return true;
        }
        let (r, c) = self.cell_at(x, y);
        if beside && y < gy {
            self.select((0, 0), (MAX_ROWS - 1, MAX_COLS - 1), self.active);
            return true;
        }
        let pressed = match (beside, y < gy) {
            (true, _) => (r, 0, r, MAX_COLS - 1),
            (_, true) => (0, c, MAX_ROWS - 1, c),
            _ => (r, c, r, c),
        };
        self.next_range(shift, pressed);
        if y < gy {
            self.drag = Some(Drag::Cols);
            let first = self.rows.first().map_or(0, |s| s.index);
            if shift {
                let a = self.anchor;
                self.anchor = (0, a.1);
                self.extent = (MAX_ROWS - 1, c);
            } else {
                self.anchor = (0, c);
                self.extent = (MAX_ROWS - 1, c);
                self.active = (first, c);
            }
            self.refresh();
            return true;
        }
        if beside {
            self.drag = Some(Drag::Rows);
            let first = self.cols.first().map_or(0, |s| s.index);
            if shift {
                let a = self.anchor;
                self.anchor = (a.0, 0);
                self.extent = (r, MAX_COLS - 1);
            } else {
                self.anchor = (r, 0);
                self.extent = (r, MAX_COLS - 1);
                self.active = (r, first);
            }
            self.refresh();
            return true;
        }
        self.drag = Some(Drag::Cells);
        if shift {
            self.extent = (r, c);
        } else {
            self.anchor = (r, c);
            self.extent = (r, c);
            self.active = (r, c);
        }
        self.refresh();
        if count >= 2 && !shift {
            self.drag = None;
            self.edit_cell(m);
        }
        true
    }

    /// The interface timer during a drag: past an edge of the grid the last move is repeated,
    /// so the grid goes on scrolling while the pointer rests there.
    pub(crate) fn drag_tick(&mut self, m: &dyn TextMeasure) -> bool {
        let (Some(_), Some((x, y))) = (self.drag, self.drag_at) else {
            return false;
        };
        let gy = self.grid_origin().1;
        if self.past_sides(x) == 0 && y >= gy && y <= self.content_end.1 {
            return false;
        }
        self.drag_to(x, y, m)
    }

    /// Whether a window x is past the last shown column (1) or before the first one (-1).
    fn past_sides(&self, x: f32) -> i64 {
        let (after, before) = if self.rtl() {
            (x < self.content_end.0, x >= self.grid_right())
        } else {
            (x > self.content_end.0, x < self.grid_origin().0)
        };
        i64::from(after) - i64::from(before && !after)
    }

    fn drag_to(&mut self, x: f32, y: f32, m: &dyn TextMeasure) -> bool {
        let Some(d) = self.drag else { return false };
        let gy = self.grid_origin().1;
        // Past the edge: scroll one row / column per move.
        let below = y > self.content_end.1;
        let past = self.past_sides(x);
        let mut scrolled = false;
        let both = matches!(
            d,
            Drag::Cells | Drag::Fill(..) | Drag::Move(..) | Drag::Point(..)
        );
        if (both || matches!(d, Drag::Rows)) && (below || y < gy) {
            scrolled |= self.scroll_by(if below { 1 } else { -1 }, 0);
        }
        if (both || matches!(d, Drag::Cols)) && past != 0 {
            scrolled |= self.scroll_by(0, past);
        }
        let at = self.on_cells(x, y);
        let (r, c) = self.cell_at(at.0, at.1);
        let before = self.extent;
        match d {
            Drag::Cells => self.extent = (r, c),
            Drag::Cols => self.extent = (MAX_ROWS - 1, c),
            Drag::Rows => self.extent = (r, MAX_COLS - 1),
            Drag::ColEdge(..) | Drag::RowEdge(..) | Drag::Break(..) => return true,
            Drag::Fill(r0, c0, r1, c1) => {
                // Along the axis the pointer left the selection by the most cells.
                let down = r.saturating_sub(r1);
                let up = r0.saturating_sub(r);
                let right = c.saturating_sub(c1);
                let left = c0.saturating_sub(c);
                let rows = down.max(up);
                let cols = right.max(left);
                let to = if rows == 0 && cols == 0 {
                    (r0, c0, r1, c1)
                } else if rows >= cols {
                    if down >= up {
                        (r0, c0, r, c1)
                    } else {
                        (r, c0, r1, c1)
                    }
                } else if right >= left {
                    (r0, c0, r1, c)
                } else {
                    (r0, c, r1, c1)
                };
                let changed = self.fill_to != Some(to);
                self.fill_to = Some(to);
                return changed || scrolled;
            }
            Drag::Move(gr, gc) => {
                let (r0, c0, r1, c1) = self.range_bounds();
                let dr = (i64::from(r) - i64::from(gr)).max(-i64::from(r0));
                let dc = (i64::from(c) - i64::from(gc)).max(-i64::from(c0));
                let mv = |v: u32, d: i64| (i64::from(v) + d) as u32;
                let to = (mv(r0, dr), mv(c0, dc), mv(r1, dr), mv(c1, dc));
                let changed = self.fill_to != Some(to);
                self.fill_to = Some(to);
                return changed || scrolled;
            }
            Drag::Point(ar, ac) => {
                let before = self.edit.as_ref().map(|e| e.text.clone());
                self.point_ref((ar, ac), (r, c), m);
                return before != self.edit.as_ref().map(|e| e.text.clone()) || scrolled;
            }
        }
        if before != self.extent || scrolled {
            self.refresh();
            return true;
        }
        false
    }

    fn resize_edge(&mut self, rows: bool, index: u32, origin: f32, to: f32) -> bool {
        let start = if rows {
            self.rows.iter().find(|s| s.index == index).map(|s| s.start)
        } else {
            self.cols.iter().find(|s| s.index == index).map(|s| s.start)
        };
        let Some(start) = start else { return false };
        // The edge of a column of a right-to-left sheet is its left one: as wide as the pointer
        // is away from the other side.
        let to = match self.cols.iter().find(|s| s.index == index) {
            Some(s) if !rows && self.rtl() => start + s.line - 1.0 - to,
            _ => to,
        };
        let origin = match self.cols.iter().find(|s| s.index == index) {
            Some(s) if !rows && self.rtl() => start + s.line - 1.0 - origin,
            _ => origin,
        };
        if (to - origin).abs() < 1.0 {
            return false;
        }
        let size = (f64::from(to - start + 1.0) / f64::from(self.k())).max(0.0);
        self.run_at_edge(rows, index, json!({ "cmd": "resize", "size": size }))
    }

    // ------------------------------------------------------------------ drawing

    /// The whole grid image must be drawn again.
    fn redraw_all(&mut self) {
        self.grid_dirty = true;
        self.full_redraw = true;
        self.content_gen += 1;
    }

    /// Redraw the grid image when the cells, scroll or size changed. A pure scroll by whole
    /// pixels in one direction keeps the still-visible part and draws only the newly exposed
    /// rows / columns ([GridStore::scroll]).
    pub fn prepare(&mut self, store: &mut dyn GridStore) -> Result<(), String> {
        if !self.grid_dirty {
            return Ok(());
        }
        if self.layout.is_some() {
            let list = self.layout_list()?;
            store.update(&list, &self.engine, self.k())?;
            self.drawn = None;
            self.grid_dirty = false;
            self.full_redraw = false;
            return Ok(());
        }
        let outside = self.breaks.as_ref().map(|areas| {
            (
                areas.iter().map(|a| a.range).collect::<Vec<_>>(),
                pages_impl::OUTSIDE_GREY,
            )
        });
        let vp = self.viewport();
        let show_grid = self.show_grid;
        let show_formulas = self.show_formulas;
        let k = self.k();
        // A vertical scroll that turns the ring: lay out only the exposed rows (with two
        // pixels around them for the lines on their edges).
        if self.band_lists && !self.full_redraw {
            if let Some((_, bands, Some(shift))) = self
                .drawn
                .and_then(|from| self.blit_plan(from, (vp.width as f32, vp.height as f32), k))
            {
                if shift[0] == 0 && !bands.is_empty() {
                    let w = (vp.width as f32 * k).ceil() as u32;
                    let h = (vp.height as f32 * k).ceil() as u32;
                    let mut lists = Vec::new();
                    for b in &bands {
                        let y0 = b[1].saturating_sub(2);
                        let y1 = (b[1] + b[3] + 2).min(h);
                        let band_vp = Viewport {
                            scroll_y: vp.scroll_y + f64::from(y0) / f64::from(k),
                            height: f64::from(y1 - y0) / f64::from(k),
                            ..vp
                        };
                        let list = self
                            .engine
                            .render_viewport_with(self.sheet, &band_vp, |o| {
                                o.headers = Some(false);
                                o.gridline_color = GRID_LINE;
                                o.outside.clone_from(&outside);
                                if !show_grid {
                                    o.gridlines = Some(false);
                                }
                                if show_formulas {
                                    o.show_formulas = Some(true);
                                }
                            })
                            .map_err(|e| e.to_string())?;
                        lists.push(GridBand {
                            rect: *b,
                            origin: [0, y0],
                            list,
                        });
                    }
                    if store.turn_bands(&self.engine, k, shift, &lists, (w, h))? {
                        self.drawn = Some(self.scroll);
                        self.grid_dirty = false;
                        return Ok(());
                    }
                }
            }
        }
        let list = self
            .engine
            .render_viewport_with(self.sheet, &vp, |o| {
                o.headers = Some(false);
                o.gridline_color = GRID_LINE;
                o.outside.clone_from(&outside);
                if !show_grid {
                    o.gridlines = Some(false);
                }
                if show_formulas {
                    o.show_formulas = Some(true);
                }
            })
            .map_err(|e| e.to_string())?;
        let plan = if self.full_redraw {
            None
        } else {
            self.drawn
                .and_then(|from| self.blit_plan(from, (list.width, list.height), k))
        };
        match plan {
            Some((moves, bands, _)) if moves.is_empty() && bands.is_empty() => {}
            Some((moves, bands, shift)) => {
                let turned = match shift {
                    Some(s) => store.turn(&list, &self.engine, k, s, &bands)?,
                    None => false,
                };
                if !turned {
                    store.scroll(&list, &self.engine, k, &moves, &bands)?;
                }
            }
            None => store.update(&list, &self.engine, k)?,
        }
        self.drawn = Some(self.scroll);
        self.grid_dirty = false;
        self.full_redraw = false;
        Ok(())
    }

    /// Moves and bands that turn the image drawn at scroll rom into the current one, or
    /// None when it must be drawn whole (both directions, fractional pixels, a jump
    /// larger than the scrolling part); with the shift of the whole image when nothing is
    /// frozen along the scroll (a ring store turns instead of moving pixels).
    #[allow(clippy::type_complexity)]
    fn blit_plan(
        &self,
        from: (f64, f64),
        (lw, lh): (f32, f32),
        k: f32,
    ) -> Option<(Vec<GridMove>, Vec<[u32; 4]>, Option<[i64; 2]>)> {
        let w = (lw * k).ceil() as i64;
        let h = (lh * k).ceil() as i64;
        let whole = |v: f64| {
            let r = v.round();
            ((v - r).abs() < 0.01).then_some(r as i64)
        };
        let dx = whole((self.scroll.0 - from.0) * f64::from(k))?;
        let dy = whole((self.scroll.1 - from.1) * f64::from(k))?;
        if dx == 0 && dy == 0 {
            return Some((Vec::new(), Vec::new(), None));
        }
        // Sideways a right-to-left sheet is drawn whole.
        if dx != 0 && (dy != 0 || self.rtl()) {
            return None;
        }
        let (gx, gy) = self.grid_origin();
        // Frozen rows / columns stay; the scrolling part starts after their boundary line.
        let fixed = if dy == 0 {
            self.freeze.0.map_or(0, |x| (x - gx + 1.0) as i64)
        } else {
            self.freeze.1.map_or(0, |y| (y - gy + 1.0) as i64)
        }
        .clamp(0, if dy == 0 { w } else { h });
        let (len, d) = if dy == 0 { (w, dx) } else { (h, dy) };
        let room = len - fixed;
        let n = d.abs();
        if n >= room {
            return None;
        }
        let u = |v: i64| v.max(0) as u32;
        // Along the scrolling axis: (source start, destination start, kept length, band start).
        let (src, dst, band) = if d > 0 {
            (fixed + n, fixed, len - n)
        } else {
            (fixed, fixed + n, fixed)
        };
        let keep = room - n;
        let mut moves = Vec::new();
        let mut bands = Vec::new();
        let rect = |a: i64, l: i64| -> [u32; 4] {
            if dy == 0 {
                [u(a), 0, u(l), u(h)]
            } else {
                [0, u(a), u(w), u(l)]
            }
        };
        if fixed > 0 {
            let r = rect(0, fixed);
            moves.push(GridMove {
                src: r,
                dst: [0, 0],
            });
            // Redraw around the frozen boundary line itself.
            bands.push(rect((fixed - 2).max(0), 4.min(len - (fixed - 2).max(0))));
        }
        let s = rect(src, keep);
        let at = if dy == 0 { [u(dst), 0] } else { [0, u(dst)] };
        moves.push(GridMove { src: s, dst: at });
        bands.push(rect(band, n));
        let shift = (fixed == 0).then_some([dx, dy]);
        Some((moves, bands, shift))
    }

    /// Where Enter moves the active cell: (rows, columns) per press, `None` to stay
    /// (the reference's Advanced option "After pressing Enter, move selection").
    pub fn set_enter_move(&mut self, dir: Option<(i64, i64)>) {
        self.enter_move = dir;
    }

    /// Where Enter moves the active cell (`None`: it stays).
    pub fn enter_move(&self) -> Option<(i64, i64)> {
        self.enter_move
    }

    /// Switch the R1C1 reference style (§18.17.2 formulas are stored in A1 notation; only
    /// what is shown and typed changes).
    pub fn set_r1c1(&mut self, on: bool) {
        if self.r1c1 != on {
            self.r1c1 = on;
            self.label_widths.clear();
            self.load_details();
        }
    }

    /// Whether the R1C1 reference style is on.
    pub fn r1c1(&self) -> bool {
        self.r1c1
    }

    /// Column header label: letters, or the column number in R1C1 style.
    fn col_label(&self, col: u32) -> String {
        if self.r1c1 {
            (col + 1).to_string()
        } else {
            col_to_letters(col)
        }
    }

    /// Whether Ctrl is held with the next mouse release (the host reads the key state).
    pub fn set_mouse_ctrl(&mut self, on: bool) {
        self.mouse_ctrl = on;
    }

    /// Lay out only the newly exposed rows when the grid image turns (default on; off
    /// lays out the whole viewport, for measurements).
    pub fn set_band_lists(&mut self, on: bool) {
        self.band_lists = on;
    }

    /// The grid image must be drawn again (text rendering or device changed).
    pub fn invalidate(&mut self) {
        self.redraw_all();
    }

    /// Caret rectangle of the in-cell editor (window pixels), for input method windows.
    pub fn caret_rect(&self) -> Option<[f32; 4]> {
        let e = self.edit.as_ref()?;
        let [l, t, r, b] = self.active_rect?;
        let (l, w) = self.editor_box(e, l, r);
        let x = l + 1.0 + self.editor_text_x(e, w) + e.caret_x;
        Some([x, t + 1.0, 1.0, b - t - 1.0])
    }

    fn pad(&self) -> f32 {
        (2.0 * self.scale * self.zoom).round()
    }

    /// Paint headers, the grid image (`Painter::page(0)`), the selection and the editor.
    pub fn paint(&self, p: &mut dyn Painter) {
        if self.layout.is_some() {
            self.paint_layout(p);
            return;
        }
        let [fx, fy, fw, fh] = self.frame;
        let (gx, gy) = self.grid_origin();
        let (right, bottom) = (self.grid_right(), fy + fh);
        p.push_clip(fx, fy, fw, fh);
        p.fill_rect(gx, gy, right - gx, bottom - gy, Rgba(255, 255, 255, 255));
        p.page(0, gx as i32, gy as i32);
        self.paint_breaks(p);
        // A selected drawing (chart) hides the cell selection: no highlighted headers, tint
        // or frame, as on the reference.
        let (r0, c0, r1, c1) = if self.object_selected {
            (u32::MAX, u32::MAX, u32::MAX, u32::MAX)
        } else {
            self.range_bounds()
        };
        let full_cols = r0 == 0 && r1 == MAX_ROWS - 1;
        let full_rows = c0 == 0 && c1 == MAX_COLS - 1;
        // Headers first: the selection frame covers their edge lines, as on the reference.
        self.paint_headers(p, (r0, c0, r1, c1), full_rows, full_cols);
        let sel_rect = if self.object_selected {
            None
        } else {
            self.sel_rect
        };
        if !self.object_selected {
            p.push_clip(gx, gy, right - gx, bottom - gy);
            self.paint_areas(p);
            p.pop_clip();
        }
        // Selection tint (all cells but the active one), then the frame.
        if let Some([l0, t0, r0_, b0]) = sel_rect {
            // Inside the frame's one-pixel white ring.
            let (l, t, r, b) = (l0 + 1.0, t0 + 1.0, r0_ - 1.0, b0 - 1.0);
            if (r0, c0) != (r1, c1) {
                p.push_clip(gx, gy, right - gx, bottom - gy);
                let rr = r.min(right);
                let bb = b.min(bottom);
                if let Some([al, at, ar, ab]) = self.active_rect {
                    // Tint around the active cell: above, below, left, right bands.
                    p.fill_rect(l + 1.0, t + 1.0, rr - l - 1.0, (at - t).max(0.0), SEL_TINT);
                    p.fill_rect(
                        l + 1.0,
                        ab + 1.0,
                        rr - l - 1.0,
                        (bb - ab - 1.0).max(0.0),
                        SEL_TINT,
                    );
                    p.fill_rect(l + 1.0, at + 1.0, (al - l).max(0.0), ab - at, SEL_TINT);
                    p.fill_rect(
                        ar + 1.0,
                        at + 1.0,
                        (rr - ar - 1.0).max(0.0),
                        ab - at,
                        SEL_TINT,
                    );
                } else {
                    p.fill_rect(l + 1.0, t + 1.0, rr - l - 1.0, bb - t - 1.0, SEL_TINT);
                }
                p.pop_clip();
            }
        }
        // Copied range: dashed frame.
        self.paint_copied(p, right, bottom);
        // Formula references: one coloured frame per reference.
        let w2 = (2.0 * self.scale / 1.25).round().max(2.0);
        p.push_clip(gx, gy, right - gx, bottom - gy);
        // Measured: a 2 px frame over the surrounding gridlines and one pixel outside them, a
        // 10 % tint (over gridlines and text) inside a one-pixel white ring, and a 5 px square framed in white on
        // each corner.
        let hs = (5.0 * self.scale / 1.25).round().max(5.0);
        let frames = self.ref_frames();
        let white = Rgba(255, 255, 255, 255);
        for &(color, [l, t, r, b]) in &frames {
            p.fill_rect(l + 1.0, t + 1.0, r - l - 1.0, 1.0, white);
            p.fill_rect(l + 1.0, b - 1.0, r - l - 1.0, 1.0, white);
            p.fill_rect(l + 1.0, t + 1.0, 1.0, b - t - 1.0, white);
            p.fill_rect(r - 1.0, t + 1.0, 1.0, b - t - 1.0, white);
            let tint = Rgba(color.0, color.1, color.2, REF_TINT_ALPHA);
            p.fill_rect(l + 2.0, t + 2.0, r - l - 3.0, b - t - 3.0, tint);
        }
        for &(color, [l, t, r, b]) in &frames {
            p.fill_rect(l - 1.0, t - 1.0, r - l + 3.0, w2, color);
            p.fill_rect(l - 1.0, b - w2 + 2.0, r - l + 3.0, w2, color);
            p.fill_rect(l - 1.0, t, w2, b - t + 1.0, color);
            p.fill_rect(r - w2 + 2.0, t, w2, b - t + 1.0, color);
            for (cx, cy) in [(l, t), (r, t), (l, b), (r, b)] {
                let (x, y) = (cx - (hs / 2.0).floor(), cy - (hs / 2.0).floor());
                p.fill_rect(x - 1.0, y - 1.0, hs + 2.0, hs + 2.0, white);
                p.fill_rect(x, y, hs, hs, color);
            }
        }
        // Fill handle drag: grey frame around the cells being filled.
        if let Some((r0, c0, r1, c1)) = self.fill_to {
            let ((l, r), (t, b)) = (self.x_span(c0, c1), self.y_span(r0, r1));
            let grey = Rgba(0x80, 0x80, 0x80, 255);
            p.fill_rect(l, t, r - l + 1.0, 1.0, grey);
            p.fill_rect(l, b, r - l + 1.0, 1.0, grey);
            p.fill_rect(l, t, 1.0, b - t + 1.0, grey);
            p.fill_rect(r, t, 1.0, b - t + 1.0, grey);
        }
        p.pop_clip();
        if let Some([l, t, r, b]) = sel_rect {
            let over = if self.rtl() { 4.0 } else { 2.0 };
            p.push_clip(gx - 2.0, gy - 2.0, right - gx + over, bottom - gy + 2.0);
            let w = (2.0 * self.scale / 1.25).round().max(2.0);
            let (x0, y0, x1, y1) = (l - w + 1.0, t - w + 1.0, r + w, b + w);
            p.fill_rect(x0, y0, x1 - x0, w, SEL_GREEN);
            p.fill_rect(x0, y1 - w, x1 - x0, w, SEL_GREEN);
            p.fill_rect(x0, y0, w, y1 - y0, SEL_GREEN);
            p.fill_rect(x1 - w, y0, w, y1 - y0, SEL_GREEN);
            // Fill handle: a square on the bottom-right corner with a white edge.
            if !full_cols && !full_rows && self.edit.is_none() && self.areas.is_empty() {
                let h = (5.0 * self.scale / 1.25).round().max(5.0);
                // At the end of the last row: on the left of a right-to-left sheet.
                let side = if self.rtl() { x0 + w } else { x1 };
                let (hx, hy) = (side - w / 2.0 - h / 2.0, y1 - w / 2.0 - h / 2.0);
                p.fill_rect(
                    hx - 1.0,
                    hy - 1.0,
                    h + 2.0,
                    h + 2.0,
                    Rgba(255, 255, 255, 255),
                );
                p.fill_rect(hx, hy, h, h, SEL_GREEN);
            }
            p.pop_clip();
        }
        self.paint_editor(p);
        p.pop_clip();
        // Frozen pane lines.
        if let Some(x) = self.freeze.0 {
            p.fill_rect(x, fy, 1.0, fh, FREEZE_LINE);
        }
        if let Some(y) = self.freeze.1 {
            p.fill_rect(fx, y, fw, 1.0, FREEZE_LINE);
        }
    }

    fn paint_copied(&self, p: &mut dyn Painter, right: f32, bottom: f32) {
        let Some((s, range)) = self.copied else {
            return;
        };
        if s != self.sheet {
            return;
        }
        for range in std::iter::once(range).chain(self.copied_areas.iter().copied()) {
            self.paint_marching(p, range, right, bottom);
        }
    }

    fn paint_marching(&self, p: &mut dyn Painter, range: CellRange, right: f32, bottom: f32) {
        let (gx, gy) = self.grid_origin();
        let (l, r) = self.x_span(range.first.col, range.last.col);
        let (t, b) = self.y_span(range.first.row, range.last.row);
        let dash = (3.0 * self.scale).round();
        let w = (2.0 * self.scale / 1.25).round().max(2.0);
        p.push_clip(gx, gy, right - gx, bottom - gy);
        let mut x = l;
        while x < r {
            let len = dash.min(r - x);
            p.fill_rect(x, t - 1.0, len, w, SEL_GREEN);
            p.fill_rect(x, b, len, w, SEL_GREEN);
            x += 2.0 * dash;
        }
        let mut y = t;
        while y < b {
            let len = dash.min(b - y);
            p.fill_rect(l - 1.0, y, w, len, SEL_GREEN);
            p.fill_rect(r, y, w, len, SEL_GREEN);
            y += 2.0 * dash;
        }
        p.pop_clip();
    }

    /// Left edge and width of the in-cell editor over the cell (`l`, `r`). It grows to the right;
    /// on a right-to-left sheet to the left, and the text stays at the right side.
    fn editor_box(&self, e: &Editor, l: f32, r: f32) -> (f32, f32) {
        let more = (4.0 * self.scale).round();
        let w = (e.text_w + 2.0 * self.pad() + more).max(r - l - 1.0);
        if self.rtl() {
            let w = w.min(r - self.grid_origin().0).max(1.0);
            (r - w - 1.0, w)
        } else {
            (l, w.min(self.grid_right() - l - 1.0))
        }
    }

    /// Where the text of the in-cell editor starts, from the left edge of its box.
    fn editor_text_x(&self, e: &Editor, w: f32) -> f32 {
        let pad = self.pad();
        if self.rtl() {
            (w - pad - e.text_w).max(pad).round()
        } else {
            pad
        }
    }

    fn paint_editor(&self, p: &mut dyn Painter) {
        let (Some(e), Some([l, t, r, b])) = (self.edit.as_ref(), self.active_rect) else {
            return;
        };
        let font = self.edit_font();
        let (l, w) = self.editor_box(e, l, r);
        // The cell's padding above and below; where the text starts across.
        let below = self.pad() / 2.0;
        let pad = self.editor_text_x(e, w);
        p.fill_rect(l + 1.0, t + 1.0, w, b - t - 1.0, Rgba(255, 255, 255, 255));
        let color = rgba_hex(&self.format.color).unwrap_or(Rgba(0, 0, 0, 255));
        let line_h = font.size * 1.22;
        // Bottom aligned like the cell's default vertical alignment.
        let ty = (b - below - line_h).round().max(t + 1.0);
        let shown = format!("{}{}{}", &e.text[..e.caret], e.preedit, &e.text[e.caret..]);
        p.push_clip(l + 1.0, t + 1.0, w, b - t - 1.0);
        if e.runs.is_empty() {
            p.text_font(&shown, l + 1.0 + pad, ty, &font, color);
        } else {
            for (x, range, c) in &e.runs {
                if let Some(part) = e.text.get(range.clone()) {
                    p.text_font(part, l + 1.0 + pad + x, ty, &font, c.unwrap_or(color));
                }
            }
        }

        // An AutoComplete suggestion is shown selected.
        if let Some(a) = e.auto {
            let x0 = (l + 1.0 + pad + e.auto_x).round();
            let x1 = (l + 1.0 + pad + e.text_w).round();
            p.fill_rect(
                x0,
                (t + 3.0).round(),
                x1 - x0,
                (b - t - 5.0).max(1.0),
                Rgba(0x00, 0x78, 0xd7, 255),
            );
            if let Some(rest) = e.text.get(a..) {
                p.text_font(rest, x0, ty, &font, Rgba(255, 255, 255, 255));
            }
        }
        let cx = (l + 1.0 + pad + e.caret_x).round();
        p.fill_rect(
            cx,
            (t + 3.0).round(),
            1.0,
            (b - t - 5.0).max(1.0),
            Rgba(0, 0, 0, 255),
        );
        p.pop_clip();
    }

    fn paint_headers(
        &self,
        p: &mut dyn Painter,
        (r0, c0, r1, c1): (u32, u32, u32, u32),
        full_rows: bool,
        full_cols: bool,
    ) {
        let [fx, fy, _, fh] = self.frame;
        let (gx, gy) = self.grid_origin();
        let (right, bottom) = (self.grid_right(), fy + fh);
        let rtl = self.rtl();
        // The band of the row headers: left of the cells, right of them on a right-to-left
        // sheet; the pixel next to the cells is its edge.
        let (hx, hw) = if rtl {
            (right, self.hdr_w())
        } else {
            (fx, gx - fx)
        };
        let (edge, inner) = if rtl { (hx, hx + 1.0) } else { (gx - 1.0, hx) };
        let font = Font {
            family: &self.header_font.0,
            size: (self.header_font.1 as f32 * self.k()).max(1.0),
            weight: 400,
            italic: false,
            underline: false,
        };
        let line_h = (font.size * 1.22).round();
        // Column headers.
        p.push_clip(gx, fy, right - gx, gy - fy);
        p.fill_rect(gx, fy, right - gx, gy - fy, HDR_BG);
        for c in &self.cols {
            let others = !self.object_selected
                && (self.areas.iter()).any(|a| (a.1..=a.3).contains(&c.index));
            let sel = others || (c.index >= c0 && c.index <= c1);
            let (x0, x1) = (c.start, c.line);
            if sel {
                p.fill_rect(x0, fy, x1 - x0, gy - fy, HDR_SEL_BG);
            }
            let line = if sel || full_rows {
                HDR_SEL_LINE
            } else {
                HDR_COL_LINE
            };
            let end = if rtl { x0 - 1.0 } else { x1 };
            p.fill_rect(end, fy, 1.0, gy - fy - 1.0, line);
            let label = self.col_label(c.index);
            let ink = if sel { SEL_GREEN } else { HDR_TEXT };
            // Measured: column letters sit one pixel higher than row numbers in their band.
            self.centred(
                p,
                &label,
                &font,
                (x0, x1),
                (fy - 1.0, gy - 2.0),
                line_h,
                ink,
            );
        }
        p.fill_rect(gx, gy - 1.0, right - gx, 1.0, HDR_EDGE);
        p.pop_clip();
        // Row headers.
        p.push_clip(hx, gy, hw, bottom - gy);
        p.fill_rect(hx, gy, hw, bottom - gy, HDR_BG);
        for r in &self.rows {
            let others = !self.object_selected
                && (self.areas.iter()).any(|a| (a.0..=a.2).contains(&r.index));
            let sel = others || (r.index >= r0 && r.index <= r1);
            let (y0, y1) = (r.start, r.line);
            if sel {
                p.fill_rect(hx, y0, hw, y1 - y0, HDR_SEL_BG);
            }
            let line = if sel || full_cols {
                HDR_SEL_LINE
            } else {
                HDR_ROW_LINE
            };
            p.fill_rect(inner, y1, hw - 1.0, 1.0, line);
            let ink = if sel { SEL_GREEN } else { HDR_TEXT };
            self.centred(
                p,
                &(r.index + 1).to_string(),
                &font,
                (inner, inner + hw - 1.0),
                (y0, y1),
                line_h,
                ink,
            );
        }
        p.fill_rect(edge, gy, 1.0, bottom - gy, HDR_EDGE);
        p.pop_clip();
        // Corner: select-all triangle.
        p.fill_rect(hx, fy, hw, gy - fy, HDR_BG);
        p.fill_rect(edge, fy, 1.0, gy - fy, HDR_EDGE);
        p.fill_rect(hx, gy - 1.0, hw, 1.0, HDR_EDGE);
        let s = (gy - fy - (8.0 * self.scale).round()).max(4.0);
        // Its right angle is next to the cells.
        let away = (4.0 * self.scale).round();
        let (ex, ey) = (if rtl { hx + away } else { gx - away }, gy - away);
        let leg = if rtl { -s * 0.75 } else { s * 0.75 };
        p.path(
            &[
                PathSeg::M(ex, ey - s * 0.75),
                PathSeg::L(ex, ey),
                PathSeg::L(ex - leg, ey),
                PathSeg::Z,
            ],
            Some(CORNER_MARK),
            None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn centred(
        &self,
        p: &mut dyn Painter,
        s: &str,
        font: &Font<'_>,
        (x0, x1): (f32, f32),
        (y0, y1): (f32, f32),
        line_h: f32,
        ink: Rgba,
    ) {
        let w = self.label_w(s, font);
        p.text_font(
            s,
            ((x0 + x1 - w) / 2.0).round(),
            ((y0 + y1 - line_h) / 2.0).round(),
            font,
            ink,
        );
    }

    /// Measured width of a header label ([`SheetView::measure_labels`]); an estimate of
    /// half an em per character until then.
    fn label_w(&self, s: &str, font: &Font<'_>) -> f32 {
        self.label_widths
            .get(s)
            .copied()
            .unwrap_or_else(|| s.chars().count() as f32 * font.size * 0.52)
    }

    /// Window box of a visible cell: left and top gridline, right and bottom gridline.
    pub(crate) fn cell_box(&self, r: u32, c: u32) -> Option<[f32; 4]> {
        if self.page_layout() {
            return self.layout_cell_box(r, c).map(|b| b.0);
        }
        let row = self.rows.iter().find(|s| s.index == r)?;
        let col = self.cols.iter().find(|s| s.index == c)?;
        Some([col.start - 1.0, row.start - 1.0, col.line, row.line])
    }

    /// Pixels of the window a point of the sheet takes in a cell.
    pub(crate) fn cell_point(&self, r: u32, c: u32) -> f32 {
        let page = if self.page_layout() {
            self.layout_cell_box(r, c).map_or(1.0, |b| b.1)
        } else {
            1.0
        };
        self.scale * self.zoom() * 96.0 / 72.0 * page
    }

    /// Window pixels of the point `off` (down, along) into cell (`r`, `c`), each side by itself:
    /// `None` where its row or column is not shown.
    pub(crate) fn spot(&self, (r, c): (u32, u32), off: [f32; 2]) -> (Option<f32>, Option<f32>) {
        let k = self.cell_point(r, c);
        let rtl = self.rtl();
        let along = |a: f32, b: f32| if rtl { b - off[1] * k } else { a + off[1] * k };
        if self.page_layout() {
            let cell = self.layout_cell_box(r, c).map(|b| b.0);
            return (
                cell.map(|b| along(b[0], b[2])),
                cell.map(|b| b[1] + off[0] * k),
            );
        }
        let col = self.cols.iter().find(|s| s.index == c);
        let row = self.rows.iter().find(|s| s.index == r);
        (
            col.map(|s| along(s.start, s.line)),
            row.map(|s| s.start + off[0] * k),
        )
    }

    /// Placed rows: index, first pixel, closing gridline (tests).
    #[cfg(test)]
    pub(crate) fn rows_for_test(&self) -> Vec<(u32, f32, f32)> {
        self.rows
            .iter()
            .map(|s| (s.index, s.start, s.line))
            .collect()
    }

    /// Placed columns (tests).
    #[cfg(test)]
    pub(crate) fn cols_for_test(&self) -> Vec<(u32, f32, f32)> {
        self.cols
            .iter()
            .map(|s| (s.index, s.start, s.line))
            .collect()
    }

    /// Selection frame (tests).
    #[cfg(test)]
    pub(crate) fn sel_rect_for_test(&self) -> Option<[f32; 4]> {
        self.sel_rect
    }

    /// Grid frame (tests).
    #[cfg(test)]
    pub(crate) fn frame_for_test(&self) -> [f32; 4] {
        self.frame
    }

    /// Measure the header labels now shown (call after input, with the host's text measure).
    pub fn measure_labels(&mut self, m: &dyn TextMeasure) {
        let size = (self.header_font.1 as f32 * self.k()).max(1.0);
        if size != self.label_size {
            self.label_widths.clear();
            self.label_size = size;
        }
        let font = Font {
            family: &self.header_font.0,
            size,
            weight: 400,
            italic: false,
            underline: false,
        };
        let labels: Vec<String> = self
            .cols
            .iter()
            .map(|c| self.col_label(c.index))
            .chain(self.rows.iter().map(|r| (r.index + 1).to_string()))
            .filter(|l| !self.label_widths.contains_key(l))
            .collect();
        for l in labels {
            let w = m.measure_font(&l, &font).0;
            self.label_widths.insert(l, w);
        }
        if self.label_widths.len() > 20_000 {
            self.label_widths.clear();
        }
    }
}

/// The next absolute / relative form of the cell reference (or range) touching byte `caret` of
/// formula `text`, and the caret after it: `$A$1` → `A$1` → `$A1` → `A1` → `$A$1`.
pub fn cycle_reference(text: &str, caret: usize) -> Option<(String, usize)> {
    let b = text.as_bytes();
    let part = |c: u8| c.is_ascii_alphanumeric() || c == b'$' || c == b':';
    let mut s = caret.min(b.len());
    while s > 0 && part(b[s - 1]) {
        s -= 1;
    }
    let mut e = caret.min(b.len());
    while e < b.len() && part(b[e]) {
        e += 1;
    }
    let token = text.get(s..e)?;
    // Each cell of a range: optional $, letters, optional $, digits.
    let parse = |cell: &str| -> Option<(bool, String, bool, String)> {
        let mut rest = cell;
        let abs_c = rest.starts_with('$');
        rest = rest.trim_start_matches('$');
        let letters: String = rest.chars().take_while(char::is_ascii_alphabetic).collect();
        rest = &rest[letters.len()..];
        let abs_r = rest.starts_with('$');
        rest = rest.trim_start_matches('$');
        let ok = !letters.is_empty()
            && letters.len() <= 3
            && !rest.is_empty()
            && rest.chars().all(|c| c.is_ascii_digit());
        ok.then(|| (abs_c, letters, abs_r, rest.to_owned()))
    };
    let cells: Vec<_> = token.split(':').map(parse).collect::<Option<Vec<_>>>()?;
    let (ac, _, ar, _) = cells.first()?.clone();
    // Next state from the first cell's state.
    let (nc, nr) = match (ac, ar) {
        (true, true) => (false, true),
        (false, true) => (true, false),
        (true, false) => (false, false),
        (false, false) => (true, true),
    };
    let out: Vec<String> = cells
        .iter()
        .map(|(_, l, _, d)| {
            format!(
                "{}{l}{}{d}",
                if nc { "$" } else { "" },
                if nr { "$" } else { "" }
            )
        })
        .collect();
    let new = out.join(":");
    let mut text = text.to_owned();
    text.replace_range(s..e, &new);
    Some((text, s + new.len()))
}

/// A formula's references converted between A1 and R1C1 notation relative to the cell at
/// `at` (`to_r1c1`: A1 → R1C1). Text that is not a formula, or does not parse, is kept.
pub(crate) fn convert_refs(text: &str, at: (u32, u32), to_r1c1: bool) -> String {
    use bo_formula::{ParseOptions, RefStyle};
    let Some(body) = text.strip_prefix('=') else {
        return text.to_owned();
    };
    let (from, to) = if to_r1c1 {
        (RefStyle::A1, RefStyle::R1C1)
    } else {
        (RefStyle::R1C1, RefStyle::A1)
    };
    let opts = |style| ParseOptions {
        style,
        origin_row: at.0,
        origin_col: at.1,
    };
    match bo_formula::parse_with(body, &opts(from)) {
        Ok(expr) => format!("={}", bo_formula::format_with(&expr, &opts(to))),
        Err(_) => text.to_owned(),
    }
}
