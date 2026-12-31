//! Grid geometry: column widths and row heights in points, cumulative offsets
//! with hidden rows/columns, hit-testing and merged-cell rectangles.
//!
//! Column widths follow ECMA-376 Part 1, §18.3.1.13 `col/@width`: a width is a
//! number of characters of the maximum digit width (MDW) of the default font,
//! including 5 px of padding, and converts to pixels as
//! `Truncate(((256 * width + Truncate(128 / MDW)) / 256) * MDW)`. Pixels are at
//! 96 dpi (1 px = 0.75 pt).

use crate::cell_layout::{wrap_lines, wrap_ranges};
use crate::fit::{FitFont, WordWidths};
use bo_model::sheet::{CellRange, CellRef, CellValue, Stylesheet, Worksheet, MAX_COLS, MAX_ROWS};
use bo_text::{FaceId, FontManager};
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeSet, HashMap};
use std::hash::{Hash, Hasher};

pub use bo_model::sheet::{col_to_letters, letters_to_col};

/// Points per pixel at 96 dpi.
pub const PT_PER_PX: f64 = 0.75;

/// Column width factor while a sheet shows formulas (`sheetView/@showFormulas`,
/// ECMA-376 Part 1, §18.3.1.87): formula text is usually longer than the result,
/// so every column is drawn twice as wide (our choice; the file widths are unchanged).
pub const SHOW_FORMULAS_WIDTH: f64 = 2.0;

/// Smallest font height in pixels of [`ROW_PX`].
const ROW_PX_FROM: usize = 10;

/// Height in pixels of a row without a height, by default font and by the font's height in
/// pixels, 10 to 40: measured black-box in half points on a 120 dpi screen. It hangs on the
/// pixels alone: Calibri 11 has 15 of them at 96 dpi (20 = 15 pt), 18 at 120 dpi (24 = 14.4 pt)
/// and 22 at 144 dpi (29 = 14.5 pt).
#[rustfmt::skip]
const ROW_PX: [(&str, [u8; 31]); 13] = [
    ("calibri", [13, 14, 16, 17, 19, 20, 21, 23, 24, 25, 26, 28, 29, 30, 31, 33, 34, 35, 37, 38, 39, 40, 42, 43, 44, 45, 47, 48, 49, 50, 52]),
    ("calibri light", [13, 14, 16, 17, 19, 20, 21, 23, 24, 25, 26, 28, 29, 30, 31, 33, 34, 35, 37, 38, 39, 40, 42, 43, 44, 45, 47, 48, 49, 50, 52]),
    ("arial", [13, 14, 16, 17, 18, 19, 20, 22, 23, 24, 25, 27, 28, 29, 31, 31, 33, 34, 35, 36, 38, 39, 40, 41, 42, 44, 45, 46, 48, 49, 50]),
    ("times new roman", [13, 14, 16, 17, 18, 20, 21, 22, 23, 25, 26, 27, 28, 30, 31, 32, 33, 35, 36, 37, 38, 39, 41, 42, 43, 44, 46, 47, 48, 49, 51]),
    ("segoe ui", [13, 14, 16, 19, 21, 22, 23, 25, 28, 27, 32, 34, 33, 34, 35, 39, 40, 41, 42, 44, 45, 46, 50, 49, 50, 51, 52, 54, 55, 56, 58]),
    ("tahoma", [13, 14, 15, 17, 18, 19, 20, 22, 23, 24, 25, 26, 28, 29, 30, 31, 32, 34, 35, 36, 37, 38, 40, 41, 42, 43, 44, 46, 47, 48, 49]),
    ("verdana", [13, 14, 15, 17, 18, 19, 20, 21, 23, 24, 27, 26, 27, 29, 30, 33, 34, 33, 35, 36, 37, 40, 39, 41, 42, 43, 46, 47, 47, 48, 49]),
    ("cambria", [13, 14, 16, 17, 18, 19, 21, 22, 23, 24, 25, 27, 28, 29, 30, 32, 33, 34, 35, 36, 38, 39, 40, 41, 43, 44, 45, 46, 47, 49, 50]),
    ("courier new", [13, 14, 16, 18, 19, 20, 21, 23, 24, 25, 26, 28, 29, 30, 32, 33, 34, 35, 37, 38, 39, 40, 42, 43, 44, 46, 47, 48, 49, 51, 52]),
    ("consolas", [13, 14, 16, 17, 19, 20, 21, 22, 24, 25, 26, 27, 29, 30, 31, 32, 34, 35, 36, 37, 39, 40, 41, 42, 44, 45, 46, 47, 49, 50, 51]),
    ("century gothic", [13, 14, 19, 18, 21, 22, 23, 22, 23, 24, 25, 26, 27, 28, 32, 33, 34, 35, 36, 38, 39, 38, 41, 42, 42, 44, 45, 46, 47, 48, 51]),
    ("georgia", [13, 14, 16, 17, 18, 19, 20, 22, 23, 24, 26, 27, 29, 30, 31, 32, 33, 34, 35, 36, 38, 39, 40, 41, 42, 44, 45, 46, 47, 49, 50]),
    ("trebuchet ms", [13, 14, 20, 20, 19, 22, 24, 24, 24, 25, 27, 28, 29, 30, 31, 33, 34, 37, 38, 38, 39, 40, 41, 43, 45, 45, 46, 48, 50, 50, 51]),
];

/// Font-derived sheet metrics.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetMetrics {
    /// Maximum digit width of the default font, in pixels.
    pub mdw_px: f64,
    /// Default row height in points when the sheet does not specify one.
    pub default_row_height_pt: f64,
    /// Width of one level of `alignment/@indent` in points: three spaces of the default font
    /// (§18.8.1). Measured black-box on paper: 7.56 pt with Calibri 11, 8.28 pt with Arial 10,
    /// whatever the font of the cell.
    pub indent_pt: f64,
    /// Pixels of a digit and device pixels a point of the screen stored widths are shown for,
    /// where that is not the 96 dpi one ([`SheetGeometry::for_display`]).
    pub screen_digit: Option<(f64, f64)>,
}

impl Default for SheetMetrics {
    /// Metrics of an 11 pt default font with a 7 px digit width.
    fn default() -> Self {
        SheetMetrics {
            mdw_px: 7.0,
            default_row_height_pt: 15.0,
            indent_pt: 7.5,
            screen_digit: None,
        }
    }
}

/// Pixels of a row without a height at `ppp` device pixels a point ([`ROW_PX`]; other fonts:
/// their line and 2 px).
fn default_row_px(styles: &Stylesheet, fonts: &mut FontManager, ppp: f64) -> f64 {
    let f = styles.fonts.first();
    let name = f.and_then(|f| f.name.as_deref()).unwrap_or("Calibri");
    let size = f.and_then(|f| f.size).unwrap_or(11.0);
    row_px(name, size, fonts, ppp)
}

/// Pixels of a row for a line in the font `name` at `ppp` device pixels a point. A row of several
/// lines is as many times as high (measured black-box: 162 wrapped rows, three fonts).
pub(crate) fn row_px(name: &str, size: f64, fonts: &mut FontManager, ppp: f64) -> f64 {
    let em = (size * ppp).round().clamp(1.0, 1_000.0);
    let known = ROW_PX
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name.trim()))
        .and_then(|(_, px)| px.get((em as usize).checked_sub(ROW_PX_FROM)?));
    if let Some(px) = known {
        return f64::from(*px);
    }
    let line = fonts.resolve(name, false, false).map_or(1.22, |face| {
        let info = fonts.info(face);
        f64::from(i32::from(info.ascender) - i32::from(info.descender) + i32::from(info.line_gap))
            / f64::from(info.units_per_em.max(1))
    });
    (line * em).round() + 2.0
}

