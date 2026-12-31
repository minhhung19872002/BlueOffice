//! Render the visible part of a worksheet into a `bo-render` display list
//! ([`PageList`]) that the web canvas, PNG and PDF backends draw unchanged.
//!
//! Drawing order per region: background, gridlines, cell fills (which hide
//! gridlines, as fills do in common spreadsheet applications), text, borders.
//! Headers (column letters, row numbers) are drawn last. Coordinates are points.
//!
//! Conditional formatting (§18.3.1.18) overlays fills, font changes, data bars
//! and icons; sparklines ([MS-XLSX] `x14:sparklineGroup`, [`crate::sparkline`]) are drawn
//! in their cells before the text; AutoFilter header buttons (§18.3.1.2) and charts placed on the
//! sheet (§20.5 drawing anchors) are drawn on top of the cells.
//!
//! Row/column default styles are drawn on empty cells; rotated (and stacked) text is drawn
//! with a transform (§18.8.1 `textRotation`).

mod frames;
pub(crate) use frames::{slicer_look, Button as SlicerButton};

use crate::across::{self, Across};
use crate::cell_layout::{
    layout_line, mirrored_rotation, rotated_extent, rotation_degrees, shrink_scale, wrap_lines,
    wrap_ranges, Place, RotatedLine,
};
use crate::cf::CellFormat;
use crate::color::resolve_color;
use crate::geometry::{self, col_to_letters, Rect, SheetGeometry, SheetMetrics, PT_PER_PX};
use crate::numfmt::{format_code, FormatOptions, Formatted, Locale, NumberFormat};
use crate::rich::{within, RichFit, Run};
use crate::viewport::{PaneKind, PaneRegion, ViewLayout, Viewport};
use bo_model::sheet::{
    BorderEdge, Cell, CellRange, CellRef, CellValue, CellXf, DrawingKind, DrawingRef, Fill, Font,
    SheetView, Stylesheet, ThemeColors, Workbook, Worksheet,
};
use bo_render::{Command, Glyph, GradientStop, PageList, Paint, PathSeg, Rgba};
use bo_text::{FaceId, FontManager};
use std::ops::Range;

/// The gridlines of a printed page: one dot of a printer of 600 dpi, in points.
const PRINTER_DOT: f64 = 0.12;

/// A part of a cell's text in a font of its own; the sizes of the font are for one em.
#[derive(Debug, Clone)]
struct Part {
    run: Run,
    face: FaceId,
    size: f32,
    color: Rgba,
    ascent: f64,
    descent: f64,
    gap: f64,
    underline: f64,
    strikeout: f64,
    thick: f64,
    /// Width of all its text on one line, once measured.
    wide: Option<f64>,
}

impl Part {
    /// Makes it `k` times as large.
    fn scale(&mut self, k: f64) {
        self.size = (f64::from(self.size) * k) as f32;
        self.run.rise *= k;
        self.run.full *= k;
        self.run.font.size = self.run.font.size.map(|s| s * k);
        self.wide = None;
    }
}

/// A line of text in several fonts, in points.
#[derive(Debug, Clone, Copy, Default)]
struct Line {
    ascent: f64,
    descent: f64,
    /// From this line to the next.
    pitch: f64,
}

/// Height of the line `range` of `text`: that of its largest font.
fn line_of(parts: &[Part], text: &str, range: &Range<usize>) -> Line {
    // The space or line break it ends with belongs to it.
    let more = usize::from(text[range.end..].starts_with(['\n', ' ']));
    let all = range.start..range.end + more;
    let mut line = Line::default();
    for p in parts
        .iter()
        .filter(|p| within(&p.run.range, &all).is_some())
    {
        let size = p.run.full;
        line.ascent = line.ascent.max(p.ascent * size);
        line.descent = line.descent.max(p.descent * size);
        line.pitch = line.pitch.max((p.ascent + p.descent + p.gap) * size);
    }
    line
}

/// Rendering options.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderOptions {
    /// Locale for number formatting (separators, month names).
    pub locale: Locale,
    /// Override the sheet view's `showGridLines` (§18.3.1.87).
    pub gridlines: Option<bool>,
    /// Override the sheet view's `showRowColHeaders`.
    pub headers: Option<bool>,
    /// Colour of the cell gridlines.
    pub gridline_color: Rgba,
    /// Background of cells without a fill.
    pub background: Rgba,
    /// Background of the row and column headers.
    pub header_background: Rgba,
    /// Text colour of the header labels.
    pub header_text: Rgba,
    /// Colour of the lines between header cells.
    pub header_line: Rgba,
    /// Largest font size of header labels in points: they have the size of the workbook's
    /// first font up to it.
    pub header_font_size: f32,
    /// Serial date-time for `TODAY()`/`NOW()` in conditional formats.
    pub now: Option<f64>,
    /// Draw charts placed on the sheet.
    pub charts: bool,
    /// Draw the slicers and timelines of the sheet ([MS-XLSX] slicer and timeline frames).
    /// Off on screen, where the editor shows them as controls; on for printing and PDF.
    pub frames: bool,
    /// Lay the sheet out without its frozen panes (printing).
    pub ignore_frozen: bool,
    /// Whether pivot tables have their + / − buttons as on the screen, not only those that ask
    /// for them on paper; `None`: where frozen panes count.
    pub pivot_buttons: Option<bool>,
    /// Drawn for a page of paper: grid lines are black hairlines and headers have no filter
    /// buttons, as the reference prints them (measured black-box).
    pub paper: bool,
    /// Pre-drawn SmartArt fallbacks by drawing part name ([`DrawingOverlay`]),
    /// placed at the anchors of the sheet's [`Worksheet::diagrams`].
    pub drawings: std::sync::Arc<std::collections::BTreeMap<String, DrawingOverlay>>,
    /// Text shown instead of error values when printing (`pageSetup/@errors`,
    /// ECMA-376 Part 1, §18.3.1.63 and the §18.18 ST_PrintError type): `""` blank, `"--"`, `"#N/A"`;
    /// `None` shows errors as displayed.
    pub error_text: Option<String>,
    /// Override the sheet view's `showFormulas` (§18.3.1.87): formula cells show
    /// their formula text instead of the result.
    pub show_formulas: Option<bool>,
    /// Pixel sizes / fetch states of pictures in cells, by media id
    /// ([`crate::cell_image`]); stored pictures missing here are measured from their bytes.
    pub images: std::sync::Arc<crate::cell_image::ImageStates>,
    /// Page break preview: cells outside these ranges (the print areas) take the colour
    /// as their background instead of [`RenderOptions::background`].
    pub outside: Option<(Vec<CellRange>, Rgba)>,
    /// Sheet background (ECMA-376 Part 1, §18.3.1.67 `picture`): image id and tile size in
    /// points, repeated from A1 behind the cells. Screen only (never printed).
    pub backdrop: Option<(String, f64, f64)>,
}

/// Vector drawing of a SmartArt fallback ([MS-ODRAWXML] `dsp:drawing`), drawn
/// for a `w`×`h` point box and scaled to the anchor's current size.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawingOverlay {
    /// Width of the drawing box (points).
    pub w: f64,
    /// Height of the drawing box (points).
    pub h: f64,
    /// Drawing commands in box coordinates.
    pub commands: Vec<Command>,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions {
            locale: Locale::VI_VN,
            gridlines: None,
            headers: None,
            gridline_color: Rgba(0xDA, 0xDC, 0xE0, 255),
            background: Rgba(255, 255, 255, 255),
            header_background: Rgba(0xF3, 0xF4, 0xF6, 255),
            header_text: Rgba(0x3C, 0x40, 0x43, 255),
            header_line: Rgba(0xC0, 0xC4, 0xC8, 255),
            header_font_size: 11.0,
            now: None,
            charts: true,
            frames: false,
            ignore_frozen: false,
            pivot_buttons: None,
            paper: false,
            drawings: std::sync::Arc::default(),
            error_text: None,
            show_formulas: None,
            images: std::sync::Arc::default(),
            outside: None,
            backdrop: None,
        }
    }
}

/// Text of General number `n` that `fits`: as many decimals as fit (dropping trailing
/// zeros), else scientific notation with as many mantissa digits as fit; `None` when nothing
/// fits. Values that would round to zero use scientific notation.
fn general_fit(n: f64, decimal: char, fits: &mut dyn FnMut(&str) -> bool) -> Option<String> {
    let local = |s: &str| {
        if decimal == '.' {
            s.to_owned()
        } else {
            s.replace('.', &decimal.to_string())
        }
    };
    let trim = |s: &str| {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            s.to_owned()
        }
    };
    if n.abs() < 1e11 {
        for d in (0..=10).rev() {
            let s = trim(&format!("{n:.d$}"));
            if n != 0.0
                && s.trim_start_matches('-')
                    .chars()
                    .all(|c| c == '0' || c == '.')
            {
                break;
            }
            let s = local(&s);
            if fits(&s) {
                return Some(s);
            }
        }
    }
    for m in (0..=5).rev() {
        let s = format!("{n:.m$E}");
        let (mant, exp) = s.split_once('E')?;
        let e: i32 = exp.parse().ok()?;
        let sign = if e < 0 { '-' } else { '+' };
        let t = local(&format!("{}E{sign}{:02}", trim(mant), e.abs()));
        if fits(&t) {
            return Some(t);
        }
    }
    None
}

/// General number `n` in at most `chars` characters, a minus aside.
pub fn general_text(n: f64, decimal: char, chars: usize) -> String {
    let mut fits = |t: &str| t.trim_start_matches('-').chars().count() <= chars;
    general_fit(n, decimal, &mut fits).unwrap_or_default()
}

/// Display text of a cell value with its number format (§18.8.30 / §18.8.31).
pub fn format_cell(wb: &Workbook, cell: &Cell, locale: &Locale) -> Formatted {
    let id = wb.styles.xf(cell.style).map_or(0, |x| x.num_fmt_id);
    let code = format_code(&wb.styles, id, locale);
    NumberFormat::parse_with(&code, locale).format(
        &cell.value,
        &FormatOptions {
            locale: *locale,
            date1904: wb.date1904,
        },
    )
}

/// `text` in the font of `cell` as lines at most `width` points wide, broken between words.
pub fn text_lines(
    wb: &Workbook,
    cell: &Cell,
    fonts: &mut FontManager,
    text: &str,
    width: f64,
) -> Vec<String> {
    let font = wb
        .styles
        .xf(cell.style)
        .and_then(|x| wb.styles.fonts.get(x.font_id as usize))
        .or_else(|| wb.styles.fonts.first())
        .cloned()
        .unwrap_or_default();
    let size = font.size.unwrap_or(11.0);
    let name = font.name.unwrap_or_else(|| "Calibri".into());
    let face = fonts.resolve(&name, font.bold, font.italic);
    let mut measure = |t: &str| match face {
        Some(face) => f64::from(fonts.measure(face, t, size as f32)),
        None => t.chars().count() as f64 * size * 0.55,
    };
    wrap_lines(text, width.max(1.0), &mut measure)
}

/// Width and height in points that the displayed text of `cell` needs in a column `col_width`
/// wide, cell padding included (column / row AutoFit). Wrapped text keeps the lines it has in
/// that column. Measured black-box with "Hello world" in Calibri 11: 55.8 × 14.4 pt upright,
/// 51 × 48.6 at 45°, 19.2 × 55.8 at 90°, one indent 7.2 pt wider.
pub fn measure_cell(
    wb: &Workbook,
    cell: &Cell,
    fonts: &mut FontManager,
    locale: &Locale,
    metrics: SheetMetrics,
    col_width: f64,
) -> (f64, f64) {
    let text = format_cell(wb, cell, locale).text;
    let xf = wb.styles.xf(cell.style);
    let align = xf.and_then(|x| x.alignment.clone()).unwrap_or_default();
    let font = xf
        .and_then(|x| wb.styles.fonts.get(x.font_id as usize))
        .or_else(|| wb.styles.fonts.first())
        .cloned()
        .unwrap_or_default();
    let own = font.clone();
    let size = font.size.unwrap_or(11.0);
    let name = font.name.unwrap_or_else(|| "Calibri".into());
    let face = fonts.resolve(&name, font.bold, font.italic);
    let mut measure = |t: &str| match face {
        Some(face) => f64::from(fonts.measure(face, t, size as f32)),
        None => t.chars().count() as f64 * size * 0.55,
    };
    let pad = 6.0 * PT_PER_PX;
    let indent = f64::from(align.indent.unwrap_or(0)) * metrics.indent_pt;
    let rotation = align
        .text_rotation
        .filter(|r| *r != 0 && (*r <= 180 || *r == 255));
    let is_number = matches!(cell.value, CellValue::Number(_));
    let mut lines: Vec<String> = if rotation == Some(255) {
        let one = |c: char| c.to_string();
        text.chars()
            .filter(|c| !c.is_whitespace())
            .map(one)
            .collect()
    } else if rotation.is_some() {
        vec![text.replace('\n', " ")]
    } else if align.wrap_text && !is_number {
        let avail = (col_width - 4.0 * PT_PER_PX - indent).max(1.0);
        wrap_lines(&text, avail, &mut measure)
    } else {
        text.split('\n').map(str::to_owned).collect()
    };
    if lines.is_empty() {
        lines.push(String::new());
    }
    let mut w = lines.iter().map(|l| measure(l)).fold(0.0, f64::max);
    let mut line_h = face.map_or(size * 1.3, |face| {
        let info = fonts.info(face);
        let upem = f64::from(info.units_per_em.max(1));
        let units =
            i32::from(info.ascender) - i32::from(info.descender) + i32::from(info.line_gap.max(0));
        f64::from(units) * size / upem
    });
    // A turned line with fonts of its own: all its parts, as high as the largest one.
    let runs = match rotation {
        Some(r) if r != 255 => crate::rich::runs(cell, &text, &own),
        _ => None,
    };
    if let Some(runs) = runs {
        (w, line_h) = turned_parts(&runs, &text, fonts);
    }
    let px = |pt: f64| (pt / PT_PER_PX).ceil() * PT_PER_PX;
    let h = line_h * lines.len() as f64;
    match rotation.and_then(rotation_degrees) {
        Some(deg) => {
            let (bw, bh) = rotated_extent(w, h, deg);
            let ends = 4.0 * PT_PER_PX * deg.to_radians().sin().abs();
            (bw + pad + indent, px(bh + ends) + 2.0 * PT_PER_PX)
        }
        None => (w + pad + indent, px(h) + 2.0 * PT_PER_PX),
    }
}

/// Width of the parts of a line beside each other, and the height of the highest one, in points.
fn turned_parts(runs: &[crate::rich::Run], text: &str, fonts: &mut FontManager) -> (f64, f64) {
    let (mut width, mut height) = (0.0, 0.0_f64);
    for run in runs {
        let f = &run.font;
        let size = f.size.unwrap_or(11.0);
        let name = f.name.as_deref().unwrap_or("Calibri");
        let part = text[run.range.clone()].replace('\n', " ");
        let Some(face) = fonts.resolve(name, f.bold, f.italic) else {
            width += part.chars().count() as f64 * size * 0.55;
            height = height.max(run.full * 1.3);
            continue;
        };
        width += f64::from(fonts.measure(face, &part, size as f32));
        let info = fonts.info(face);
        let units =
            i32::from(info.ascender) - i32::from(info.descender) + i32::from(info.line_gap.max(0));
        height = height.max(f64::from(units) * run.full / f64::from(info.units_per_em.max(1)));
    }
    (width, height)
}

/// Render the visible cells of sheet `sheet` into one display-list page whose
/// size is the viewport size.
pub fn render_viewport(
    wb: &Workbook,
    sheet: usize,
    geom: &SheetGeometry,
    viewport: &Viewport,
    opts: &RenderOptions,
    fonts: &mut FontManager,
) -> PageList {
    let mut page = PageList {
        width: viewport.width as f32,
        height: viewport.height as f32,
        commands: Vec::new(),
    };
    let Some(ws) = wb.sheets.get(sheet) else {
        return page;
    };
    let view = ws.views.first();
    let show_grid = opts
        .gridlines
        .or_else(|| view.and_then(|v| v.show_grid_lines))
        .unwrap_or(true);
    let show_headers = opts
        .headers
        .or_else(|| view.and_then(|v| v.show_headers))
        .unwrap_or(true);
    let mut vp = *viewport;
    if !show_headers {
        vp.header_width = 0.0;
        vp.header_height = 0.0;
    }
    let layout = if opts.ignore_frozen {
        ViewLayout::for_panes(geom, ws, &vp, 0, 0)
    } else {
        ViewLayout::for_sheet(geom, ws, &vp)
    };
    let show_formulas = opts
        .show_formulas
        .unwrap_or_else(|| view.is_some_and(SheetView::show_formulas));
    let mut r = Renderer {
        wb,
        ws,
        sheet,
        show_formulas,
        cf: std::collections::HashMap::new(),
        grid: show_grid,
        filled: std::collections::HashSet::new(),
        open: std::collections::HashSet::new(),
        drill: std::collections::HashMap::new(),
        geom,
        opts,
        fonts,
        below: None,
        rows_below: std::collections::HashMap::new(),
        theme: wb.theme.as_ref(),
        out: &mut page.commands,
    };
    for pane in &layout.panes {
        r.pane(pane, show_grid);
    }
    if show_headers {
        r.headers(&layout);
    }
    page
}

/// The nearest cells with something in them left and right of the columns `cols`, when what
/// they show can run over the empty cells beside it: a text, or a block of cells it is
/// centred over or repeated in.
fn texts_beside<'w>(
    ws: &'w Worksheet,
    styles: &Stylesheet,
    geom: &SheetGeometry,
    row: u32,
    cols: &std::ops::Range<u32>,
) -> [Option<(CellRef, &'w Cell)>; 2] {
    let full = |(_, c): &(&(u32, u32), &Cell)| !matches!(c.value, CellValue::Empty);
    let text = |(&(r, c), cell): (&(u32, u32), &'w Cell)| {
        let text = matches!(cell.value, CellValue::Text(_) | CellValue::RichText(_))
            || styles
                .xf(cell.style)
                .and_then(|x| Across::of(x.alignment.as_ref()?.horizontal.as_deref()))
                .is_some();
        (text && geom.col_width(c) > 0.0).then_some((CellRef::new(r, c), cell))
    };
    let left = ws.cells.range((row, 0)..(row, cols.start)).rev().find(full);
    let right = ws.cells.range((row, cols.end)..(row + 1, 0)).find(full);
    [left.and_then(text), right.and_then(text)]
}

struct Renderer<'a> {
    wb: &'a Workbook,
    ws: &'a Worksheet,
    sheet: usize,
    /// `sheetView/@showFormulas` (§18.3.1.87): formula cells show `=formula`.
    show_formulas: bool,
    /// Conditional formatting of the pane being drawn.
    cf: std::collections::HashMap<(u32, u32), CellFormat>,
    /// Gridlines are drawn.
    grid: bool,
    /// Cells of the pane being drawn that have a fill.
    filled: std::collections::HashSet<(u32, u32)>,
    /// Cells of the pane being drawn whose edge towards the column before is under a text that
    /// runs over it.
    open: std::collections::HashSet<(u32, u32)>,
    /// Item labels of pivot tables in the pane being drawn that leave room for a + / − button.
    drill: std::collections::HashMap<(u32, u32), crate::pivot::drill::Label>,
    geom: &'a SheetGeometry,
    opts: &'a RenderOptions,
    fonts: &'a mut FontManager,
    /// Pixels the fonts of the cell styles need below the baseline ([`geometry::below_px`]), the
    /// first for the workbook's own font, and those of the rows seen so far.
    below: Option<Vec<f64>>,
    rows_below: std::collections::HashMap<u32, f64>,
    theme: Option<&'a ThemeColors>,
    out: &'a mut Vec<Command>,
}

