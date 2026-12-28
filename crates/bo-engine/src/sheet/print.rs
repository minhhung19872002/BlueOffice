//! Printing and PDF export of worksheets honouring the page setup
//! (ECMA-376 Part 1, §18.3.1.63 `pageSetup`: paper size, orientation, scale,
//! fitToWidth / fitToHeight with §18.3.1.65 `pageSetUpPr/@fitToPage`,
//! pageOrder, firstPageNumber / useFirstPageNumber, blackAndWhite, draft,
//! cellComments, errors; §18.3.1.62 `pageMargins`; §18.3.1.70 `printOptions`
//! (gridlines, headings, centring); §18.3.1.46 `headerFooter`; print areas
//! and print titles from the `_xlnm.Print_Area` / `_xlnm.Print_Titles`
//! defined names, §18.2.6; manual breaks §18.3.1.74 / §18.3.1.14).
//!
//! The same pagination drives the PDF export and the print preview
//! (`printPreview` command). Choices of ours where the spec is silent:
//! * each print area starts on a new page and is paginated on its own;
//! * page numbers (`&P`) and the page count (`&N`) are counted per sheet;
//! * even / first page headers follow the physical page position (1 = odd);
//! * row / column headings have the size of a row and of its number in the workbook's first
//!   font, black lines and no fill, as the reference prints them;
//! * black and white: fills become white, text and lines black, shape fills grey;
//! * draft: charts, pictures and SmartArt are left out;
//! * comments "at end": one line per comment `A1: author: text` on pages after
//!   the sheet; comments "as displayed" print nothing extra (comment
//!   visibility is not part of the model).

use super::{EngineError, Result, SheetEngine, ViewRequest, MAX_COLS, MAX_ROWS};
use bo_model::sheet::{
    letters_to_col, Cell, CellRange, CellRef, CellValue, Fill, RawAttr, Workbook, Worksheet,
};
use bo_render::{Command, DisplayList, PageList, Paint, Rgba};
use bo_sheet::geometry::{SheetGeometry, PT_PER_PX};
use bo_sheet::headerfooter::{self as hf, HfAlign, HfBase, HfContext, HfFormat};
use bo_sheet::render::{format_cell, render_viewport, RenderOptions};
use bo_sheet::viewport::{right_to_left, Viewport};

/// Printed pages of every visible sheet plus (sheet name, first page index).
pub(crate) type PrintedPages = (Vec<PageList>, Vec<(String, usize)>);

/// Points per inch.
const PT_PER_IN: f64 = 72.0;
/// Font size of end-of-sheet comment lines.
const COMMENT_SIZE: f64 = 10.0;

/// Paper size in points for `paperSize` (§18.3.1.63; default A4).
pub(super) fn paper(size: Option<u32>) -> (f64, f64) {
    match size {
        Some(1) => (612.0, 792.0),  // Letter
        Some(5) => (612.0, 1008.0), // Legal
        Some(8) => (842.0, 1191.0), // A3
        Some(11) => (420.0, 595.0), // A5
        Some(13) => (516.0, 729.0), // B5 (JIS)
        _ => (595.0, 842.0),        // A4
    }
}

/// An optional inclusive span of rows or columns.
pub(super) type Span = Option<(u32, u32)>;

/// Row span `(first, last)` and column span of `_xlnm.Print_Titles`
/// (`Sheet1!$1:$2,Sheet1!$A:$A`).
pub(super) fn parse_titles(text: &str) -> (Span, Span) {
    let mut rows = None;
    let mut cols = None;
    for part in text.split(',') {
        let addr = part
            .rsplit_once('!')
            .map_or(part, |(_, a)| a)
            .replace('$', "");
        let Some((a, b)) = addr.trim().split_once(':') else {
            continue;
        };
        if let (Ok(x), Ok(y)) = (a.parse::<u32>(), b.parse::<u32>()) {
            if x >= 1 && y >= x {
                rows = Some((x - 1, y - 1));
            }
        } else if let (Some(x), Some(y)) = (letters_to_col(a), letters_to_col(b)) {
            if y >= x {
                cols = Some((x, y));
            }
        }
    }
    (rows, cols)
}

/// `_xlnm.Print_Titles` text for title rows and / or columns (`None` when both are absent).
pub(super) fn titles_text(quoted_sheet: &str, rows: Span, cols: Span) -> Option<String> {
    let mut parts = Vec::new();
    if let Some((a, b)) = rows {
        parts.push(format!("{quoted_sheet}!${}:${}", a + 1, b + 1));
    }
    if let Some((a, b)) = cols {
        parts.push(format!(
            "{quoted_sheet}!${}:${}",
            bo_model::sheet::col_to_letters(a),
            bo_model::sheet::col_to_letters(b)
        ));
    }
    (!parts.is_empty()).then(|| parts.join(","))
}

/// Value of a preserved `pageSetup` attribute.
pub(super) fn attr<'a>(attrs: &'a [RawAttr], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

/// Sets (or removes with `None`) a preserved attribute, keeping its position.
pub(super) fn set_attr(attrs: &mut Vec<RawAttr>, name: &str, value: Option<String>) {
    match (attrs.iter().position(|(k, _)| k == name), value) {
        (Some(i), Some(v)) => attrs[i].1 = v,
        (Some(i), None) => {
            attrs.remove(i);
        }
        (None, Some(v)) => attrs.push((name.to_owned(), v)),
        (None, None) => {}
    }
}

fn attr_bool(attrs: &[RawAttr], name: &str) -> bool {
    matches!(attr(attrs, name), Some("1" | "true"))
}

/// `pageSetup/@cellComments` (§18.18 ST_CellComments).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CommentsMode {
    None,
    AtEnd,
    AsDisplayed,
}

/// Print settings of a sheet resolved from the model.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Settings {
    /// Paper width and height in points (after orientation).
    pub page: (f64, f64),
    /// Left, right, top, bottom, header, footer margins in points.
    pub margins: [f64; 6],
    /// Fit to `(wide, tall)` pages (0 = no limit), when `fitToPage` is on.
    pub fit: Option<(u32, u32)>,
    /// Scale percent (10–400).
    pub scale: u32,
    /// `pageOrder="overThenDown"`.
    pub over_then_down: bool,
    pub headings: bool,
    pub gridlines: bool,
    pub center_h: bool,
    pub center_v: bool,
    /// Number of the first page.
    pub first_page: u32,
    pub black_white: bool,
    pub draft: bool,
    /// Error replacement text (`None` = as displayed).
    pub errors: Option<String>,
    pub comments: CommentsMode,
}

impl Settings {
    /// Printable width and height of the paper inside the margins (points).
    pub(super) fn avail(&self) -> (f64, f64) {
        let [ml, mr, mt, mb, ..] = self.margins;
        let (pw, ph) = self.page;
        ((pw - ml - mr).max(36.0), (ph - mt - mb).max(36.0))
    }
}

/// Where the printed block of one page goes (see `SheetEngine::frame_box`).
struct FrameBox {
    /// Page position of the block (margins and centring applied).
    x0: f64,
    y0: f64,
    /// Heading column width / heading row height (unscaled).
    hw: f64,
    hh: f64,
    /// Repeated title columns width / title rows height (unscaled).
    tw: f64,
    th: f64,
    rows_band: Span,
    cols_band: Span,
    /// Body width / height (unscaled).
    bw: f64,
    bh: f64,
    /// Right edge of the block when the columns run from the right (§18.3.1.87).
    right: Option<f64>,
}

impl FrameBox {
    /// Page x of what starts `dx` points into the block and is `w` wide (points of the sheet).
    fn at(&self, (dx, w): (f64, f64), scale: f64) -> f64 {
        self.right
            .map_or(self.x0 + dx * scale, |right| right - (dx + w) * scale)
    }
}

/// Cells of one printed page (page layout view).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PageCells {
    pub cols: (u32, u32),
    pub rows: (u32, u32),
    pub scale: f64,
    /// Page position (points) of the top-left corner of the first body cell.
    pub origin: (f64, f64),
    /// The columns run from the right: `origin` is the right edge of the first one.
    pub rtl: bool,
    /// Place of the page: print area, pages before it across and down.
    pub at: (usize, usize, usize),
}