/// Dots a point of the printer whose dots the reference lays pages out in.
pub(crate) const DOTS: f64 = 600.0 / 72.0;

/// Device pixels a point of the 120 dpi screen the pages were measured with.
pub const PAGE_PPP: f64 = 120.0 / 72.0;

/// Pixels a line of the font `name` has above and below its baseline and between it and the
/// next, at `ppp` device pixels a point; each part is whole.
pub(crate) fn line_px(name: &str, size: f64, fonts: &mut FontManager, ppp: f64) -> (f64, f64, f64) {
    let em = (size * ppp).round().max(1.0);
    let part = |v: i16, upem: f64| (f64::from(v) * em / upem).round();
    (fonts.resolve(name, false, false)).map_or(
        ((0.95 * em).round(), (0.27 * em).round(), 0.0),
        |face| {
            let info = fonts.info(face);
            let upem = f64::from(info.units_per_em.max(1));
            (
                part(info.ascender, upem),
                -part(info.descender, upem),
                part(info.line_gap, upem),
            )
        },
    )
}

/// Pixels from the baseline of text at the bottom of a cell to the cell's edge, for one font: what
/// its line has below the baseline, and one.
pub(crate) fn below_px(name: &str, size: f64, fonts: &mut FontManager, ppp: f64) -> f64 {
    line_px(name, size, fonts, ppp).1 + 1.0
}

/// How far the text at the bottom of a cell stands above its edge. All cells of a row have one
/// baseline, that of the font reaching furthest down (see [`below_px`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Under {
    /// Device pixels a point the fonts are measured at.
    pub(crate) ppp: f64,
    /// Points of a pixel below the baseline.
    unit: f64,
    /// Points less.
    less: f64,
}

impl Under {
    fn screen(ppp: f64) -> Under {
        Under {
            ppp,
            unit: 1.0 / ppp,
            less: 0.0,
        }
    }

    /// Points for `px` of [`below_px`]; on paper in whole dots.
    pub(crate) fn points(&self, px: f64) -> f64 {
        if self.less > 0.0 {
            (px * self.unit * DOTS).round() / DOTS - self.less
        } else {
            px * self.unit
        }
    }
}

/// Whether a row or the sheet's format says where its text stands (`x14ac:dyDescent`,
/// [MS-XLSX]): its height was fitted when the file was written.
fn fitted(attrs: &[bo_model::sheet::RawAttr]) -> bool {
    attrs.iter().any(|(name, _)| name.ends_with("dyDescent"))
}

/// Forgets the height the file has for row `row`, unless somebody set it: the row follows its
/// content again. The reference does so with every change of a cell (measured black-box: lines
/// more and fewer, contents cleared, wrapping off, a larger font), not when a column changes.
pub fn follow_content(row: &mut bo_model::sheet::RowInfo) {
    if !row.custom_height {
        row.height = None;
        row.attrs.retain(|(name, _)| !name.ends_with("dyDescent"));
    }
}

/// How many lines wrapped texts have in the room of their column, kept while a workbook is open:
/// a change of one cell must not break the lines of all the others again.
#[derive(Debug, Default)]
pub struct RowFits {
    lines: HashMap<u64, usize>,
    words: WordWidths,
    /// Work left in this slice; `None`: everything at once.
    left: Option<usize>,
}

impl RowFits {
    /// Texts remembered; then it starts anew.
    const MAX: usize = 1 << 20;
    /// Work of a slice: cells looked at, those measured count [`Self::MEASURED`] times.
    const SLICE: usize = 100_000;
    const MEASURED: usize = 20;

    /// From now on a sheet is fitted slice by slice (`true`) or whole.
    pub fn in_slices(&mut self, slices: bool) {
        self.left = slices.then_some(Self::SLICE);
    }

    fn work(&mut self, n: usize) {
        self.left = self.left.map(|l| l.saturating_sub(n));
    }

    fn lines(&mut self, fit: &FitFont, fonts: &mut FontManager, room: f64, text: &str) -> usize {
        let mut key = DefaultHasher::new();
        fit.hash_to(&mut key);
        room.to_bits().hash(&mut key);
        text.hash(&mut key);
        if self.lines.len() >= Self::MAX {
            self.lines.clear();
        }
        let key = key.finish();
        if let Some(n) = self.lines.get(&key) {
            return *n;
        }
        self.work(Self::MEASURED);
        let n = fit.lines(fonts, &mut self.words, room, text);
        self.lines.insert(key, n);
        n
    }
}

/// Cells of a sheet with their row and column.
type Cells<'a> = Box<dyn Iterator<Item = (&'a (u32, u32), &'a bo_model::sheet::Cell)> + 'a>;

/// What a format says about the height of its rows, worked out once for all its cells.
struct TallFormat {
    face: FaceId,
    name: String,
    size: f64,
    /// Points of a line of the font.
    line: f64,
    /// The font on the screen, and the pixels of a row with one line of it.
    fit: Option<(FitFont, f64)>,
}

/// Whether text of format `style` can make its row higher: wrapped, turned or larger than the
/// default font.
pub fn is_tall(styles: &Stylesheet, style: u32) -> bool {
    let default_size = styles.fonts.first().and_then(|f| f.size).unwrap_or(11.0);
    styles.cell_xfs.get(style as usize).is_some_and(|x| {
        let a = x.alignment.as_ref();
        a.is_some_and(|a| a.wrap_text || a.text_rotation.is_some_and(|r| r != 0))
            || styles
                .fonts
                .get(x.font_id as usize)
                .and_then(|f| f.size)
                .is_some_and(|s| s > default_size)
    })
}

/// Rows of their own height, or hidden, in whole pixels of a screen.
///
/// The reference takes heights nobody set from the file only where they were fitted (rows and
/// format with `dyDescent`, measured black-box): such a row without `ht` has the file's
/// `defaultRowHeight`, rows not in the file that of the screen. Heights in other files that are
/// those of the default font follow the screen.
fn screen_rows(
    ws: &Worksheet,
    metrics: &SheetMetrics,
    ppp: f64,
    default: f64,
    only: Option<&BTreeSet<u32>>,
) -> Vec<(u32, u32, f64)> {
    let px = |h: f64| (h * ppp).round() / ppp;
    let file_default = ws.format.default_row_height;
    let kept = fitted(&ws.format.attrs);
    ws.rows
        .iter()
        .filter(|(i, _)| only.is_none_or(|o| o.contains(i)))
        .filter_map(|(&i, r)| {
            let kept = kept && fitted(&r.attrs);
            let size = match r.height {
                _ if r.hidden => 0.0,
                Some(h) if r.custom_height || kept => px(h),
                Some(h)
                    if file_default.is_none_or(|d| (h - d).abs() < 0.01)
                        || (h - metrics.default_row_height_pt).abs() < 0.01 =>
                {
                    default
                }
                Some(h) => px(h),
                None if kept => px(file_default?),
                None => return None,
            };
            Some((i, i, size))
        })
        .collect()
}