fn f(v: f64) -> f32 {
    v as f32
}

fn intersects(m: &CellRange, rows: &std::ops::Range<u32>, cols: &std::ops::Range<u32>) -> bool {
    m.first.row < rows.end
        && m.last.row >= rows.start
        && m.first.col < cols.end
        && m.last.col >= cols.start
}

/// Horizontal placement of cell text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HAlign {
    Left,
    Center,
    Right,
}

impl Renderer<'_> {
    fn fill_rect(&mut self, r: Rect, color: Rgba) {
        if r.w > 0.0 && r.h > 0.0 {
            self.out.push(Command::FillRect {
                x: f(r.x),
                y: f(r.y),
                w: f(r.w),
                h: f(r.h),
                color,
            });
        }
    }

    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, width: f64, color: Rgba) {
        self.out.push(Command::Line {
            x1: f(x1),
            y1: f(y1),
            x2: f(x2),
            y2: f(y2),
            width: f(width),
            color,
            dash: None,
        });
    }

    fn screen_rect(p: &PaneRegion, r: Rect) -> Rect {
        p.to_screen_rect(r)
    }

    fn xf(&self, cell: &Cell) -> Option<&CellXf> {
        self.wb.styles.xf(cell.style)
    }

    /// A boolean or empty cell whose format carries a checkbox ([MS-XLSX] §2.3.9.4).
    fn shows_checkbox(&self, cell: &Cell) -> bool {
        matches!(cell.value, CellValue::Bool(_) | CellValue::Empty)
            && (cell.formula.is_none() || matches!(cell.value, CellValue::Bool(_)))
            && self.xf(cell).is_some_and(|x| x.checkbox)
    }

    /// Sheet rectangle of the cell at `at` (the whole merge for a merge anchor).
    fn cell_box(&self, at: CellRef, merges: &[CellRange]) -> Rect {
        match merges.iter().find(|m| m.first == at) {
            Some(m) => {
                let a = self.geom.cell_rect(m.first.row, m.first.col);
                let b = self.geom.cell_rect(m.last.row, m.last.col);
                Rect {
                    x: a.x,
                    y: a.y,
                    w: b.x + b.w - a.x,
                    h: b.y + b.h - a.y,
                }
            }
            None => self.geom.cell_rect(at.row, at.col),
        }
    }

    /// The sheet's background picture, tiled from the top left of A1 over the pane.
    fn backdrop(&mut self, p: &PaneRegion) {
        /// Tiles drawn per pane at most (a tiny picture on a large screen).
        const MAX_TILES: usize = 4000;
        let Some((image, w, h)) = self.opts.backdrop.clone() else {
            return;
        };
        if !(w >= 1.0 && h >= 1.0) {
            return;
        }
        let s = p.screen;
        // Screen position of the sheet's origin, then the first tile reaching the pane.
        let (ox, oy) = (p.to_screen_x(0.0), p.to_screen_y(0.0));
        let first =
            |edge: f64, origin: f64, size: f64| origin + ((edge - origin) / size).floor() * size;
        let (x0, mut y) = (first(s.x, ox, w), first(s.y, oy, h));
        let mut left = MAX_TILES;
        while y < s.y + s.h {
            let mut x = x0;
            while x < s.x + s.w {
                if left == 0 {
                    return;
                }
                left -= 1;
                self.out.push(Command::Image {
                    x: f(x),
                    y: f(y),
                    w: f(w),
                    h: f(h),
                    image: image.clone(),
                    crop: None,
                    rotation: 0.0,
                });
                x += w;
            }
            y += h;
        }
    }

    fn pane(&mut self, p: &PaneRegion, show_grid: bool) {
        let s = p.screen;
        if s.w <= 0.0 || s.h <= 0.0 {
            return;
        }
        self.out.push(Command::PushClip {
            x: f(s.x),
            y: f(s.y),
            w: f(s.w),
            h: f(s.h),
        });
        self.fill_rect(s, self.opts.background);
        if let Some((areas, color)) = self.opts.outside.clone() {
            // Page break preview: the cells outside the print areas are grey.
            self.fill_rect(s, color);
            for a in &areas {
                let r = Self::screen_rect(p, self.geom.range_rect(*a));
                self.fill_rect(r, self.opts.background);
            }
        }
        self.backdrop(p);
        self.filled.clear();
        self.open.clear();
        // Printed only when the report asks for it (§18.10.1.73 `printDrill`).
        self.drill = crate::pivot::drill::sheet_labels(
            self.wb,
            self.sheet,
            &p.rows,
            &p.cols,
            self.opts.pivot_buttons.unwrap_or(!self.opts.ignore_frozen),
        )
        .into_iter()
        .map(|l| ((l.row, l.col), l))
        .collect();
        let merges: Vec<CellRange> = self
            .geom
            .merges()
            .iter()
            .copied()
            .filter(|m| intersects(m, &p.rows, &p.cols))
            .collect();
        if show_grid {
            self.gridlines(p, &merges);
        }
        // Cells: visit the visible rows, plus anchors of merges that start off-screen.
        let mut cells: Vec<(CellRef, &Cell)> = Vec::new();
        for row in p.rows.clone() {
            if self.geom.row_height(row) <= 0.0 {
                continue;
            }
            for (&(r, c), cell) in self.ws.cells.range((row, p.cols.start)..(row, p.cols.end)) {
                let at = CellRef::new(r, c);
                match merges.iter().find(|m| m.contains(at)) {
                    Some(m) if m.first != at => {}
                    _ => cells.push((at, cell)),
                }
            }
        }
        for m in &merges {
            let inside = p.rows.contains(&m.first.row) && p.cols.contains(&m.first.col);
            if !inside {
                if let Some(cell) = self.ws.cell(m.first.row, m.first.col) {
                    cells.push((m.first, cell));
                }
            }
        }
        // Empty positions take the row style (§18.3.1.73 `row/@s` with
        // `customFormat`), else the column style (§18.3.1.13 `col/@style`).
        let synth = self.default_styled_cells(p, &merges);
        cells.extend(synth.iter().map(|(at, c)| (*at, c)));
        self.cf = crate::cf::evaluate(
            self.wb,
            self.sheet,
            p.rows.clone(),
            p.cols.clone(),
            self.opts.now,
        );
        // Table styles (§18.5.1.5) under the conditional formats.
        crate::table_style::overlay(
            self.wb,
            self.sheet,
            p.rows.clone(),
            p.cols.clone(),
            &mut self.cf,
        );
        let mut leaning = Vec::new();
        for &(at, cell) in &cells {
            let rect = Self::screen_rect(p, self.geom.cell_rect(at.row, at.col));
            if self.leaning(cell, p.rtl).is_some() {
                leaning.push((at, cell, rect));
            } else if self.cell_fill(cell, rect) {
                self.filled.insert((at.row, at.col));
            }
        }
        // Over the cells beside them.
        for (at, cell, rect) in leaning {
            if self.leaning_fill(cell, rect, p.rtl) {
                self.filled.insert((at.row, at.col));
            }
        }
        // Conditional fills (also on positions without a cell).
        let mut cf: Vec<((u32, u32), CellFormat)> =
            self.cf.iter().map(|(k, v)| (*k, v.clone())).collect();
        cf.sort_by_key(|(k, _)| *k);
        for ((r, c), f) in &cf {
            let at = CellRef::new(*r, *c);
            if self.geom.row_height(*r) <= 0.0 || self.geom.col_width(*c) <= 0.0 {
                continue;
            }
            if merges.iter().any(|m| m.contains(at) && m.first != at) {
                continue;
            }
            let rect = Self::screen_rect(p, self.geom.cell_rect(*r, *c));
            if let Some(color) = f.fill {
                self.fill_rect(rect, color);
                self.filled.insert((*r, *c));
            }
            if let Some(bar) = f.bar {
                // Inset 1 px at the left and top, 2 px at the right and 2.4 px at the
                // bottom (the bar lines up with a desktop spreadsheet's at 125 %: one pixel
                // from the cell's left and top edges, three above the gridline below).
                let (mut left, mut right) = (PT_PER_PX, 2.0 * PT_PER_PX);
                if p.rtl {
                    std::mem::swap(&mut left, &mut right);
                }
                let (top, bottom) = (PT_PER_PX, 2.4 * PT_PER_PX);
                let inner = Rect {
                    x: rect.x + left,
                    y: rect.y + top,
                    w: (rect.w - left - right).max(0.0),
                    h: (rect.h - top - bottom).max(0.0),
                };
                self.out.extend(crate::cf_draw::data_bar(&bar, inner));
            }
            if let Some(icon) = &f.icon {
                // A 12 pt square two pixels in from the cell's left edge, centred
                // vertically (16 px at 100 %, as a desktop spreadsheet draws them).
                let s = (rect.h - 2.0 * PT_PER_PX).clamp(4.0, 12.0);
                let cmds = crate::icons::icon(
                    &icon.set,
                    icon.index,
                    icon.count,
                    rect.x + 2.0 * PT_PER_PX,
                    rect.y + (rect.h - s) / 2.0,
                    s,
                );
                self.out.extend(cmds);
            }
        }
        self.sparklines(p);
        // Pictures in cells and checkbox controls ([MS-XLSX] §2.3.6.1.10–11, §2.3.9.4).
        let mut failed: std::collections::HashMap<(u32, u32), String> =
            std::collections::HashMap::new();
        for &(at, cell) in &cells {
            let rect = Self::screen_rect(p, self.cell_box(at, &merges));
            if let Some(img) = cell.image.as_deref() {
                match crate::cell_image::draw(img, rect, &self.opts.images) {
                    Ok(cmds) => self.out.extend(cmds),
                    Err(e) => {
                        failed.insert((at.row, at.col), e);
                    }
                }
            } else if self.shows_checkbox(cell) {
                let on = matches!(cell.value, CellValue::Bool(true));
                self.out.extend(crate::cell_image::checkbox(rect, on));
            }
        }
        for &(at, cell) in &cells {
            if cell.image.is_some() || self.shows_checkbox(cell) {
                let Some(e) = failed.get(&(at.row, at.col)) else {
                    continue;
                };
                let shown = Cell {
                    value: CellValue::Error(bo_model::sheet::CellError::parse(e)),
                    image: None,
                    ..cell.clone()
                };
                self.cell_text(p, at, &shown, &merges);
                continue;
            }
            self.cell_text(p, at, cell, &merges);
        }
        // Texts that start outside the pane and run into it: beyond a freeze line, or
        // scrolled away.
        for row in p.rows.clone() {
            if self.geom.row_height(row) <= 0.0 {
                continue;
            }
            for (at, cell) in texts_beside(self.ws, &self.wb.styles, self.geom, row, &p.cols)
                .into_iter()
                .flatten()
                .filter(|(at, _)| self.geom.merge_at(*at).is_none())
            {
                self.cell_text(p, at, cell, &merges);
            }
        }
        // Table style borders (§18.5.1.5) under the cells' own borders.
        self.table_borders(p, &merges);
        for &(at, cell) in &cells {
            let rect = Self::screen_rect(p, self.geom.cell_rect(at.row, at.col));
            self.cell_borders(at, cell, rect, p.rtl);
        }
        self.rule_borders(p, &merges);
        if !self.opts.paper {
            self.filter_buttons(p);
        }
        // Objects over the cells, the last one on top (§20.5.2.35 wsDr).
        for (r, _) in self.ws.drawings() {
            match r.kind {
                DrawingKind::Slicer | DrawingKind::Timeline if self.opts.frames => self.frame(p, r),
                DrawingKind::Chart if self.opts.charts => self.chart(p, r.index),
                DrawingKind::ShapeGroup | DrawingKind::SmartArt if self.opts.charts => {
                    self.diagram(p, r);
                    // The charts in a group, over its shapes.
                    let group = (r.kind == DrawingKind::ShapeGroup)
                        .then(|| self.ws.shape_groups.get(r.index))
                        .flatten();
                    for (i, c) in self.ws.charts.iter().enumerate() {
                        let own = c.in_group.as_ref().zip(group);
                        if own.is_some_and(|(at, g)| at.key == g.key && !g.hidden) {
                            self.chart(p, i);
                        }
                    }
                }
                _ => {}
            }
        }
        self.out.push(Command::PopClip);
    }

    /// Sparklines ([MS-XLSX] `x14:sparklineGroup`) located in the pane, clipped to their cell.
    fn sparklines(&mut self, p: &PaneRegion) {
        for (gi, g) in self.ws.sparkline_groups.iter().enumerate() {
            for (si, s) in g.sparklines.iter().enumerate() {
                let at = s.location;
                if !p.rows.contains(&at.row)
                    || !p.cols.contains(&at.col)
                    || self.geom.row_height(at.row) <= 0.0
                    || self.geom.col_width(at.col) <= 0.0
                {
                    continue;
                }
                let rect = Self::screen_rect(p, self.geom.cell_rect(at.row, at.col));
                let cmds = crate::sparkline::render(self.wb, self.sheet, gi, si, rect);
                if cmds.is_empty() {
                    continue;
                }
                self.out.push(Command::PushClip {
                    x: f(rect.x),
                    y: f(rect.y),
                    w: f(rect.w),
                    h: f(rect.h),
                });
                self.out.extend(cmds);
                self.out.push(Command::PopClip);
            }
        }
    }

    /// Style-only cells for visible empty positions of styled rows / columns.
    fn default_styled_cells(&self, p: &PaneRegion, merges: &[CellRange]) -> Vec<(CellRef, Cell)> {
        let col_styles: Vec<(u32, u32)> = p
            .cols
            .clone()
            .filter_map(|c| {
                let s = self.ws.col_info(c)?.style?;
                (s != 0 && self.geom.col_width(c) > 0.0).then_some((c, s))
            })
            .collect();
        let mut out = Vec::new();
        for row in p.rows.clone() {
            if self.geom.row_height(row) <= 0.0 {
                continue;
            }
            let row_style = self
                .ws
                .rows
                .get(&row)
                .and_then(|r| r.style)
                .filter(|s| *s != 0);
            let candidates: Vec<(u32, u32)> = match row_style {
                Some(s) => p
                    .cols
                    .clone()
                    .filter(|c| self.geom.col_width(*c) > 0.0)
                    .map(|c| (c, s))
                    .collect(),
                None => col_styles.clone(),
            };
            for (c, style) in candidates {
                let at = CellRef::new(row, c);
                if self.ws.cell(row, c).is_some() || merges.iter().any(|m| m.contains(at)) {
                    continue;
                }
                out.push((at, Cell::new(CellValue::Empty).with_style(style)));
                if out.len() >= 200_000 {
                    return out;
                }
            }
        }
        out
    }

    /// AutoFilter dropdown buttons on the header row (§18.3.1.2 `autoFilter`,
    /// §18.3.2.7 `filterColumn/@hiddenButton`).
    fn filter_buttons(&mut self, p: &PaneRegion) {
        // (header row, column, filtered) of the sheet's AutoFilter and of the tables whose
        // header row shows filter buttons (§18.5.1.2 table/autoFilter, ECMA-376 Part 1).
        let mut buttons: Vec<(u32, u32, bool)> = Vec::new();
        if let Some(af) = &self.ws.auto_filter {
            for col in af.range.first.col..=af.range.last.col {
                let fc = af
                    .columns
                    .iter()
                    .find(|c| af.range.first.col + c.col_id == col);
                if fc.is_some_and(|c| c.hidden_button || c.show_button == Some(false)) {
                    continue;
                }
                let active =
                    fc.is_some_and(|c| !matches!(c.filter, bo_model::sheet::ColumnFilter::None));
                buttons.push((af.range.first.row, col, active));
            }
        }
        for t in &self.ws.tables {
            if t.auto_filter.is_none() || !crate::table::has_header(t) {
                continue;
            }
            let xml = t.auto_filter.as_deref().unwrap_or_default();
            for col in t.range.first.col..=t.range.last.col {
                // §18.3.2.7 filterColumn colId with hiddenButton / a criterion.
                let id = format!("colId=\"{}\"", col - t.range.first.col);
                let fc = xml.split("<filterColumn").skip(1).find(|f| f.contains(&id));
                if fc.is_some_and(|f| {
                    f.contains("hiddenButton=\"1\"") || f.contains("showButton=\"0\"")
                }) {
                    continue;
                }
                let active = fc.is_some_and(|f| {
                    f.contains("<filters")
                        || f.contains("<custom")
                        || f.contains("<top10")
                        || f.contains("<dynamic")
                        || f.contains("<color")
                });
                buttons.push((t.range.first.row, col, active));
            }
        }
        // Pivot tables in compact layout: field buttons on the "Row Labels" / "Column Labels"
        // headers (§18.10.1.73 `compact`, `location/@firstDataRow`, `@firstHeaderRow`).
        for pt in &self.ws.pivots {
            if pt.layout != bo_model::sheet::PivotLayout::Compact || !pt.options.show_headers {
                continue;
            }
            let at = pt.location.first;
            // A funnel when a field of the axis has hidden items or a label / value filter:
            // its fields share the one button.
            let filtered = |fields: &[u32]| {
                fields.iter().any(|f| {
                    !pt.field(*f).hidden.is_empty()
                        || pt.field_filters.iter().any(|x| x.field == *f)
                })
            };
            if !pt.rows.is_empty() && pt.first_data_row > 0 {
                buttons.push((at.row + pt.first_data_row - 1, at.col, filtered(&pt.rows)));
            }
            if !pt.cols.is_empty() && pt.first_header_row > 0 {
                buttons.push((
                    at.row + pt.first_header_row - 1,
                    at.col + pt.first_data_col,
                    filtered(&pt.cols),
                ));
            }
        }
        for (row, col, active) in buttons {
            if !p.rows.contains(&row)
                || self.geom.row_height(row) <= 0.0
                || !p.cols.contains(&col)
                || self.geom.col_width(col) <= 0.0
            {
                continue;
            }
            let r = Self::screen_rect(p, self.geom.cell_rect(row, col));
            // Measured on the reference at 125 % (1 px = 0.6 pt): a square button one pixel
            // inside the row (top and bottom) and the right gridline, 1 px grey edge, a face
            // shading from white to a cool light grey, a dark grey ▾ in the middle.
            let px = 0.6;
            let s = (r.h - 3.0 * px).clamp(6.0, 14.0);
            let b = Rect {
                x: if p.rtl { r.x + px } else { r.x + r.w - s - px },
                y: r.y + px + ((r.h - 3.0 * px) - s).max(0.0) / 2.0,
                w: s,
                h: s,
            };
            self.out.push(Command::Path {
                segs: vec![
                    bo_render::PathSeg::M(f(b.x), f(b.y)),
                    bo_render::PathSeg::L(f(b.x + b.w), f(b.y)),
                    bo_render::PathSeg::L(f(b.x + b.w), f(b.y + b.h)),
                    bo_render::PathSeg::L(f(b.x), f(b.y + b.h)),
                    bo_render::PathSeg::Z,
                ],
                fill: Some(bo_render::Paint::Linear {
                    x1: f(b.x),
                    y1: f(b.y),
                    x2: f(b.x),
                    y2: f(b.y + b.h),
                    stops: vec![
                        bo_render::GradientStop {
                            offset: 0.0,
                            color: Rgba(0xFF, 0xFF, 0xFF, 255),
                        },
                        bo_render::GradientStop {
                            offset: 1.0,
                            color: Rgba(0xEF, 0xF2, 0xF7, 255),
                        },
                    ],
                }),
                stroke: None,
            });
            let edge = Rgba(0xA6, 0xAC, 0xB3, 255);
            let (x0, y0, x1, y1) = (
                b.x + px / 2.0,
                b.y + px / 2.0,
                b.x + b.w - px / 2.0,
                b.y + b.h - px / 2.0,
            );
            self.line(x0, y0, x1, y0, px, edge);
            self.line(x0, y1, x1, y1, px, edge);
            self.line(x0, y0, x0, y1, px, edge);
            self.line(x1, y0, x1, y1, px, edge);
            let color = Rgba(0x5E, 0x60, 0x63, 255);
            let (cx, cy) = (b.x + b.w / 2.0, b.y + b.h / 2.0);
            let tri = |cx: f64, top: f64, half: f64| {
                vec![
                    bo_render::PathSeg::M(f(cx - half), f(top)),
                    bo_render::PathSeg::L(f(cx + half), f(top)),
                    bo_render::PathSeg::L(f(cx), f(top + half)),
                    bo_render::PathSeg::Z,
                ]
            };
            if active {
                // A criterion: a funnel, with a small ▾ at its lower left.
                let (fx, top, half) = (cx + 1.5 * px, cy - 4.5 * px, 4.0 * px);
                self.out.push(Command::Path {
                    segs: vec![
                        bo_render::PathSeg::M(f(fx - half), f(top)),
                        bo_render::PathSeg::L(f(fx + half), f(top)),
                        bo_render::PathSeg::L(f(fx + px), f(top + 4.0 * px)),
                        bo_render::PathSeg::L(f(fx + px), f(top + 8.0 * px)),
                        bo_render::PathSeg::L(f(fx - px), f(top + 7.0 * px)),
                        bo_render::PathSeg::L(f(fx - px), f(top + 4.0 * px)),
                        bo_render::PathSeg::Z,
                    ],
                    fill: Some(bo_render::Paint::Solid { color }),
                    stroke: None,
                });
                self.out.push(Command::Path {
                    segs: tri(cx - 4.5 * px, cy + 2.0 * px, 2.5 * px),
                    fill: Some(bo_render::Paint::Solid { color }),
                    stroke: None,
                });
            } else {
                // ▾ 7 px wide, 4 px tall, its top one pixel above the middle.
                self.out.push(Command::Path {
                    segs: tri(cx, cy - 1.5 * px, 3.5 * px),
                    fill: Some(bo_render::Paint::Solid { color }),
                    stroke: None,
                });
            }
        }
    }

    /// A SmartArt drawing over the cells of its two-cell anchor (§20.5.2.33 twoCellAnchor; §21.4.2.6 relIds).
    fn diagram(&mut self, p: &PaneRegion, r: DrawingRef) {
        if r.kind == DrawingKind::ShapeGroup {
            self.shape(p, r.index);
            return;
        }
        let Some(d) = self.ws.diagrams.get(r.index) else {
            return;
        };
        let Some(ov) = self.opts.drawings.get(&d.part) else {
            return;
        };
        let x0 = self.geom.col_x(d.from.col);
        let y0 = self.geom.row_y(d.from.row);
        let (w, h) = match d.to {
            Some(to) => (self.geom.col_x(to.col) - x0, self.geom.row_y(to.row) - y0),
            None => (ov.w, ov.h),
        };
        if w <= 0.0 || h <= 0.0 || ov.w <= 0.0 || ov.h <= 0.0 {
            return;
        }
        let at = p.to_screen_rect(Rect { x: x0, y: y0, w, h });
        let (sx, sy) = (at.x, at.y);
        let s = p.screen;
        if sx > s.x + s.w || sy > s.y + s.h || sx + w < s.x || sy + h < s.y {
            return;
        }
        self.out.push(Command::PushClip {
            x: f(sx),
            y: f(sy),
            w: f(w),
            h: f(h),
        });
        self.out.push(Command::PushTransform {
            m: [f(w / ov.w), 0.0, 0.0, f(h / ov.h), f(sx), f(sy)],
        });
        self.out.extend(ov.commands.iter().cloned());
        self.out.push(Command::PopTransform);
        self.out.push(Command::PopClip);
    }

    /// A picture, shape or group; its outline, shadow or turned corners may leave its box.
    fn shape(&mut self, p: &PaneRegion, index: usize) {
        let Some(g) = self.ws.shape_groups.get(index).filter(|g| !g.hidden) else {
            return;
        };
        let Some(ov) = self.opts.drawings.get(&g.key) else {
            return;
        };
        let b = crate::shapes::shape_box(g, self.geom);
        if ov.w <= 0.0 || ov.h <= 0.0 {
            return;
        }
        let at = p.to_screen_rect(b);
        let (sx, sy) = (at.x, at.y);
        let s = p.screen;
        // How far a turned box or a shadow may reach.
        let more = b.w.max(b.h) + 20.0;
        if sx - more > s.x + s.w
            || sy - more > s.y + s.h
            || sx + b.w + more < s.x
            || sy + b.h + more < s.y
        {
            return;
        }
        let scale = |now: f64, was: f64| if now > 0.0 { f(now / was) } else { 1.0 };
        self.out.push(Command::PushTransform {
            m: [scale(b.w, ov.w), 0.0, 0.0, scale(b.h, ov.h), f(sx), f(sy)],
        });
        self.out.extend(ov.commands.iter().cloned());
        self.out.push(Command::PopTransform);
    }

    /// A chart anchored on the sheet (§20.5.2.33 `twoCellAnchor`), clipped to the pane.
    fn chart(&mut self, p: &PaneRegion, index: usize) {
        let Some(chart) = self.ws.charts.get(index) else {
            return;
        };
        let b = crate::shapes::chart_rect(self.ws, chart, self.geom);
        let (x0, y0, w, h) = (b.x, b.y, b.w.max(60.0), b.h.max(40.0));
        let at = p.to_screen_rect(Rect { x: x0, y: y0, w, h });
        let (sx, sy) = (at.x, at.y);
        let s = p.screen;
        if sx > s.x + s.w || sy > s.y + s.h || sx + w < s.x || sy + h < s.y {
            return;
        }
        self.out.push(Command::PushClip {
            x: f(sx),
            y: f(sy),
            w: f(w),
            h: f(h),
        });
        self.out.push(Command::PushTransform {
            m: [1.0, 0.0, 0.0, 1.0, f(sx), f(sy)],
        });
        let mut cmds = Vec::new();
        // §21.2.2.216 txPr: the chart's typeface (`a:latin`), else the workbook's font; a
        // bold title (§21.2.2.210).
        let name = chart.format.font_face.clone().unwrap_or_else(|| {
            self.wb
                .styles
                .fonts
                .first()
                .and_then(|f| f.name.clone())
                .unwrap_or_else(|| "Calibri".into())
        });
        let regular = self.fonts.resolve(&name, false, false);
        let bold = self.fonts.resolve(&name, true, false).or(regular);
        let mut plain = |b| self.fonts.resolve(crate::chart::PLAIN_FACE, b, false);
        let plain = [plain(false).or(regular), plain(true).or(bold)];
        let locale = self.opts.locale;
        {
            let fonts = &mut *self.fonts;
            let mut label = |text: &str,
                             [l, t, r, b]: [f64; 4],
                             align: crate::chart::Align,
                             size: f64,
                             color: Rgba,
                             pen: crate::chart::Pen,
                             out: &mut Vec<Command>| {
                let heavy = pen.bold;
                let spacing = pen.spacing as f32;
                let face = if crate::chart::is_plain_title(chart, text, align, size) {
                    plain[usize::from(heavy)]
                } else if heavy {
                    bold
                } else {
                    regular
                };
                let Some(face) = face else { return };
                let size32 = size as f32;
                let kern = crate::chart::is_kerned(chart, size);
                let mut width = 0f32;
                for (range, fid) in fonts.itemize(face, text) {
                    let fscale = size32 / f32::from(fonts.info(fid).units_per_em.max(1));
                    let shaped = fonts.shape_kern(fid, &text[range], kern);
                    width += shaped.iter().map(|g| g.x_advance as f32).sum::<f32>() * fscale;
                    width += spacing * shaped.len() as f32;
                }
                let width = f64::from(width);
                let info = fonts.info(face).clone();
                let upem = f64::from(info.units_per_em.max(1));
                let asc = f64::from(info.ascender) * size / upem;
                let desc = -f64::from(info.descender) * size / upem;
                let x = match align {
                    crate::chart::Align::Left => l,
                    crate::chart::Align::Center => f64::midpoint(l, r) - width / 2.0,
                    crate::chart::Align::Right => r - width,
                };
                let baseline = t + ((b - t) - asc - desc) / 2.0 + asc;
                let mut gx = 0f32;
                let mut x_run = x;
                for (range, fid) in fonts.itemize(face, text) {
                    let part = &text[range];
                    let fscale = size32 / f32::from(fonts.info(fid).units_per_em.max(1));
                    let shaped = fonts.shape_kern(fid, part, kern);
                    let start = gx;
                    let glyphs: Vec<Glyph> = shaped
                        .iter()
                        .map(|g| {
                            let gl = Glyph(
                                g.glyph_id,
                                gx - start + g.x_offset as f32 * fscale,
                                -(g.y_offset as f32) * fscale,
                                g.cluster,
                            );
                            gx += g.x_advance as f32 * fscale + spacing;
                            gl
                        })
                        .collect();
                    if !part.trim().is_empty() {
                        out.push(Command::Glyphs {
                            face: fid.0,
                            size: size32,
                            x: f(x_run),
                            y: f(baseline),
                            color,
                            text: part.to_owned(),
                            glyphs,
                        });
                    }
                    x_run = x + f64::from(gx);
                }
            };
            crate::chart::draw_chart_pen(
                self.wb, self.sheet, chart, w, h, &locale, &mut label, &mut cmds,
            );
        }
        self.out.extend(cmds);
        self.out.push(Command::PopTransform);
        self.out.push(Command::PopClip);
    }

    fn gridlines(&mut self, p: &PaneRegion, merges: &[CellRange]) {
        let s = p.screen;
        let (color, w) = if self.opts.paper {
            (Rgba(0, 0, 0, 255), PRINTER_DOT)
        } else {
            (self.opts.gridline_color, PT_PER_PX)
        };
        // One dot is black on paper, but grey where a page is shown on a screen: the reference
        // draws such a line twice, which is as thin on paper and darker on the screen.
        let times = if self.opts.paper { 2 } else { 1 };
        for c in p.cols.clone() {
            if self.geom.col_width(c) <= 0.0 {
                continue;
            }
            // The last pixel of the column: at its left where the columns run right to left.
            let inside = if p.rtl { w / 2.0 } else { -w / 2.0 };
            let x = p.to_screen_x(self.geom.col_x(c + 1)) + inside;
            for _ in 0..times {
                self.line(x, s.y, x, s.y + s.h, w, color);
            }
        }
        for r in p.rows.clone() {
            if self.geom.row_height(r) <= 0.0 {
                continue;
            }
            let y = p.to_screen_y(self.geom.row_y(r + 1)) - w / 2.0;
            for _ in 0..times {
                self.line(s.x, y, s.x + s.w, y, w, color);
            }
        }
        // Merged areas have no inner gridlines.
        for m in merges {
            let r = Self::screen_rect(p, self.geom.range_rect(*m));
            let inner = Rect {
                x: if p.rtl { r.x + w } else { r.x },
                y: r.y,
                w: r.w - w,
                h: r.h - w,
            };
            self.fill_rect(inner, self.opts.background);
        }
        // Neither has a pivot table in compact or outline form (measured in the reference).
        for pt in &self.ws.pivots {
            if pt.layout == bo_model::sheet::PivotLayout::Tabular
                || !intersects(&pt.location, &p.rows, &p.cols)
            {
                continue;
            }
            let r = Self::screen_rect(p, self.geom.range_rect(pt.location));
            let inner = Rect {
                x: if p.rtl { r.x + w } else { r.x },
                y: r.y,
                w: r.w - w,
                h: r.h - w,
            };
            self.fill_rect(inner, self.opts.background);
        }
    }

    /// The + / − button of an outer pivot item: a small box in front of its label, standing on
    /// the line of the text (measured black-box: 11 px at 125 %, 7 px from the cell's edge).
    fn drill_button(&mut self, rtl: bool, rect: Rect, indent: f64, baseline: f64, closed: bool) {
        use crate::pivot::drill::{BUTTON, BUTTON_X};
        let from = BUTTON_X + indent;
        let px = 0.6;
        let x = if rtl {
            rect.x + rect.w - from - BUTTON
        } else {
            rect.x + from
        };
        let y = baseline - BUTTON;
        let edge = Rgba(0x9A, 0xA8, 0xC2, 255);
        // The edge with its corners left out, then the face.
        self.fill_rect(
            Rect {
                x: x + px,
                y,
                w: BUTTON - 2.0 * px,
                h: BUTTON,
            },
            edge,
        );
        self.fill_rect(
            Rect {
                x,
                y: y + px,
                w: BUTTON,
                h: BUTTON - 2.0 * px,
            },
            edge,
        );
        self.fill_rect(
            Rect {
                x: x + px,
                y: y + px,
                w: BUTTON - 2.0 * px,
                h: BUTTON - 2.0 * px,
            },
            Rgba(0xE4, 0xE6, 0xE6, 255),
        );
        let mark = Rgba(0x3D, 0x4D, 0x7A, 255);
        let middle = (BUTTON - px) / 2.0;
        let long = BUTTON - 4.0 * px;
        self.fill_rect(
            Rect {
                x: x + 2.0 * px,
                y: y + middle,
                w: long,
                h: px,
            },
            mark,
        );
        if closed {
            self.fill_rect(
                Rect {
                    x: x + middle,
                    y: y + 2.0 * px,
                    w: px,
                    h: long,
                },
                mark,
            );
        }
    }

    /// The line after each of `cols` goes where the text from `x0` to `x1` runs across it: the
    /// gridline, and later the borders of the cells beside it (measured in the reference).
    fn open_between(
        &mut self,
        p: &PaneRegion,
        row: u32,
        cols: std::ops::Range<u32>,
        (x0, x1): (f64, f64),
    ) {
        let r = self.geom.cell_rect(row, cols.start);
        let y = p.to_screen_y(r.y);
        let w = if self.opts.paper {
            PRINTER_DOT
        } else {
            PT_PER_PX
        };
        for c in cols {
            let x = p.to_screen_x(self.geom.col_x(c + 1));
            if x0 >= x || x1 <= x || self.geom.col_width(c) <= 0.0 {
                continue;
            }
            self.open.insert((row, c + 1));
            if self.grid && !self.filled.contains(&(row, c)) {
                let x = x + if p.rtl { w / 2.0 } else { -w / 2.0 };
                // On paper wider than the line: shown on a screen, a trace of the pixels it
                // touches would stay. Not into the colour of the next cell.
                let over = if !self.opts.paper {
                    0.0
                } else if self.filled.contains(&(row, c + 1)) {
                    PRINTER_DOT
                } else {
                    PT_PER_PX
                };
                self.line(x, y, x, y + r.h - w, w + 2.0 * over, self.opts.background);
            }
        }
    }

    /// No lines between the cells of a block, wherever its text is (measured black-box).
    fn open_block(&mut self, p: &PaneRegion, block: CellRange) {
        let first = block.first.col.max(p.cols.start.saturating_sub(1));
        let last = block.last.col.min(p.cols.end);
        if first < last {
            let all = (f64::NEG_INFINITY, f64::INFINITY);
            self.open_between(p, block.first.row, first..last, all);
        }
    }

    /// Fills a cell; `false`: it has no fill.
    fn cell_fill(&mut self, cell: &Cell, rect: Rect) -> bool {
        let Some(xf) = self.xf(cell) else {
            return false;
        };
        let Some(fill) = self.wb.styles.fills.get(xf.fill_id as usize) else {
            return false;
        };
        match fill {
            Fill::Pattern(pf) => {
                // §18.8.32 patternFill: a solid pattern paints fgColor.
                let pattern = match pf.pattern.as_deref() {
                    None | Some("none") => return false,
                    Some(p) => p,
                };
                let fg = pf
                    .fg
                    .as_ref()
                    .and_then(|c| resolve_color(c, self.theme))
                    .unwrap_or(Rgba(0, 0, 0, 255));
                if pattern == "solid" {
                    self.fill_rect(rect, fg);
                    return true;
                }
                let bg = pf
                    .bg
                    .as_ref()
                    .and_then(|c| resolve_color(c, self.theme))
                    .unwrap_or(Rgba(255, 255, 255, 255));
                self.pattern_fill(pattern, fg, bg, rect);
            }
            Fill::Gradient(g) => self.gradient_fill(g, rect),
        }
        true
    }

    /// §18.18.55 ST_PatternType drawn as a desktop spreadsheet shows it on screen: the
    /// dotted and checked patterns (greys, dark grid, trellises) as their density (the mix
    /// of foreground and background), the stripes and the light grid as one-pixel (light)
    /// or two-pixel (dark) lines every four pixels over the background.
    fn pattern_fill(&mut self, pattern: &str, fg: Rgba, bg: Rgba, rect: Rect) {
        let mix = |k: f64| {
            let m = |a: u8, b: u8| (f64::from(a) * k + f64::from(b) * (1.0 - k)).round() as u8;
            Rgba(m(fg.0, bg.0), m(fg.1, bg.1), m(fg.2, bg.2), 255)
        };
        let density = match pattern {
            "darkGray" | "darkTrellis" => Some(0.75),
            "mediumGray" | "darkGrid" => Some(0.5),
            "lightTrellis" => Some(0.375),
            "lightGray" => Some(0.25),
            "gray125" => Some(0.125),
            "gray0625" => Some(0.0625),
            _ => None,
        };
        if let Some(k) = density {
            self.fill_rect(rect, mix(k));
            return;
        }
        self.fill_rect(rect, bg);
        let step = 4.0 * PT_PER_PX;
        let w = if pattern.starts_with("dark") {
            2.0
        } else {
            1.0
        } * PT_PER_PX;
        let kind = pattern
            .trim_start_matches("dark")
            .trim_start_matches("light");
        self.out.push(Command::PushClip {
            x: rect.x as f32,
            y: rect.y as f32,
            w: rect.w as f32,
            h: rect.h as f32,
        });
        // Lines on one grid for the whole page, so neighbouring cells join up.
        let first = |v: f64| (v / step).floor() * step;
        let horizontal = matches!(kind, "Horizontal" | "Grid");
        let vertical = matches!(kind, "Vertical" | "Grid");
        if horizontal {
            let mut y = first(rect.y);
            while y < rect.y + rect.h {
                self.fill_rect(
                    Rect {
                        x: rect.x,
                        y,
                        w: rect.w,
                        h: w,
                    },
                    fg,
                );
                y += step;
            }
        }
        if vertical {
            let mut x = first(rect.x);
            while x < rect.x + rect.w {
                self.fill_rect(
                    Rect {
                        x,
                        y: rect.y,
                        w,
                        h: rect.h,
                    },
                    fg,
                );
                x += step;
            }
        }
        let down = matches!(kind, "Down" | "Trellis");
        let up = matches!(kind, "Up" | "Trellis");
        if down || up {
            // Diagonals at 45°, `step` apart horizontally, covering the cell.
            let span = rect.h;
            let mut x = first(rect.x - span) - step;
            while x < rect.x + rect.w + span {
                if down {
                    self.line(x, rect.y, x + span, rect.y + span, w, fg);
                }
                if up {
                    self.line(x, rect.y + span, x + span, rect.y, w, fg);
                }
                x += step;
            }
        }
        self.out.push(Command::PopClip);
    }

    /// §18.8.24 gradientFill: a linear gradient at `degree` (clockwise from left → right)
    /// or a path gradient from the inner rectangle `left`/`right`/`top`/`bottom` out to
    /// the edges (drawn as a radial gradient around that rectangle's centre).
    fn gradient_fill(&mut self, g: &bo_model::sheet::GradientFill, rect: Rect) {
        let stops: Vec<GradientStop> = g
            .stops
            .iter()
            .filter_map(|(pos, c)| {
                resolve_color(c, self.theme).map(|color| GradientStop {
                    offset: pos.clamp(0.0, 1.0) as f32,
                    color,
                })
            })
            .collect();
        match stops.as_slice() {
            [] => return,
            [one] => {
                self.fill_rect(rect, one.color);
                return;
            }
            _ => {}
        }
        let (x0, y0, x1, y1) = (rect.x, rect.y, rect.x + rect.w, rect.y + rect.h);
        if g.kind.as_deref() == Some("path") {
            // From the inner rectangle to the edges (measured on seven of them).
            let v = |v: Option<f64>| v.unwrap_or(0.0);
            let frame = bo_render::pathgrad::Frame {
                corners: [(x0, y0), (x1, y0), (x0, y1)],
                inner: [v(g.left), v(g.top), 1.0 - v(g.right), 1.0 - v(g.bottom)],
            };
            let (x0, y0, x1, y1) = (x0 as f32, y0 as f32, x1 as f32, y1 as f32);
            let cell = [
                PathSeg::M(x0, y0),
                PathSeg::L(x1, y0),
                PathSeg::L(x1, y1),
                PathSeg::L(x0, y1),
                PathSeg::Z,
            ];
            if let Some(cmds) = bo_render::pathgrad::fill(&cell, &frame, &stops) {
                self.out.extend(cmds);
                return;
            }
        }
        let paint = if g.kind.as_deref() == Some("path") {
            let fx = |a: Option<f64>, b: Option<f64>| {
                (a.unwrap_or(0.0) + b.unwrap_or(0.0)).clamp(0.0, 2.0) / 2.0
            };
            let cx = x0 + rect.w * fx(g.left, g.right);
            let cy = y0 + rect.h * fx(g.top, g.bottom);
            let r = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)]
                .iter()
                .map(|(x, y)| ((x - cx).powi(2) + (y - cy).powi(2)).sqrt())
                .fold(0.0_f64, f64::max);
            Paint::Radial {
                cx: cx as f32,
                cy: cy as f32,
                r: r.max(0.01) as f32,
                stops,
            }
        } else {
            let (sin, cos) = g.degree.unwrap_or(0.0).to_radians().sin_cos();
            let (cx, cy) = (x0 + rect.w / 2.0, y0 + rect.h / 2.0);
            let half = f64::midpoint(rect.w * cos.abs(), rect.h * sin.abs());
            Paint::Linear {
                x1: (cx - cos * half) as f32,
                y1: (cy - sin * half) as f32,
                x2: (cx + cos * half) as f32,
                y2: (cy + sin * half) as f32,
                stops,
            }
        };
        let (x0, y0, x1, y1) = (x0 as f32, y0 as f32, x1 as f32, y1 as f32);
        self.out.push(Command::Path {
            segs: vec![
                PathSeg::M(x0, y0),
                PathSeg::L(x1, y0),
                PathSeg::L(x1, y1),
                PathSeg::L(x0, y1),
                PathSeg::Z,
            ],
            fill: Some(paint),
            stroke: None,
        });
    }

    fn edge(&mut self, e: &BorderEdge, x1: f64, y1: f64, x2: f64, y2: f64, vertical: bool) {
        // §18.18.3 ST_BorderStyle → line width in points.
        let width = match e.style.as_deref() {
            None | Some("none") => return,
            Some("hair") => 0.5,
            Some(
                "medium" | "mediumDashed" | "mediumDashDot" | "mediumDashDotDot" | "slantDashDot",
            ) => 1.5,
            Some("thick") => 2.25,
            _ => PT_PER_PX,
        };
        let color = e
            .color
            .as_ref()
            .and_then(|c| resolve_color(c, self.theme))
            .unwrap_or(Rgba(0, 0, 0, 255));
        if e.style.as_deref() == Some("double") {
            let d = PT_PER_PX;
            if vertical {
                self.line(x1 - d, y1, x2 - d, y2, PT_PER_PX, color);
                self.line(x1 + d, y1, x2 + d, y2, PT_PER_PX, color);
            } else {
                self.line(x1, y1 - d, x2, y2 - d, PT_PER_PX, color);
                self.line(x1, y1 + d, x2, y2 + d, PT_PER_PX, color);
            }
        } else {
            // §18.18.3 dashed / dotted styles.
            let dash = match e.style.as_deref() {
                Some("dotted" | "hair") => Some([1.0, 1.0]),
                Some("dashed" | "mediumDashed") => Some([3.0, 1.5]),
                Some(
                    "dashDot" | "mediumDashDot" | "dashDotDot" | "mediumDashDotDot"
                    | "slantDashDot",
                ) => Some([3.0, 1.0]),
                _ => None,
            };
            self.out.push(Command::Line {
                x1: f(x1),
                y1: f(y1),
                x2: f(x2),
                y2: f(y2),
                width: f(width),
                color,
                dash,
            });
        }
    }

    /// Borders the table styles draw in pane `p` (cells with their own border on an edge keep
    /// it).
    fn table_borders(&mut self, p: &PaneRegion, merges: &[CellRange]) {
        let list = crate::table_style::borders(self.wb, self.sheet, p.rows.clone(), p.cols.clone());
        for (r, c, edges) in list {
            if self.geom.row_height(r) <= 0.0 || self.geom.col_width(c) <= 0.0 {
                continue;
            }
            let at = CellRef::new(r, c);
            if merges.iter().any(|m| m.contains(at) && m.first != at) {
                continue;
            }
            let own = self
                .ws
                .cell(r, c)
                .and_then(|cell| self.xf(cell))
                .and_then(|xf| self.wb.styles.borders.get(xf.border_id as usize).cloned())
                .unwrap_or_default();
            let has = |e: &BorderEdge| e.style.as_deref().is_some_and(|s| s != "none");
            let mine = [
                has(&own.top),
                has(&own.bottom),
                has(&own.left),
                has(&own.right),
            ];
            let rect = Self::screen_rect(p, self.geom.cell_rect(r, c));
            let (x0, y0, x1, y1) = (rect.x, rect.y, rect.x + rect.w, rect.y + rect.h);
            let (xl, xr) = if p.rtl { (x1, x0) } else { (x0, x1) };
            let lines = [
                (x0, y0, x1, y0, false),
                (x0, y1, x1, y1, false),
                (xl, y0, xl, y1, true),
                (xr, y0, xr, y1, true),
            ];
            for (k, e) in edges.iter().enumerate() {
                let Some(e) = e else { continue };
                // None where a text runs from one cell into the next.
                let open = match k {
                    2 => self.open.contains(&(r, c)),
                    3 => self.open.contains(&(r, c + 1)),
                    _ => false,
                };
                if mine[k] || open {
                    continue;
                }
                let style = match (e.double, e.width) {
                    (true, _) => "double",
                    (_, 2) => "medium",
                    (_, 3) => "thick",
                    _ => "thin",
                };
                let edge = BorderEdge {
                    style: Some(style.into()),
                    color: Some(bo_model::sheet::SheetColor::rgb(&e.color)),
                };
                let (ax, ay, bx, by, v) = lines[k];
                self.edge(&edge, ax, ay, bx, by, v);
            }
        }
    }

    /// Lines of conditional formats (§18.8.15 dxf border), over those of the cells.
    fn rule_borders(&mut self, p: &PaneRegion, merges: &[CellRange]) {
        let mut list: Vec<(CellRef, bo_model::sheet::Border)> = self
            .cf
            .iter()
            .filter(|((r, c), _)| p.rows.contains(r) && p.cols.contains(c))
            .filter_map(|((r, c), f)| Some((CellRef::new(*r, *c), f.border.clone()?)))
            .filter(|(at, _)| !merges.iter().any(|m| m.contains(*at) && m.first != *at))
            .collect();
        list.sort_by_key(|(at, _)| (at.row, at.col));
        for (at, b) in list {
            if self.geom.row_height(at.row) <= 0.0 || self.geom.col_width(at.col) <= 0.0 {
                continue;
            }
            let r = Self::screen_rect(p, self.geom.cell_rect(at.row, at.col));
            let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
            let (xl, xr) = if p.rtl { (x1, x0) } else { (x0, x1) };
            self.edge(&b.top, x0, y0, x1, y0, false);
            self.edge(&b.bottom, x0, y1, x1, y1, false);
            self.edge(&b.left, xl, y0, xl, y1, true);
            self.edge(&b.right, xr, y0, xr, y1, true);
        }
    }

    /// How far to the right the top of `cell` stands from its bottom, for one point of height:
    /// the sides of a cell with slanted text lean with it once the cell has a border (measured
    /// black-box: §18.8.1 textRotation 1–89 and 91–179, any of the four borders; a fill alone
    /// stays upright).
    fn leaning(&self, cell: &Cell, rtl: bool) -> Option<f64> {
        let xf = self.xf(cell)?;
        let r = xf.alignment.as_ref()?.text_rotation?;
        if !matches!(r, 1..=89 | 91..=179) {
            return None;
        }
        let b = self.wb.styles.borders.get(xf.border_id as usize)?;
        let drawn = |e: &BorderEdge| e.style.as_deref().is_some_and(|s| s != "none");
        if ![&b.top, &b.bottom, &b.left, &b.right]
            .into_iter()
            .any(drawn)
        {
            return None;
        }
        let deg = rotation_degrees(if rtl { mirrored_rotation(r) } else { r })?;
        Some(1.0 / deg.to_radians().tan())
    }

    /// The fill of a cell whose sides lean; `false`: it has none.
    fn leaning_fill(&mut self, cell: &Cell, r: Rect, rtl: bool) -> bool {
        let Some(shift) = self.leaning(cell, rtl).map(|k| k * r.h) else {
            return false;
        };
        let start = self.out.len();
        if !self.cell_fill(cell, r) {
            return false;
        }
        // One colour: that of a pattern's ground or of the start of a gradient.
        let color = self.out.drain(start..).find_map(|c| match c {
            Command::FillRect { color, .. } => Some(color),
            Command::Path { fill, .. } => match fill? {
                Paint::Solid { color } => Some(color),
                Paint::Linear { stops, .. } | Paint::Radial { stops, .. } => {
                    stops.first().map(|s| s.color)
                }
            },
            _ => None,
        });
        let Some(color) = color else { return false };
        let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
        self.out.push(Command::Path {
            segs: vec![
                PathSeg::M((x0 + shift) as f32, y0 as f32),
                PathSeg::L((x1 + shift) as f32, y0 as f32),
                PathSeg::L(x1 as f32, y1 as f32),
                PathSeg::L(x0 as f32, y1 as f32),
                PathSeg::Z,
            ],
            fill: Some(Paint::Solid { color }),
            stroke: None,
        });
        true
    }

    /// Whether the top border of the cell under `at` stands beside it, that cell's sides leaning.
    fn top_moved_below(&self, at: CellRef, rtl: bool) -> bool {
        let below = self.ws.cells.get(&(at.row + 1, at.col));
        below.is_some_and(|c| {
            self.leaning(c, rtl).is_some()
                && (self.xf(c))
                    .and_then(|x| self.wb.styles.borders.get(x.border_id as usize))
                    .is_some_and(|b| b.top.style.as_deref().is_some_and(|s| s != "none"))
        })
    }

    /// The left and right borders change sides where the columns run right to left; the
    /// diagonals stay as they are.
    fn cell_borders(&mut self, at: CellRef, cell: &Cell, r: Rect, rtl: bool) {
        let Some(xf) = self.xf(cell) else { return };
        let Some(b) = self.wb.styles.borders.get(xf.border_id as usize).cloned() else {
            return;
        };
        let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
        let (xl, xr) = if rtl { (x1, x0) } else { (x0, x1) };
        if let Some(shift) = self.leaning(cell, rtl).map(|k| k * r.h) {
            self.edge(&b.top, x0 + shift, y0, x1 + shift, y0, false);
            // The line between two such cells is the top of the lower one.
            if !self.top_moved_below(at, rtl) {
                self.edge(&b.bottom, x0, y1, x1, y1, false);
            }
            self.edge(&b.left, xl + shift, y0, xl, y1, true);
            self.edge(&b.right, xr + shift, y0, xr, y1, true);
            return;
        }
        self.edge(&b.top, x0, y0, x1, y0, false);
        self.edge(&b.bottom, x0, y1, x1, y1, false);
        // None where a text runs from one cell into the next.
        if !self.open.contains(&(at.row, at.col)) {
            self.edge(&b.left, xl, y0, xl, y1, true);
        }
        if !self.open.contains(&(at.row, at.col + 1)) {
            self.edge(&b.right, xr, y0, xr, y1, true);
        }
        if b.diagonal_down {
            self.edge(&b.diagonal, x0, y0, x1, y1, false);
        }
        if b.diagonal_up {
            self.edge(&b.diagonal, x0, y1, x1, y0, false);
        }
    }

    fn font_of(&self, cell: &Cell) -> Font {
        let fonts = &self.wb.styles.fonts;
        self.xf(cell)
            .and_then(|x| fonts.get(x.font_id as usize))
            .or_else(|| fonts.first())
            .cloned()
            .unwrap_or_default()
    }

    /// Glyph runs for `text` (with per-character font fallback); returns the width.
    #[allow(clippy::type_complexity)]
    fn shape_runs(
        &mut self,
        face: FaceId,
        text: &str,
        size: f32,
    ) -> (Vec<(FaceId, String, Vec<Glyph>, f64)>, f64) {
        let mut x = 0f32;
        let mut runs = Vec::new();
        for (range, fid) in self.fonts.itemize(face, text) {
            let part = &text[range];
            let fscale = size / f32::from(self.fonts.info(fid).units_per_em.max(1));
            let shaped = self.fonts.shape(fid, part);
            let start = x;
            let mut glyphs = Vec::with_capacity(shaped.len());
            for g in shaped.iter() {
                glyphs.push(Glyph(
                    g.glyph_id,
                    x - start + g.x_offset as f32 * fscale,
                    -(g.y_offset as f32) * fscale,
                    g.cluster,
                ));
                x += g.x_advance as f32 * fscale;
            }
            runs.push((fid, part.to_owned(), glyphs, f64::from(x - start)));
        }
        (runs, f64::from(x))
    }

    fn emit_text(
        &mut self,
        face: FaceId,
        text: &str,
        size: f32,
        x: f64,
        baseline: f64,
        color: Rgba,
    ) -> f64 {
        self.emit_within(face, text, size, x, baseline, color, f64::INFINITY)
    }

    /// [`Self::emit_text`] with the characters closer together where the text is wider than `room`.
    #[allow(clippy::too_many_arguments)]
    fn emit_within(
        &mut self,
        face: FaceId,
        text: &str,
        size: f32,
        x: f64,
        baseline: f64,
        color: Rgba,
        room: f64,
    ) -> f64 {
        let (mut runs, mut width) = self.shape_runs(face, text, size);
        if width > room {
            let k = room / width;
            for (_, _, glyphs, run_w) in &mut runs {
                for g in glyphs {
                    g.1 *= k as f32;
                }
                *run_w *= k;
            }
            width = room;
        }
        let mut rx = x;
        for (fid, part, glyphs, run_w) in runs {
            if !part.trim().is_empty() {
                self.out.push(Command::Glyphs {
                    face: fid.0,
                    size,
                    x: f(rx),
                    y: f(baseline),
                    color,
                    text: part,
                    glyphs,
                });
            }
            rx += run_w;
        }
        width
    }

    fn measure(&mut self, face: FaceId, text: &str, size: f32) -> f64 {
        self.shape_runs(face, text, size).1
    }

    /// The width of `text` where each letter takes whole pixels of a screen of `ppp` device
    /// pixels a point.
    fn screen_width(&mut self, face: FaceId, text: &str, size: f32, ppp: f64) -> f64 {
        let em = (f64::from(size) * ppp).round();
        let mut px = 0.0;
        for (range, fid) in self.fonts.itemize(face, text) {
            let upem = f64::from(self.fonts.info(fid).units_per_em.max(1));
            for g in self.fonts.shape(fid, &text[range]).iter() {
                px += (f64::from(g.x_advance) * em / upem).round();
            }
        }
        px / ppp
    }

    /// The parts of a cell's text with fonts of their own (§18.4.4 r), ready to be drawn. The
    /// font of a conditional format goes over all of them; a part without a font has the cell's,
    /// one without a colour is black.
    fn parts(
        &mut self,
        cell: &Cell,
        shown: &str,
        own: &Font,
        color: Rgba,
        cf: &CellFormat,
    ) -> Option<Vec<Part>> {
        let runs = crate::rich::runs(cell, shown, own)?;
        let mut out = Vec::with_capacity(runs.len());
        for mut run in runs {
            let font = &mut run.font;
            font.bold = cf.bold.unwrap_or(font.bold);
            font.italic = cf.italic.unwrap_or(font.italic);
            font.strike = cf.strike.unwrap_or(font.strike);
            if let Some(u) = cf.underline {
                font.underline = u.then(|| "single".to_owned());
            }
            let name = font.name.as_deref().unwrap_or("Calibri");
            let face = self.fonts.resolve(name, font.bold, font.italic)?;
            let color = if run.inherits || cf.font_color.is_some() {
                color
            } else {
                (font.color.as_ref())
                    .and_then(|c| resolve_color(c, self.theme))
                    .unwrap_or(Rgba(0, 0, 0, 255))
            };
            let info = self.fonts.info(face);
            let upem = f64::from(info.units_per_em.max(1));
            out.push(Part {
                face,
                size: run.font.size.unwrap_or(11.0) as f32,
                color,
                ascent: f64::from(info.ascender) / upem,
                descent: -f64::from(info.descender) / upem,
                gap: f64::from(info.line_gap.max(0)) / upem,
                underline: f64::from(info.underline_position) / upem,
                strikeout: f64::from(info.strikeout_position) / upem,
                thick: f64::from(info.underline_thickness) / upem,
                wide: None,
                run,
            });
        }
        Some(out)
    }

    /// Width of the part `range` of `text`.
    fn parts_width(&mut self, parts: &mut [Part], text: &str, range: &Range<usize>) -> f64 {
        let mut width = 0.0;
        for p in parts {
            let Some(r) = within(&p.run.range, range) else {
                continue;
            };
            if let Some(w) = p.wide.filter(|_| r == p.run.range) {
                width += w;
                continue;
            }
            let w = self.measure(p.face, &text[r.clone()], p.size);
            if r == p.run.range && !text[r].contains('\n') {
                p.wide = Some(w);
            }
            width += w;
        }
        width
    }

    /// Draws the part `range` of `text` from `x` on, no wider than `room`.
    fn emit_parts(
        &mut self,
        parts: &mut [Part],
        text: &str,
        range: &Range<usize>,
        mut x: f64,
        baseline: f64,
        room: f64,
    ) {
        let width = self.parts_width(parts, text, range);
        let k = if width > room { room / width } else { 1.0 };
        for p in parts {
            let Some(r) = within(&p.run.range, range) else {
                continue;
            };
            let part = &text[r];
            let at = baseline - p.run.rise;
            let limit = if k < 1.0 {
                self.measure(p.face, part, p.size) * k
            } else {
                f64::INFINITY
            };
            let own = self.emit_within(p.face, part, p.size, x, at, p.color, limit);
            // §18.8.22 font u / strike.
            let size = f64::from(p.size);
            let thick = (p.thick * size).max(0.5);
            let mut lines = Vec::new();
            match p.run.font.underline.as_deref() {
                None | Some("none") => {}
                Some(u) => {
                    let y = at - p.underline * size;
                    lines.push(y);
                    if u.starts_with("double") {
                        lines.push(y + 2.0 * thick);
                    }
                }
            }
            if p.run.font.strike {
                lines.push(at - p.strikeout * size);
            }
            for y in lines {
                self.line(x, y, x + own, y, thick, p.color);
            }
            x += own;
        }
    }

    /// The value in its number format, that of a conditional format first (§18.8.14).
    fn shown(&self, at: CellRef, cell: &Cell) -> Formatted {
        let code = self
            .cf
            .get(&(at.row, at.col))
            .and_then(|c| c.num_fmt.as_deref());
        let Some(code) = code else {
            return format_cell(self.wb, cell, &self.opts.locale);
        };
        NumberFormat::parse_with(code, &self.opts.locale).format(
            &cell.value,
            &FormatOptions {
                locale: self.opts.locale,
                date1904: self.wb.date1904,
            },
        )
    }

    #[allow(clippy::too_many_lines)]
    fn cell_text(&mut self, p: &PaneRegion, at: CellRef, cell: &Cell, merges: &[CellRange]) {
        if matches!(cell.value, CellValue::Empty) {
            return;
        }
        // Show formulas (§18.3.1.87 showFormulas): the formula text, left aligned
        // unless the cell sets an alignment (our choice), without number formatting.
        let formula = if self.show_formulas {
            cell.formula
                .as_ref()
                .filter(|f| !f.text.is_empty())
                .map(|f| format!("={}", f.text))
        } else {
            None
        };
        let as_formula = formula.is_some();
        let mut fmt = match formula {
            Some(text) => Formatted {
                text,
                ..Formatted::default()
            },
            None => self.shown(at, cell),
        };
        if let (false, CellValue::Error(_), Some(t)) =
            (as_formula, &cell.value, &self.opts.error_text)
        {
            fmt.text.clone_from(t);
        }
        if fmt.text.is_empty() {
            return;
        }
        let cf = self.cf.get(&(at.row, at.col)).cloned().unwrap_or_default();
        if cf.hide_value {
            return;
        }
        let mut font = self.font_of(cell);
        // Conditional formatting font overrides (§18.8.14 dxf font).
        if let Some(b) = cf.bold {
            font.bold = b;
        }
        if let Some(i) = cf.italic {
            font.italic = i;
        }
        if let Some(s) = cf.strike {
            font.strike = s;
        }
        if let Some(u) = cf.underline {
            font.underline = u.then(|| "single".to_owned());
        }
        let mut size = font.size.unwrap_or(11.0) as f32;
        let name = font.name.clone().unwrap_or_else(|| "Calibri".into());
        let Some(face) = self.fonts.resolve(&name, font.bold, font.italic) else {
            return;
        };
        let color = cf
            .font_color
            .or_else(|| {
                fmt.color.map(|c| {
                    let (r, g, b) = c.rgb();
                    Rgba(r, g, b, 255)
                })
            })
            .or_else(|| {
                font.color
                    .as_ref()
                    .and_then(|c| resolve_color(c, self.theme))
            })
            .unwrap_or(Rgba(0, 0, 0, 255));
        let align = self
            .xf(cell)
            .and_then(|x| x.alignment.clone())
            .unwrap_or_default();
        let is_number = matches!(cell.value, CellValue::Number(_));
        // §18.18.40 ST_HorizontalAlignment; `general` aligns numbers right, text
        // left, booleans and errors centred.
        let halign = match align.horizontal.as_deref() {
            Some("left" | "fill" | "justify" | "distributed") => HAlign::Left,
            Some("center" | "centerContinuous") => HAlign::Center,
            Some("right") => HAlign::Right,
            // Show formulas: constants are left aligned too, as the reference shows them.
            _ if as_formula || self.show_formulas => HAlign::Left,
            _ => match cell.value {
                CellValue::Number(_) | CellValue::Date(_) => HAlign::Right,
                CellValue::Bool(_) | CellValue::Error(_) => HAlign::Center,
                // §18.8.1 readingOrder: right-to-left text starts at the right.
                _ if align.reading_order == Some(2) => HAlign::Right,
                _ => HAlign::Left,
            },
        };
        let own = Self::screen_rect(p, self.geom.cell_rect(at.row, at.col));
        // The cells it is centred over or repeated in (§18.18.40 centerContinuous, fill).
        let across = Across::of(align.horizontal.as_deref());
        let block = match across {
            Some(_) => across::block(self.ws, &self.wb.styles, self.geom.merges(), at),
            None => CellRange::single(at),
        };
        let rect = if block.last == at {
            own
        } else {
            Self::screen_rect(p, self.geom.range_rect(block))
        };
        // On paper the reference leaves four dots and a quarter of a digit of the cell's font, up
        // to whole dots, beside a text (measured black-box: Calibri and Arial, 8 to 36 points).
        let printed = (self.opts.paper)
            .then(|| crate::fit::FitFont::new(&font, self.fonts, geometry::DOTS))
            .flatten();
        let pad = match &printed {
            Some(fit) => (fit.quarter() + 4.0) * PRINTER_DOT,
            None => 2.0 * PT_PER_PX,
        };
        let mut own_indent = f64::from(align.indent.unwrap_or(0)) * self.geom.metrics.indent_pt;
        // An indent moves a centred block half its width (measured black-box).
        let shift = if across == Some(Across::Center) {
            std::mem::take(&mut own_indent) / 2.0
        } else {
            0.0
        };
        // Room for the + / − button of a pivot item, on the side its text starts from.
        let drill = self
            .drill
            .get(&(at.row, at.col))
            .copied()
            .filter(|_| align.text_rotation.unwrap_or(0) == 0);
        let indent = own_indent
            + drill
                .filter(|_| (halign == HAlign::Left) != p.rtl)
                .map_or(0.0, |d| d.shift);
        let info = self.fonts.info(face).clone();
        let upem = f64::from(info.units_per_em.max(1));
        let rotation = align
            .text_rotation
            .filter(|r| *r != 0 && (*r <= 180 || *r == 255))
            .map(|r| if p.rtl { mirrored_rotation(r) } else { r });
        // Turned text and numbers of the General alignment stand where the line starts from the
        // bottom of the cell: rising text at the left and falling text at the right, straight up
        // at the right and straight down at the left, all the other way round in a right-to-left
        // sheet; stacked text in the middle (measured black-box).
        let general = matches!(align.horizontal.as_deref(), None | Some("general"));
        // Parts of the text in fonts of their own (§18.4.4 r).
        let mut parts = if as_formula {
            None
        } else {
            self.parts(cell, &fmt.text, &font, color, &cf)
        };
        let halign = match rotation {
            Some(255) if general => HAlign::Center,
            Some(r) if general && halign != HAlign::Center => {
                if matches!(r, 1..=89 | 180) == p.rtl {
                    HAlign::Right
                } else {
                    HAlign::Left
                }
            }
            // Text straight up or down keeps its side of the column's start in a right-to-left
            // sheet, unlike slanted text (measured black-box).
            Some(90 | 180) if p.rtl && halign == HAlign::Left => HAlign::Right,
            Some(90 | 180) if p.rtl && halign == HAlign::Right => HAlign::Left,
            _ => halign,
        };
        // §18.8.1 alignment/@shrinkToFit: scale the font down until the (unwrapped,
        // possibly rotated) text fits the cell width.
        let shrinks = align.shrink_to_fit && across != Some(Across::Fill);
        if shrinks && !align.wrap_text && rotation != Some(255) {
            let avail = (rect.w - 2.0 * pad - indent).max(0.0);
            let mut one = fmt.clone();
            one.text = one.text.replace('\n', " ");
            let w = match &mut parts {
                Some(parts) => self.parts_width(parts, &one.text, &(0..one.text.len())),
                None => layout_line(&one, 0.0, &mut |t: &str| self.measure(face, t, size)).width,
            };
            let needed = match rotation.and_then(rotation_degrees) {
                Some(deg) => {
                    let lh = f64::from(i32::from(info.ascender) - i32::from(info.descender))
                        * f64::from(size)
                        / upem;
                    rotated_extent(w, lh, deg).0
                }
                None => w,
            };
            let k = shrink_scale(needed, avail);
            size = (f64::from(size) * k) as f32;
            for part in parts.iter_mut().flatten() {
                part.scale(k);
            }
        }
        let ascent = f64::from(info.ascender) * f64::from(size) / upem;
        let descent = -f64::from(info.descender) * f64::from(size) / upem;
        let line_h = ascent + descent + f64::from(info.line_gap.max(0)) * f64::from(size) / upem;

        // §18.8.1 alignment/@textRotation: 1–90 counter-clockwise, 91–180 clockwise
        // by (value − 90) degrees, 255 = vertical (stacked) text.
        if let Some(rot) = rotation {
            self.open_block(p, block);
            let pad = 2.0 * PT_PER_PX;
            let v = align.vertical.as_deref();
            let text = fmt.text.replace('\n', " ");
            let leaning = self.leaning(cell, p.rtl);
            // The text of a leaning cell is cut at its top and bottom alone.
            let beside = leaning.map_or(0.0, |k| (k * rect.h).abs());
            self.out.push(Command::PushClip {
                x: f(rect.x - beside),
                y: f(rect.y),
                w: f(rect.w + 2.0 * beside),
                h: f(rect.h),
            });
            if rot == 255 {
                let chars: Vec<(usize, char)> = (text.char_indices())
                    .filter(|(_, c)| *c != ' ')
                    .take(1000)
                    .collect();
                let total = line_h * chars.len() as f64;
                let top = match v {
                    Some("top") => rect.y + pad / 2.0,
                    Some("center" | "justify" | "distributed") => rect.y + (rect.h - total) / 2.0,
                    _ => rect.y + rect.h - total - pad / 2.0,
                };
                for (i, (at, ch)) in chars.iter().enumerate() {
                    let s = ch.to_string();
                    let own = parts.iter().flatten().find(|p| p.run.range.contains(at));
                    let (face, size, color) =
                        own.map_or((face, size, color), |p| (p.face, p.size, p.color));
                    let w = self.measure(face, &s, size);
                    let x = match halign {
                        HAlign::Left => rect.x + pad + indent,
                        HAlign::Right => rect.x + rect.w - pad - w,
                        HAlign::Center => rect.x + (rect.w - w) / 2.0 - shift,
                    };
                    self.emit_text(face, &s, size, x, top + line_h * i as f64 + ascent, color);
                }
            } else {
                let deg = rotation_degrees(rot).unwrap_or(0.0);
                let whole = 0..text.len();
                let w = match &mut parts {
                    Some(parts) => self.parts_width(parts, &text, &whole),
                    None => self.measure(face, &text, size),
                };
                let (ascent, descent) = parts.as_ref().map_or((ascent, descent), |parts| {
                    let line = line_of(parts, &text, &whole);
                    (line.ascent, line.descent)
                });
                // Bounding box of the rotated line, placed by the cell alignment.
                let place_h = match halign {
                    HAlign::Left => Place::Start,
                    HAlign::Right => Place::End,
                    HAlign::Center => Place::Center,
                };
                let place_v = match v {
                    Some("top") => Place::Start,
                    Some("center" | "justify" | "distributed") => Place::Center,
                    _ => Place::End,
                };
                let slanted = deg.abs() > 0.5 && deg.abs() < 89.5;
                let geo = if slanted && (self.opts.paper || leaning.is_some()) {
                    // The height of the line as Windows has it, whatever the font says besides.
                    let tall = |face: FaceId, size: f32| {
                        let i = self.fonts.info(face);
                        let of = |v: u16| {
                            f64::from(v) * f64::from(size) / f64::from(i.units_per_em.max(1))
                        };
                        (of(i.win_ascent), of(i.win_descent))
                    };
                    let win = match &parts {
                        Some(parts) => (parts.iter().map(|p| tall(p.face, p.size)))
                            .fold((0.0_f64, 0.0_f64), |a, b| (a.0.max(b.0), a.1.max(b.1))),
                        None => tall(face, size),
                    };
                    let (ascent, descent) = if win.0 > 0.0 { win } else { (ascent, descent) };
                    let leaning = leaning.is_some();
                    RotatedLine::slanted(
                        rect, w, ascent, descent, deg, place_h, place_v, indent, leaning,
                    )
                } else {
                    RotatedLine::new(rect, w, ascent, descent, deg, place_h, place_v, pad, indent)
                };
                // Counter-clockwise on screen (y down): x' = cos·x + sin·y, y' = −sin·x + cos·y.
                self.out.push(Command::PushTransform {
                    m: geo.matrix().map(f),
                });
                let (x0, baseline) = (geo.local_x, geo.local_y);
                if let Some(parts) = &mut parts {
                    self.emit_parts(parts, &text, &whole, x0, baseline, f64::INFINITY);
                } else {
                    let width = self.emit_text(face, &text, size, x0, baseline, color);
                    let thick =
                        (f64::from(info.underline_thickness) * f64::from(size) / upem).max(0.5);
                    if font.underline.as_deref().is_some_and(|u| u != "none") {
                        let y =
                            baseline - f64::from(info.underline_position) * f64::from(size) / upem;
                        self.line(x0, y, x0 + width, y, thick, color);
                    }
                    if font.strike {
                        let y =
                            baseline - f64::from(info.strikeout_position) * f64::from(size) / upem;
                        self.line(x0, y, x0 + width, y, thick, color);
                    }
                }
                self.out.push(Command::PopTransform);
            }
            self.out.push(Command::PopClip);
            return;
        }

        // Lines: wrapped text or a single line.
        // A repeated number has to fit its own cell, anything else its block.
        let filled = across == Some(Across::Fill);
        let room = (rect.w - 2.0 * pad - indent).max(0.0);
        let avail = if filled && is_number {
            (own.w - 2.0 * pad - indent).max(0.0)
        } else {
            room
        };
        // A General number too wide for its column shows fewer decimals, then scientific
        // notation, before `#` (black-box behaviour of desktop spreadsheets for the General
        // format, ECMA-376 Part 1, §18.8.30 numFmtId 0).
        // Lines are broken and numbers fitted in whole pixels of the screen or whole dots of the
        // paper (see `fit`), where the font's own are known.
        let paper = printed.is_some();
        let ppp = if paper {
            Some(geometry::DOTS)
        } else {
            self.geom.screen.filter(|_| !self.opts.paper)
        };
        let breaks = ppp
            .filter(|_| !shrinks)
            .and_then(|ppp| match &printed {
                Some(fit) => Some(fit.clone()),
                None => crate::fit::FitFont::new(&font, self.fonts, ppp),
            })
            .zip(ppp);
        // Lines are broken where the height of the row counts them, whatever the font.
        let fit = breaks.clone().filter(|(fit, _)| fit.exact());
        // Points a number of `extent` pixels needs.
        let needs = |f: &crate::fit::FitFont, extent: f64, ppp: f64| {
            let beside = if paper { f.paper_pad() } else { f.pad() };
            (extent + beside) / ppp - 2.0 * pad - 1e-6
        };
        let line_room = |f: &crate::fit::FitFont, width: f64| {
            if paper {
                f.paper_line_room(width)
            } else {
                f.line_room(width)
            }
        };
        if let (CellValue::Number(n), false) = (&cell.value, as_formula) {
            let general = self.xf(cell).map_or(0, |x| x.num_fmt_id) == 0;
            let decimal = self.opts.locale.decimal;
            let mut shows = |t: &str| match &fit {
                Some((fit, ppp)) => {
                    // Decimals need half a digit more on paper (measured black-box).
                    let more = if paper && t.contains(decimal) {
                        fit.half_digit()
                    } else {
                        0.0
                    };
                    needs(fit, fit.extent(self.fonts, t) + more, *ppp) <= avail
                }
                None => self.measure(face, t, size) <= avail,
            };
            if general && !fmt.invalid && !shows(&fmt.text) {
                let fitted = general_fit(*n, decimal, &mut shows);
                if let Some(t) = fitted {
                    fmt.text = t;
                }
            }
        }
        let mut lines: Vec<String> = Vec::new();
        // `_x` gaps and `*x` fill (§18.8.31) for a single unwrapped line.
        let mut one = fmt.clone();
        one.text = one.text.replace('\n', " ");
        let mut single = layout_line(&one, avail, &mut |t: &str| self.measure(face, t, size));
        let text = if fmt.fill.is_some() || (parts.is_some() && !align.wrap_text) {
            single.text.clone()
        } else {
            fmt.text.clone()
        };
        // A repeated text is one line.
        let wraps = align.wrap_text && !is_number && !filled;
        // Text in several fonts: its lines as parts of `text`.
        let mut ranges: Vec<Range<usize>> = Vec::new();
        if let Some(parts) = &mut parts {
            if wraps {
                let runs: Vec<Run> = parts.iter().map(|p| p.run.clone()).collect();
                let pixels = breaks.as_ref().and_then(|(fit, ppp)| {
                    let rich = RichFit::new(&runs, self.fonts, *ppp)?;
                    Some((line_room(fit, rect.w - indent), rich, *ppp))
                });
                ranges = match pixels {
                    Some((room, rich, ppp)) => wrap_ranges(&text, room, &mut |r| {
                        rich.extent(self.fonts, &text, &r) / ppp
                    }),
                    None => wrap_ranges(&text, avail, &mut |r| self.parts_width(parts, &text, &r)),
                };
                lines = ranges.iter().map(|r| text[r.clone()].to_owned()).collect();
            } else {
                ranges.push(0..single.text.len());
                lines.push(single.text.clone());
            }
        } else if wraps {
            lines = match &breaks {
                Some((fit, ppp)) => {
                    let room = line_room(fit, rect.w - indent);
                    wrap_lines(&text, room, &mut |t| fit.extent(self.fonts, t) / ppp)
                }
                None => wrap_lines(&text, avail, &mut |t| self.measure(face, t, size)),
            };
        } else {
            lines.push(single.text.clone());
        }
        let mut use_single = !wraps && parts.is_none();
        // Numbers that do not fit show `#` across the cell. The reference application counts
        // whole pixels of digits, which on a screen are up to 3 % narrower than the font says:
        // a date in Calibri 11 (56.1 pt with its margins) still shows in a column of 55.8 pt.
        // The margins have room for the difference.
        let tolerance = (single.width * 0.03).clamp(0.5, 2.0);
        let narrow = is_number
            && match &fit {
                Some((fit, ppp)) => {
                    let mut extent = |t: &str| fit.extent(self.fonts, t) / ppp;
                    let own = layout_line(&one, 0.0, &mut extent).width;
                    needs(fit, own * ppp, *ppp) > avail
                }
                None => single.width > avail + tolerance,
            };
        if is_number && (fmt.invalid || narrow) {
            let hw = self.measure(face, "#", size).max(0.1);
            let n = ((avail / hw).floor() as usize).max(1);
            lines = vec!["#".repeat(n.min(255))];
            use_single = false;
        } else {
            self.open_block(p, block);
            if filled && fmt.fill.is_none() {
                let n = if let Some(ppp) = self.geom.screen {
                    // Measured black-box at 120 dpi over 960 px, 20 texts in Calibri 11 and
                    // Arial 10: letters are whole pixels wide, and only the margin at the start
                    // is kept free.
                    let known = crate::fit::FitFont::new(&font, self.fonts, ppp)
                        .filter(crate::fit::FitFont::exact);
                    let width = match known {
                        Some(f) => f.extent(self.fonts, &one.text) / ppp,
                        None => self.screen_width(face, &one.text, size, ppp),
                    };
                    across::repeats(width, room + pad, 0.0)
                } else {
                    let slack = (room * 0.03).clamp(0.5, pad);
                    across::repeats(single.width, room, slack)
                };
                if n > 1 {
                    one.text = one.text.repeat(n);
                    single = layout_line(&one, room, &mut |t: &str| self.measure(face, t, size));
                }
            }
        }
        if use_single {
            // Draw the laid-out runs (gaps are not drawn).
            single.segments.retain(|sg| !sg.text.is_empty());
        }

        // Clip: the cell, or for unwrapped left/right text the run of empty cells it overflows into.
        let mut clip = rect;
        // The columns it covers.
        let (mut low, mut high) = (at.col, block.last.col);
        let width0 = if use_single {
            single.width
        } else if let Some(parts) = &mut parts {
            self.parts_width(parts, &lines[0], &(0..lines[0].len()))
        } else {
            self.measure(face, &lines[0], size)
        };
        if !wraps
            && !is_number
            && !filled
            && width0 > avail
            && merges.iter().all(|m| !m.contains(at))
        {
            let row_cells = |c: u32| {
                self.ws
                    .cell(at.row, c)
                    .is_some_and(|c| !matches!(c.value, CellValue::Empty))
            };
            // The text runs over the empty cells after it (`true`: towards higher columns) or
            // before it, on the side its alignment leaves open.
            match halign {
                HAlign::Left | HAlign::Right if (halign == HAlign::Left) != p.rtl => {
                    let mut c = at.col + 1;
                    let mut more = 0.0;
                    while c < p.cols.end
                        && !row_cells(c)
                        && rect.w + more - pad - indent < width0 + pad
                    {
                        more += self.geom.col_width(c);
                        c += 1;
                    }
                    high = c - 1;
                    clip.w += more;
                    if p.rtl {
                        clip.x -= more;
                    }
                }
                HAlign::Left | HAlign::Right => {
                    let mut c = at.col;
                    let mut more = 0.0;
                    while c > p.cols.start
                        && !row_cells(c - 1)
                        && rect.w + more - pad - indent < width0 + pad
                    {
                        c -= 1;
                        more += self.geom.col_width(c);
                    }
                    low = c;
                    clip.w += more;
                    if !p.rtl {
                        clip.x -= more;
                    }
                }
                HAlign::Center
                    if matches!(cell.value, CellValue::Text(_) | CellValue::RichText(_)) =>
                {
                    let over = (width0 - rect.w) / 2.0;
                    let (mut before, mut after) = (0.0, 0.0);
                    let mut c = at.col;
                    while c > 0 && before < over && !row_cells(c - 1) {
                        c -= 1;
                        before += self.geom.col_width(c);
                    }
                    low = c;
                    let mut c = block.last.col + 1;
                    while c < p.cols.end && after < over && !row_cells(c) {
                        after += self.geom.col_width(c);
                        c += 1;
                    }
                    high = c - 1;
                    clip.x -= if p.rtl { after } else { before };
                    clip.w += before + after;
                }
                HAlign::Center => {}
            }
        }
        let outside = !p.cols.contains(&at.col) && self.geom.merge_at(at).is_none();
        if outside && (clip.x + clip.w <= p.screen.x || clip.x >= p.screen.x + p.screen.w) {
            return;
        }
        if low < at.col || high > block.last.col {
            let x = match halign {
                HAlign::Left => rect.x + pad + indent,
                HAlign::Right => rect.x + rect.w - pad - width0 - indent,
                HAlign::Center => rect.x + (rect.w - width0) / 2.0 - shift,
            };
            self.open_between(p, at.row, low..high, (x, x + width0));
        }
        self.out.push(Command::PushClip {
            x: f(clip.x),
            y: f(clip.y),
            w: f(clip.w),
            h: f(clip.h),
        });
        // On a screen lines are as far apart as rows of one line are high, as the reference has
        // them and as a row fitted to them has room for.
        let line_h = match self.geom.screen {
            Some(ppp) if !self.opts.paper && lines.len() > 1 => {
                let name = font.name.as_deref().unwrap_or("Calibri");
                crate::geometry::row_px(name, f64::from(size), self.fonts, ppp) / ppp
            }
            _ => line_h,
        };
        // Every line of text in several fonts has a height of its own.
        let mut rows: Vec<Line> = Vec::new();
        if let Some(parts) = &parts {
            // The height of a single line does not matter.
            let pixels = (self.geom.screen).filter(|_| !self.opts.paper && ranges.len() > 1);
            let runs: Vec<Run> = match pixels {
                Some(_) => parts.iter().map(|p| p.run.clone()).collect(),
                None => Vec::new(),
            };
            for r in &ranges {
                let mut line = line_of(parts, &text, r);
                if let Some(ppp) = pixels {
                    line.pitch = crate::rich::line_px(&runs, &text, r, self.fonts, ppp) / ppp;
                }
                rows.push(line);
            }
        }
        let total_h = match rows.split_last() {
            Some((last, before)) => {
                before.iter().map(|l| l.pitch).sum::<f64>() + last.ascent + last.descent
            }
            None => line_h * (lines.len().max(1) - 1) as f64 + ascent + descent,
        };
        // §18.18.88 ST_VerticalAlignment (default bottom).
        let top = match align.vertical.as_deref() {
            Some("top") if self.opts.paper => {
                rect.y
                    + 4.0 * PRINTER_DOT
                    + f64::from(info.line_gap.max(0)) * f64::from(size) / upem
            }
            Some("top") => rect.y + pad / 2.0,
            Some("center" | "justify" | "distributed") => rect.y + (rect.h - total_h) / 2.0,
            // Text at the bottom has its last baseline where the font reaching furthest down
            // in the row has it, whatever its own size (measured black-box).
            _ => {
                let last = rows.last().map_or(descent, |l| l.descent);
                rect.y + rect.h - total_h + last - self.under(at, merges, p.cols.end)
            }
        };
        if let Some((d, b)) = drill.and_then(|d| Some((d, d.button?))) {
            let before = own_indent + d.shift - crate::pivot::drill::SHIFT;
            self.drill_button(p.rtl, rect, before, top + ascent, b.collapsed);
        }
        let mut above = 0.0;
        for (i, line) in lines.iter().enumerate() {
            // Lines broken in whole pixels can be a little wider than their room.
            let room = if wraps && fit.is_some() {
                avail
            } else {
                f64::INFINITY
            };
            let w = if use_single {
                single.width
            } else if let Some(parts) = &mut parts {
                self.parts_width(parts, &text, &ranges[i]).min(room)
            } else {
                self.measure(face, line, size).min(room)
            };
            let x = match halign {
                HAlign::Left => rect.x + pad + indent,
                HAlign::Right => rect.x + rect.w - pad - w - indent,
                HAlign::Center => rect.x + (rect.w - w) / 2.0 - shift,
            };
            if let (Some(parts), Some(row)) = (&mut parts, rows.get(i)) {
                let baseline = top + above + row.ascent;
                above += row.pitch;
                self.emit_parts(parts, &text, &ranges[i], x, baseline, room);
                continue;
            }
            let baseline = top + line_h * i as f64 + ascent;
            let width = if use_single {
                for sg in single.segments.clone() {
                    self.emit_text(face, &sg.text, size, x + sg.x, baseline, color);
                }
                single.width
            } else {
                self.emit_within(face, line, size, x, baseline, color, room)
            };
            // §18.8.22 font u / strike: underline below the baseline, strike through x-height.
            let thick = (f64::from(info.underline_thickness) * f64::from(size) / upem).max(0.5);
            if font.underline.as_deref().is_some_and(|u| u != "none") {
                let y = baseline - f64::from(info.underline_position) * f64::from(size) / upem;
                self.line(x, y, x + width, y, thick, color);
                if font
                    .underline
                    .as_deref()
                    .is_some_and(|u| u.starts_with("double"))
                {
                    self.line(x, y + 2.0 * thick, x + width, y + 2.0 * thick, thick, color);
                }
            }
            if font.strike {
                let y = baseline - f64::from(info.strikeout_position) * f64::from(size) / upem;
                self.line(x, y, x + width, y, thick, color);
            }
        }
        self.out.push(Command::PopClip);
    }

    /// Points between the baseline of text at the bottom of the cell `at` and the cell's edge.
    fn under(&mut self, at: CellRef, merges: &[CellRange], cols: u32) -> f64 {
        let under = self.geom.under;
        let below = self.below.take().unwrap_or_else(|| {
            let styles = &self.wb.styles;
            let mut of = |font: Option<&bo_model::sheet::Font>| {
                let name = font.and_then(|f| f.name.as_deref()).unwrap_or("Calibri");
                let size = font.and_then(|f| f.size).unwrap_or(11.0);
                geometry::below_px(name, size, self.fonts, under.ppp)
            };
            let fonts: Vec<f64> = styles.fonts.iter().map(|f| of(Some(f))).collect();
            let own = fonts.first().copied().unwrap_or_else(|| of(None));
            let font = |x: &CellXf| fonts.get(x.font_id as usize).copied().unwrap_or(own);
            std::iter::once(own)
                .chain(styles.cell_xfs.iter().map(font))
                .collect()
        });
        let own = below[0];
        let most = below.iter().copied().fold(own, f64::max);
        let of = |style: u32| below.get(style as usize + 1).copied().unwrap_or(own);
        let rich = |r: &mut Self, cell: &Cell| {
            let CellValue::RichText(runs) = &cell.value else {
                return 0.0;
            };
            (runs.iter().filter_map(|r| r.font.as_ref()))
                .map(|f| {
                    let name = f.name.as_deref().unwrap_or("Calibri");
                    geometry::below_px(name, f.size.unwrap_or(11.0), r.fonts, under.ppp)
                })
                .fold(0.0, f64::max)
        };
        let px = if merges.iter().any(|m| m.contains(at)) {
            let cell = self.ws.cell(at.row, at.col);
            cell.map_or(own, |c| own.max(of(c.style)).max(rich(self, c)))
        } else if let Some(px) = self.rows_below.get(&at.row) {
            *px
        } else {
            // Fonts of parts of a text count too; far to the right nothing looks for them.
            let near = 0..cols.max(1024);
            let mut px = own;
            for (&(_, c), cell) in self.ws.cells.range((at.row, 0)..=(at.row, u32::MAX)) {
                if px >= most && !near.contains(&c) {
                    break;
                }
                let need = of(cell.style).max(rich(self, cell));
                let here = CellRef::new(at.row, c);
                if need > px && merges.iter().all(|m| !m.contains(here)) {
                    px = need;
                }
            }
            self.rows_below.insert(at.row, px);
            px
        };
        self.below = Some(below);
        under.points(px)
    }

    /// The label of a row or column: in the middle, a tall row's on the line where its cells
    /// have their text (at the bottom), as the reference.
    fn header_label(&mut self, text: &str, r: Rect) {
        let own = (self.wb.styles.fonts.first()).and_then(|f| f.size);
        let mut size = own
            .map_or(11.0, |s| s as f32)
            .min(self.opts.header_font_size);
        let name = self
            .wb
            .styles
            .fonts
            .first()
            .and_then(|f| f.name.clone())
            .unwrap_or_else(|| "Calibri".into());
        let Some(face) = self.fonts.resolve(&name, false, false) else {
            return;
        };
        let info = self.fonts.info(face).clone();
        // Row numbers of many digits get smaller rather than cut.
        let room = (r.w - 2.0).max(1.0);
        let mut w = self.measure(face, text, size);
        if w > room && text.starts_with(|c: char| c.is_ascii_digit()) {
            size = (f64::from(size) * room / w) as f32;
            w = self.measure(face, text, size);
        }
        let upem = f64::from(info.units_per_em.max(1));
        let ascent = f64::from(info.ascender) * f64::from(size) / upem;
        let descent = -f64::from(info.descender) * f64::from(size) / upem;
        let x = r.x + (r.w - w) / 2.0;
        let line = r.h.min(self.geom.metrics.default_row_height_pt);
        let baseline = r.y + r.h - (line - ascent - descent) / 2.0 - descent;
        let color = self.opts.header_text;
        self.emit_text(face, text, size, x, baseline, color);
    }

    fn headers(&mut self, layout: &ViewLayout) {
        let vp = layout.viewport;
        let (bg, line) = (self.opts.header_background, self.opts.header_line);
        let lw = PT_PER_PX;
        let rtl = layout.rtl;
        // The row headers: at the left, or at the right of a right-to-left sheet; `edge` is
        // their line towards the cells.
        let (side, edge) = if rtl {
            let x = vp.width - vp.header_width;
            (x, x + lw / 2.0)
        } else {
            (0.0, vp.header_width - lw / 2.0)
        };
        // Column headers above the bottom regions (main + left), row headers left
        // of the right regions (main + top).
        for p in &layout.panes {
            if matches!(p.kind, PaneKind::Main | PaneKind::Left) && vp.header_height > 0.0 {
                let band = Rect {
                    x: p.screen.x,
                    y: 0.0,
                    w: p.screen.w,
                    h: vp.header_height,
                };
                if band.w > 0.0 {
                    self.out.push(Command::PushClip {
                        x: f(band.x),
                        y: f(band.y),
                        w: f(band.w),
                        h: f(band.h),
                    });
                    self.fill_rect(band, bg);
                    for c in p.cols.clone() {
                        let w = self.geom.col_width(c);
                        if w <= 0.0 {
                            continue;
                        }
                        let cell = Rect {
                            y: 0.0,
                            h: vp.header_height,
                            ..p.to_screen_rect(Rect {
                                x: self.geom.col_x(c),
                                y: 0.0,
                                w,
                                h: 0.0,
                            })
                        };
                        self.header_label(&col_to_letters(c), cell);
                        let end = if rtl {
                            cell.x + lw / 2.0
                        } else {
                            cell.x + w - lw / 2.0
                        };
                        self.line(end, 0.0, end, vp.header_height, lw, line);
                    }
                    self.line(
                        band.x,
                        band.h - lw / 2.0,
                        band.x + band.w,
                        band.h - lw / 2.0,
                        lw,
                        line,
                    );
                    self.out.push(Command::PopClip);
                }
            }
            if matches!(p.kind, PaneKind::Main | PaneKind::Top) && vp.header_width > 0.0 {
                let band = Rect {
                    x: side,
                    y: p.screen.y,
                    w: vp.header_width,
                    h: p.screen.h,
                };
                if band.h > 0.0 {
                    self.out.push(Command::PushClip {
                        x: f(band.x),
                        y: f(band.y),
                        w: f(band.w),
                        h: f(band.h),
                    });
                    self.fill_rect(band, bg);
                    for r in p.rows.clone() {
                        let h = self.geom.row_height(r);
                        if h <= 0.0 {
                            continue;
                        }
                        let y = p.to_screen_y(self.geom.row_y(r));
                        if y < band.y - 1e-6 {
                            // The hidden near edge of a row cut by scrolling: a line without
                            // width tells it to the editor (nothing is drawn).
                            self.line(side, y, side + vp.header_width, y, 0.0, line);
                        }
                        let cell = Rect {
                            x: side,
                            y,
                            w: vp.header_width,
                            h,
                        };
                        self.header_label(&(r + 1).to_string(), cell);
                        self.line(
                            side,
                            y + h - lw / 2.0,
                            side + vp.header_width,
                            y + h - lw / 2.0,
                            lw,
                            line,
                        );
                    }
                    self.line(edge, band.y, edge, band.y + band.h, lw, line);
                    self.out.push(Command::PopClip);
                }
            }
        }
        if vp.header_width > 0.0 && vp.header_height > 0.0 {
            let corner = Rect {
                x: side,
                y: 0.0,
                w: vp.header_width,
                h: vp.header_height,
            };
            self.fill_rect(corner, bg);
            self.line(edge, 0.0, edge, corner.h, lw, line);
            self.line(
                side,
                corner.h - lw / 2.0,
                side + corner.w,
                corner.h - lw / 2.0,
                lw,
                line,
            );
        }
        // Frozen-pane divider lines.
        if layout.frozen_cols > 0 || layout.frozen_rows > 0 {
            if let Some(main) = layout.panes.iter().find(|p| p.kind == PaneKind::Main) {
                let c = Rgba(0x9A, 0xA0, 0xA6, 255);
                if layout.frozen_cols > 0 {
                    let x = main.screen.x + if rtl { main.screen.w } else { 0.0 };
                    self.line(x, vp.header_height, x, vp.height, lw, c);
                }
                if layout.frozen_rows > 0 {
                    let from = if rtl { 0.0 } else { vp.header_width };
                    self.line(
                        from,
                        main.screen.y,
                        from + vp.width - vp.header_width,
                        main.screen.y,
                        lw,
                        c,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod general_fit_tests {
    #[test]
    fn general_numbers_lose_decimals_then_go_scientific() {
        let max = |n: usize| move |t: &str| t.chars().count() <= n;
        assert_eq!(
            super::general_fit(-0.000_125, ',', &mut max(8)).as_deref(),
            Some("-0,00013")
        );
        assert_eq!(
            super::general_fit(46_341.482_361, '.', &mut max(8)).as_deref(),
            Some("46341.48")
        );
        assert_eq!(
            super::general_fit(1.0 / 3.0, '.', &mut max(8)).as_deref(),
            Some("0.333333")
        );
        assert_eq!(
            super::general_fit(123_456_789_012.0, '.', &mut max(8)).as_deref(),
            Some("1.23E+11")
        );
        assert_eq!(
            super::general_fit(0.000_000_012_3, '.', &mut max(6)).as_deref(),
            Some("1E-08")
        );
        assert_eq!(super::general_fit(123_456.0, '.', &mut max(2)), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::SheetMetrics;
    use bo_model::sheet::{Border, CellAlignment, RowInfo, Stylesheet};

    fn fonts() -> FontManager {
        let mut fm = FontManager::new();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        fm.add_fonts_from_dir(&dir);
        fm
    }

    fn workbook() -> Workbook {
        let mut wb = Workbook::new();
        let mut ss = Stylesheet::default_styles();
        let red_fill = ss.add_fill(Fill::solid("FF0000"));
        let num = ss.add_num_fmt("#,##0.00");
        let border = ss.add_border(Border {
            bottom: BorderEdge {
                style: Some("thick".into()),
                color: None,
            },
            ..Border::default()
        });
        let filled = ss.add_xf(CellXf {
            fill_id: red_fill,
            border_id: border,
            ..CellXf::default()
        });
        let numxf = ss.add_xf(CellXf {
            num_fmt_id: num,
            ..CellXf::default()
        });
        let centered = ss.add_xf(CellXf {
            alignment: Some(CellAlignment {
                horizontal: Some("center".into()),
                ..CellAlignment::default()
            }),
            ..CellXf::default()
        });
        wb.styles = ss;
        let ws = &mut wb.sheets[0];
        ws.set_cell(
            0,
            0,
            Cell::new(CellValue::Text("Xin chào thế giới, overflow".into())),
        );
        ws.set_cell(1, 1, Cell::new(CellValue::Number(1234.5)).with_style(numxf));
        ws.set_cell(2, 0, Cell::new(CellValue::Empty).with_style(filled));
        ws.set_cell(3, 2, Cell::new(CellValue::Bool(true)).with_style(centered));
        ws.set_cell(4, 0, Cell::new(CellValue::Number(123_456_789_012.0)));
        ws.merges.push(CellRange::parse("D1:E2").unwrap());
        ws.set_cell(0, 3, Cell::new(CellValue::Text("merged".into())));
        wb
    }

    #[test]
    fn table_headers_show_filter_buttons() {
        let mut wb = workbook();
        wb.sheets[0].tables.push(bo_model::sheet::Table {
            range: CellRange::parse("F1:H4").unwrap(),
            auto_filter: Some(
                r#"<autoFilter ref="F1:H4"><filterColumn colId="1" hiddenButton="1"/></autoFilter>"#
                    .into(),
            ),
            ..bo_model::sheet::Table::default()
        });
        let buttons = |wb: &Workbook| {
            let geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
            let vp = Viewport::new(800.0, 300.0);
            render_viewport(wb, 0, &geom, &vp, &RenderOptions::default(), &mut fonts())
                .commands
                .iter()
                .filter(|c| {
                    matches!(c, Command::Path { fill: Some(bo_render::Paint::Solid { color }), .. }
                        if *color == Rgba(0x5E, 0x60, 0x63, 255))
                })
                .count()
        };
        // F and H have buttons; G's is hidden (§18.3.2.7 hiddenButton).
        assert_eq!(buttons(&wb), 2);
        wb.sheets[0].tables[0].auto_filter = None;
        assert_eq!(buttons(&wb), 0);
    }

    /// A text runs over the empty cells beside it also where it starts outside the pane: beyond
    /// a freeze line, or scrolled away (black-box: the desktop reference shows the rest of it).
    #[test]
    fn a_text_runs_into_the_pane_from_outside() {
        use bo_model::sheet::{Pane, PaneState, SheetView};
        let long = "A title long enough for quite a few columns of the sheet";
        let texts = |wb: &Workbook, col: u32| {
            let geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
            let mut vp = Viewport::new(800.0, 300.0);
            vp.scroll_x = geom.col_x(col);
            render_viewport(wb, 0, &geom, &vp, &RenderOptions::default(), &mut fonts())
                .commands
                .iter()
                .filter(|c| matches!(c, Command::Glyphs { text, .. } if text == long))
                .count()
        };
        let mut wb = workbook();
        wb.sheets[0].cells.clear();
        wb.sheets[0].set_cell(0, 0, Cell::new(CellValue::Text(long.into())));
        assert_eq!(texts(&wb, 0), 1);
        assert_eq!(texts(&wb, 2), 1);
        assert_eq!(texts(&wb, 20), 0);
        // Both panes of a frozen first column draw their part.
        wb.sheets[0].views = vec![SheetView {
            pane: Some(Pane {
                x_split: 1.0,
                state: PaneState::Frozen,
                ..Pane::default()
            }),
            ..SheetView::default()
        }];
        assert_eq!(texts(&wb, 0), 2);
        wb.sheets[0].views.clear();
        // Another cell stops it.
        wb.sheets[0].set_cell(0, 1, Cell::new(CellValue::Number(1.0)));
        assert_eq!(texts(&wb, 2), 0);
    }

    /// The narrowest columns that still show a number, measured in the reference application
    /// (pixels of 0.6 pt): a date 55.8 pt, eight digits with a comma 49.8 pt.
    #[test]
    fn a_number_shows_in_the_columns_that_are_wide_enough() {
        let narrowest = |format: &str, n: f64| {
            let mut wb = Workbook::new();
            let mut ss = Stylesheet::default_styles();
            let num_fmt_id = ss.add_num_fmt(format);
            let xf = ss.add_xf(CellXf {
                num_fmt_id,
                ..CellXf::default()
            });
            wb.styles = ss;
            let cell = Cell::new(CellValue::Number(n)).with_style(xf);
            wb.sheets[0].set_cell(0, 0, cell);
            let shown = |wb: &mut Workbook, width: f64| {
                wb.sheets[0].cols = vec![bo_model::sheet::ColInfo {
                    min: 0,
                    max: 0,
                    width: Some(width),
                    custom_width: true,
                    ..bo_model::sheet::ColInfo::default()
                }];
                let geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
                let vp = Viewport::new(200.0, 60.0);
                let page =
                    render_viewport(wb, 0, &geom, &vp, &RenderOptions::default(), &mut fonts());
                let hashes = (page.commands.iter())
                    .any(|c| matches!(c, Command::Glyphs { text, .. } if text.starts_with('#')));
                (!hashes).then(|| geom.col_width(0))
            };
            (0..100)
                .map_while(|k| shown(&mut wb, 14.0 - f64::from(k) * 0.1))
                .last()
                .unwrap()
        };
        let date = narrowest("dd/mm/yyyy", 45_306.0);
        assert!((54.0..=55.8).contains(&date), "{date}");
        let number = narrowest("0.0", 1_234_567.0);
        assert!((48.0..=49.8).contains(&number), "{number}");
    }

    #[test]
    fn format_cell_uses_style_number_format() {
        let wb = workbook();
        let c = wb.sheets[0].cell(1, 1).unwrap();
        assert_eq!(format_cell(&wb, c, &Locale::VI_VN).text, "1.234,50");
        assert_eq!(format_cell(&wb, c, &Locale::EN_US).text, "1,234.50");
    }

    #[test]
    fn show_formulas_draws_formula_text_and_widens_columns() {
        let mut wb = workbook();
        let mut c = Cell::new(CellValue::Number(2.0));
        c.formula = Some(bo_model::sheet::Formula::normal("1+1"));
        wb.sheets[0].set_cell(5, 0, c);
        let texts = |wb: &Workbook, opts: &RenderOptions| -> Vec<String> {
            let geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
            let vp = Viewport::new(600.0, 300.0);
            render_viewport(wb, 0, &geom, &vp, opts, &mut fonts())
                .commands
                .iter()
                .filter_map(|c| match c {
                    Command::Glyphs { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .collect()
        };
        if fonts().is_empty() {
            return;
        }
        let plain = texts(&wb, &RenderOptions::default());
        assert!(plain.iter().any(|t| t == "2"), "{plain:?}");
        assert!(!plain.iter().any(|t| t.contains("=1+1")));
        // The render option, then the sheet view attribute (§18.3.1.87 showFormulas).
        let forced = texts(
            &wb,
            &RenderOptions {
                show_formulas: Some(true),
                ..RenderOptions::default()
            },
        );
        assert!(forced.iter().any(|t| t == "=1+1"), "{forced:?}");
        let mut view = bo_model::sheet::SheetView::default();
        view.set_show_formulas(true);
        wb.sheets[0].views.push(view);
        let from_view = texts(&wb, &RenderOptions::default());
        assert!(from_view.iter().any(|t| t == "=1+1"));
        // Text cells are unchanged.
        assert!(from_view.iter().any(|t| t.starts_with("Xin")));
        // Columns are drawn twice as wide: default 8 chars of a 7 px digit =
        // 8·7 + 5 = 61 px → 64 px (multiple of 8) = 48 pt, so 96 pt.
        let geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
        assert!((geom.col_width(0) - 96.0).abs() < 1e-9);
    }

    #[test]
    fn renders_cells_fills_borders_and_headers() {
        let wb = workbook();
        let geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
        let vp = Viewport::new(400.0, 200.0);
        let mut fm = fonts();
        let page = render_viewport(&wb, 0, &geom, &vp, &RenderOptions::default(), &mut fm);
        assert_eq!((page.width, page.height), (400.0, 200.0));
        let texts: Vec<&str> = page
            .commands
            .iter()
            .filter_map(|c| match c {
                Command::Glyphs { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        if !fm.is_empty() {
            assert!(texts.iter().any(|t| t.contains("Xin")), "{texts:?}");
            assert!(texts.contains(&"1.234,50"));
            assert!(texts.contains(&"TRUE"));
            assert!(texts.contains(&"merged"));
            assert!(texts.contains(&"A") && texts.contains(&"1"), "headers");
        }
        // Red fill of A3 at x = 30 (header), y = 15 + 2 × 15.
        assert!(page.commands.iter().any(|c| matches!(c,
            Command::FillRect { x, y, color: Rgba(255, 0, 0, 255), .. } if *x == 30.0 && *y == 45.0)));
        // Thick bottom border of A3.
        assert!(page.commands.iter().any(|c| matches!(c,
            Command::Line { width, y1, .. } if *width == 2.25 && *y1 == 60.0)));
        // Clips are balanced.
        let push = page
            .commands
            .iter()
            .filter(|c| matches!(c, Command::PushClip { .. }))
            .count();
        let pop = page
            .commands
            .iter()
            .filter(|c| matches!(c, Command::PopClip))
            .count();
        assert_eq!(push, pop);
        // JSON bridge works.
        assert!(page.to_json().contains("\"op\":\"fillRect\""));
    }

    #[test]
    fn row_numbers_stand_where_the_cells_have_their_text() {
        if fonts().is_empty() {
            return;
        }
        let mut wb = workbook();
        let ws = &mut wb.sheets[0];
        ws.cells.clear();
        ws.rows.entry(1).or_default().height = Some(60.0);
        ws.rows.entry(1).or_default().custom_height = true;
        let label = |wb: &Workbook, scroll: u32, want: &str| {
            let geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
            let mut vp = Viewport::new(400.0, 200.0);
            vp.scroll_y = geom.row_y(scroll);
            let o = RenderOptions::default();
            let page = render_viewport(wb, 0, &geom, &vp, &o, &mut fonts());
            let run = page.commands.iter().find_map(|c| match c {
                Command::Glyphs { text, y, size, .. } if text == want => Some((*y, *size)),
                _ => None,
            });
            run.unwrap_or_else(|| panic!("{want}"))
        };
        // Rows of 15 and 60 points under a header of 15: the same distance from the bottom.
        let (one, two) = (label(&wb, 0, "1"), label(&wb, 0, "2"));
        assert!(
            ((30.0 - one.0) - (90.0 - two.0)).abs() < 1e-3,
            "{one:?} {two:?}"
        );
        assert!(one.0 > 22.5 && one.0 < 30.0);
        // The size of the cells; numbers that would not fit get smaller.
        assert!((one.1 - 11.0).abs() < 1e-3);
        assert!(label(&wb, 1_048_500, "1048501").1 < 11.0);
    }

    #[test]
    fn draws_sparklines_in_their_cells() {
        let mut wb = Workbook::new();
        for (c, v) in [1.0, 3.0, 2.0].iter().enumerate() {
            wb.sheets[0].set_cell(0, c as u32, Cell::new(CellValue::Number(*v)));
        }
        crate::sparkline::insert(
            &mut wb,
            0,
            bo_model::sheet::SparklineType::Column,
            "A1:C1",
            CellRange::parse("D1").unwrap(),
        )
        .unwrap();
        let geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
        let cell = geom.cell_rect(0, 3);
        let opts = RenderOptions {
            headers: Some(false),
            ..RenderOptions::default()
        };
        let page = render_viewport(
            &wb,
            0,
            &geom,
            &Viewport::new(400.0, 200.0),
            &opts,
            &mut fonts(),
        );
        let series = Rgba(0x2E, 0x6D, 0xB4, 255);
        let bars: Vec<(f32, f32, f32, f32)> = page
            .commands
            .iter()
            .filter_map(|c| match c {
                Command::FillRect { x, y, w, h, color } if *color == series => {
                    Some((*x, *y, *w, *h))
                }
                _ => None,
            })
            .collect();
        assert_eq!(bars.len(), 3);
        // The tallest bar (3 of 0..3) fills the plot box: cell height − 2 × 2 pt.
        let tall = bars[1];
        assert!((tall.3 - (cell.h - 4.0) as f32).abs() < 1e-3);
        assert!((tall.1 - (cell.y + 2.0) as f32).abs() < 1e-3);
        assert!(bars
            .iter()
            .all(|b| b.0 >= cell.x as f32 && b.0 + b.2 <= (cell.x + cell.w) as f32));
    }

    #[test]
    fn hidden_gridlines_and_headers() {
        let mut wb = workbook();
        wb.sheets[0].views.push(bo_model::sheet::SheetView {
            show_grid_lines: Some(false),
            show_headers: Some(false),
            ..Default::default()
        });
        let geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
        let vp = Viewport::new(200.0, 100.0);
        let page = render_viewport(
            &wb,
            0,
            &geom,
            &vp,
            &RenderOptions::default(),
            &mut FontManager::new(),
        );
        let grid = RenderOptions::default().gridline_color;
        assert!(!page
            .commands
            .iter()
            .any(|c| matches!(c, Command::Line { color, .. } if *color == grid)));
        // Without headers the grid starts at the origin: A3 fill at y = 30.
        assert!(page.commands.iter().any(|c| matches!(c,
            Command::FillRect { x, y, color: Rgba(255, 0, 0, 255), .. } if *x == 0.0 && *y == 30.0)));
        // Out-of-range sheet → empty page.
        let empty = render_viewport(
            &wb,
            9,
            &geom,
            &vp,
            &RenderOptions::default(),
            &mut FontManager::new(),
        );
        assert_eq!(empty.commands.len(), 0);
    }

    // Measured in the reference: the gridline and the border between two cells go where a text
    // runs across them, and only there; a filled cell keeps its colour.
    #[test]
    fn a_text_over_the_next_cells_has_no_lines_through_it() {
        let mut wb = workbook();
        let text = |s: &str| Cell::new(CellValue::Text(s.into()));
        let ws = &mut wb.sheets[0];
        ws.cells.clear();
        ws.cells
            .insert((0, 0), text("A text long enough for two more cells"));
        ws.cells.insert((1, 0), text("Hi"));
        let geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
        let vp = Viewport::new(600.0, 200.0);
        let opts = RenderOptions::default();
        let page = render_viewport(&wb, 0, &geom, &vp, &opts, &mut fonts());
        let row = f(vp.header_height + geom.row_height(0));
        let gone: Vec<(f32, f32)> = page
            .commands
            .iter()
            .filter_map(|c| match c {
                Command::Line {
                    x1, x2, y2, color, ..
                } if x1 == x2 && *color == opts.background => Some((*x1, *y2)),
                _ => None,
            })
            .collect();
        assert!(!gone.is_empty(), "the gridline after A1 is covered");
        assert!(
            gone.iter().all(|(_, y)| *y <= row),
            "only in row 1: {gone:?}"
        );
        let first = f(vp.header_width + geom.col_width(0) - PT_PER_PX / 2.0);
        assert!((gone[0].0 - first).abs() < 0.01, "{gone:?} {first}");
    }

    #[test]
    fn pattern_and_gradient_fills_are_drawn() {
        let mut wb = workbook();
        let c = |h: &str| Some(bo_model::sheet::SheetColor::rgb(h));
        let stripes = wb
            .styles
            .add_fill(Fill::Pattern(bo_model::sheet::PatternFill {
                pattern: Some("darkHorizontal".into()),
                fg: c("0000FF"),
                bg: c("FFFF00"),
            }));
        let grey = wb
            .styles
            .add_fill(Fill::Pattern(bo_model::sheet::PatternFill {
                pattern: Some("lightGray".into()),
                fg: c("000000"),
                bg: c("FFFFFF"),
            }));
        let gradient = wb
            .styles
            .add_fill(Fill::Gradient(bo_model::sheet::GradientFill {
                degree: Some(90.0),
                stops: vec![
                    (0.0, bo_model::sheet::SheetColor::rgb("FF0000")),
                    (1.0, bo_model::sheet::SheetColor::rgb("00FF00")),
                ],
                ..Default::default()
            }));
        for (col, fill) in [(10, stripes), (11, grey), (12, gradient)] {
            let xf = wb.styles.add_xf(CellXf {
                fill_id: fill,
                ..CellXf::default()
            });
            wb.sheets[0].cells.insert(
                (0, col),
                Cell {
                    value: CellValue::Number(1.0),
                    style: xf,
                    ..Cell::default()
                },
            );
        }
        let geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
        let vp = Viewport::new(1200.0, 200.0);
        let page = render_viewport(&wb, 0, &geom, &vp, &RenderOptions::default(), &mut fonts());
        let rects = |r: u8, g: u8, b: u8| {
            page.commands
                .iter()
                .filter(|c| matches!(c, Command::FillRect { color, .. } if *color == Rgba(r, g, b, 255)))
                .count()
        };
        // Stripes: the yellow background, then blue lines every four pixels.
        assert_eq!(rects(255, 255, 0), 1);
        assert!(rects(0, 0, 255) >= 3, "stripes");
        // 25 % grey: a quarter of black over white.
        assert_eq!(rects(191, 191, 191), 1);
        // The gradient runs from top (red) to bottom (green).
        let linear = page.commands.iter().find_map(|c| match c {
            Command::Path {
                fill: Some(Paint::Linear { y1, y2, stops, .. }),
                ..
            } => Some((*y1 < *y2, stops.len())),
            _ => None,
        });
        assert_eq!(linear, Some((true, 2)));
    }

    #[test]
    fn row_and_column_styles_fill_empty_cells() {
        let mut wb = workbook();
        let blue = wb.styles.add_fill(Fill::solid("0000FF"));
        let green = wb.styles.add_fill(Fill::solid("00FF00"));
        let row_xf = wb.styles.add_xf(CellXf {
            fill_id: blue,
            ..CellXf::default()
        });
        let col_xf = wb.styles.add_xf(CellXf {
            fill_id: green,
            ..CellXf::default()
        });
        let ws = &mut wb.sheets[0];
        ws.rows.insert(
            6,
            bo_model::sheet::RowInfo {
                style: Some(row_xf),
                ..Default::default()
            },
        );
        ws.cols.push(bo_model::sheet::ColInfo {
            min: 5,
            max: 5,
            style: Some(col_xf),
            ..Default::default()
        });
        let geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
        let vp = Viewport::new(600.0, 200.0);
        let page = render_viewport(&wb, 0, &geom, &vp, &RenderOptions::default(), &mut fonts());
        let fill = |r: u8, g: u8, b: u8| {
            page.commands
                .iter()
                .filter(|c| matches!(c, Command::FillRect { color, .. } if *color == Rgba(r, g, b, 255)))
                .count()
        };
        // Row 7 is blue across the visible columns; column F green on the other rows.
        assert!(fill(0, 0, 255) >= 5, "row style");
        assert!(fill(0, 255, 0) >= 5, "column style");
    }

    /// The texts of a row with the alignment `h` in B, C, … (`None`: empty): what is drawn, the
    /// middle of it in columns from B on, and the columns with an open right edge.
    fn across_row(h: &str, cells: &[Option<CellValue>], rtl: bool) -> (Vec<(String, f64)>, usize) {
        let mut wb = workbook();
        let xf = wb.styles.add_xf(CellXf {
            alignment: Some(CellAlignment {
                horizontal: Some(h.into()),
                ..CellAlignment::default()
            }),
            ..CellXf::default()
        });
        let ws = &mut wb.sheets[0];
        ws.cells.clear();
        ws.views = vec![SheetView {
            right_to_left: rtl,
            ..SheetView::default()
        }];
        for (i, v) in cells.iter().enumerate() {
            let v = v.clone().unwrap_or(CellValue::Empty);
            ws.set_cell(2, 1 + i as u32, Cell::new(v).with_style(xf));
        }
        let geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
        let opts = RenderOptions {
            headers: Some(false),
            ..RenderOptions::default()
        };
        let vp = Viewport::new(480.0, 200.0);
        let page = render_viewport(&wb, 0, &geom, &vp, &opts, &mut fonts());
        let col = geom.col_width(1);
        let mut texts = Vec::new();
        for c in &page.commands {
            if let Command::Glyphs {
                x, text, glyphs, ..
            } = c
            {
                let end = glyphs.last().map_or(0.0, |g| f64::from(g.1));
                let mid = f64::from(*x) + end / 2.0;
                let mid = if rtl { 480.0 - mid } else { mid };
                texts.push((text.clone(), mid / col - 1.0));
            }
        }
        let y = geom.row_y(2);
        let open = page
            .commands
            .iter()
            .filter(|c| {
                matches!(c, Command::Line { x1, x2, y1, color, .. }
                    if x1 == x2 && (f64::from(*y1) - y).abs() < 0.01 && *color == opts.background)
            })
            .count();
        (texts, open)
    }

    /// Black-box at 120 dpi: how often a text is repeated over twelve columns of 80 pixels.
    #[test]
    fn a_filled_text_is_repeated_by_whole_pixels_of_the_screen() {
        for (name, size, text, times) in [
            ("Calibri", 11.0, "x", 119),
            ("Calibri", 11.0, "-", 159),
            ("Calibri", 11.0, "*", 106),
            ("Calibri", 11.0, "ab", 53),
            ("Calibri", 11.0, "Hello", 25),
            ("Calibri", 11.0, ".", 191),
            ("Calibri", 11.0, "W", 59),
            ("Arial", 10.0, "-", 159),
            ("Arial", 10.0, "ab", 53),
            ("Arial", 10.0, "W", 56),
            ("Arial", 10.0, "Hello", 27),
        ] {
            let mut wb = workbook();
            let font_id = wb.styles.fonts.len() as u32;
            let mut font = wb.styles.fonts.first().cloned().unwrap_or_default();
            (font.name, font.size) = (Some(name.into()), Some(size));
            wb.styles.fonts.push(font);
            let style = wb.styles.add_xf(CellXf {
                font_id,
                alignment: Some(CellAlignment {
                    horizontal: Some("fill".into()),
                    ..CellAlignment::default()
                }),
                ..CellXf::default()
            });
            let ws = &mut wb.sheets[0];
            ws.cells.clear();
            for c in 0..12 {
                let v = if c == 0 {
                    CellValue::Text(text.into())
                } else {
                    CellValue::Empty
                };
                ws.set_cell(2, c, Cell::new(v).with_style(style));
            }
            let mut fonts = fonts();
            let ppp = 120.0 / 72.0;
            let mut geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
            geom.screen = Some(ppp);
            assert!((geom.col_width(3) * ppp - 80.0).abs() < 0.01);
            let opts = RenderOptions {
                headers: Some(false),
                ..RenderOptions::default()
            };
            let vp = Viewport::new(800.0, 200.0);
            let page = render_viewport(&wb, 0, &geom, &vp, &opts, &mut fonts);
            let drawn = page.commands.iter().find_map(|c| match c {
                Command::Glyphs { text, .. } => Some(text.len()),
                _ => None,
            });
            assert_eq!(drawn.map(|n| n / text.len()), Some(times), "{name} {text}");
        }
    }

    /// Black-box: a content is centred over the empty cells after it with the same alignment,
    /// and there are no lines between them.
    #[test]
    fn a_text_is_centred_across_the_selection() {
        let text = |s: &str| Some(CellValue::Text(s.into()));
        for rtl in [false, true] {
            let (t, open) = across_row("centerContinuous", &[text("Title"), None, None, None], rtl);
            assert_eq!(t.len(), 1);
            assert!((t[0].1 - 2.0).abs() < 0.1, "{t:?}");
            assert_eq!(open, 3);
        }
        let cells = [text("Title"), None, text("xx"), None];
        let (t, open) = across_row("centerContinuous", &cells, false);
        assert!(
            (t[0].1 - 1.0).abs() < 0.1 && (t[1].1 - 3.0).abs() < 0.1,
            "{t:?}"
        );
        assert_eq!(open, 2);
        // Numbers too, with the room of all the cells.
        let long = Some(CellValue::Number(123_456_789.0));
        let (t, _) = across_row("centerContinuous", &[long, None], false);
        assert_eq!(t[0].0, "123456789");
        assert!((t[0].1 - 1.0).abs() < 0.1, "{t:?}");
    }

    /// Black-box: `fill` repeats a content over the same cells, whole ones only.
    #[test]
    fn fill_repeats_the_content() {
        let text = |s: &str| Some(CellValue::Text(s.into()));
        let (t, open) = across_row("fill", &[text("ab"), text("-+"), None, None], false);
        assert_eq!(t[0].0, "abababab");
        let n = t[1].0.len() / 2;
        assert!((15..=16).contains(&n) && t[1].0 == "-+".repeat(n), "{t:?}");
        assert_eq!(open, 2);
        // A text too long for the cell ends with it, though the next cells are empty.
        let long = "A long text that runs over more than the cell";
        let (t, open) = across_row("fill", &[text(long)], false);
        assert_eq!((t[0].0.as_str(), open), (long, 0));
        // A number has to fit its own cell.
        let (t, _) = across_row("fill", &[Some(CellValue::Number(12.0)), None], false);
        assert!(
            t[0].0.len() >= 14 && t[0].0.replace("12", "").is_empty(),
            "{t:?}"
        );
    }

    /// Bounding box of the only turned line of a sheet with `text` in C3, drawn at 0,0.
    fn turned(value: CellValue, rotation: u32, rtl: bool, horizontal: Option<&str>) -> (Rect, f64) {
        let mut wb = workbook();
        let xf = wb.styles.add_xf(CellXf {
            alignment: Some(CellAlignment {
                text_rotation: Some(rotation),
                horizontal: horizontal.map(str::to_owned),
                ..CellAlignment::default()
            }),
            ..CellXf::default()
        });
        let ws = &mut wb.sheets[0];
        ws.cells.clear();
        ws.set_cell(2, 2, Cell::new(value).with_style(xf));
        ws.rows.entry(2).or_default().height = Some(80.0);
        ws.rows.entry(2).or_default().custom_height = true;
        ws.views = vec![SheetView {
            right_to_left: rtl,
            ..SheetView::default()
        }];
        let geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
        let vp = Viewport::new(400.0, 200.0);
        let page = render_viewport(&wb, 0, &geom, &vp, &RenderOptions::default(), &mut fonts());
        let i = page
            .commands
            .iter()
            .position(|c| matches!(c, Command::PushTransform { .. }))
            .expect("rotation transform");
        let (Command::PushTransform { m }, Command::PushClip { x, y, w, h }) =
            (&page.commands[i], &page.commands[i - 1])
        else {
            panic!("a clip and a transform");
        };
        let cell = Rect {
            x: f64::from(*x),
            y: f64::from(*y),
            w: f64::from(*w),
            h: f64::from(*h),
        };
        // Middle of the line within the cell, 0 left to 1 right, and the sine on the screen.
        let middle = (f64::from(m[4]) - cell.x) / cell.w;
        (Rect { x: middle, ..cell }, -f64::from(m[1]))
    }

    #[test]
    fn turned_text_of_the_general_alignment_and_right_to_left() {
        if fonts().is_empty() {
            return;
        }
        let text = || CellValue::Text("Ab".into());
        // (stored rotation, right-to-left, rises, at the left), as the reference draws them.
        for (rotation, rtl, rises, left) in [
            (45, false, true, true),
            (20, false, true, true),
            (135, false, false, false),
            (90, false, true, false),
            (180, false, false, true),
            (135, true, true, false),
            (45, true, false, true),
            (90, true, true, true),
            (180, true, false, false),
        ] {
            for value in [text(), CellValue::Number(12.0)] {
                let (at, sin) = turned(value, rotation, rtl, None);
                assert_eq!(sin > 0.0, rises, "{rotation} {rtl}");
                assert_eq!(at.x < 0.5, left, "{rotation} {rtl}");
            }
            let (at, _) = turned(CellValue::Bool(true), rotation, rtl, None);
            assert!((at.x - 0.5).abs() < 1e-3, "{rotation} {rtl}");
        }
        // Left and right as set: only upright text changes sides in a right-to-left sheet.
        for (rotation, rtl, same) in [
            (45, false, true),
            (90, false, true),
            (45, true, true),
            (135, true, true),
            (90, true, false),
            (180, true, false),
        ] {
            for side in ["left", "right"] {
                let (at, _) = turned(text(), rotation, rtl, Some(side));
                assert_eq!(
                    at.x < 0.5,
                    (side == "left") == same,
                    "{rotation} {rtl} {side}"
                );
            }
        }
    }

    #[test]
    fn autofit_counts_the_indent_the_rotation_and_the_wrapped_lines() {
        let mut fm = fonts();
        if fm.is_empty() {
            return;
        }
        let mut wb = workbook();
        let metrics = SheetMetrics::from_styles(&wb.styles, &mut fm);
        let mut size = |text: &str, a: CellAlignment, col: f64| {
            let xf = wb.styles.add_xf(CellXf {
                alignment: Some(a),
                ..CellXf::default()
            });
            let cell = Cell::new(CellValue::Text(text.into())).with_style(xf);
            measure_cell(&wb, &cell, &mut fm, &Locale::default(), metrics, col)
        };
        let plain = CellAlignment::default;
        let (w, h) = size("Hello world", plain(), 50.0);
        let indented = CellAlignment {
            indent: Some(2),
            ..plain()
        };
        let (w2, h2) = size("Hello world", indented, 50.0);
        assert!((w2 - w - 2.0 * metrics.indent_pt).abs() < 1e-6 && h2 == h);
        // Three spaces of Calibri 11 (7.46 pt), not three digits (15.75 pt).
        assert!((7.0..8.0).contains(&metrics.indent_pt), "{metrics:?}");
        let up = CellAlignment {
            text_rotation: Some(90),
            ..plain()
        };
        let (wu, hu) = size("Hello world", up, 50.0);
        assert!(wu < 22.0 && (hu - w).abs() < 3.0, "{wu} {hu} {w}");
        let wrapped = CellAlignment {
            wrap_text: true,
            ..plain()
        };
        let (ww, hw) = size("Hello world", wrapped, 50.0);
        assert!(ww < w && hw > 1.8 * h - 3.0, "{ww} {hw} {h}");
    }

    /// Cells with borders and slanted text, and one with a fill alone (measured black-box:
    /// b.xlsx printed; 60.48 pt high, 50.17 pt wide, Calibri 11).
    // source: ECMA-376 Part 1, §18.8.1 textRotation
    #[test]
    fn cells_with_borders_lean_with_their_slanted_text() {
        let mut fm = fonts();
        if fm.is_empty() {
            return;
        }
        for (rotation, bordered, dx) in [
            (45, true, 60.5),
            (30, true, 104.8),
            (105, true, -225.8),
            (45, false, 0.0),
        ] {
            let mut wb = workbook();
            let fill_id = wb.styles.add_fill(Fill::solid("FFFF00"));
            let line = |on: bool| BorderEdge {
                style: on.then(|| "thin".into()),
                color: None,
            };
            let border_id = wb.styles.add_border(Border {
                top: line(bordered),
                bottom: line(bordered),
                left: line(bordered),
                right: line(bordered),
                ..Border::default()
            });
            let xf = wb.styles.add_xf(CellXf {
                fill_id,
                border_id,
                alignment: Some(CellAlignment {
                    text_rotation: Some(rotation),
                    ..CellAlignment::default()
                }),
                ..CellXf::default()
            });
            let ws = &mut wb.sheets[0];
            ws.cells.clear();
            let cell = Cell::new(CellValue::Text("Text3".into())).with_style(xf);
            ws.cells.insert((0, 5), cell);
            ws.rows.insert(
                0,
                RowInfo {
                    height: Some(60.5),
                    custom_height: true,
                    ..RowInfo::default()
                },
            );
            let geom = SheetGeometry::new(&wb.sheets[0], &wb.styles, &mut fm);
            let vp = Viewport::new(600.0, 200.0);
            let opts = RenderOptions::default();
            let page = render_viewport(&wb, 0, &geom, &vp, &opts, &mut fm);
            let lean = page.commands.iter().find_map(|c| match c {
                Command::Path { segs, .. } if segs.len() == 5 => match (&segs[0], &segs[3]) {
                    (PathSeg::M(x0, _), PathSeg::L(x1, _)) => Some(f64::from(x0 - x1)),
                    _ => None,
                },
                _ => None,
            });
            assert_eq!(lean.is_some(), bordered, "{rotation}");
            assert!(
                (lean.unwrap_or(0.0) - dx).abs() < 1.0,
                "{rotation}: {lean:?}"
            );
            let sides = page.commands.iter().filter(|c| {
                matches!(c, Command::Line { x1, x2, y1, y2, .. }
                    if (y1 - y2).abs() > 50.0 && f64::from(x1 - x2 ) - dx < 1.0
                        && (x1 - x2).abs() > 1.0)
            });
            assert_eq!(sides.count(), if bordered { 2 } else { 0 }, "{rotation}");
        }
    }

    #[test]
    fn rotated_text_is_drawn_rotated() {
        let mut wb = workbook();
        let up = wb.styles.add_xf(CellXf {
            alignment: Some(CellAlignment {
                text_rotation: Some(45),
                ..CellAlignment::default()
            }),
            ..CellXf::default()
        });
        let stacked = wb.styles.add_xf(CellXf {
            alignment: Some(CellAlignment {
                text_rotation: Some(255),
                ..CellAlignment::default()
            }),
            ..CellXf::default()
        });
        let ws = &mut wb.sheets[0];
        ws.set_cell(
            7,
            1,
            Cell::new(CellValue::Text("Xoay".into())).with_style(up),
        );
        ws.set_cell(
            7,
            2,
            Cell::new(CellValue::Text("Dọc".into())).with_style(stacked),
        );
        let geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
        let vp = Viewport::new(400.0, 200.0);
        let mut fm = fonts();
        if fm.is_empty() {
            return;
        }
        let page = render_viewport(&wb, 0, &geom, &vp, &RenderOptions::default(), &mut fm);
        let i = page
            .commands
            .iter()
            .position(|c| matches!(c, Command::PushTransform { .. }))
            .expect("rotation transform");
        let Command::PushTransform { m } = &page.commands[i] else {
            unreachable!()
        };
        let s = std::f32::consts::FRAC_1_SQRT_2;
        assert!((m[0] - s).abs() < 1e-3 && (m[1] + s).abs() < 1e-3, "{m:?}");
        assert!(matches!(&page.commands[i + 1], Command::Glyphs { text, .. } if text == "Xoay"));
        // Stacked text: one glyph run per character.
        for ch in ["D", "ọ", "c"] {
            assert!(page
                .commands
                .iter()
                .any(|c| matches!(c, Command::Glyphs { text, .. } if text == ch)));
        }
    }

    #[test]
    fn shrink_to_fit_scales_the_font_and_skip_leaves_a_gap() {
        let mut wb = workbook();
        let shrink = wb.styles.add_xf(CellXf {
            alignment: Some(CellAlignment {
                shrink_to_fit: true,
                ..CellAlignment::default()
            }),
            ..CellXf::default()
        });
        let plain_id = wb.styles.add_num_fmt("0");
        let skip_id = wb.styles.add_num_fmt("0_W");
        let plain = wb.styles.add_xf(CellXf {
            num_fmt_id: plain_id,
            ..CellXf::default()
        });
        let skip = wb.styles.add_xf(CellXf {
            num_fmt_id: skip_id,
            ..CellXf::default()
        });
        let ws = &mut wb.sheets[0];
        let long = "Một dòng chữ rất dài không vừa ô";
        ws.set_cell(
            8,
            1,
            Cell::new(CellValue::Text(long.into())).with_style(shrink),
        );
        ws.set_cell(9, 1, Cell::new(CellValue::Number(7.0)).with_style(plain));
        ws.set_cell(10, 1, Cell::new(CellValue::Number(8.0)).with_style(skip));
        let geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
        let vp = Viewport::new(400.0, 250.0);
        let mut fm = fonts();
        if fm.is_empty() {
            return;
        }
        let page = render_viewport(&wb, 0, &geom, &vp, &RenderOptions::default(), &mut fm);
        let glyph = |t: &str| {
            page.commands.iter().find_map(|c| match c {
                Command::Glyphs { text, size, x, .. } if text == t => Some((*size, *x)),
                _ => None,
            })
        };
        // The long text is drawn smaller than 11 pt, starting inside its cell.
        let (size, _) = glyph(long).expect("shrunk text");
        assert!(size < 11.0 && size > 1.0, "{size}");
        // `_W` keeps a gap as wide as "W" to the right of the digit, so the
        // right-aligned 8 sits further left than the plain 7 by that width.
        let (_, x7) = glyph("7").expect("plain number");
        let (_, x8) = glyph("8").expect("number with gap");
        let face = fm.resolve("Calibri", false, false).expect("font");
        let gap = fm.measure(face, "W", 11.0);
        let d7 = fm.measure(face, "7", 11.0);
        let d8 = fm.measure(face, "8", 11.0);
        // Right edges: x7 + w(7) and x8 + w(8) + w(W) coincide.
        assert!(
            ((x7 + d7) - (x8 + d8 + gap)).abs() < 0.01,
            "{x7} {x8} {gap}"
        );
    }
}