/// One printed page (page layout view).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PageBox {
    /// Paper width and height in points (after orientation).
    pub size: (f64, f64),
    /// Left, right, top, bottom, header, footer margins in points.
    pub margins: [f64; 6],
    /// Left and right margins of the header and footer in points.
    pub hf_sides: (f64, f64),
    /// `None` for an end-of-sheet comments page.
    pub cells: Option<PageCells>,
    /// Header and footer text (§18.3.1.46) and the pages it belongs to: `odd`, `even`, `first`.
    pub header: Option<String>,
    pub footer: Option<String>,
    pub hf: &'static str,
    /// An empty page after the printed ones.
    pub spare: bool,
}

/// Print settings of `ws`; `default_paper` for a page setup without a paper size (A4 when
/// `None`).
pub(super) fn settings_on(ws: &Worksheet, default_paper: Option<u32>) -> Settings {
    let ps = &ws.page_setup;
    let (mut pw, mut ph) = paper(ps.paper_size.or(default_paper));
    if ps.orientation.as_deref() == Some("landscape") {
        std::mem::swap(&mut pw, &mut ph);
    }
    let m = ps.margins.unwrap_or_default();
    let a = &ps.attrs;
    // §18.18 ST_PrintError: displayed / blank / dash / NA.
    let errors = match attr(a, "errors") {
        Some("blank") => Some(String::new()),
        Some("dash") => Some("--".to_owned()),
        Some("NA") => Some("#N/A".to_owned()),
        _ => None,
    };
    let comments = match attr(a, "cellComments") {
        Some("atEnd") => CommentsMode::AtEnd,
        Some("asDisplayed") => CommentsMode::AsDisplayed,
        _ => CommentsMode::None,
    };
    let first_page = if attr_bool(a, "useFirstPageNumber") {
        attr(a, "firstPageNumber")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1)
    } else {
        1
    };
    Settings {
        page: (pw, ph),
        margins: [m.left, m.right, m.top, m.bottom, m.header, m.footer].map(|v| v * PT_PER_IN),
        fit: (ws.props.fit_to_page == Some(true))
            .then(|| (ps.fit_to_width.unwrap_or(1), ps.fit_to_height.unwrap_or(1))),
        scale: ps.scale.unwrap_or(100).clamp(10, 400),
        over_then_down: attr(a, "pageOrder") == Some("overThenDown"),
        headings: ps.print_headings,
        gridlines: ps.print_grid_lines,
        center_h: ps.horizontal_centered,
        center_v: ps.vertical_centered,
        first_page,
        black_white: attr_bool(a, "blackAndWhite"),
        draft: attr_bool(a, "draft"),
        errors,
        comments,
    }
}

/// Left and right margins of the header and footer (points). §18.3.1.46
/// `headerFooter/@alignWithMargins`, on unless it says otherwise: those of the page; off: they
/// stay where they are whatever the page's are. The value is not published: 0.7 in, the side
/// margins of a new sheet.
pub(super) fn hf_sides(ws: &Worksheet, st: &Settings) -> (f64, f64) {
    const OWN: f64 = 0.7 * PT_PER_IN;
    match attr(&ws.page_setup.header_footer_attrs, "alignWithMargins") {
        Some("0" | "false") => (OWN, OWN),
        _ => (st.margins[0], st.margins[1]),
    }
}

/// Splits `first..=last` into page spans no wider than `avail` (at least
/// one entry each), honouring manual breaks (break *after* the index).
pub(super) fn spans(
    sizes: &dyn Fn(u32) -> f64,
    first: u32,
    last: u32,
    avail: f64,
    breaks: &[u32],
    slack: f64,
) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mut start = first;
    let mut acc = 0.0;
    let mut i = first;
    while i <= last {
        let s = sizes(i);
        if acc > 0.0 && acc + s > avail + slack {
            out.push((start, i - 1));
            start = i;
            acc = 0.0;
        }
        acc += s;
        if breaks.contains(&i) && i < last {
            out.push((start, i));
            start = i + 1;
            acc = 0.0;
        }
        i += 1;
    }
    if start <= last {
        out.push((start, last));
    }
    out
}

/// Inputs of [`paginate`] (all lengths in unscaled sheet points).
pub(super) struct PageInput<'a> {
    pub col_w: &'a dyn Fn(u32) -> f64,
    pub row_h: &'a dyn Fn(u32) -> f64,
    pub area: CellRange,
    /// Printable width and height of the paper (inside the margins).
    pub avail: (f64, f64),
    /// Width / height repeated on every page (title columns / rows plus headings).
    pub fixed: (f64, f64),
    pub fit: Option<(u32, u32)>,
    pub scale_pct: u32,
    pub col_breaks: &'a [u32],
    pub row_breaks: &'a [u32],
    pub over_then_down: bool,
}

/// Pages of one print area.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Pagination {
    pub scale: f64,
    /// Column spans, left to right.
    pub cols: Vec<(u32, u32)>,
    /// Row spans, top to bottom.
    pub rows: Vec<(u32, u32)>,
    /// Pages in print order as `(column span index, row span index)`.
    pub order: Vec<(usize, usize)>,
    /// Width / height repeated on every page (from [`PageInput::fixed`]).
    pub fixed: (f64, f64),
}

/// Scale and page breaks of one print area. Fitting (§18.3.1.63) uses
/// `scale = min(wide·W / (content width + wide·fixed width), tall·H / (content
/// height + tall·fixed height))`, never above 100 % nor below 10 %.
pub(super) fn paginate(p: &PageInput<'_>) -> Pagination {
    let a = p.area;
    let content_w: f64 = (a.first.col..=a.last.col).map(p.col_w).sum();
    let content_h: f64 = (a.first.row..=a.last.row).map(p.row_h).sum();
    let (aw0, ah0) = p.avail;
    let scale = if let Some((fw, fh)) = p.fit {
        let mut s: f64 = 1.0;
        if fw > 0 && content_w > 0.0 {
            let n = f64::from(fw);
            s = s.min(aw0 * n / (content_w + p.fixed.0 * n));
        }
        if fh > 0 && content_h > 0.0 {
            let n = f64::from(fh);
            s = s.min(ah0 * n / (content_h + p.fixed.1 * n));
        }
        s.clamp(0.1, 1.0)
    } else {
        f64::from(p.scale_pct.clamp(10, 400)) / 100.0
    };
    let aw = (aw0 / scale - p.fixed.0).max(10.0);
    let ah = (ah0 / scale - p.fixed.1).max(10.0);
    // Measured on the reference: at a set scale, rows that fill the page exactly (45 ×
    // 14.4 pt on 648 pt) do not fit and the last one starts the next page; a scale
    // fitted to the pages fills them to the edge.
    let slack = if p.fit.is_some() { 0.01 } else { -0.01 };
    let cols = spans(p.col_w, a.first.col, a.last.col, aw, p.col_breaks, slack);
    let rows = spans(p.row_h, a.first.row, a.last.row, ah, p.row_breaks, slack);
    let mut order = Vec::with_capacity(cols.len() * rows.len());
    if p.over_then_down {
        for r in 0..rows.len() {
            for c in 0..cols.len() {
                order.push((c, r));
            }
        }
    } else {
        for c in 0..cols.len() {
            for r in 0..rows.len() {
                order.push((c, r));
            }
        }
    }
    Pagination {
        scale,
        cols,
        rows,
        order,
        fixed: p.fixed,
    }
}

/// Areas printed for a sheet: every print area, else used cells and charts.
fn print_areas(
    wb: &Workbook,
    sheet: usize,
    ws: &Worksheet,
    geom: &bo_sheet::geometry::SheetGeometry,
) -> Vec<CellRange> {
    if let Some(pa) = &ws.print_area {
        let v: Vec<CellRange> = pa
            .split(',')
            .filter_map(|part| bo_sheet::cells::resolve_ref(wb, sheet, part.trim()))
            .map(|(_, r)| r)
            .collect();
        if !v.is_empty() {
            return v;
        }
    }
    let mut r = ws.used_range();
    for cr in object_areas(ws, geom) {
        r = Some(match r {
            Some(u) => CellRange::new(
                CellRef::new(u.first.row.min(cr.first.row), u.first.col.min(cr.first.col)),
                CellRef::new(u.last.row.max(cr.last.row), u.last.col.max(cr.last.col)),
            ),
            None => cr,
        });
    }
    // The pages start at A1 whatever is empty before the data (measured: a value in L3 alone is
    // on the second of two pages).
    r.map(|r| CellRange::new(CellRef::new(0, 0), r.last))
        .into_iter()
        .collect()
}