impl SheetMetrics {
    /// Measure the default font (`fonts[0]` of the stylesheet, §18.8.23).
    pub fn from_styles(styles: &Stylesheet, fonts: &mut FontManager) -> SheetMetrics {
        let f = styles.fonts.first();
        let name = f.and_then(|f| f.name.as_deref()).unwrap_or("Calibri");
        let size = f.and_then(|f| f.size).unwrap_or(11.0);
        let Some(face) = fonts.resolve(name, false, false) else {
            return SheetMetrics {
                mdw_px: (size * 7.0 / 11.0).round().max(1.0),
                default_row_height_pt: size * 15.0 / 11.0,
                indent_pt: size * 7.5 / 11.0,
                screen_digit: None,
            };
        };
        let digit_pt = (0..10)
            .map(|d| f64::from(fonts.measure(face, &d.to_string(), size as f32)))
            .fold(0.0, f64::max);
        let mdw_px = (digit_pt / PT_PER_PX).round().max(1.0);
        let info = fonts.info(face);
        let upem = f64::from(info.units_per_em.max(1));
        let line = f64::from(
            i32::from(info.ascender) - i32::from(info.descender) + i32::from(info.line_gap),
        ) * size
            / upem;
        // Text line in whole pixels plus 2 px of cell padding.
        let px = (line / PT_PER_PX).ceil() + 2.0;
        SheetMetrics {
            mdw_px,
            default_row_height_pt: px * PT_PER_PX,
            indent_pt: 3.0 * f64::from(fonts.measure(face, " ", size as f32)),
            screen_digit: None,
        }
    }

    /// Convert a column width in characters (§18.3.1.13) to points.
    pub fn width_to_pt(&self, width: f64) -> f64 {
        let mdw = self.mdw_px;
        let px = (((256.0 * width + (128.0 / mdw).trunc()) / 256.0) * mdw).trunc();
        px.max(0.0) * PT_PER_PX
    }

    /// Default column width in points for a sheet (§18.3.1.81 `sheetFormatPr`):
    /// `defaultColWidth` when present, otherwise `baseColWidth` (default 8)
    /// characters plus 5 px padding, rounded up to a multiple of 8 px.
    pub fn default_col_pt(&self, ws: &Worksheet) -> f64 {
        if let Some(w) = ws.format.default_col_width {
            return self.width_to_pt(w);
        }
        let base = f64::from(ws.format.base_col_width.unwrap_or(8));
        let px = base * self.mdw_px + 5.0;
        ((px / 8.0).ceil() * 8.0) * PT_PER_PX
    }
}

/// One axis (rows or columns): a default size with sorted, non-overlapping
/// overrides, supporting O(log n) offset and index lookups.
#[derive(Debug, Clone, PartialEq)]
pub struct Axis {
    default: f64,
    count: u32,
    /// (first, last inclusive, size)
    overrides: Vec<(u32, u32, f64)>,
    /// Sum of (size − default) × len of all overrides before index i.
    prefix: Vec<f64>,
}

impl Axis {
    /// Build an axis. Overlapping overrides: later entries win where they overlap the start.
    pub fn new(default: f64, count: u32, mut overrides: Vec<(u32, u32, f64)>) -> Axis {
        overrides.retain(|o| o.0 <= o.1 && o.0 < count);
        overrides.sort_by_key(|o| o.0);
        let mut clean: Vec<(u32, u32, f64)> = Vec::with_capacity(overrides.len());
        for (a, b, s) in overrides {
            let b = b.min(count - 1);
            if let Some(last) = clean.last() {
                if a <= last.1 {
                    if b <= last.1 {
                        continue;
                    }
                    clean.push((last.1 + 1, b, s));
                    continue;
                }
            }
            clean.push((a, b, s));
        }
        let mut prefix = Vec::with_capacity(clean.len() + 1);
        let mut acc = 0.0;
        for (a, b, s) in &clean {
            prefix.push(acc);
            acc += (s - default) * f64::from(b - a + 1);
        }
        prefix.push(acc);
        Axis {
            default,
            count,
            overrides: clean,
            prefix,
        }
    }

    /// Number of entries on the axis.
    pub fn count(&self) -> u32 {
        self.count
    }

    /// Size of entry `i` in points (0 when hidden).
    pub fn size(&self, i: u32) -> f64 {
        let k = self.overrides.partition_point(|o| o.0 <= i);
        if k > 0 {
            let (_, b, s) = self.overrides[k - 1];
            if i <= b {
                return s;
            }
        }
        self.default
    }

    /// Offset of the start of entry `i` from the start of the axis.
    pub fn offset(&self, i: u32) -> f64 {
        let i = i.min(self.count);
        let k = self.overrides.partition_point(|o| o.0 < i);
        let mut off = f64::from(i) * self.default + self.prefix[k];
        if k > 0 {
            let (a, b, s) = self.overrides[k - 1];
            if i <= b {
                // Inside override k-1: remove the part not yet reached.
                off -= (s - self.default) * f64::from(b + 1 - i);
            }
            let _ = a;
        }
        off
    }

    /// Index of the entry containing position `pos` (clamped to the axis).
    pub fn index_at(&self, pos: f64) -> u32 {
        if pos <= 0.0 {
            return self.first_visible(0);
        }
        let (mut lo, mut hi) = (0u32, self.count);
        // Largest i with offset(i) <= pos.
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if self.offset(mid) <= pos {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    }

    /// First entry ≥ `i` with a non-zero size (or `i` when none).
    pub fn first_visible(&self, i: u32) -> u32 {
        let mut j = i;
        while j < self.count && self.size(j) <= 0.0 {
            j += 1;
        }
        if j >= self.count {
            i
        } else {
            j
        }
    }
}

/// A rectangle in points.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    /// Left edge in points.
    pub x: f64,
    /// Top edge in points.
    pub y: f64,
    /// Width in points.
    pub w: f64,
    /// Height in points.
    pub h: f64,
}

/// Pixels a point of the screen the widths of `ws` were set on, for a digit of `digit_pt` points.
///
/// Known (§18.3.1.13): a set width is whole pixels over the digit of the screen in whole pixels,
/// cut to 1/256, so 88 px at 120 dpi (digit 9 px) are stored as 9.77734375 and 68 px at 96 dpi
/// (7 px) as 9.7109375; the first of the usual scales that explains all widths is taken.
/// Known too (black-box at 120 dpi): the reference counts offsets on the screen it runs on, so a
/// file with widths of 96 dpi has them grow by 1.045 there as well, and its page hangs on the PC.
/// Assumed: whoever saved a file prints it on the same screen, hence the scale of its widths
/// (1.074 for 96 dpi, not measured), and 96 dpi where no scale explains them (other writers) or
/// nothing is set. A default column has 48 pt at both, a wide one is up to 4 % off otherwise.
fn saved_scale(ws: &Worksheet, digit_pt: f64) -> f64 {
    const PLAIN: f64 = 96.0 / 72.0;
    let explains = |ppp: f64| {
        let mdw = (digit_pt * ppp).round().max(1.0);
        ws.cols
            .iter()
            .filter(|c| !c.hidden)
            .filter_map(|c| c.width)
            .chain(ws.format.default_col_width)
            .all(|w| {
                let cut = ((w * mdw).round() / mdw * 256.0 + 1e-6).floor() / 256.0;
                (cut - w).abs() < 1e-6
            })
    };
    [96.0, 120.0, 144.0, 168.0, 192.0]
        .into_iter()
        .map(|dpi| dpi / 72.0)
        .find(|ppp| explains(*ppp))
        .unwrap_or(PLAIN)
}

/// Pixels a point to lay the rows of `ws` out in for pages where no screen is known: those the
/// drawings on them count in ([`saved_scale`]), so that both fit together.
#[must_use]
pub fn page_ppp(ws: &Worksheet, styles: &Stylesheet, fonts: &mut FontManager) -> f64 {
    let f = styles.fonts.first();
    let name = f.and_then(|f| f.name.as_deref()).unwrap_or("Calibri");
    let size = f.and_then(|f| f.size).unwrap_or(11.0);
    saved_scale(ws, widest_digit(name, size, fonts))
}