/// The cells under everything that lies over the sheet `ws` and is printed.
fn object_areas(ws: &Worksheet, geom: &SheetGeometry) -> Vec<CellRange> {
    // Charts, slicers, timelines and SmartArt: the cells under their anchors. An edge exactly between two
    // cells is in the second one (measured black-box: a chart that ends with column J needs the
    // page of K, one 0.6 pt narrower does not).
    let charts = ws.charts.iter().filter(|c| c.in_group.is_none());
    let frames = (charts.map(|c| (c.from, c.to, (14, 7))))
        .chain((ws.slicers.iter()).map(|s| (s.from, s.to, (9, 1))))
        .chain((ws.timelines.iter()).map(|t| (t.from, t.to, (6, 5))))
        .chain((ws.diagrams.iter()).map(|d| (d.from, d.to, (0, 0))))
        .map(|(from, to, (rows, cols))| {
            let to = to.unwrap_or(CellRef::new(from.row + rows, from.col + cols));
            CellRange::new(
                from,
                CellRef::new(to.row.max(from.row), to.col.max(from.col)),
            )
        });
    // Shapes and pictures: the cells they lie on, even in part (§20.5.2.33 twoCellAnchor).
    let shapes = ws.shape_groups.iter().filter(|s| !s.hidden).map(|s| {
        let b = bo_sheet::shapes::shape_box(s, geom);
        let end = |from: f64, size: f64| from + size.max(0.0) + 0.01;
        CellRange::new(
            CellRef::new(geom.rows.index_at(b.y), geom.cols.index_at(b.x)),
            CellRef::new(
                geom.rows.index_at(end(b.y, b.h)),
                geom.cols.index_at(end(b.x, b.w)),
            ),
        )
    });
    // Notes that print as they are shown (measured: the pages reach their boxes).
    let shown = attr(&ws.page_setup.attrs, "cellComments") == Some("asDisplayed");
    let notes = super::notes_cmd::shown_cells(ws).filter(|_| shown);
    let controls = super::formctl_print::printed_cells(ws, geom);
    (frames.chain(shapes).chain(notes).chain(controls)).collect()
}

/// Takes the pages after the last one with something on it from the end of `p`: without a print
/// area the reference does not print them (measured in its PDF files, in both page orders: values
/// in A1, A60 and L1 make three pages, in L60 instead of L1 four). A fill or a border is something;
/// gridlines, headings, headers and footers are not. Empty pages before it are printed.
fn drop_blank_end(p: &mut Pagination, over_then_down: bool, marks: impl Iterator<Item = CellRef>) {
    let span = |spans: &[(u32, u32)], at: u32| {
        let i = spans.partition_point(|s| s.1 < at);
        i.min(spans.len().saturating_sub(1))
    };
    let (across, down) = (p.cols.len(), p.rows.len());
    let last = marks
        .map(|m| {
            let (c, r) = (span(&p.cols, m.col), span(&p.rows, m.row));
            if over_then_down {
                r * across + c
            } else {
                c * down + r
            }
        })
        .max();
    p.order.truncate(last.map_or(1, |i| i + 1));
}

/// End of `span` grown by the next columns / rows while their total size stays within
/// `avail` (the page is filled up to its edge); never past `max - 1`.
pub(super) fn fill_span(size: &dyn Fn(u32) -> f64, span: (u32, u32), avail: f64, max: u32) -> u32 {
    let mut used: f64 = (span.0..=span.1).map(size).sum();
    let mut end = span.1;
    while end + 1 < max {
        let s = size(end + 1);
        if used + s > avail + 0.01 {
            break;
        }
        used += s;
        end += 1;
    }
    end
}

/// One printed page before drawing.
enum Frame {
    Cells {
        cols: (u32, u32),
        rows: (u32, u32),
        scale: f64,
        at: (usize, usize, usize),
        /// Not printed: the page layout view shows it to go on writing.
        spare: bool,
    },
    Comments(Vec<String>),
}

/// How many of `frames` are printed.
fn printed(frames: &[Frame]) -> usize {
    let spare = |f: &&Frame| matches!(f, Frame::Cells { spare: true, .. });
    frames.len() - frames.iter().filter(spare).count()
}

#[allow(clippy::cast_possible_truncation)]
fn f(v: f64) -> f32 {
    v as f32
}

/// Header / footer text of the page at `index` (0-based) for the sheet's settings.
fn hf_texts(ws: &Worksheet, index: usize) -> (Option<&str>, Option<&str>) {
    let p = &ws.page_setup;
    if p.different_first && index == 0 {
        (p.first_header.as_deref(), p.first_footer.as_deref())
    } else if p.different_odd_even && index % 2 == 1 {
        (p.even_header.as_deref(), p.even_footer.as_deref())
    } else {
        (p.odd_header.as_deref(), p.odd_footer.as_deref())
    }
}

/// Suffix of the picture shape ids of page `index`: `FIRST`, `EVEN` or none (the same
/// choice as [`hf_texts`]).
fn hf_suffix(ws: &Worksheet, index: usize) -> &'static str {
    let p = &ws.page_setup;
    if p.different_first && index == 0 {
        "FIRST"
    } else if p.different_odd_even && index % 2 == 1 {
        "EVEN"
    } else {
        ""
    }
}

/// Black-and-white printing: white fills, black text and lines, grey shape fills.
fn black_and_white(commands: &mut [Command]) {
    const BLACK: Rgba = Rgba(0, 0, 0, 255);
    for c in commands {
        match c {
            Command::FillRect { color, .. } => *color = Rgba(255, 255, 255, color.3),
            Command::Glyphs { color, .. } | Command::Line { color, .. } => *color = BLACK,
            Command::Path { fill, stroke, .. } => {
                if let Some(Paint::Solid { color }) = fill {
                    let l = (0.299 * f64::from(color.0)
                        + 0.587 * f64::from(color.1)
                        + 0.114 * f64::from(color.2))
                    .round()
                    .clamp(0.0, 255.0);
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let g = l as u8;
                    *color = Rgba(g, g, g, color.3);
                }
                if let Some(s) = stroke {
                    s.color = BLACK;
                }
            }
            _ => {}
        }
    }
}

/// Cells begin 4 dots of 600 dpi inside the margins, below and beside the headings too
/// (measured black-box, with and without grid lines).
const INSET: f64 = 0.48;

impl SheetEngine {
    /// Rows and columns of `sheet` as the pages have them.
    pub(super) fn print_geometry(&mut self, sheet: usize) -> Result<SheetGeometry> {
        let own = if self.display_ppp.is_some() {
            Some(self.printing(|e| e.geometry(sheet).cloned())?)
        } else {
            self.print_geometry.get(sheet).cloned().flatten()
        };
        let wb = self.wb.as_deref().ok_or(EngineError::NoDocument)?;
        let ws = wb
            .sheets
            .get(sheet)
            .ok_or(EngineError::PageOutOfRange(sheet))?;
        if let (Some(g), None) = (&own, self.display_ppp) {
            return Ok(g.clone());
        }
        let screen = own.unwrap_or_else(|| {
            // Without a screen of its own (and on the web, whose rows follow the browser's):
            // the rows of the screen the widths in the file were set on.
            let locale = self.locale;
            let text_of = |c: &Cell| format_cell(wb, c, &locale).text;
            let ppp = bo_sheet::geometry::page_ppp(ws, &wb.styles, &mut self.fonts);
            SheetGeometry::for_display(
                ws,
                &wb.styles,
                &mut self.fonts,
                ppp,
                &text_of,
                &mut self.row_fits,
            )
        });
        let g = screen.for_print(ws, &wb.styles, &mut self.fonts);
        if self.display_ppp.is_none() {
            self.print_geometry.resize_with(wb.sheets.len(), || None);
            self.print_geometry[sheet] = Some(g.clone());
        }
        Ok(g)
    }

    fn render_band(
        &mut self,
        sheet: usize,
        (sx, sy, w, h): (f64, f64, f64, f64),
        opts: &RenderOptions,
    ) -> Result<PageList> {
        let geom = &self.print_geometry(sheet)?;
        let wb = self.wb.as_deref().ok_or(EngineError::NoDocument)?;
        let req = ViewRequest {
            sheet,
            scroll_x: sx,
            scroll_y: sy,
            width: w,
            height: h,
        };
        let mut vp: Viewport = req.viewport();
        vp.header_width = 0.0;
        vp.header_height = 0.0;
        Ok(render_viewport(wb, sheet, geom, &vp, opts, &mut self.fonts))
    }

    /// Default font (family, size) of the workbook (first `font` of the stylesheet).
    pub(super) fn base_font(&self) -> (String, f64) {
        let font = self.wb.as_deref().and_then(|w| w.styles.fonts.first());
        (
            font.and_then(|x| x.name.clone())
                .unwrap_or_else(|| "Calibri".into()),
            font.and_then(|x| x.size).unwrap_or(11.0),
        )
    }

    /// Width of the printed row numbers up to `last_row` (0-based) and height of the printed
    /// column letters: room for three digits at least with the padding of a column (§18.3.1.13),
    /// a row of the first font, and [`INSET`] (measured black-box in Calibri 11 and 16).
    fn heading_box(&mut self, sheet: usize, last_row: u32) -> Result<(f64, f64)> {
        let row = self.print_geometry(sheet)?.metrics.default_row_height_pt;
        let (name, size) = self.base_font();
        #[allow(clippy::cast_possible_truncation)]
        let digit = match self.fonts.resolve(&name, false, false) {
            Some(face) => f64::from(self.fonts.measure(face, "0", size as f32)),
            None => size * 0.507,
        };
        let digits = (last_row + 1).to_string().len().max(3);
        let padding = 2.0 * (digit / PT_PER_PX / 4.0).ceil() + 1.0;
        #[allow(clippy::cast_precision_loss)]
        let width = digits as f64 * digit + padding * PT_PER_PX;
        Ok((width + INSET, row + INSET))
    }

    /// Values for `&D` `&T` `&Z` `&F` `&A` (from the engine clock, file and sheet names).
    fn hf_context(&self, sheet: usize) -> HfContext {
        let wb = self.wb.as_deref();
        let opts = bo_sheet::numfmt::FormatOptions {
            locale: self.locale,
            date1904: wb.is_some_and(|w| w.date1904),
        };
        let (date, time) = self.live.now().map_or_else(Default::default, |now| {
            (
                bo_sheet::numfmt::format_number(now, self.locale.short_date, &opts).text,
                bo_sheet::numfmt::format_number(now, "hh:mm", &opts).text,
            )
        });
        let (path, file) = match self.name.rfind(['/', '\\']) {
            Some(i) => (self.name[..=i].to_owned(), self.name[i + 1..].to_owned()),
            None => (String::new(), self.name.clone()),
        };
        HfContext {
            page: 0,
            pages: 0,
            date,
            time,
            path,
            file,
            sheet: wb
                .and_then(|w| w.sheets.get(sheet))
                .map(|s| s.name.clone())
                .unwrap_or_default(),
        }
    }

    /// Lines listed on the "comments at end" pages.
    fn comment_lines(&self, sheet: usize) -> Vec<String> {
        let Some(ws) = self.wb.as_deref().and_then(|w| w.sheets.get(sheet)) else {
            return Vec::new();
        };
        let mut items: Vec<(CellRef, String, String)> = ws
            .comments
            .iter()
            .map(|c| {
                (
                    c.cell,
                    c.author.clone(),
                    c.text.iter().map(|r| r.text.as_str()).collect::<String>(),
                )
            })
            .collect();
        let persons = self.wb.as_deref().map(|w| &w.persons);
        for t in &ws.threaded_comments {
            let who = persons
                .and_then(|p| p.iter().find(|p| p.id == t.person_id))
                .map(|p| p.display_name.clone())
                .unwrap_or_default();
            if !items.iter().any(|(c, _, x)| *c == t.cell && *x == t.text) {
                items.push((t.cell, who, t.text.clone()));
            }
        }
        items.sort_by_key(|(c, _, _)| (c.row, c.col));
        let mut lines = Vec::new();
        for (cell, author, text) in items {
            let mut parts = text.split('\n');
            let first = parts.next().unwrap_or_default();
            if author.is_empty() {
                lines.push(format!("{cell}: {first}"));
            } else {
                lines.push(format!("{cell}: {author}: {first}"));
            }
            lines.extend(parts.map(|p| format!("    {p}")));
        }
        lines
    }

    /// Where the cells of a page go: the page origin of the printed block
    /// (margins and centring applied) and the bands in front of the body.
    fn frame_box(
        &mut self,
        sheet: usize,
        st: &Settings,
        (c0, c1): (u32, u32),
        (r0, r1): (u32, u32),
        scale: f64,
    ) -> Result<FrameBox> {
        let ws = self.sheet(sheet)?;
        let (titles_rows, titles_cols) = ws
            .print_titles
            .as_deref()
            .map_or((None, None), parse_titles);
        let g = self.print_geometry(sheet)?;
        let width = |a: u32, b: u32| g.col_x(b + 1) - g.col_x(a);
        let height = |a: u32, b: u32| g.row_y(b + 1) - g.row_y(a);
        let (pw, ph) = st.page;
        let [ml, mr, mt, mb, ..] = st.margins;
        let (aw0, ah0) = ((pw - ml - mr).max(36.0), (ph - mt - mb).max(36.0));
        // Titles already on the page are not repeated.
        let rows_band = titles_rows.filter(|(_, b)| r0 > *b);
        let cols_band = titles_cols.filter(|(_, b)| c0 > *b);
        let th = rows_band.map_or(0.0, |(a, b)| height(a, b));
        let tw = cols_band.map_or(0.0, |(a, b)| width(a, b));
        let (hw, hh) = if st.headings {
            let last = titles_rows.map_or(r1, |(_, b)| b.max(r1));
            self.heading_box(sheet, last)?
        } else {
            (INSET, INSET)
        };
        let bw = width(c0, c1);
        let bh = height(r0, r1);
        let whole = (bw + tw + hw) * scale;
        // A sheet that runs from the right is printed from the right margin.
        let rtl = right_to_left(self.sheet(sheet)?);
        let mut x0 = if rtl { pw - mr - whole } else { ml };
        let mut y0 = mt;
        // Cells in the middle of a page stand 0.36 pt before it at any scale (measured black-box
        // at 100 and 200 %, from the left and from the right): this much counts after them.
        let after = 0.72 + INSET * scale;
        if st.center_h {
            let free = ((aw0 - whole - after) / 2.0).max(0.0);
            x0 += if rtl { -free } else { free };
        }
        if st.center_v {
            y0 += ((ah0 - (bh + th + hh) * scale - after) / 2.0).max(0.0);
        }
        Ok(FrameBox {
            right: rtl.then_some(x0 + whole),
            x0,
            y0,
            hw,
            hh,
            tw,
            th,
            rows_band,
            cols_band,
            bw,
            bh,
        })
    }

    /// Pagination of every print area of `sheet` (§18.2.6 `_xlnm.Print_Area`, else
    /// the used range), in print order.
    pub(super) fn paginations(
        &mut self,
        sheet: usize,
        st: &Settings,
    ) -> Result<Vec<(CellRange, Pagination)>> {
        let geom = self.print_geometry(sheet)?;
        let wb = self.wb()?;
        let mut areas = print_areas(wb, sheet, self.sheet(sheet)?, &geom);
        if self.sheet(sheet)?.print_area.is_none() {
            for a in &mut areas {
                a.last.col = self.text_reach(sheet, &geom, *a)?;
            }
        }
        self.paginate_areas(sheet, st, areas)
    }