/// Width of the widest digit of a font in points.
fn widest_digit(name: &str, size: f64, fonts: &mut FontManager) -> f64 {
    let Some(face) = fonts.resolve(name, false, false) else {
        return size * 0.507;
    };
    (0..10)
        .map(|d| f64::from(fonts.measure(face, &d.to_string(), size as f32)))
        .fold(0.0, f64::max)
}

/// Geometry of one worksheet.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetGeometry {
    /// Column widths and positions.
    pub cols: Axis,
    /// Row heights and positions.
    pub rows: Axis,
    /// Default sizes and font metrics used to convert units.
    pub metrics: SheetMetrics,
    /// Device pixels a point of the screen lines are broken and numbers fitted for
    /// ([`crate::fit`]), `None` for paper.
    pub screen: Option<f64>,
    pub(crate) under: Under,
    merges: Vec<CellRange>,
    /// Device pixels a point rows are fitted to their content at; `None`: they are not.
    fitted_at: Option<f64>,
    /// The first row not fitted yet.
    unfitted: Option<u32>,
    /// Columns and rows of the screen where `cols` and `rows` are those of a page
    /// ([`SheetGeometry::for_print`]).
    unprinted: Option<(Axis, Axis)>,
}

/// How many times `screen` a size on paper is; 1 for what is hidden or not printed.
fn grown(paper: f64, screen: Option<f64>) -> f64 {
    screen.filter(|s| *s > 0.0).map_or(1.0, |s| paper / s)
}

impl SheetGeometry {
    /// Geometry using font metrics measured from the stylesheet's default font.
    pub fn new(ws: &Worksheet, styles: &Stylesheet, fonts: &mut FontManager) -> SheetGeometry {
        Self::with_metrics(ws, SheetMetrics::from_styles(styles, fonts))
    }

    /// Geometry from known metrics.
    pub fn with_metrics(ws: &Worksheet, metrics: SheetMetrics) -> SheetGeometry {
        let widen = if ws
            .views
            .first()
            .is_some_and(bo_model::sheet::SheetView::show_formulas)
        {
            SHOW_FORMULAS_WIDTH
        } else {
            1.0
        };
        let col_default = metrics.default_col_pt(ws) * widen;
        let cols = ws
            .cols
            .iter()
            .filter(|c| c.hidden || c.width.is_some())
            .map(|c| {
                let size = if c.hidden {
                    0.0
                } else {
                    c.width
                        .map_or(col_default, |w| metrics.width_to_pt(w) * widen)
                };
                (c.min, c.max, size)
            })
            .collect();
        let row_default = if ws.format.zero_height {
            0.0
        } else {
            ws.format
                .default_row_height
                .unwrap_or(metrics.default_row_height_pt)
        };
        let rows = ws
            .rows
            .iter()
            .filter(|(_, r)| r.hidden || r.height.is_some())
            .map(|(&i, r)| {
                let size = if r.hidden {
                    0.0
                } else {
                    r.height.unwrap_or(row_default)
                };
                (i, i, size)
            })
            .collect();
        SheetGeometry {
            cols: Axis::new(col_default, MAX_COLS, cols),
            rows: Axis::new(row_default, MAX_ROWS, rows),
            metrics,
            screen: Some(crate::fit::PLAIN),
            under: Under::screen(crate::fit::PLAIN),
            merges: ws.merges.clone(),
            unprinted: None,
            fitted_at: None,
            unfitted: None,
        }
    }

    /// The file's geometry with rows in whole pixels of a screen of `ppp` device pixels a point
    /// at 100 % zoom: rows without a height of their own are as high as the reference has them
    /// for the default font ([`ROW_PX`]) or their content needs, set heights are rounded.
    /// Columns stay as they are.
    pub fn for_screen_rows(
        ws: &Worksheet,
        styles: &Stylesheet,
        fonts: &mut FontManager,
        ppp: f64,
        text_of: &dyn Fn(&bo_model::sheet::Cell) -> String,
        fits: &mut RowFits,
    ) -> SheetGeometry {
        let mut g = Self::new(ws, styles, fonts);
        if !(ppp.is_finite() && ppp > 0.0) || ws.format.zero_height {
            return g;
        }
        let default = match ws.format.default_row_height {
            Some(h) if ws.format.custom_height => (h * ppp).round(),
            _ => default_row_px(styles, fonts, ppp),
        } / ppp;
        g.under = Under::screen(ppp);
        g.fit_all(ws, styles, fonts, ppp, default, text_of, fits);
        g
    }

    /// Every row as high as it was set or its content needs.
    #[allow(clippy::too_many_arguments)]
    fn fit_all(
        &mut self,
        ws: &Worksheet,
        styles: &Stylesheet,
        fonts: &mut FontManager,
        ppp: f64,
        default: f64,
        text_of: &dyn Fn(&bo_model::sheet::Cell) -> String,
        fits: &mut RowFits,
    ) {
        let mut rows = screen_rows(ws, &self.metrics, ppp, default, None);
        let (fitted, rest) = Self::fit_rows(
            ws, styles, fonts, self, ppp, default, text_of, fits, None, 0,
        );
        rows.extend(fitted);
        self.rows = Axis::new(default, MAX_ROWS, rows);
        self.fitted_at = Some(ppp);
        self.unfitted = rest;
    }

    /// The first row not fitted to its content yet: it and those below have the heights of the
    /// file or of an empty row until [`Self::fit_more`] comes to them.
    #[must_use]
    pub fn unfitted(&self) -> Option<u32> {
        self.unfitted
    }

    /// Fits the next rows of a sheet fitted slice by slice ([`RowFits::in_slices`]).
    pub fn fit_more(
        &mut self,
        ws: &Worksheet,
        styles: &Stylesheet,
        fonts: &mut FontManager,
        text_of: &dyn Fn(&bo_model::sheet::Cell) -> String,
        fits: &mut RowFits,
    ) {
        let (Some(ppp), Some(from)) = (self.fitted_at, self.unfitted) else {
            return;
        };
        let default = self.rows.default;
        let (new, rest) = Self::fit_rows(
            ws, styles, fonts, self, ppp, default, text_of, fits, None, from,
        );
        self.unfitted = rest;
        if new.is_empty() {
            return;
        }
        let fitted: std::collections::HashSet<u32> = new.iter().map(|r| r.0).collect();
        let mut all = std::mem::take(&mut self.rows.overrides);
        all.retain(|(r, _, _)| !fitted.contains(r));
        all.extend(new);
        self.rows = Axis::new(default, MAX_ROWS, all);
    }

    /// Fits `rows` again after their cells changed.
    pub fn refit(
        &mut self,
        ws: &Worksheet,
        styles: &Stylesheet,
        fonts: &mut FontManager,
        rows: &BTreeSet<u32>,
        text_of: &dyn Fn(&bo_model::sheet::Cell) -> String,
        fits: &mut RowFits,
    ) {
        let Some(ppp) = self.fitted_at else { return };
        let default = self.rows.default;
        let mut new = screen_rows(ws, &self.metrics, ppp, default, Some(rows));
        let fitted = Self::fit_rows(
            ws,
            styles,
            fonts,
            self,
            ppp,
            default,
            text_of,
            fits,
            Some(rows),
            0,
        );
        new.extend(fitted.0);
        let new = Axis::new(default, MAX_ROWS, new);
        if rows
            .iter()
            .all(|r| (new.size(*r) - self.rows.size(*r)).abs() < 1e-9)
        {
            return;
        }
        // Every row with a height of its own is an entry of its own.
        let mut all = std::mem::take(&mut self.rows.overrides);
        all.retain(|(r, _, _)| !rows.contains(r));
        all.extend(new.overrides);
        self.rows = Axis::new(default, MAX_ROWS, all);
    }

    /// Geometry as a desktop spreadsheet shows the sheet at `ppp` device pixels per point:
    /// rows whose height was not set by hand are as tall as the default font's line in whole
    /// pixels plus 2 px at that scale (Calibri 11: 20 px at 96 dpi, 24 px = 14.4 pt at 120 dpi,
    /// measured black-box), other heights are rounded to whole pixels. Columns with a stored width
    /// use the digit width at that scale in whole pixels; default columns are unchanged.
    ///
    /// Rows without a stored height grow to their content as the reference fits them on
    /// opening: wrapped text over the column width, vertical (stacked) and rotated text,
    /// fonts larger than the default; `text_of` gives a cell's displayed text. Pages are made from
    /// these rows ([`SheetGeometry::for_print`]).
    pub fn for_display(
        ws: &Worksheet,
        styles: &Stylesheet,
        fonts: &mut FontManager,
        ppp: f64,
        text_of: &dyn Fn(&bo_model::sheet::Cell) -> String,
        fits: &mut RowFits,
    ) -> SheetGeometry {
        let mut g = Self::new(ws, styles, fonts);
        if !(ppp.is_finite() && ppp > 0.0) {
            return g;
        }
        g.screen = Some(ppp);
        g.under = Under::screen(ppp);
        if ws.format.zero_height {
            return g;
        }
        let f = styles.fonts.first();
        let name = f.and_then(|f| f.name.as_deref()).unwrap_or("Calibri");
        let size = f.and_then(|f| f.size).unwrap_or(11.0);
        // Columns with a stored width count characters of the digit width at this scale in
        // whole pixels (§18.3.1.13 with the screen's MDW): Calibri 11 has 9 px digits at
        // 120 dpi, so a 16-character column is 144 px as measured on the reference, not
        // 112 px × 1.25 = 140 px. Columns at the default width keep their size.
        let digit_pt = fonts
            .resolve(name, false, false)
            .map_or(size * 5.25 / 11.0, |face| {
                (0..10)
                    .map(|d| f64::from(fonts.measure(face, &d.to_string(), size as f32)))
                    .fold(0.0, f64::max)
            });
        let mdw = (digit_pt * ppp).round().max(1.0);
        if (mdw - g.metrics.mdw_px * PT_PER_PX * ppp).abs() > 1e-6 {
            let widen = if ws
                .views
                .first()
                .is_some_and(bo_model::sheet::SheetView::show_formulas)
            {
                SHOW_FORMULAS_WIDTH
            } else {
                1.0
            };
            let cols = ws
                .cols
                .iter()
                .filter(|c| c.hidden || c.width.is_some())
                .map(|c| {
                    let size = match c.width {
                        _ if c.hidden => 0.0,
                        Some(w) => {
                            let px = (((256.0 * w + (128.0 / mdw).trunc()) / 256.0) * mdw).trunc();
                            px.max(0.0) / ppp * widen
                        }
                        None => g.cols.default,
                    };
                    (c.min, c.max, size)
                })
                .collect();
            g.cols = Axis::new(g.cols.default, MAX_COLS, cols);
            g.metrics.screen_digit = Some((mdw, ppp));
        }
        let file_default = ws.format.default_row_height;
        let default = match file_default {
            Some(h) if ws.format.custom_height => (h * ppp).round() / ppp,
            _ => default_row_px(styles, fonts, ppp) / ppp,
        };
        g.fit_all(ws, styles, fonts, ppp, default, text_of, fits);
        g
    }

    /// The same rows with the columns as wide as a page has them: on paper, and in the page
    /// layout view, a stored width counts digits of the printer (§18.3.1.13 with the MDW at
    /// 600 dpi) instead of whole screen pixels, so that columns come out a little wider or
    /// narrower than on the screen. Measured black-box in points, width 8.11 (default) and 50:
    /// Calibri 11 50.4 and 286.2 (screen 48 and 274.2), Arial 10 49.2 and 280.2 (48, 274.2),
    /// Times New Roman 12 52.8 and 304.2 (the same), Calibri 14 61.2 and 358.2 (62.4, 364.2).
    ///
    /// Rows are as many times higher than on the screen as a row of the default font is: on paper
    /// that has its line in dots and 8 dots, on the screen its pixels ([`ROW_PX`]). Measured
    /// black-box with ten default fonts of 8 to 20 points: Calibri 11 has 121 dots for 24 pixels,
    /// and a row of 100 pixels 504 dots; Arial 10 103 for 22 and 468.
    #[must_use]
    pub fn for_print(
        mut self,
        ws: &Worksheet,
        styles: &Stylesheet,
        fonts: &mut FontManager,
    ) -> SheetGeometry {
        let ppp = self.screen.take().unwrap_or(PAGE_PPP);
        let f = styles.fonts.first();
        let name = f.and_then(|f| f.name.as_deref()).unwrap_or("Calibri");
        let size = f.and_then(|f| f.size).unwrap_or(11.0);
        if !(size.is_finite() && size > 0.0) {
            return self;
        }
        let px = row_px(name, size, fonts, ppp);
        let (above, below, gap) = line_px(name, size, fonts, DOTS);
        let dots = (above + below + gap + 8.0) / px;
        // Whole dots; the reference drops a part of one.
        let row = |h: f64| ((h * ppp).round() * dots + 0.06).floor() / DOTS;
        let rows = Axis::new(
            row(self.rows.default),
            MAX_ROWS,
            (self.rows.overrides.iter())
                .map(|&(a, b, h)| (a, b, row(h)))
                .collect(),
        );
        let screen_rows = std::mem::replace(&mut self.rows, rows);
        self.metrics.default_row_height_pt = row(px / ppp);
        self.under = Under {
            ppp,
            unit: (below + 8.0) / DOTS / below_px(name, size, fonts, ppp),
            less: 1.0 / DOTS,
        };
        let digit_pt = widest_digit(name, size, fonts);
        // The font has a whole number of dots, and so has its digit.
        let mdw = (digit_pt / size * (size * DOTS).round()).round().max(1.0);
        let screen_mdw = (digit_pt * PAGE_PPP).round().max(1.0);
        let widen = if ws
            .views
            .first()
            .is_some_and(bo_model::sheet::SheetView::show_formulas)
        {
            SHOW_FORMULAS_WIDTH
        } else {
            1.0
        };
        let width = |chars: f64| (chars * mdw).max(0.0) / DOTS * widen;
        let default = ws.format.default_col_width.unwrap_or_else(|| {
            // §18.3.1.81 baseColWidth: the digits and the padding, up to a multiple of 8 px.
            let base = f64::from(ws.format.base_col_width.unwrap_or(8));
            let padding = 2.0 * (screen_mdw / 4.0).ceil() + 1.0;
            ((base * screen_mdw + padding) / 8.0).ceil() * 8.0 / screen_mdw
        });
        // The same columns on the screen the file was saved on, whose points the offsets of
        // drawings count in.
        let saved = saved_scale(ws, digit_pt);
        let saved_mdw = (digit_pt * saved).round().max(1.0);
        let on_screen = |chars: f64| {
            let px = (chars + (128.0 / saved_mdw).trunc() / 256.0) * saved_mdw;
            px.trunc().max(0.0) / saved * widen
        };
        let saved_default = ws.format.default_col_width.unwrap_or_else(|| {
            let base = f64::from(ws.format.base_col_width.unwrap_or(8));
            let padding = 2.0 * (saved_mdw / 4.0).ceil() + 1.0;
            ((base * saved_mdw + padding) / 8.0).ceil() * 8.0 / saved_mdw
        });
        let axis = |default: f64, points: &dyn Fn(f64) -> f64| {
            let cols = ws
                .cols
                .iter()
                .filter(|c| c.hidden || c.width.is_some())
                .map(|c| {
                    let size = if c.hidden {
                        0.0
                    } else {
                        points(c.width.unwrap_or(default))
                    };
                    (c.min, c.max, size)
                })
                .collect();
            Axis::new(points(default), MAX_COLS, cols)
        };
        self.cols = axis(default, &width);
        self.unprinted = Some((axis(saved_default, &on_screen), screen_rows));
        self
    }