    /// Last column of `area` or, further on, the last one that text running over the edge of
    /// its cell lies on: without a print area the reference prints up to there.
    fn text_reach(&mut self, sheet: usize, geom: &SheetGeometry, area: CellRange) -> Result<u32> {
        let locale = self.locale;
        let wb = self.wb.as_deref().ok_or(EngineError::NoDocument)?;
        let ws = wb
            .sheets
            .get(sheet)
            .ok_or(EngineError::PageOutOfRange(sheet))?;
        let edge = geom.col_x(area.last.col + 1);
        let rtl = right_to_left(ws);
        let mut reach = edge;
        let mut cells = ws
            .cells
            .iter()
            .filter(|(_, c)| c.value != CellValue::Empty)
            .peekable();
        while let Some((&(row, col), cell)) = cells.next() {
            // Only the last cell of a row has nothing beside it.
            if cells.peek().is_some_and(|((r, _), _)| *r == row) {
                continue;
            }
            let chars = match &cell.value {
                CellValue::Text(t) => t.chars().count(),
                CellValue::RichText(runs) => runs.iter().map(|r| r.text.chars().count()).sum(),
                _ => continue,
            };
            let xf = wb.styles.xf(cell.style);
            let size = xf
                .and_then(|x| wb.styles.fonts.get(x.font_id as usize)?.size)
                .unwrap_or(11.0);
            let (x, own) = (geom.col_x(col), geom.col_width(col));
            let align = xf.and_then(|x| x.alignment.clone()).unwrap_or_default();
            // Letters are not wider than high: most texts need no measuring.
            let room = reach - x - f64::from(align.indent.unwrap_or(0)) * geom.metrics.indent_pt;
            if chars as f64 * size * 1.2 + 6.0 < room
                || align.wrap_text
                || align.text_rotation.is_some_and(|r| r != 0)
                || geom.row_height(row) <= 0.0
                || own <= 0.0
                || ws.merge_at(CellRef::new(row, col)).is_some()
            {
                continue;
            }
            let (w, _) = bo_sheet::render::measure_cell(
                wb,
                cell,
                &mut self.fonts,
                &locale,
                geom.metrics,
                own,
            );
            // The width has 6 px of padding, half of it before the text.
            let pad = 4.5;
            reach = reach.max(match align.horizontal.as_deref() {
                None | Some("general") => x + w - pad / 2.0,
                Some("left") if !rtl => x + w - pad / 2.0,
                Some("right") if rtl => x + w - pad / 2.0,
                Some("center") => x + (own + w - pad) / 2.0,
                _ => continue,
            });
        }
        if reach <= edge {
            return Ok(area.last.col);
        }
        let mut last = area.last.col;
        while last + 1 < MAX_COLS && geom.col_x(last + 1) < reach {
            last += 1;
        }
        Ok(last)
    }

    /// Pagination of `areas` of `sheet` with its print settings.
    fn paginate_areas(
        &mut self,
        sheet: usize,
        st: &Settings,
        areas: Vec<CellRange>,
    ) -> Result<Vec<(CellRange, Pagination)>> {
        let ws = self.sheet(sheet)?;
        let (titles_rows, titles_cols) = ws
            .print_titles
            .as_deref()
            .map_or((None, None), parse_titles);
        let col_breaks = ws.page_setup.col_breaks.clone();
        let row_breaks = ws.page_setup.row_breaks.clone();
        let g = self.print_geometry(sheet)?;
        let width = |a: u32, b: u32| g.col_x(b + 1) - g.col_x(a);
        let height = |a: u32, b: u32| g.row_y(b + 1) - g.row_y(a);
        let avail = st.avail();
        let mut out = Vec::new();
        for area in areas {
            let last_row = titles_rows.map_or(area.last.row, |(_, b)| b.max(area.last.row));
            let (hw, hh) = if st.headings {
                self.heading_box(sheet, last_row)?
            } else {
                (0.0, 0.0)
            };
            let fixed = (
                titles_cols.map_or(0.0, |(a, b)| width(a, b)) + hw,
                titles_rows.map_or(0.0, |(a, b)| height(a, b)) + hh,
            );
            let p = paginate(&PageInput {
                col_w: &|c| g.col_width(c),
                row_h: &|r| g.row_height(r),
                area,
                avail,
                fixed,
                fit: st.fit,
                scale_pct: st.scale,
                col_breaks: &col_breaks,
                row_breaks: &row_breaks,
                over_then_down: st.over_then_down,
            });
            out.push((area, p));
        }
        Ok(out)
    }

    /// The last cells of everything a page of `ws` shows: values with the text running over
    /// their edge, fills and borders, coloured ranges and objects. Rather one too many: a page is
    /// left out only when it is empty for certain.
    fn marks(
        &mut self,
        sheet: usize,
        geom: &SheetGeometry,
        pages: &[(u32, u32)],
    ) -> Result<Vec<CellRef>> {
        let locale = self.locale;
        let wb = self.wb.as_deref().ok_or(EngineError::NoDocument)?;
        let ws = (wb.sheets.get(sheet)).ok_or(EngineError::PageOutOfRange(sheet))?;
        let styles = &wb.styles;
        // Styles that show on an empty cell.
        let shown: Vec<bool> = (styles.cell_xfs.iter())
            .map(|x| {
                let fill = styles.fills.get(x.fill_id as usize);
                let border = styles.borders.get(x.border_id as usize);
                fill.is_some_and(|f| match f {
                    Fill::Pattern(p) => p.pattern.as_deref().is_some_and(|p| p != "none"),
                    Fill::Gradient(_) => true,
                }) || border.is_some_and(|b| {
                    [&b.left, &b.right, &b.top, &b.bottom, &b.diagonal]
                        .into_iter()
                        .any(|e| e.style.as_deref().is_some_and(|s| s != "none"))
                })
            })
            .collect();
        let mut marks: Vec<CellRef> = object_areas(ws, geom).iter().map(|r| r.last).collect();
        marks.extend(ws.tables.iter().map(|t| t.range.last));
        marks.extend(ws.pivots.iter().map(|p| p.location.last));
        marks.extend(
            (ws.sparkline_groups.iter())
                .flat_map(|g| &g.sparklines)
                .map(|s| s.location),
        );
        // Colours by a rule may be on empty cells as well, as far as cells were used.
        if let Some(used) = ws.used_range() {
            let rules = ws.conditional_formats.iter().flat_map(|c| &c.sqref);
            marks.extend(
                rules
                    .filter(|r| r.first.row <= used.last.row && r.first.col <= used.last.col)
                    .map(|r| {
                        CellRef::new(r.last.row.min(used.last.row), r.last.col.min(used.last.col))
                    }),
            );
        }
        for (&(row, col), cell) in &ws.cells {
            let looks = shown.get(cell.style as usize).copied().unwrap_or(false);
            let chars = match &cell.value {
                CellValue::Empty if !looks => continue,
                CellValue::Text(t) => t.chars().count(),
                CellValue::RichText(runs) => runs.iter().map(|r| r.text.chars().count()).sum(),
                _ => 0,
            };
            let mut last = CellRef::new(row, col);
            // Letters are not wider than high: most texts need no measuring.
            let xf = styles.xf(cell.style);
            let size = xf
                .and_then(|x| styles.fonts.get(x.font_id as usize)?.size)
                .unwrap_or(11.0);
            let at = |reach: f64| geom.cols.index_at(geom.col_x(col) + reach).max(col);
            let same = |c: u32| pages.iter().any(|p| p.0 <= col && c <= p.1);
            let turned = xf
                .and_then(|x| x.alignment.as_ref())
                .is_some_and(|a| a.wrap_text || a.text_rotation.is_some_and(|r| r != 0));
            if chars > 0 && !turned && !same(at(chars as f64 * size * 1.2 + 6.0)) {
                let own = geom.col_width(col);
                let fonts = &mut self.fonts;
                let (w, _) =
                    bo_sheet::render::measure_cell(wb, cell, fonts, &locale, geom.metrics, own);
                last.col = at(w);
            }
            marks.push(last);
        }
        marks.extend(
            ws.merges
                .iter()
                .filter(|m| ws.cells.contains_key(&(m.first.row, m.first.col)))
                .map(|m| m.last),
        );
        Ok(marks)
    }

    /// Pages of one sheet in print order (cells pages, then comments pages).
    fn frames(&mut self, sheet: usize, st: &Settings) -> Result<Vec<Frame>> {
        self.frames_for(sheet, st, false)
    }