    /// Heights of rows without a stored height (of `only`, or all from `from` on) whose cells
    /// need more than `default`, and the row the next slice starts at.
    #[allow(clippy::too_many_arguments)]
    fn fit_rows(
        ws: &Worksheet,
        styles: &Stylesheet,
        fonts: &mut FontManager,
        g: &SheetGeometry,
        ppp: f64,
        default: f64,
        text_of: &dyn Fn(&bo_model::sheet::Cell) -> String,
        fits: &mut RowFits,
        only: Option<&BTreeSet<u32>>,
        from: u32,
    ) -> (Vec<(u32, u32, f64)>, Option<u32>) {
        let default_size = styles.fonts.first().and_then(|f| f.size).unwrap_or(11.0);
        // Styles that can make a row taller; without any, nothing is scanned.
        let tall: Vec<bool> = (0..styles.cell_xfs.len())
            .map(|i| is_tall(styles, i as u32))
            .collect();
        // Text in several fonts can too, when a part is larger, raised or in another font.
        let base = styles.fonts.first().and_then(|f| f.name.as_deref());
        let rich = |c: &bo_model::sheet::Cell| {
            let CellValue::RichText(runs) = &c.value else {
                return false;
            };
            runs.iter().filter_map(|r| r.font.as_ref()).any(|f| {
                f.size.is_some_and(|s| s > default_size)
                    || f.vert_align.as_deref().is_some_and(|v| v != "baseline")
                    || (f.name.is_some() && f.name.as_deref() != base)
            })
        };
        if only.is_none() && !tall.iter().any(|t| *t) && !ws.cells.values().any(rich) {
            return (Vec::new(), None);
        }
        let mut out: Vec<(u32, u32, f64)> = Vec::new();
        let pad = 2.0 * PT_PER_PX;
        let cells: Cells = match only {
            Some(rows) => Box::new(
                rows.iter()
                    .flat_map(|r| ws.cells.range((*r, 0)..=(*r, u32::MAX))),
            ),
            None => Box::new(ws.cells.range((from, 0)..)),
        };
        let mut formats: HashMap<u32, Option<TallFormat>> = HashMap::new();
        let plain = bo_model::sheet::Font::default();
        let mut row = None;
        for (&(r, c), cell) in cells {
            // A slice ends between two rows.
            if row != Some(r) {
                if row.is_some() && only.is_none() && fits.left == Some(0) {
                    return (out, Some(r));
                }
                row = Some(r);
            }
            fits.work(1);
            if !(tall.get(cell.style as usize).copied().unwrap_or(false) || rich(cell))
                || ws
                    .rows
                    .get(&r)
                    .is_some_and(|i| i.height.is_some() || i.hidden)
                || g.merge_at(CellRef::new(r, c)).is_some()
            {
                continue;
            }
            let Some(xf) = styles.cell_xfs.get(cell.style as usize) else {
                continue;
            };
            let font = styles.fonts.get(xf.font_id as usize).unwrap_or(&plain);
            let format = formats.entry(cell.style).or_insert_with(|| {
                let size = font.size.unwrap_or(default_size);
                let name = font.name.clone().unwrap_or_else(|| "Calibri".into());
                let face = fonts.resolve(&name, font.bold, font.italic)?;
                let info = fonts.info(face);
                let upem = f64::from(info.units_per_em.max(1));
                let line =
                    i32::from(info.ascender) - i32::from(info.descender) + i32::from(info.line_gap);
                let fit = g.screen.and_then(|s| FitFont::new(font, fonts, s));
                Some(TallFormat {
                    face,
                    size,
                    line: f64::from(line) * size / upem,
                    fit: fit.map(|f| (f, row_px(&name, size, fonts, ppp))),
                    name,
                })
            });
            let Some(TallFormat {
                face,
                name,
                size,
                line: line_h,
                fit,
            }) = format
            else {
                continue;
            };
            let (face, size, line_h) = (*face, *size, *line_h);
            let text = text_of(cell);
            if text.is_empty() {
                continue;
            }
            let align = xf.alignment.clone().unwrap_or_default();
            let runs = match align.text_rotation {
                None | Some(0) => crate::rich::runs(cell, &text, font),
                _ => None,
            };
            let need = match align.text_rotation.filter(|r| *r != 0) {
                None if runs.is_some() => {
                    let runs = runs.unwrap_or_default();
                    let indent = f64::from(align.indent.unwrap_or(0)) * g.metrics.indent_pt;
                    let at = CellRef::new(r, c);
                    let width =
                        crate::across::wrap_width(ws, styles, &g.merges, at, &|c| g.col_width(c));
                    let screen = g.screen.unwrap_or(ppp);
                    // Widths matter only where lines are broken.
                    fits.work(RowFits::MEASURED);
                    let parts = if align.wrap_text {
                        FitFont::new(font, fonts, screen)
                            .zip(crate::rich::RichFit::new(&runs, fonts, screen))
                    } else {
                        None
                    };
                    let room = (parts.as_ref())
                        .map_or(f64::INFINITY, |(fit, _)| fit.line_room(width - indent));
                    let mut extent = |r| {
                        parts
                            .as_ref()
                            .map_or(0.0, |(_, f)| f.extent(fonts, &text, &r) / screen)
                    };
                    let one = text.replace('\n', " ");
                    let shown = if align.wrap_text { &text } else { &one };
                    let lines = wrap_ranges(shown, room, &mut extent);
                    (lines.iter())
                        .map(|l| crate::rich::line_px(&runs, shown, l, fonts, ppp) / ppp)
                        .sum()
                }
                Some(255) => {
                    let n = text.chars().filter(|c| !c.is_whitespace()).count() as f64;
                    n * line_h + 2.0 * pad
                }
                Some(rot) => {
                    let deg = if rot <= 90 {
                        f64::from(rot)
                    } else {
                        f64::from(rot) - 90.0
                    };
                    let w = f64::from(fonts.measure(face, &text, size as f32));
                    w * deg.to_radians().sin().abs() + line_h * deg.to_radians().cos().abs() + pad
                }
                None if align.wrap_text => {
                    let indent = f64::from(align.indent.unwrap_or(0)) * g.metrics.indent_pt;
                    let at = CellRef::new(r, c);
                    let width =
                        crate::across::wrap_width(ws, styles, &g.merges, at, &|c| g.col_width(c));
                    if let Some((fit, row)) = fit {
                        let room = fit.line_room(width - indent);
                        let lines = fits.lines(fit, fonts, room, &text);
                        *row / ppp * lines as f64
                    } else {
                        let avail = (width - 2.0 * pad - indent).max(1.0);
                        let lines = wrap_lines(&text, avail, &mut |t| {
                            f64::from(fonts.measure(face, t, size as f32))
                        })
                        .len();
                        line_h * lines as f64 + 2.0 * PT_PER_PX
                    }
                }
                None if g.screen.is_some() => row_px(name, size, fonts, ppp) / ppp,
                None => line_h + 2.0 * PT_PER_PX,
            };
            // Whole pixels, as the default height is.
            let need = ((need * ppp).round() / ppp).max(default);
            if need > default + 1e-6 {
                match out.last_mut() {
                    Some(last) if last.0 == r => last.2 = last.2.max(need),
                    _ => out.push((r, r, need)),
                }
            }
        }
        (out, None)
    }