    /// Pages of one sheet; with `layout` (page layout view) and no set print area the pages
    /// are full of cells: they start at A1 (an empty sheet shows one page of empty cells)
    /// and the last page across / down takes the columns / rows that still fit on the
    /// paper — the grid continues to the page edge, as in a spreadsheet's page layout view.
    fn frames_for(&mut self, sheet: usize, st: &Settings, layout: bool) -> Result<Vec<Frame>> {
        let avail = st.avail();
        let mut out = Vec::new();
        let mut pags = self.paginations(sheet, st)?;
        let mut spares = Vec::new();
        if layout && self.sheet(sheet)?.print_area.is_none() {
            // The first page starts at A1 (the used range may start further in).
            let last = pags
                .iter()
                .map(|(a, _)| a.last)
                .fold(CellRef::new(0, 0), |m, c| {
                    CellRef::new(m.row.max(c.row), m.col.max(c.col))
                });
            let area = CellRange::new(CellRef::new(0, 0), last);
            pags = self.paginate_areas(sheet, st, vec![area])?;
            let g = self.print_geometry(sheet)?;
            for (_, p) in &mut pags {
                let aw = (avail.0 / p.scale - p.fixed.0).max(10.0);
                let ah = (avail.1 / p.scale - p.fixed.1).max(10.0);
                if let Some(span) = p.cols.last_mut() {
                    span.1 = fill_span(&|c| g.col_width(c), *span, aw, MAX_COLS);
                }
                if let Some(span) = p.rows.last_mut() {
                    span.1 = fill_span(&|r| g.row_height(r), *span, ah, MAX_ROWS);
                }
                // A row and a column of empty pages after the last ones.
                let next = |spans: &[(u32, u32)], size: &dyn Fn(u32) -> f64, avail, max| {
                    let at = spans.last().map_or(0, |s| s.1 + 1);
                    (at < max).then(|| (at, fill_span(size, (at, at), avail, max)))
                };
                let (nc, nr) = (p.cols.len(), p.rows.len());
                let across = next(&p.cols, &|c| g.col_width(c), aw, MAX_COLS);
                let below = next(&p.rows, &|r| g.row_height(r), ah, MAX_ROWS);
                let cols: Vec<_> = p.cols.iter().copied().chain(across).collect();
                let rows: Vec<_> = p.rows.iter().copied().chain(below).collect();
                for (c, &cols) in cols.iter().enumerate() {
                    for (r, &rows) in rows.iter().enumerate() {
                        if c >= nc || r >= nr {
                            spares.push(Frame::Cells {
                                cols,
                                rows,
                                scale: p.scale,
                                at: (0, c, r),
                                spare: true,
                            });
                        }
                    }
                }
            }
        } else if self.sheet(sheet)?.print_area.is_none() {
            // Repeated titles are on every page.
            if self.sheet(sheet)?.print_titles.is_none() {
                let g = self.print_geometry(sheet)?;
                for (_, p) in &mut pags {
                    let marks = self.marks(sheet, &g, &p.cols)?;
                    drop_blank_end(p, st.over_then_down, marks.into_iter());
                }
            }
        }
        for (area, (_, p)) in pags.into_iter().enumerate() {
            for (c, r) in p.order {
                out.push(Frame::Cells {
                    cols: p.cols[c],
                    rows: p.rows[r],
                    scale: p.scale,
                    at: (area, c, r),
                    spare: false,
                });
            }
        }
        if st.comments == CommentsMode::AtEnd {
            let lines = self.comment_lines(sheet);
            let per_page = ((avail.1 / (COMMENT_SIZE * 1.2)).floor() as usize).max(1);
            for chunk in lines.chunks(per_page) {
                out.push(Frame::Comments(chunk.to_vec()));
            }
        }
        out.extend(spares);
        Ok(out)
    }

    /// Page layout of a sheet (SHEET-VIEW-001 page layout view): paper size,
    /// margins and, for pages of cells, the cell spans, the scale and the page
    /// position of the first body cell; the printed pages, then with `spare` the empty ones
    /// around them.
    pub(super) fn page_layout(&mut self, sheet: usize, spare: bool) -> Result<Vec<PageBox>> {
        let st = settings_on(self.sheet(sheet)?, self.paper_unless_set());
        let frames = self.frames_for(sheet, &st, true)?;
        let print = printed(&frames);
        let shown = if spare { frames.len() } else { print };
        let mut out = Vec::with_capacity(shown);
        for (i, fr) in frames.iter().take(shown).enumerate() {
            let cells = match fr {
                Frame::Cells {
                    cols,
                    rows,
                    scale,
                    at,
                    ..
                } => {
                    let b = self.frame_box(sheet, &st, *cols, *rows, *scale)?;
                    Some(PageCells {
                        cols: *cols,
                        rows: *rows,
                        scale: *scale,
                        origin: (
                            b.at((b.hw + b.tw, 0.0), *scale),
                            b.y0 + (b.hh + b.th) * scale,
                        ),
                        rtl: b.right.is_some(),
                        at: *at,
                    })
                }
                Frame::Comments(_) => None,
            };
            let ws = self.sheet(sheet)?;
            let (header, footer) = hf_texts(ws, i);
            out.push(PageBox {
                size: st.page,
                margins: st.margins,
                hf_sides: hf_sides(ws, &st),
                cells,
                header: header.map(str::to_owned),
                footer: footer.map(str::to_owned),
                spare: i >= print,
                hf: match hf_suffix(ws, i) {
                    "FIRST" => "first",
                    "EVEN" => "even",
                    _ => "odd",
                },
            });
        }
        Ok(out)
    }