    /// Column width in points (0 if hidden).
    pub fn col_width(&self, col: u32) -> f64 {
        self.cols.size(col)
    }

    /// How much wider column `col` is than on the screen, which the offsets of drawings in it count
    /// in: on paper a drawing grows with its columns (measured in the export: a default column
    /// has 50.18 pt there instead of 48, and 50 pt of a drawing in a wide one 52.28).
    #[must_use]
    pub fn stretch(&self, col: u32) -> f64 {
        let screen = self.unprinted.as_ref().map(|(cols, _)| cols.size(col));
        grown(self.col_width(col), screen)
    }

    /// [`SheetGeometry::stretch`] of row `row`: a row of 14.4 pt has 14.52 pt on paper.
    #[must_use]
    pub fn stretch_row(&self, row: u32) -> f64 {
        let screen = self.unprinted.as_ref().map(|(_, rows)| rows.size(row));
        grown(self.row_height(row), screen)
    }

    /// Row height in points (0 if hidden).
    pub fn row_height(&self, row: u32) -> f64 {
        self.rows.size(row)
    }

    /// X of the left edge of `col`.
    pub fn col_x(&self, col: u32) -> f64 {
        self.cols.offset(col)
    }

    /// Y of the top edge of `row`.
    pub fn row_y(&self, row: u32) -> f64 {
        self.rows.offset(row)
    }

    /// Merged range containing `c`.
    pub fn merge_at(&self, c: CellRef) -> Option<CellRange> {
        self.merges.iter().copied().find(|m| m.contains(c))
    }

    /// Merged ranges.
    pub fn merges(&self) -> &[CellRange] {
        &self.merges
    }

    /// Rectangle of a range.
    pub fn range_rect(&self, r: CellRange) -> Rect {
        let x = self.col_x(r.first.col);
        let y = self.row_y(r.first.row);
        Rect {
            x,
            y,
            w: self.col_x(r.last.col + 1) - x,
            h: self.row_y(r.last.row + 1) - y,
        }
    }

    /// Rectangle of a cell, expanded to its merged range if it belongs to one.
    pub fn cell_rect(&self, row: u32, col: u32) -> Rect {
        let c = CellRef::new(row, col);
        self.range_rect(self.merge_at(c).unwrap_or(CellRange::single(c)))
    }