    /// Draws one page of `sheet`.
    #[allow(clippy::too_many_lines, clippy::too_many_arguments)]
    fn draw_frame(
        &mut self,
        sheet: usize,
        st: &Settings,
        frame: &Frame,
        index: usize,
        pages: usize,
        opts: &RenderOptions,
    ) -> Result<PageList> {
        let (pw, ph) = st.page;
        let [ml, mr, mt, mb, mh, mf] = st.margins;
        let (aw0, ah0) = ((pw - ml - mr).max(36.0), (ph - mt - mb).max(36.0));
        let (font, size) = self.base_font();
        let theme = self.wb.as_deref().and_then(|w| w.theme.clone());
        let mut commands = Vec::new();
        let mut page_scale = 1.0;
        match frame {
            Frame::Cells {
                cols: (c0, c1),
                rows: (r0, r1),
                scale,
                ..
            } => {
                let (c0, c1, r0, r1, scale) = (*c0, *c1, *r0, *r1, *scale);
                page_scale = scale;
                let g = self.print_geometry(sheet)?;
                let width = |a: u32, b: u32| g.col_x(b + 1) - g.col_x(a);
                let height = |a: u32, b: u32| g.row_y(b + 1) - g.row_y(a);
                let block = self.frame_box(sheet, st, (c0, c1), (r0, r1), scale)?;
                let FrameBox {
                    x0,
                    y0,
                    hw,
                    hh,
                    tw,
                    th,
                    rows_band,
                    cols_band,
                    bw,
                    bh,
                    right,
                } = block;
                // Local (unscaled) origin of the cells, right / below the headings.
                let lx = hw;
                let ly = hh;
                let place = |eng: &mut SheetEngine,
                             commands: &mut Vec<Command>,
                             (sx, sy, w, h): (f64, f64, f64, f64),
                             dx: f64,
                             dy: f64|
                 -> Result<()> {
                    if w <= 0.0 || h <= 0.0 {
                        return Ok(());
                    }
                    let mut band = eng.render_band(sheet, (sx, sy, w, h), opts)?;
                    let (px, py) = (block.at((dx, w), scale), y0 + dy * scale);
                    commands.push(Command::PushClip {
                        x: f(px),
                        y: f(py),
                        w: f(w * scale),
                        h: f(h * scale),
                    });
                    commands.push(Command::PushTransform {
                        m: [f(scale), 0.0, 0.0, f(scale), f(px), f(py)],
                    });
                    commands.append(&mut band.commands);
                    if !st.draft {
                        commands.extend(eng.controls_drawn(sheet, (sx, sy, w, h))?);
                    }
                    if st.comments == CommentsMode::AsDisplayed {
                        commands.extend(eng.notes_drawn(sheet, (sx, sy, w, h))?);
                    }
                    commands.push(Command::PopTransform);
                    commands.push(Command::PopClip);
                    Ok(())
                };
                let (bx, by) = (lx + tw, ly + th);
                place(
                    self,
                    &mut commands,
                    (g.col_x(c0), g.row_y(r0), bw, bh),
                    bx,
                    by,
                )?;
                if let Some((a, b)) = rows_band {
                    place(
                        self,
                        &mut commands,
                        (g.col_x(c0), g.row_y(a), bw, height(a, b)),
                        bx,
                        ly,
                    )?;
                }
                if let Some((a, b)) = cols_band {
                    place(
                        self,
                        &mut commands,
                        (g.col_x(a), g.row_y(r0), width(a, b), bh),
                        lx,
                        by,
                    )?;
                }
                if let (Some((ra, rb)), Some((ca, cb))) = (rows_band, cols_band) {
                    place(
                        self,
                        &mut commands,
                        (g.col_x(ca), g.row_y(ra), width(ca, cb), height(ra, rb)),
                        lx,
                        ly,
                    )?;
                }
                if opts.paper && (st.gridlines || st.headings) {
                    // Printed grid lines and headings have a frame of 8 dots of 600 dpi around them, its
                    // far edges 4 dots past the last line (measured black-box).
                    let (t, past) = (0.96, INSET);
                    let w = (hw + tw + bw) * scale + past;
                    let h = (hh + th + bh) * scale + past;
                    for (x, y, w, h) in [
                        (x0, y0, w, t),
                        (x0, y0 + h - t, w, t),
                        (x0, y0, t, h),
                        (x0 + w - t, y0, t, h),
                    ] {
                        commands.push(Command::FillRect {
                            x: f(x),
                            y: f(y),
                            w: f(w),
                            h: f(h),
                            color: Rgba(0, 0, 0, 255),
                        });
                    }
                }
                if st.headings {
                    // §18.3.1.70 printOptions/@headings: column letters and row numbers.
                    let mut cols = Vec::new();
                    if let Some((a, b)) = cols_band {
                        cols.push((a, b, lx));
                    }
                    cols.push((c0, c1, bx));
                    let mut rows = Vec::new();
                    if let Some((a, b)) = rows_band {
                        rows.push((a, b, ly));
                    }
                    rows.push((r0, r1, by));
                    let base = HfBase {
                        font: &font,
                        size,
                        theme: None,
                        scale: 1.0,
                    };
                    let all = hw + tw + bw;
                    let mut local = Vec::new();
                    let mut label = |(x, y, w, h): (f64, f64, f64, f64), label: String| {
                        let x = if right.is_some() { all - x - w } else { x };
                        local.extend(hf::draw(
                            &mut self.fonts,
                            &[(HfFormat::default(), label)],
                            &base,
                            HfAlign::Center,
                            x + w / 2.0,
                            y + (h - size * 1.2) / 2.0,
                        ));
                    };
                    // Black lines of 8 dots of 600 dpi around the headings whatever the scale,
                    // in the middle of the grid's own lines, and nothing behind the labels
                    // (measured black-box).
                    let t = 0.96;
                    let mut lines = Vec::new();
                    let down = |x: f64, len: f64| {
                        let x = if right.is_some() { all - x } else { x };
                        (x0 + x * scale - t / 2.0, y0, t, len * scale)
                    };
                    let across = |y: f64, len: f64| {
                        let x = if right.is_some() { all - len } else { 0.0 };
                        (x0 + x * scale, y0 + y * scale - t / 2.0, len * scale, t)
                    };
                    lines.push(down(hw, hh + th + bh));
                    lines.push(across(hh, all));
                    for (a, b, x) in cols {
                        let mut cx = x;
                        for c in a..=b {
                            let w = g.col_width(c);
                            if w > 0.0 {
                                label((cx, 0.0, w, hh), bo_model::sheet::col_to_letters(c));
                                lines.push(down(cx + w, hh));
                            }
                            cx += w;
                        }
                    }
                    for (a, b, y) in rows {
                        let mut cy = y;
                        for r in a..=b {
                            let h = g.row_height(r);
                            if h > 0.0 {
                                label((0.0, cy, hw, h), (r + 1).to_string());
                                lines.push(across(cy + h, hw));
                            }
                            cy += h;
                        }
                    }
                    for (x, y, w, h) in lines {
                        commands.push(Command::FillRect {
                            x: f(x),
                            y: f(y),
                            w: f(w),
                            h: f(h),
                            color: Rgba(0, 0, 0, 255),
                        });
                    }
                    commands.push(Command::PushTransform {
                        m: [f(scale), 0.0, 0.0, f(scale), f(x0), f(y0)],
                    });
                    commands.append(&mut local);
                    commands.push(Command::PopTransform);
                }
            }
            Frame::Comments(lines) => {
                let base = HfBase {
                    font: &font,
                    size: COMMENT_SIZE,
                    theme: None,
                    scale: 1.0,
                };
                commands.push(Command::PushClip {
                    x: f(ml),
                    y: f(mt),
                    w: f(aw0),
                    h: f(ah0),
                });
                let mut y = mt;
                for l in lines {
                    let runs = vec![(HfFormat::default(), l.clone())];
                    commands.extend(hf::draw(
                        &mut self.fonts,
                        &runs,
                        &base,
                        HfAlign::Left,
                        ml,
                        y,
                    ));
                    y += COMMENT_SIZE * 1.2;
                }
                commands.push(Command::PopClip);
            }
        }
        // §18.3.1.46 headerFooter: header top at the header margin, footer bottom
        // at the footer margin; `scaleWithDoc` (default on) scales the text.
        let ws = self.sheet(sheet)?;
        let (hl, hr) = hf_sides(ws, st);
        let (head, foot) = hf_texts(ws, index);
        let (head, foot) = (head.map(hf::parse), foot.map(hf::parse));
        // `&G` pictures (§18.3.1.50 legacyDrawingHF): the section's VML shape.
        let pictures = self
            .wb
            .as_deref()
            .map(|wb| bo_xlsx::hfpicture::pictures(ws, &wb.opaque.parts))
            .unwrap_or_default();
        let suffix = hf_suffix(ws, index);
        let scale_with_doc = attr(&ws.page_setup.header_footer_attrs, "scaleWithDoc")
            .is_none_or(|v| v == "1" || v == "true");
        let mut ctx = self.hf_context(sheet);
        ctx.page = st.first_page + u32::try_from(index).unwrap_or(0);
        ctx.pages = u32::try_from(pages).unwrap_or(u32::MAX);
        let base = HfBase {
            font: &font,
            size,
            theme: theme.as_ref(),
            scale: if scale_with_doc { page_scale } else { 1.0 },
        };
        for (text, header) in [(head, true), (foot, false)] {
            let Some(text) = text else { continue };
            for (sec, align, x, letter) in [
                (&text.left, HfAlign::Left, hl, 'L'),
                (&text.center, HfAlign::Center, (hl + pw - hr) / 2.0, 'C'),
                (&text.right, HfAlign::Right, pw - hr, 'R'),
            ] {
                let runs = hf::expand(sec, &ctx);
                let id = format!("{letter}{}{suffix}", if header { 'H' } else { 'F' });
                let picture = pictures
                    .iter()
                    .find(|p| p.section == id)
                    .filter(|_| sec.iter().any(|p| p.field == hf::HfField::Picture));
                if runs.is_empty() && picture.is_none() {
                    continue;
                }
                // Our layout: the picture sits on its own above the section's text (header)
                // or below it (footer), aligned like the section, at its printed size
                // scaled like the text.
                let (pw_pt, ph_pt) = picture.map_or((0.0, 0.0), |p| {
                    (p.width * base.scale, p.height * base.scale)
                });
                let text_h = if runs.is_empty() {
                    0.0
                } else {
                    hf::height(&runs, &base)
                };
                if let Some(p) = picture {
                    let px = match align {
                        HfAlign::Left => x,
                        HfAlign::Center => x - pw_pt / 2.0,
                        HfAlign::Right => x - pw_pt,
                    };
                    let py = if header { mh } else { ph - mf - ph_pt };
                    commands.push(Command::Image {
                        x: f(px),
                        y: f(py),
                        w: f(pw_pt),
                        h: f(ph_pt),
                        image: p.image_part.clone(),
                        crop: None,
                        rotation: 0.0,
                    });
                }
                if runs.is_empty() {
                    continue;
                }
                let top = if header {
                    mh + ph_pt
                } else {
                    ph - mf - ph_pt - text_h
                };
                commands.extend(hf::draw(&mut self.fonts, &runs, &base, align, x, top));
            }
        }
        if st.draft {
            commands.retain(|c| !matches!(c, Command::Image { .. }));
        }
        if st.black_white {
            black_and_white(&mut commands);
        }
        Ok(PageList {
            width: f(pw),
            height: f(ph),
            commands,
        })
    }

    /// The printed pages of one sheet (empty when there is nothing to print).
    pub(crate) fn print_pages(&mut self, sheet: usize) -> Result<Vec<PageList>> {
        let st = settings_on(self.sheet(sheet)?, self.paper_unless_set());
        let frames = self.frames(sheet, &st)?;
        let opts = self.print_options(&st);
        let n = frames.len();
        frames
            .iter()
            .enumerate()
            .map(|(i, fr)| self.draw_frame(sheet, &st, fr, i, n, &opts))
            .collect()
    }

    /// Render options of printed pages. Objects changed since the screen was last drawn (or never
    /// drawn, in a program without one) are drawn again first.
    fn print_options(&mut self, st: &Settings) -> RenderOptions {
        self.refresh_drawings();
        let drawings = if st.draft {
            std::sync::Arc::default()
        } else {
            self.live_drawings()
        };
        RenderOptions {
            locale: self.locale,
            now: self.live.now(),
            gridlines: Some(st.gridlines),
            headers: Some(false),
            ignore_frozen: true,
            paper: true,
            charts: !st.draft,
            frames: !st.draft,
            drawings,
            error_text: st.errors.clone(),
            images: self.web_images.states(),
            ..RenderOptions::default()
        }
    }

    /// Print preview: page count of `sheet` and the display list of page `page`
    /// (only that page is drawn). With `layout` (page layout view) the pages are the
    /// full-page grid of [`SheetEngine::frames_for`] and the sheet's own gridlines show
    /// as on screen.
    pub(crate) fn print_preview(
        &mut self,
        sheet: usize,
        page: usize,
        layout: bool,
    ) -> Result<serde_json::Value> {
        let st = settings_on(self.sheet(sheet)?, self.paper_unless_set());
        let frames = self.frames_for(sheet, &st, layout)?;
        let n = printed(&frames);
        let mut opts = self.print_options(&st);
        opts.paper = !layout;
        opts.pivot_buttons = layout.then_some(true);
        if layout && !st.gridlines {
            // §18.3.1.87 sheetView/@showGridLines decides, as in the normal view.
            opts.gridlines = None;
        }
        let page = page.min(frames.len().saturating_sub(1));
        let p = match frames.get(page) {
            Some(fr) => Some(self.draw_frame(sheet, &st, fr, page, n, &opts)?),
            None => None,
        };
        Ok(serde_json::json!({ "pages": n, "page": p }))
    }

    /// Printed pages of `sheets` in order (File › Print of the native BlueSheet: the active
    /// sheet or the entire workbook), or of `selection` on the first of them (Print
    /// Selection: the selection takes the place of the print area, §18.2.6
    /// `_xlnm.Print_Area`, for this job only). Hidden sheets print nothing.
    pub fn print_job_pages(
        &mut self,
        sheets: &[usize],
        selection: Option<CellRange>,
    ) -> Result<Vec<PageList>> {
        self.printing(|e| {
            let mut out = Vec::new();
            for (i, &sheet) in sheets.iter().enumerate() {
                if e.info()?.sheets.get(sheet).is_some_and(|s| s.hidden) {
                    continue;
                }
                match selection.filter(|_| i == 0) {
                    Some(range) => {
                        let wb = e.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
                        let ws = wb.sheets.get_mut(sheet).ok_or(EngineError::NoDocument)?;
                        let kept = ws.print_area.replace(range.to_string());
                        let pages = e.print_pages(sheet);
                        if let Some(ws) = e.wb.as_deref_mut().and_then(|w| w.sheets.get_mut(sheet))
                        {
                            ws.print_area = kept;
                        }
                        out.extend(pages?);
                    }
                    None => out.extend(e.print_pages(sheet)?),
                }
            }
            Ok(out)
        })
    }

    /// Print preview of a [`SheetEngine::print_job_pages`] job: the number of pages and the
    /// display list of page `page` only (the others are paginated, not drawn).
    pub fn print_job_preview(
        &mut self,
        sheets: &[usize],
        selection: Option<CellRange>,
        page: usize,
    ) -> Result<(usize, Option<PageList>)> {
        self.printing(|e| {
            let mut total = 0;
            let mut shown = None;
            for (i, &sheet) in sheets.iter().enumerate() {
                if e.info()?.sheets.get(sheet).is_some_and(|s| s.hidden) {
                    continue;
                }
                let sel = selection.filter(|_| i == 0);
                let kept = match sel {
                    Some(range) => {
                        let wb = e.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
                        let ws = wb.sheets.get_mut(sheet).ok_or(EngineError::NoDocument)?;
                        Some(ws.print_area.replace(range.to_string()))
                    }
                    None => None,
                };
                let r = (|| -> Result<()> {
                    let st = settings_on(e.sheet(sheet)?, e.paper_unless_set());
                    let frames = e.frames(sheet, &st)?;
                    let n = frames.len();
                    if shown.is_none() && page >= total && page < total + n {
                        let opts = e.print_options(&st);
                        let k = page - total;
                        shown = Some(e.draw_frame(sheet, &st, &frames[k], k, n, &opts)?);
                    }
                    total += n;
                    Ok(())
                })();
                if let Some(kept) = kept {
                    if let Some(ws) = e.wb.as_deref_mut().and_then(|w| w.sheets.get_mut(sheet)) {
                        ws.print_area = kept;
                    }
                }
                r?;
            }
            Ok((total, shown))
        })
    }

    /// Display lists of pages `pages` of `sheet` in the page layout view (the native page
    /// layout view draws only the pages it shows; see [`SheetEngine::print_preview`]).
    pub fn page_layout_lists(
        &mut self,
        sheet: usize,
        pages: &[usize],
    ) -> Result<Vec<(usize, PageList)>> {
        self.printing(|e| e.page_layout_lists_at(sheet, pages))
    }

    fn page_layout_lists_at(
        &mut self,
        sheet: usize,
        pages: &[usize],
    ) -> Result<Vec<(usize, PageList)>> {
        let st = settings_on(self.sheet(sheet)?, self.paper_unless_set());
        let frames = self.frames_for(sheet, &st, true)?;
        let n = printed(&frames);
        let mut opts = self.print_options(&st);
        opts.paper = false;
        opts.pivot_buttons = Some(true);
        if !st.gridlines {
            opts.gridlines = None;
        }
        let mut out = Vec::with_capacity(pages.len());
        for &i in pages {
            if let Some(fr) = frames.get(i) {
                out.push((i, self.draw_frame(sheet, &st, fr, i, n, &opts)?));
            }
        }
        Ok(out)
    }

    /// Printed pages of every visible sheet, with each sheet's name and first
    /// page index (sheets without pages are left out of the list of firsts).
    pub(crate) fn printed_pages(&mut self) -> Result<PrintedPages> {
        let n = self.wb()?.sheets.len();
        let mut pages = Vec::new();
        let mut firsts = Vec::new();
        for sheet in 0..n {
            if self.info()?.sheets.get(sheet).is_some_and(|s| s.hidden) {
                continue;
            }
            let more = self.print_pages(sheet)?;
            if !more.is_empty() {
                firsts.push((self.wb()?.sheets[sheet].name.clone(), pages.len()));
            }
            pages.extend(more);
        }
        if pages.is_empty() {
            pages.push(PageList {
                width: 595.0,
                height: 842.0,
                commands: Vec::new(),
            });
        }
        Ok((pages, firsts))
    }

    /// PDF of every visible sheet laid out by its page setup, with the export
    /// choices set by `setPdfExport` (CORE-FMT-002).
    pub fn export_pdf(&mut self) -> Result<Vec<u8>> {
        if self.pdf_export != bo_pdf::ExportChoices::default() {
            let c = self.pdf_export;
            return self.export_pdf_with(&c);
        }
        let (pages, _) = self.printed_pages()?;
        // Pictures in cells and IMAGE pictures (SHEET-CELL-001).
        let images = self.media_of(&pages);
        bo_pdf::write_pdf_with_images(
            &DisplayList { pages },
            &self.fonts,
            &bo_pdf::PdfMeta {
                title: Some(self.name.clone()),
            },
            &images,
        )
        .map_err(EngineError::from)
    }
}

#[cfg(test)]
#[path = "print_tests.rs"]
mod tests;