    /// Cell at sheet position (x, y) in points; merged cells resolve to the
    /// top-left (anchor) cell of the merge.
    pub fn hit_test(&self, x: f64, y: f64) -> CellRef {
        let c = CellRef::new(self.rows.index_at(y), self.cols.index_at(x));
        self.merge_at(c).map_or(c, |m| m.first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::sheet::{ColInfo, RowInfo};

    fn sheet() -> Worksheet {
        let mut ws = Worksheet::new("S");
        ws.cols.push(ColInfo {
            min: 1,
            max: 2,
            width: Some(20.0),
            custom_width: true,
            ..ColInfo::default()
        });
        ws.cols.push(ColInfo {
            min: 4,
            max: 4,
            hidden: true,
            ..ColInfo::default()
        });
        ws.rows.insert(
            1,
            RowInfo {
                height: Some(30.0),
                custom_height: true,
                ..RowInfo::default()
            },
        );
        ws.rows.insert(
            3,
            RowInfo {
                hidden: true,
                ..RowInfo::default()
            },
        );
        ws.merges.push(CellRange::parse("B2:C3").unwrap());
        ws
    }

    // source: ECMA-376 Part 1, §18.3.1.13 col/@width pixel formula, MDW = 7 px
    #[test]
    fn width_conversion() {
        let m = SheetMetrics::default();
        // 9.140625 characters (8.43 + padding) → 64 px → 48 pt.
        assert_eq!(m.width_to_pt(9.140_625), 48.0);
        // 20 characters → trunc((5120+18)/256*7) = 140 px → 105 pt.
        assert_eq!(m.width_to_pt(20.0), 105.0);
        assert_eq!(m.width_to_pt(0.0), 0.0);
        // Default: 8 × 7 + 5 = 61 px → 64 px → 48 pt.
        assert_eq!(m.default_col_pt(&Worksheet::new("x")), 48.0);
    }

    #[test]
    fn offsets_and_hidden() {
        let g = SheetGeometry::with_metrics(&sheet(), SheetMetrics::default());
        assert_eq!(g.col_width(0), 48.0);
        assert_eq!(g.col_width(1), 105.0);
        assert_eq!(g.col_width(4), 0.0);
        assert_eq!(g.col_x(0), 0.0);
        assert_eq!(g.col_x(1), 48.0);
        assert_eq!(g.col_x(2), 153.0);
        assert_eq!(g.col_x(3), 258.0);
        assert_eq!(g.col_x(5), 306.0, "hidden column E adds nothing");
        assert_eq!(g.col_x(6), 354.0);
        assert_eq!(g.row_y(1), 15.0);
        assert_eq!(g.row_y(2), 45.0);
        assert_eq!(g.row_y(4), 60.0, "hidden row 4");
        assert_eq!(g.row_y(5), 75.0);
        assert_eq!(g.row_y(1000), 15.0 * 998.0 + 30.0);
    }

    #[test]
    fn hit_testing() {
        let g = SheetGeometry::with_metrics(&sheet(), SheetMetrics::default());
        assert_eq!(g.hit_test(0.0, 0.0), CellRef::new(0, 0));
        assert_eq!(g.hit_test(47.9, 14.9), CellRef::new(0, 0));
        assert_eq!(g.hit_test(48.0, 0.0), CellRef::new(0, 1));
        // Inside the B2:C3 merge → anchor B2.
        assert_eq!(g.hit_test(200.0, 50.0), CellRef::new(1, 1));
        // Past the hidden column E (x 306..354 is F).
        assert_eq!(g.hit_test(310.0, 0.0), CellRef::new(0, 5));
        // Past the hidden row 4: y 60..75 is row 5 (index 4).
        assert_eq!(g.hit_test(0.0, 61.0), CellRef::new(4, 0));
        let r = g.cell_rect(2, 2);
        assert_eq!((r.x, r.y, r.w, r.h), (48.0, 15.0, 210.0, 45.0));
        // Far away cells.
        assert_eq!(
            g.hit_test(48.0 * 100.0 + 200.0, 15.0 * 50_000.0 - 1.0).row,
            49_999
        );
    }

    #[test]
    fn column_letters_reexported() {
        assert_eq!(col_to_letters(27), "AB");
        assert_eq!(letters_to_col("AB"), Some(27));
    }

    // Slicers from 50 to 68 pt wide, 12 pt into column B: the export has 52.3 to 71.2 pt.
    #[test]
    fn drawings_grow_with_the_columns_of_the_page() {
        let mut fonts = FontManager::new();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        fonts.add_fonts_from_dir(&dir);
        let (ws, styles) = (Worksheet::default(), Stylesheet::default());
        let screen = SheetGeometry::new(&ws, &styles, &mut fonts);
        let at = |g: &SheetGeometry, col, pt: i64| {
            crate::shapes::marker(g, CellRef::new(0, col), (pt * 12_700, 0)).0
        };
        let wide = |g: &SheetGeometry, end: i64| at(g, 2, end) - at(g, 1, 12);
        assert!((wide(&screen, 14) - 50.0).abs() < 0.01);
        let page = screen.for_print(&ws, &styles, &mut fonts);
        for (end, want) in [(14, 52.32), (22, 60.72), (32, 71.16)] {
            let got = wide(&page, end);
            assert!((got - want).abs() < 0.4, "{got} for {want}");
        }
        // The offset counts on the screen the width was set on: 88 px at 120 dpi are 52.8 pt (55.2 pt
        // on the page, measured), 68 px at 96 dpi 51 pt. A width no screen explains counts at 96 dpi.
        let mut set = |width: f64| {
            let mut ws = Worksheet::default();
            ws.cols.push(bo_model::sheet::ColInfo {
                min: 1,
                max: 1,
                width: Some(width),
                ..Default::default()
            });
            let g = SheetGeometry::new(&ws, &styles, &mut fonts);
            let g = g.for_print(&ws, &styles, &mut fonts);
            assert!((g.stretch(0) - 1.0454).abs() < 0.003, "{}", g.stretch(0));
            g.col_width(1) / g.stretch(1)
        };
        for (width, points) in [
            (9.777_343_75, 52.8),
            (9.710_937_5, 51.0),
            (50.777_343_75, 274.2),
            (50.710_937_5, 266.25),
            (12.3, 64.5),
        ] {
            let got = set(width);
            assert!((got - points).abs() < 0.01, "{width}: {got} for {points}");
        }
        // The marker of a point is found again.
        let (cell, off) = crate::shapes::markers_of(
            &page,
            Rect {
                x: at(&page, 1, 12),
                y: 0.0,
                w: 10.0,
                h: 10.0,
            },
        )
        .0;
        assert_eq!((cell.col, off.0 / 12_700), (1, 12));
    }

    /// Widths in points measured in the reference's page layout view at 125 % screen scale:
    /// they are whole pixels there (0.6 pt).
    #[test]
    fn columns_on_paper_count_the_digits_of_the_printer() {
        let mut fonts = FontManager::new();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        assert!(fonts.add_fonts_from_dir(&dir) > 0, "bundled fonts missing");
        for (name, size, default, wide) in [
            ("Calibri", 11.0, 50.4, 286.2),
            ("Arial", 10.0, 49.2, 280.2),
            ("Times New Roman", 12.0, 52.8, 304.2),
            ("Calibri", 14.0, 61.2, 358.2),
        ] {
            let styles = Stylesheet {
                fonts: vec![bo_model::sheet::Font {
                    name: Some(name.into()),
                    size: Some(size),
                    ..Default::default()
                }],
                ..Default::default()
            };
            // 50 characters as the 120 dpi screen stores them: 5 characters more pixels.
            let mdw = match (name, size as u32) {
                ("Calibri", 11) | ("Arial", _) => 9.0,
                ("Calibri", _) => 12.0,
                _ => 10.0,
            };
            let stored = 50.0 + (2.0 * f64::ceil(mdw / 4.0) + 1.0) / mdw;
            let mut ws = Worksheet::default();
            ws.cols.push(bo_model::sheet::ColInfo {
                min: 1,
                max: 1,
                width: Some(stored),
                ..Default::default()
            });
            let g =
                SheetGeometry::new(&ws, &styles, &mut fonts).for_print(&ws, &styles, &mut fonts);
            assert!(
                (g.col_width(0) - default).abs() <= 0.31,
                "{name} {size}: {}",
                g.col_width(0)
            );
            assert!(
                (g.col_width(1) - wide).abs() <= 0.31,
                "{name} {size}: {}",
                g.col_width(1)
            );
        }
    }

    /// Heights of rows as the reference has them (`RowHeight` read on a 120 dpi screen; Calibri
    /// 11 at 96 and 144 dpi as its files have it).
    #[test]
    fn rows_have_whole_pixels_of_the_screen() {
        use bo_model::sheet::RowInfo;
        let mut fonts = FontManager::new();
        let styles = |name: &str, size: f64| Stylesheet {
            fonts: vec![bo_model::sheet::Font {
                name: Some(name.into()),
                size: Some(size),
                ..Default::default()
            }],
            ..Default::default()
        };
        let dpi = |d: f64| d / 72.0;
        let mut ws = Worksheet::default();
        let own = |h: f64, custom: bool| RowInfo {
            height: Some(h),
            custom_height: custom,
            ..Default::default()
        };
        ws.rows.insert(1, own(15.0, false));
        ws.rows.insert(2, own(15.0, true));
        ws.rows.insert(3, own(20.0, true));
        for (name, size, screen, px) in [
            ("Calibri", 11.0, 96.0, 20.0),
            ("Calibri", 11.0, 120.0, 24.0),
            ("Calibri", 11.0, 144.0, 29.0),
            ("Arial", 10.0, 120.0, 22.0),
            ("Times New Roman", 12.0, 120.0, 26.0),
            ("Segoe UI", 12.0, 120.0, 32.0),
        ] {
            let k = dpi(screen);
            let styles = styles(name, size);
            for (default, custom) in [(None, false), (Some(15.0), false), (Some(18.0), false)] {
                ws.format.default_row_height = default;
                ws.format.custom_height = custom;
                let g = SheetGeometry::for_screen_rows(
                    &ws,
                    &styles,
                    &mut fonts,
                    k,
                    &|_| String::new(),
                    &mut RowFits::default(),
                );
                assert!(
                    (g.row_height(9) * k - px).abs() < 1e-6,
                    "{name} {size} {screen}"
                );
                if default == Some(15.0) {
                    assert!(
                        (g.row_height(1) * k - px).abs() < 1e-6,
                        "{name}: not set by hand"
                    );
                }
                assert!((g.row_height(2) * k - (15.0 * k).round()).abs() < 1e-6);
                assert!((g.row_height(3) * k - (20.0 * k).round()).abs() < 1e-6);
            }
            // A height set for all rows is theirs.
            ws.format.default_row_height = Some(30.0);
            ws.format.custom_height = true;
            let g = SheetGeometry::for_screen_rows(
                &ws,
                &styles,
                &mut fonts,
                k,
                &|_| String::new(),
                &mut RowFits::default(),
            );
            assert!((g.row_height(9) * k - (30.0 * k).round()).abs() < 1e-6);
        }
    }

    /// Rows of a file that says they were fitted (`dyDescent`) keep its heights; read from the
    /// reference on a 120 dpi screen with `defaultRowHeight` 12.75, 15 and 20.
    #[test]
    fn fitted_rows_keep_the_heights_of_the_file() {
        use bo_model::sheet::RowInfo;
        let mut fonts = FontManager::new();
        let k = 120.0 / 72.0;
        let dy = || ("x14ac:dyDescent".to_owned(), "0.3".to_owned());
        let rows = |format: bool, row: bool, default: f64, fonts: &mut FontManager| {
            let mut ws = Worksheet::default();
            ws.format.default_row_height = Some(default);
            ws.format.attrs.extend(format.then(dy));
            for (r, height) in [(0, None), (1, Some(15.0))] {
                let attrs = row.then(dy).into_iter().collect();
                let info = RowInfo {
                    height,
                    attrs,
                    ..Default::default()
                };
                ws.rows.insert(r, info);
            }
            let g = SheetGeometry::for_screen_rows(
                &ws,
                &Stylesheet::default(),
                fonts,
                k,
                &|_| String::new(),
                &mut RowFits::default(),
            );
            [0, 1, 7].map(|r| (g.row_height(r) * k).round())
        };
        assert_eq!(rows(true, true, 12.75, &mut fonts), [21.0, 25.0, 24.0]);
        assert_eq!(rows(true, true, 15.0, &mut fonts), [25.0, 25.0, 24.0]);
        assert_eq!(rows(true, true, 20.0, &mut fonts), [33.0, 25.0, 24.0]);
        for (format, row) in [(false, false), (true, false), (false, true)] {
            assert_eq!(rows(format, row, 15.0, &mut fonts), [24.0, 24.0, 24.0]);
        }
    }
}
