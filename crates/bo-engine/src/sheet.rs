//! BlueSheet engine facade: one workbook, rendered viewport by viewport.
//!
//! Same contract as the document [`Engine`](crate::Engine): every host (WASM
//! worker, Tauri, CLI) calls these functions, results cross the boundary as
//! JSON, and the canvas draws the `bo-render` page list it gets back. Sheet
//! coordinates and viewport sizes are in points.

use crate::{EngineError, GlyphOutline, Result};
use bo_model::sheet::{
    Cell, CellRange, CellRef, CellValue, DrawingKind, DrawingRef, Formula, FormulaKind, Workbook,
    Worksheet,
};
use bo_render::PageList;
use bo_sheet::calc::FormulaAdjuster;
use bo_sheet::formula::BoFormula;
use bo_sheet::geometry::SheetGeometry;
use bo_sheet::live::LiveCalc;
use bo_sheet::numfmt::{Locale, TypedFormat};
use bo_sheet::render::{format_cell, render_viewport, DrawingOverlay, RenderOptions};
use bo_sheet::viewport::{Hit, ViewLayout, Viewport};
use bo_text::FontManager;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Arc;

mod analysis_cmd;
mod audit_cmd;
mod autosum_cmd;
mod camera_cmd;
mod cell_media_cmd;
pub(crate) mod chart_data_cmd;
mod chart_design_cmd;
mod clip_arrays;
mod clip_data;
mod clip_move;
mod clip_objects;
mod clip_parts;
mod clip_places;
mod cmd;
pub(crate) mod collab;
mod comments;
mod compare_cmd;
mod datatools_cmd;
#[cfg(test)]
mod deferred_tests;
mod drawing_insert;
mod edit_text;
mod equation_cmd;
#[cfg(test)]
mod fit_tests;
mod flash_cmd;
mod forecast_cmd;
mod format_cmd;
mod formctl_cmd;
mod formctl_print;
mod home_cmd;
mod ink_cmd;
mod inspect_cmd;
mod legacy;
mod light_undo;
mod links_cmd;
mod look_cmd;
mod math_cmd;
pub mod model_cmd;
mod names_apply;
mod names_cmd;
mod notes_cmd;
mod odf_lost;
mod ods_chart_picture;
mod ods_cond;
mod ods_extra;
mod ole_cmd;
mod outline_cmd;
mod paste_arith;
mod paste_aspect;
mod paste_opts;
mod pivot_cmd;
mod pivot_fit;
mod places;
mod png;
mod preview_cmd;
mod print;
mod print_cmd;
mod print_job;
pub mod protect;
pub mod query_cmd;
mod quick_cmd;
mod quick_pivot;
pub(crate) mod recovery;
#[cfg(test)]
mod rich_edit_tests;
#[cfg(test)]
mod rtl_tests;
mod saved_results;
mod scenario_cmd;
mod security_cmd;
mod shape_arrange;
mod shape_format;
mod shape_link_cmd;
mod shape_put;
mod shape_text_cmd;
mod shape_xml;
mod shapes_cmd;
mod shapes_copy;
mod sheets_cmd;
mod slicer_cmd;
mod smartart_cmd;
mod solver_cmd;
mod sortfilter_cmd;
mod sparkline_cmd;
mod spell_cmd;
mod stats_cmd;
mod status_cmd;
mod structure_undo;
mod table_cmd;
mod theme_file;
mod validation_cmd;
mod view_cmd;
mod wb_slot;

pub use bo_formula::set_stop_check;
pub use cmd::{Clip, PasteMode, SheetCommand};

/// Hard limits of the grid (ECMA-376 Part 1, §18.3.1.73 `row/@r` ≤ 1 048 576; 16 384 columns).
pub const MAX_ROWS: u32 = 1_048_576;
/// Maximum number of columns (`XFD`).
pub const MAX_COLS: u32 = 16_384;

/// First and last anchor cell of an object over the cells, as it is drawn; `None` when there is
/// no such object.
pub(crate) fn drawing_cells(ws: &Worksheet, r: DrawingRef) -> Option<(CellRef, CellRef)> {
    // The size of an object without an end cell (§20.5.2.24 oneCellAnchor).
    let (from, to, rows, cols) = match r.kind {
        DrawingKind::ShapeGroup => (ws.shape_groups.get(r.index)).map(|g| (g.from, g.to, 10, 6)),
        DrawingKind::SmartArt => (ws.diagrams.get(r.index)).map(|d| (d.from, d.to, 10, 6)),
        DrawingKind::Chart => (ws.charts.get(r.index)).map(|c| (c.from, c.to, 15, 8)),
        DrawingKind::Slicer => (ws.slicers.get(r.index)).map(|s| (s.from, s.to, 10, 2)),
        DrawingKind::Timeline => (ws.timelines.get(r.index)).map(|t| (t.from, t.to, 7, 6)),
    }?;
    let end = CellRef::new(from.row.saturating_add(rows), from.col.saturating_add(cols));
    Some((from, to.unwrap_or(end)))
}

/// SmartArt fallbacks ([MS-ODRAWXML] `dsp:drawing`) of every sheet, drawn as
/// vector commands for the size of their anchor when the workbook is opened. The shape with key
/// `typing` is drawn without its text, hand drawing only with `ink`.
fn diagram_overlays(
    wb: &Workbook,
    typing: Option<&str>,
    ink: bool,
    fonts: &mut FontManager,
) -> BTreeMap<String, DrawingOverlay> {
    const EMU_PER_PT: f64 = 12_700.0;
    let mut out = BTreeMap::new();
    // What the shapes are drawn with: the workbook's theme colours and its image parts.
    let theme = shape_theme(wb);
    let image = |name: &str| smartart_cmd::image_bytes(wb, name).map(<[u8]>::to_vec);
    let assets = bo_pptx::diagram::DiagramAssets {
        theme: theme.as_ref(),
        image: Some(&image),
    };
    let mut images = BTreeMap::new();
    for ws in wb
        .sheets
        .iter()
        .filter(|ws| !ws.diagrams.is_empty() || !ws.shape_groups.is_empty())
    {
        let g = SheetGeometry::new(ws, &wb.styles, fonts);
        // Groups of shapes (a diagram converted to shapes, or read from the file).
        for sg in &ws.shape_groups {
            if sg.hidden || (!ink && bo_xlsx::ink::part_of(&sg.grp_sp).is_some()) {
                continue;
            }
            // A line may be flat: the drawing of it still needs a box.
            let b = bo_sheet::shapes::shape_box(sg, &g);
            let (w, h) = (b.w.max(0.01), b.h.max(0.01));
            #[allow(clippy::cast_possible_truncation)]
            let size = ((w * EMU_PER_PT) as i64, (h * EMU_PER_PT) as i64);
            let silent =
                (typing == Some(sg.key.as_str())).then(|| shape_text_cmd::silent(&sg.grp_sp));
            let element = silent.as_deref().unwrap_or(&sg.grp_sp);
            if let Some(commands) =
                bo_pptx::diagram::sheet_group_shapes(element, size).and_then(|s| {
                    bo_pptx::diagram::render_shapes(s, &assets, size, fonts, &mut BTreeMap::new())
                })
            {
                let commands = ink_cmd::blended(wb, &sg.grp_sp, commands);
                out.insert(sg.key.clone(), DrawingOverlay { w, h, commands });
            }
        }
        for d in &ws.diagrams {
            if out.contains_key(&d.part) {
                continue;
            }
            // A new or edited diagram (CORE-SMART-005) is drawn from its own parts.
            let Some(xml) = d.xml.as_ref().map(|x| x.drawing.as_slice()).or_else(|| {
                wb.opaque
                    .parts
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case(&d.part))
                    .map(|p| p.data.as_slice())
            }) else {
                continue;
            };
            let to = d.to.unwrap_or(CellRef::new(
                d.from.row.saturating_add(10),
                d.from.col.saturating_add(6),
            ));
            let w = g.col_x(to.col) - g.col_x(d.from.col);
            let h = g.row_y(to.row) - g.row_y(d.from.row);
            #[allow(clippy::cast_possible_truncation)]
            let (we, he) = ((w * EMU_PER_PT) as i64, (h * EMU_PER_PT) as i64);
            // Its pictures, and — for a data model laid out here — its layout definition and its
            // own quick style and colours.
            let src = smartart_cmd::sources(wb, d);
            let rels = src.as_ref().map(|s| {
                if d.part == d.data {
                    &s.pictures
                } else {
                    &s.drawing_pictures
                }
            });
            let resolve = |rid: &str| {
                rels?
                    .iter()
                    .find(|(id, _)| id == rid)
                    .map(|(_, name)| name.clone())
            };
            let defs = src.as_ref().map(smartart_cmd::Sources::defs);
            let cx = bo_pptx::diagram::DiagramContext {
                resolve: Some(&resolve),
                layout: src.as_ref().and_then(|s| s.layout),
                defs: defs.as_ref(),
            };
            if let Some(commands) = bo_pptx::diagram::render_drawing_with(
                xml,
                &d.part,
                &cx,
                &assets,
                (we, he),
                fonts,
                &mut images,
            ) {
                out.insert(d.part.clone(), DrawingOverlay { w, h, commands });
            }
        }
    }
    out
}

/// The theme the drawings of the sheets use: the whole theme part (§14.2.7), so shapes with
/// a style show its fonts and effects. A workbook without that part (a new one) has the default
/// theme, with its own colours if it has any: a style (§20.5.2.30) draws nothing without one.
fn shape_theme(wb: &Workbook) -> Option<bo_model::slide::Theme> {
    theme_file::parsed_theme(wb).or_else(|| {
        let own = wb.theme.as_ref().map(diagram_theme);
        let Ok(mut theme) = look_cmd::default_theme() else {
            return own;
        };
        if let Some(own) = own {
            theme.colors.colors = own.colors.colors;
        }
        Some(theme)
    })
}

/// The theme a diagram's scheme colours resolve against: the workbook's colour scheme
/// (ECMA-376 Part 1, §20.1.6.2 clrScheme: dk1, lt1, dk2, lt2, accent1–6, hlink, folHlink).
fn diagram_theme(colors: &bo_model::sheet::ThemeColors) -> bo_model::slide::Theme {
    const SLOTS: [&str; 12] = [
        "dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5",
        "accent6", "hlink", "folHlink",
    ];
    let mut theme = bo_model::slide::Theme::default();
    theme.colors.colors = SLOTS
        .iter()
        .zip(&colors.colors)
        .filter_map(|(slot, hex)| {
            let rgb = u32::from_str_radix(hex.trim_start_matches('#'), 16).ok()?;
            Some((
                (*slot).to_owned(),
                bo_model::slide::Color::srgb(rgb & 0x00FF_FFFF),
            ))
        })
        .collect();
    theme
}

/// Fingerprint of the SmartArt diagrams and shape groups of a workbook (anchors, parts and new /
/// edited drawings).
fn diagrams_key(wb: &Workbook) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    // The drawings take the theme's colours, fonts and effects.
    if wb
        .sheets
        .iter()
        .any(|ws| !ws.diagrams.is_empty() || !ws.shape_groups.is_empty())
    {
        theme_file::theme_bytes(wb).hash(&mut h);
    }
    for (i, ws) in wb.sheets.iter().enumerate() {
        for d in &ws.diagrams {
            (i, &d.part, d.from.row, d.from.col).hash(&mut h);
            d.to.map(|t| (t.row, t.col)).hash(&mut h);
            d.xml.as_ref().map(|x| (&x.drawing, &x.rels)).hash(&mut h);
        }
        for g in &ws.shape_groups {
            (i, &g.key, g.from.row, g.from.col, &g.grp_sp).hash(&mut h);
            g.to.map(|t| (t.row, t.col)).hash(&mut h);
            (g.from_off, g.to_off, g.ext, g.hidden).hash(&mut h);
        }
    }
    h.finish()
}

/// `key` of the drawings while the text of the shape `shape` is being typed.
fn typing_key(key: u64, shape: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (key, shape).hash(&mut h);
    h.finish()
}

/// Summary of an open workbook.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorkbookInfo {
    /// File name of the workbook.
    pub name: String,
    /// Every sheet, in tab order.
    pub sheets: Vec<SheetInfo>,
    /// The file is saved encrypted with a password ([MS-OFFCRYPTO]).
    pub encrypted: bool,
    /// The file carries a VBA project or macro sheets (kept, never run).
    pub macros: bool,
    /// Contents of the opened `.xls` / `.xlsb` that are not read, so saving leaves them out:
    /// `charts`, `pictures`, `validation`, …
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lost: Vec<&'static str>,
    /// `workbookProtection/@lockStructure` (ECMA-376 Part 1, §18.2.29).
    pub structure_locked: bool,
    /// Shared for several people the old way (§18.11.1.1 `headers`: a revision log).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
    /// Cells converted from TCVN3 / VNI fonts to Unicode on open (0 = none);
    /// the conversion is the first undo step.
    pub legacy_converted: usize,
    /// Package variant (`xlsx`, `xlsm`, `xltx`, `xltm`) the next `.xlsx` save produces
    /// — the opened file's unless `saveFormat` changed it (CORE-FMT-001). A legacy
    /// `.xls` with a VBA project saves as `xlsm`.
    pub variant: Option<String>,
    /// The VBA project of the opened `.xls` was signed: the signature cannot be carried
    /// into the new file type and is left out when saving.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub vba_signature_dropped: bool,
    /// Number of links to other workbooks (§18.14 externalLink).
    #[serde(skip_serializing_if = "is_zero")]
    pub links: usize,
    /// Number of defined names people see (§18.2.5 definedName).
    #[serde(skip_serializing_if = "is_zero")]
    pub names: usize,
    /// Number of cells with a comment thread, in every sheet.
    #[serde(skip_serializing_if = "is_zero")]
    pub threads: usize,
    /// There is an edit to undo.
    pub can_undo: bool,
    /// There is an undone edit to redo.
    pub can_redo: bool,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // the signature serde calls
fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Summary of one sheet (tab bar, navigation and frozen panes).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SheetInfo {
    /// Sheet (tab) name.
    pub name: String,
    /// Used range: last row / column with content (0-based), `None` when empty.
    pub last_row: Option<u32>,
    /// Last used column (0-based), `None` when empty.
    pub last_col: Option<u32>,
    /// Number of frozen rows at the top.
    pub frozen_rows: u32,
    /// Number of frozen columns at the left.
    pub frozen_cols: u32,
    /// The columns run right to left (§18.3.1.87 `sheetView/@rightToLeft`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rtl: bool,
    /// A chart sheet (§18.3.1.12) or another sheet without cells, shown as it is in the file.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_cells: bool,
    /// The sheet is hidden or very hidden.
    pub hidden: bool,
    /// Hidden row spans `[first, last]` (filtered or hidden rows), for navigation.
    pub hidden_rows: Vec<(u32, u32)>,
    /// Hidden column spans `[first, last]`, for navigation.
    pub hidden_cols: Vec<(u32, u32)>,
    /// AutoFilter range `[r0, c0, r1, c1]`.
    pub auto_filter: Option<[u32; 4]>,
    /// The AutoFilter or a table has a filter set (§18.3.2.7 filterColumn).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub filtered: bool,
    /// Merged ranges `[r0, c0, r1, c1]`.
    pub merges: Vec<[u32; 4]>,
    /// Number of charts on the sheet.
    pub charts: usize,
    /// Number of pictures, shapes and groups that are shown.
    #[serde(skip_serializing_if = "is_zero")]
    pub shapes: usize,
    /// Number of pivot tables on the sheet.
    pub pivots: usize,
    /// `sheetProtection/@sheet` (§18.3.1.85).
    pub protected: bool,
    /// `sheetPr/tabColor` as `RRGGBB` (§18.3.1.93).
    pub tab_color: Option<String>,
    /// The sheet has page breaks set by hand (§18.3.1.74 rowBreaks, §18.3.1.14 colBreaks).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub manual_breaks: bool,
    /// The row / column outline drawn in the outline bar, when the sheet has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<OutlineInfo>,
}

/// Groups of a sheet's outline (row / column `outlineLevel`, §18.3.1.73 / §18.3.1.13).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OutlineInfo {
    /// Deepest row level in use (`sheetFormatPr/@outlineLevelRow`, §18.3.1.81).
    pub row_levels: u8,
    /// Deepest column level in use.
    pub col_levels: u8,
    /// Row groups (outer levels first), with their summary row.
    pub rows: Vec<bo_sheet::outline::OutlineGroup>,
    /// Column groups.
    pub cols: Vec<bo_sheet::outline::OutlineGroup>,
}

/// Most groups listed per axis in [`OutlineInfo`].
const MAX_OUTLINE_GROUPS: usize = 20_000;

fn outline_info(ws: &Worksheet) -> Option<OutlineInfo> {
    use bo_sheet::outline::outline_groups;
    let rows = outline_groups(ws, true, cmd::summary_after(ws, true), MAX_OUTLINE_GROUPS);
    let cols = outline_groups(ws, false, cmd::summary_after(ws, false), MAX_OUTLINE_GROUPS);
    if rows.is_empty() && cols.is_empty() {
        return None;
    }
    let deepest =
        |g: &[bo_sheet::outline::OutlineGroup]| g.iter().map(|g| g.level).max().unwrap_or(0);
    Some(OutlineInfo {
        row_levels: deepest(&rows),
        col_levels: deepest(&cols),
        rows,
        cols,
    })
}

/// Where a screen point falls (viewport-relative, points).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HitInfo {
    /// A grid cell.
    Cell {
        /// 0-based row.
        row: u32,
        /// 0-based column.
        col: u32,
    },
    /// A column header.
    ColumnHeader {
        /// 0-based column.
        col: u32,
    },
    /// A row header.
    RowHeader {
        /// 0-based row.
        row: u32,
    },
    /// Near the right edge of column `col` in the header (resize / autofit).
    ColumnEdge {
        /// 0-based column.
        col: u32,
    },
    /// Near the bottom edge of row `row` in the header.
    RowEdge {
        /// 0-based row.
        row: u32,
    },
    /// The AutoFilter button of column `col`.
    FilterButton {
        /// 0-based row of the AutoFilter header cell.
        row: u32,
        /// 0-based column.
        col: u32,
    },
    /// A chart placed on the sheet, and the cell under the point.
    Chart {
        /// 0-based index of the chart in the sheet.
        index: usize,
        /// 0-based row of the cell under the point.
        row: u32,
        /// 0-based column of the cell under the point.
        col: u32,
    },
    /// A SmartArt diagram on the sheet (CORE-SMART-005), and the cell under the point.
    SmartArt {
        /// 0-based index of the diagram in the sheet.
        index: usize,
        /// 0-based row of the cell under the point.
        row: u32,
        /// 0-based column of the cell under the point.
        col: u32,
    },
    /// A picture, shape or group of shapes on the sheet, and the cell under the point.
    Shape {
        /// 0-based index in the sheet's list of shapes.
        index: usize,
        /// 0-based row of the cell under the point.
        row: u32,
        /// 0-based column of the cell under the point.
        col: u32,
    },
    /// The top-left corner (select all).
    Corner,
    /// Outside the grid.
    None,
}

/// Screen rectangle (points) of a cell or range in the current viewport.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct ScreenRect {
    /// Left edge in points.
    pub x: f64,
    /// Top edge in points.
    pub y: f64,
    /// Width in points.
    pub w: f64,
    /// Height in points.
    pub h: f64,
}

/// What the formula bar / in-cell editor shows for a cell.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CellDetails {
    /// A1-style address (`B7`).
    pub address: String,
    /// Editable input: `=FORMULA`, a plain number, or text.
    pub input: String,
    /// Formatted display text.
    pub display: String,
    /// The range of the legacy array formula the cell belongs to (`A1:B3`): `input` then
    /// shows its formula in braces, `{=…}`, and only the whole range can be changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub array: Option<String>,
}

/// Refusal of an edit that would change some cells of a legacy array formula but not
/// all of them.
pub const ARRAY_PART: &str = "part of an array";

/// Refusal of an edit that would write into the covered cells of a merged range, or cut
/// through one.
pub const MERGED_PART: &str = "part of a merged cell";

/// Refusal of a fill or a sort over merged ranges that are not all alike.
pub const MERGED_SIZE: &str = "merged cells of different sizes";

/// The legacy array formula (anchor, range) covering `(row, col)` of `ws`, if any
/// (ECMA-376 Part 1, §18.17.2.4; a dynamic array's spill range is not one).
pub fn legacy_array_at(ws: &Worksheet, row: u32, col: u32) -> Option<((u32, u32), CellRange)> {
    let here = CellRef { row, col };
    ws.cells.iter().find_map(|(&k, c)| {
        let r = bo_sheet::formula::legacy_array_range(c.formula.as_ref()?)?;
        r.contains(here).then_some((k, r))
    })
}

/// Refuses an edit of `cells` that changes part of a legacy array formula ([`ARRAY_PART`]):
/// every array range an edited cell falls in must be edited whole.
/// `arrays`: the sheet's legacy array formulas (`WbSlot::arrays_of`; scanning every cell
/// here cost ~15 ms per Enter on a million-cell sheet).
pub(crate) fn check_array_parts(
    arrays: &[((u32, u32), CellRange)],
    cells: impl IntoIterator<Item = (u32, u32)>,
) -> Result<()> {
    let arrays: Vec<CellRange> = arrays
        .iter()
        .map(|(_, r)| *r)
        .filter(|r| r.first != r.last)
        .collect();
    if arrays.is_empty() {
        return Ok(());
    }
    let edited: std::collections::HashSet<(u32, u32)> = cells.into_iter().collect();
    for a in arrays {
        // Counted from the edited cells: an array may fill whole columns.
        let inside = edited
            .iter()
            .filter(|&&(row, col)| a.contains(CellRef { row, col }))
            .count() as u64;
        if inside > 0 && inside < u64::from(a.rows()) * u64::from(a.cols()) {
            return Err(EngineError::Sheet(ARRAY_PART.into()));
        }
    }
    Ok(())
}

/// Last used column of `ws`. Rows holding many cells are skipped through: the last cell of
/// a row is found with one ordered look-up and the next row with another, instead of
/// visiting every cell (a 1 000 000-cell sheet of 100 columns: 15 → ~2 ms per edit).
pub(crate) fn widest_column(ws: &Worksheet) -> u32 {
    let n = ws.cells.len();
    let rows = ws
        .cells
        .last_key_value()
        .map_or(0, |(k, _)| k.0 as usize + 1);
    if n < 4096 || n < rows.saturating_mul(8) {
        return ws.cells.keys().map(|k| k.1).max().unwrap_or(0);
    }
    let mut best = 0;
    let mut next = ws.cells.first_key_value().map(|(k, _)| k.0);
    while let Some(r) = next {
        if let Some((k, _)) = ws.cells.range((r, 0)..=(r, u32::MAX)).next_back() {
            best = best.max(k.1);
        }
        next = r
            .checked_add(1)
            .and_then(|r1| ws.cells.range((r1, 0)..).next().map(|(k, _)| k.0));
    }
    best
}

/// Viewport request from the UI.
#[derive(Debug, Clone, Copy)]
pub struct ViewRequest {
    /// 0-based sheet index.
    pub sheet: usize,
    /// Horizontal scroll offset of the grid, in points.
    pub scroll_x: f64,
    /// Vertical scroll offset of the grid, in points.
    pub scroll_y: f64,
    /// Viewport width in points.
    pub width: f64,
    /// Viewport height in points.
    pub height: f64,
}

impl ViewRequest {
    fn viewport(&self) -> Viewport {
        let mut vp = Viewport::new(self.width, self.height);
        vp.scroll_x = self.scroll_x.max(0.0);
        vp.scroll_y = self.scroll_y.max(0.0);
        vp
    }
}

enum UndoEntry {
    /// Previous content of individual cells.
    Cells {
        sheet: usize,
        cells: Vec<(u32, u32, Option<Cell>)>,
    },
    /// Previous column settings of a sheet (a column widened for a typed number).
    Cols {
        sheet: usize,
        cols: Vec<bo_model::sheet::ColInfo>,
    },
    /// Whole workbook before a structural change (insert/delete rows…).
    Workbook(Box<Workbook>),
    /// A sort, AutoFilter or pivot step without a copy of the cells (SHEET-PERF-002).
    Light(Box<light_undo::Light>),
    /// Inserted / deleted rows or columns: only what was removed or rewritten.
    Structure(Box<structure_undo::Structure>),
    /// Several entries undone as one step, in the order they were recorded
    /// (a BlueScript run, CORE-SCRIPT-001).
    Group(Vec<UndoEntry>),
}

/// The sheet engine.
pub struct SheetEngine {
    pub(crate) fonts: FontManager,
    pub(crate) name: String,
    /// Screen scale of the geometry ([`SheetEngine::set_display_scale`]).
    display_ppp: Option<f64>,
    /// Device pixels a point at 100 % zoom of the screen of the web editor
    /// ([`SheetEngine::set_screen_scale`]).
    screen_ppp: Option<f64>,
    /// Screen scale without the view's zoom, for printing ([`SheetEngine::set_print_scale`]),
    /// and the geometry laid out at it.
    print_ppp: Option<f64>,
    print_geometry: Vec<Option<SheetGeometry>>,
    /// `geometry` is that of pages at the moment ([`SheetEngine::printing`]).
    paper: bool,
    /// Calculate every formula when a file is opened ([`SheetEngine::set_recalc_on_open`]).
    recalc_on_open: bool,
    wb: Option<wb_slot::WbSlot>,
    geometry: Vec<Option<SheetGeometry>>,
    row_fits: bo_sheet::geometry::RowFits,
    locale: Locale,
    /// The generated names of `locale` were chosen by [`Self::set_ui_language`].
    ui_language: bool,
    /// Paper of sheets whose page setup names none (§18.3.1.63 `paperSize` absent): the
    /// system's default paper ([`SheetEngine::set_default_paper`]); A4 when unset.
    default_paper: Option<u32>,
    /// Without it the paper of the region is taken, once the engine follows the region.
    region_paper: bool,
    undo: Vec<UndoEntry>,
    redo: Vec<UndoEntry>,
    /// Persistent formula engine: edits recalculate only their dependents.
    live: LiveCalc,
    adjuster: BoFormula,
    /// Internal clipboard (cell records) for paste / paste special.
    clip: Option<Clip>,
    /// Password the next `.xlsx` saves are encrypted with ([MS-OFFCRYPTO]).
    save_password: Option<String>,
    /// Live collaboration binding (`bo-collab`).
    collab: Option<collab::SheetCollab>,
    /// The open file has macros (warning bar; preserved, never executed).
    macros: bool,
    /// What the open file has and is not read.
    lost: Vec<&'static str>,
    /// VBA project of the open file, read for display only (CORE-VBA-002).
    vba: Option<Box<crate::vba_view::VbaProjectOut>>,
    /// Package variant of the open file (what the writer reproduces, CORE-FMT-001).
    file_variant: Option<crate::variant::Variant>,
    /// Variant the next saves produce when it differs (`saveFormat`).
    save_variant: Option<crate::variant::Variant>,
    /// VBA project of the opened `.xls` rebuilt as a `vbaProject.bin` (saved into
    /// macro-enabled variants).
    legacy_vba: Option<bo_binary::vba::LegacyProject>,
    /// Cells the last legacy-font conversion changed.
    legacy_converted: usize,
    /// SmartArt drawing fallbacks of the open workbook, drawn on load and when a diagram changes.
    drawings: Arc<BTreeMap<String, DrawingOverlay>>,
    /// Fingerprint of the diagrams `drawings` were drawn for.
    drawings_key: u64,
    /// Key of the shape whose text is being typed over it: drawn without its text.
    typing: Option<String>,
    /// Review › Hide Ink: ink is not drawn. Not saved.
    ink_hidden: bool,
    /// Package parts the document inspector drops on the next save.
    scrub: crate::inspect::package::Scrub,
    /// Core / extended document properties as read and edited (CORE-UI-002).
    pub(crate) props: crate::props::PropsState,
    /// Final mark, labels and read-only state (CORE-SEC-001).
    pub(crate) sec: crate::security::FileSecurity,
    /// The open file when it is signed.
    signed: Option<crate::signed_file::SignedFile>,
    /// Protected ranges unlocked with their password: (sheet name, range name).
    pub(crate) open_ranges: Vec<(String, String)>,
    /// Names of the current user (password-to-modify user name).
    pub(crate) identity: Vec<String>,
    /// Automatic table behaviour after typing (SHEET-TABLE-001).
    table_auto: table_cmd::TableAuto,
    /// Spelling and grammar checking of text cells (CORE-SPELL-006).
    pub(crate) spell: crate::spell::SpellState,
    /// `IMAGE` pictures fetched by the host (SHEET-CELL-001).
    web_images: cell_media_cmd::WebImages,
    /// Sheets of the last print preview (CORE-PRINT-001).
    print_cache: crate::print::PreviewCache,
    /// PDF/A part, tagged PDF and bookmarks of `export_pdf` (CORE-FMT-002).
    pub(crate) pdf_export: bo_pdf::ExportChoices,
    /// Bytes of Get & Transform sources provided by the host (SHEET-PQ-001).
    query_sources: query_cmd::QuerySources,
    /// The cells as the grid shows them while a gallery is pointed at.
    preview: Option<preview_cmd::Preview>,
}

impl Default for SheetEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// `calcPr/@fullCalcOnLoad` (ECMA-376 Part 1, §18.2.2) of the workbook part.
fn full_calc_on_load(wb: &Workbook) -> bool {
    wb.unknown.iter().any(|x| {
        x.xml.contains("calcPr")
            && (x.xml.contains("fullCalcOnLoad=\"1\"") || x.xml.contains("fullCalcOnLoad=\"true\""))
    })
}

fn parse_number(s: &str, locale: &Locale) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let (t, scale) = match t.strip_suffix('%') {
        Some(p) => (p.trim_end(), 0.01),
        None => (t, 1.0),
    };
    // Locale form first: "1.234,5" (vi-VN) / "1,234.5" (en-US).
    let dec = locale.decimal;
    let group = locale.thousands;
    let normalized: String = t
        .chars()
        .filter(|&c| c != group)
        .map(|c| if c == dec { '.' } else { c })
        .collect();
    let valid = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))
    };
    let v = if valid(&normalized) {
        normalized.parse::<f64>().ok()
    } else {
        None
    }
    .or_else(|| t.parse::<f64>().ok().filter(|_| valid(t)))?;
    v.is_finite().then_some(v * scale)
}

/// Most cells of the used range (rows × columns up to the last used cell) saved as
/// CSV.
const MAX_CSV_CELLS: u64 = 64_000_000;

/// CSV text as the region writes it: its list separator between the fields, its decimal sign.
fn csv_options(locale: &Locale) -> bo_xlsx::CsvOptions {
    let base = if locale.decimal == ',' {
        bo_xlsx::CsvOptions::vi_vn()
    } else {
        bo_xlsx::CsvOptions::default()
    };
    bo_xlsx::CsvOptions {
        delimiter: locale.list,
        decimal: locale.decimal,
        ..base
    }
}

/// A workbook read from file bytes of any spreadsheet format BlueSheet opens (.csv, .xls,
/// .xlsb, .ods, .xlsx/.xlsm, .slk, .dif, .prn, .dbf); `name` gives the extension where
/// the bytes do not.
pub(crate) fn read_workbook_bytes(bytes: &[u8], name: &str, locale: &Locale) -> Result<Workbook> {
    read_workbook_and_losses(bytes, name, locale).map(|r| r.0)
}

/// The `.xls` workbook in `bytes`, such as that of a chart in a `.ppt`.
pub(crate) fn legacy_workbook(bytes: &[u8]) -> Option<Workbook> {
    bo_binary::read_xls(bytes).ok().map(legacy::from_legacy)
}

/// The workbook, and what the file has that is not read ([`bo_binary::Lost`]).
fn read_workbook_and_losses(
    bytes: &[u8],
    name: &str,
    locale: &Locale,
) -> Result<(Workbook, Vec<&'static str>)> {
    let lower = name.to_ascii_lowercase();
    let mut lost = Vec::new();
    let mut binary = |wb: bo_binary::Workbook| {
        lost = wb.lost.iter().map(|l| l.key()).collect();
        legacy::from_legacy(wb)
    };
    let mut wb = if lower.ends_with(".csv") {
        let opts = csv_options(locale);
        let ws = bo_xlsx::read_csv(bytes, &opts).map_err(|e| EngineError::Sheet(e.to_string()))?;
        let mut wb = Workbook::new();
        wb.sheets = vec![ws];
        wb
    } else if matches!(bo_binary::detect(bytes), Some(bo_binary::LegacyKind::Xls)) {
        binary(bo_binary::read_xls(bytes).map_err(|e| EngineError::Sheet(e.to_string()))?)
    } else if bo_odf::detect_mimetype(bytes).as_deref() == Some(bo_odf::MIME_ODS) {
        from_ods(&bo_odf::read_ods(bytes).map_err(|e| EngineError::Sheet(e.to_string()))?)
    } else if lower.ends_with(".xlsb") {
        binary(bo_binary::read_xlsb(bytes).map_err(|e| EngineError::Sheet(e.to_string()))?)
    } else if bytes.starts_with(b"PK\x03\x04") {
        bo_xlsx::read_xlsx(bytes).map_err(|e| EngineError::Sheet(e.to_string()))?
    } else if let Some(kind) = bo_tabular::detect(bytes, name) {
        // SYLK, DIF, formatted text and dBASE tables (CORE-FMT-004).
        bo_tabular::read(bytes, kind, locale.decimal)
            .map_err(|e| EngineError::Sheet(e.to_string()))?
    } else {
        // XML Spreadsheet 2003, HTML tables, MHTML (CORE-FMT-003).
        use crate::web_formats::WebKind;
        match crate::web_formats::detect(bytes, name) {
            Some(WebKind::XmlSpreadsheet) => bo_xlsx::read_xml_spreadsheet(bytes)
                .map_err(|e| EngineError::Sheet(e.to_string()))?,
            Some(WebKind::Html) => bo_html::read_workbook_html(bytes),
            Some(WebKind::Mht) => {
                let archive = bo_html::mht::parse(bytes);
                let root = archive
                    .root
                    .and_then(|i| archive.parts.get(i))
                    .ok_or_else(|| EngineError::Sheet("the MHTML file has no HTML page".into()))?;
                bo_html::sheet::read_workbook_html_str(&bo_encoding::web::decode_html(
                    &root.data,
                    root.charset.as_deref(),
                ))
            }
            Some(WebKind::FlatOpc) => {
                let zip = crate::web_formats::flat_package(bytes)?
                    .ok_or_else(|| EngineError::Unsupported(name.to_owned()))?;
                bo_xlsx::read_xlsx(&zip).map_err(|e| EngineError::Sheet(e.to_string()))?
            }
            None => return Err(EngineError::Unsupported(name.to_owned())),
        }
    };
    if lost.is_empty() {
        lost = recovery::take(&mut wb);
    }
    Ok((wb, lost))
}

/// OpenDocument spreadsheet (ODF 1.3 Part 3 §9, via `bo-odf`) → sheet model.
/// Values are kept; `of:` formulas are kept as cached values only (the
/// OpenFormula → A1 translation is not implemented yet).
fn from_ods(src: &bo_odf::SpreadsheetDoc) -> Workbook {
    use bo_odf::CellValue as O;
    let mut wb = Workbook::new();
    wb.sheets.clear();
    // Automatic cell styles (ODF 1.3 §16.2) → cell formats (§18.8.45 xf).
    let mut xfs: std::collections::HashMap<&str, u32> = std::collections::HashMap::new();
    for cs in &src.styles {
        let patch = bo_sheet::style::StylePatch {
            bold: cs.bold.then_some(true),
            italic: cs.italic.then_some(true),
            underline: cs.underline.then(|| "single".to_owned()),
            font_name: cs.font.clone(),
            font_size: cs.size,
            font_color: cs.color.clone(),
            fill_color: cs.background.clone(),
            h_align: cs.align.as_deref().map(|a| {
                match a {
                    "center" => "center",
                    "end" | "right" => "right",
                    "justify" => "justify",
                    _ => "left",
                }
                .to_owned()
            }),
            wrap: cs.wrap.then_some(true),
            strike: cs.strike.then_some(true),
            rotation: if cs.stacked {
                Some(255)
            } else {
                cs.rotation.map(|a| match a {
                    1..=90 => a,
                    270..=359 => 90 + (360 - a),
                    91..=180 => 90,
                    _ => 180,
                })
            },
            indent: cs
                .indent
                .map(|pt| (pt / 10.0).round().clamp(1.0, 250.0) as u32),
            shrink: cs.shrink.then_some(true),
            locked: cs.unlocked.then_some(false),
            formula_hidden: cs.formula_hidden.then_some(true),
            num_fmt: cs.data_style.as_deref().and_then(|d| {
                src.number_styles
                    .iter()
                    .find(|n| n.name == d)
                    .map(|n| n.code.clone())
            }),
            v_align: cs.v_align.as_deref().map(|v| {
                match v {
                    "top" => "top",
                    "middle" => "center",
                    _ => "bottom",
                }
                .to_owned()
            }),
            ..bo_sheet::style::StylePatch::default()
        };
        let mut xf = bo_sheet::style::patched_xf(&mut wb.styles, 0, &patch);
        if cs.borders.iter().chain(&cs.diagonals).any(Option::is_some) {
            let edge = |i: usize| {
                cs.borders[i]
                    .as_deref()
                    .map(edge_from_ods)
                    .unwrap_or_default()
            };
            let [up, down] = &cs.diagonals;
            let border = bo_model::sheet::Border {
                top: edge(0),
                right: edge(1),
                bottom: edge(2),
                left: edge(3),
                diagonal: up
                    .as_deref()
                    .or(down.as_deref())
                    .map(edge_from_ods)
                    .unwrap_or_default(),
                diagonal_up: up.is_some(),
                diagonal_down: down.is_some(),
                ..bo_model::sheet::Border::default()
            };
            let mut x = wb.styles.xf(xf).cloned().unwrap_or_default();
            x.border_id = wb.styles.add_border(border);
            x.apply_border = Some(true);
            xf = wb.styles.add_xf(x);
        }
        if let Some(f) = &cs.fill {
            let mut x = wb.styles.xf(xf).cloned().unwrap_or_default();
            x.fill_id = wb.styles.add_fill(ods_extra::fill_from_ods(f));
            x.apply_fill = Some(true);
            xf = wb.styles.add_xf(x);
        }
        xfs.insert(cs.name.as_str(), xf);
    }
    let mut picture_no = 0_usize;
    for (i, os) in src.sheets.iter().enumerate() {
        let mut ws = Worksheet::new(&os.name);
        ws.sheet_id = u32::try_from(i + 1).unwrap_or(u32::MAX);
        for c in &os.cells {
            let value = match &c.value {
                O::Float(v) | O::Percentage(v) | O::Currency { value: v, .. } => {
                    CellValue::Number(*v)
                }
                O::Date(t) => ods_date_serial(t, wb.date1904)
                    .map_or_else(|| CellValue::Text(t.clone()), CellValue::Number),
                O::Time(t) => ods_duration_days(t)
                    .map_or_else(|| CellValue::Text(t.clone()), CellValue::Number),
                O::String(t) => CellValue::Text(t.clone()),
                O::Boolean(b) => CellValue::Bool(*b),
            };
            let mut cell = Cell::new(value);
            // §19.643 table:formula in OpenFormula (ODF 1.3 Part 4) → A1.
            cell.formula = c
                .formula
                .as_deref()
                .and_then(bo_odf::from_openformula)
                .map(|text| Formula {
                    text,
                    // An array formula names the cells it fills.
                    kind: c
                        .matrix
                        .map_or(FormulaKind::Normal, |m| FormulaKind::Array {
                            range: CellRange::new(
                                CellRef::new(c.row, c.col),
                                CellRef::new(
                                    c.row.saturating_add(m.rows.saturating_sub(1)),
                                    c.col.saturating_add(m.cols.saturating_sub(1)),
                                ),
                            )
                            .to_string()
                            .into(),
                        }),
                    dynamic: c.matrix.is_some_and(|m| m.spills),
                    ..Formula::default()
                });
            // ODF has no error type: a formula with an error is a string that shows it.
            if let (Some(_), O::String(t)) = (&cell.formula, &c.value) {
                let e = bo_model::sheet::CellError::parse(t);
                if !matches!(e, bo_model::sheet::CellError::Other(_)) {
                    cell.value = CellValue::Error(e);
                }
            }
            if let Some(&xf) = c.style.as_deref().and_then(|n| xfs.get(n)) {
                cell.style = xf;
            }
            if !c.spans.is_empty() && matches!(c.value, O::String(_)) {
                cell.value = CellValue::RichText(runs_from_ods(src, &wb, cell.style, &c.spans));
            }
            if let Some(href) = &c.link {
                ws.hyperlinks.push(bo_model::sheet::Hyperlink {
                    tooltip: c.link_title.clone(),
                    ..link_from_ods(c.row, c.col, href)
                });
            }
            ws.cells.insert((c.row, c.col), cell);
        }
        ods_axes_to_sheet(os, &mut ws);
        pictures_from_ods(src, os, &wb, &mut ws, &mut picture_no);
        charts_from_ods(os, &wb, &mut ws);
        shapes_from_ods(os, &wb, &mut ws, &mut picture_no);
        notes_cmd::from_ods(os, &wb, &mut ws);
        ods_extra::threads_from_ods(os, &mut wb, &mut ws);
        ws.sparkline_groups = ods_extra::sparklines_from_ods(os);
        validations_from_ods(src, os, &mut ws);
        if let Some(p) = &os.page {
            page_from_ods(p, &mut ws);
        }
        // §18.3.1.74 rowBreaks / §18.3.1.14 colBreaks count the row or column before the break.
        let ends = |list: &[u32]| list.iter().filter_map(|n| n.checked_sub(1)).collect();
        ws.page_setup.row_breaks = ends(&os.row_breaks);
        ws.page_setup.col_breaks = ends(&os.col_breaks);
        ws.print_area = os
            .print_ranges
            .as_deref()
            .map(|p| bo_odf::odf_to_a1_ranges(p, &os.name))
            .filter(|p| !p.is_empty());
        let quoted = format!("'{}'", os.name.replace('\'', "''"));
        ws.print_titles = print::titles_text(&quoted, os.title_rows, os.title_cols);
        wb.sheets.push(ws);
    }
    chart_caches(&mut wb, true);
    pivots_from_ods(src, &mut wb);
    // Named ranges with a header row → tables; the rest with filter buttons → the AutoFilter
    // of their sheet (one per sheet).
    let mut tabled = std::collections::HashSet::new();
    let mut budget = (1_000_usize, 100_000_u32);
    for (i, r) in src.database_ranges.iter().enumerate() {
        if table_from_ods(&mut wb, r, &src.names, &mut budget) {
            tabled.insert(i);
        }
    }
    for (_, r) in src
        .database_ranges
        .iter()
        .enumerate()
        .filter(|(i, r)| r.filter_buttons && !tabled.contains(i))
    {
        let Some((Some(sheet), range)) = bo_odf::odf_ranges(&r.target).into_iter().next() else {
            continue;
        };
        let Some(range) = bo_model::sheet::CellRange::parse(&range) else {
            continue;
        };
        if let Some(ws) = wb.sheets.iter_mut().find(|w| w.name == sheet) {
            if ws.auto_filter.is_none() {
                let sort_state =
                    (!r.sort.is_empty() && range.last.row > range.first.row).then(|| {
                        use bo_model::sheet::{CellRange, CellRef, SortCondition, SortState};
                        let body = |c: u32| {
                            CellRange::new(
                                CellRef::new(range.first.row + 1, c),
                                CellRef::new(range.last.row, c),
                            )
                        };
                        SortState {
                            range: CellRange::new(
                                CellRef::new(range.first.row + 1, range.first.col),
                                range.last,
                            ),
                            case_sensitive: r.sort_case_sensitive,
                            conditions: r
                                .sort
                                .iter()
                                .filter_map(|&(f, descending)| {
                                    let c = range.first.col.checked_add(f)?;
                                    (c <= range.last.col).then(|| SortCondition {
                                        descending,
                                        range: body(c),
                                        ..SortCondition::default()
                                    })
                                })
                                .collect(),
                            ..SortState::default()
                        }
                    });
                ws.auto_filter = Some(bo_model::sheet::AutoFilter {
                    range,
                    columns: filter_from_ods(&r.filter),
                    sort_state,
                    ..Default::default()
                });
            }
        }
    }
    if let Some(p) = &src.structure_protection {
        let mut a = protection_from_ods(p, "workbookPassword", "workbook");
        a.push(("lockStructure".into(), "1".into()));
        wb.unknown.push(bo_model::sheet::RawXml {
            after: "workbookProtection".into(),
            xml: protect::to_xml("workbookProtection", &a),
        });
    }
    for (os, ws) in src.sheets.iter().zip(wb.sheets.iter_mut()) {
        if let Some(p) = &os.protection {
            let mut a = protection_from_ods(p, "password", "");
            for (k, v) in [("sheet", "1"), ("objects", "1"), ("scenarios", "1")] {
                a.push((k.into(), v.into()));
            }
            ws.unknown.push(bo_model::sheet::RawXml {
                after: "sheetProtection".into(),
                xml: protect::to_xml("sheetProtection", &a),
            });
        }
        cf_from_ods(src, os, ws, &mut wb.styles.dxfs);
    }
    wb.defined_names = src
        .names
        .iter()
        .filter_map(|n| {
            Some(bo_model::sheet::DefinedName {
                name: n.name.clone(),
                formula: bo_odf::from_openformula(&n.expression)?,
                local_sheet: n
                    .sheet
                    .filter(|&i| i < src.sheets.len())
                    .and_then(|i| u32::try_from(i).ok()),
                hidden: false,
                attrs: Vec::new(),
            })
        })
        .collect();
    if wb.sheets.is_empty() {
        wb.sheets.push(Worksheet::new("Sheet1"));
    }
    bo_xlsx::implicit::mark(&mut wb);
    wb
}

/// A number cell's ODF value type by its format (ODF 1.3 §19.385 `office:value-type`): dates
/// as `office:date-value`, times as `office:time-value` (a duration), percentages as
/// `percentage`, other numbers as `float`.
fn ods_number(wb: &Workbook, xf: u32, n: f64, locale: &Locale) -> bo_odf::CellValue {
    use bo_odf::CellValue as O;
    let id = wb.styles.xf(xf).map_or(0, |x| x.num_fmt_id);
    if id == 0 {
        return O::Float(n);
    }
    let code = bo_sheet::numfmt::format_code(&wb.styles, id, locale);
    let fmt = bo_sheet::numfmt::NumberFormat::parse(&code);
    if fmt.is_date() {
        let lower = code.to_ascii_lowercase();
        let time_only = !lower.contains('y') && !lower.contains('d');
        if time_only && n >= 0.0 && n.is_finite() {
            // xsd:duration of the serial's whole seconds.
            let secs = (n * 86_400.0).round() as u64;
            return O::Time(format!(
                "PT{}H{:02}M{:02}S",
                secs / 3600,
                secs / 60 % 60,
                secs % 60
            ));
        }
        if let Some(d) = bo_sheet::numfmt::serial_to_datetime(n, wb.date1904, 0) {
            return O::Date(if d.hour + d.minute + d.second == 0 {
                format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
            } else {
                format!(
                    "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
                    d.year, d.month, d.day, d.hour, d.minute, d.second
                )
            });
        }
    } else if code.contains('%') {
        return O::Percentage(n);
    }
    O::Float(n)
}

/// `office:date-value` (xsd:date or xsd:dateTime) → a serial date.
fn ods_date_serial(t: &str, date1904: bool) -> Option<f64> {
    let (date, time) = t.split_once('T').unwrap_or((t, ""));
    let mut ymd = date.splitn(3, '-');
    let y: i32 = ymd.next()?.parse().ok()?;
    let m: u32 = ymd.next()?.parse().ok()?;
    let d: u32 = ymd.next()?.get(..2)?.parse().ok()?;
    let mut hms = time.split(':');
    let h: u32 = hms.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let mi: u32 = hms.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let sec: f64 = hms
        .next()
        .map(|v| v.trim_end_matches(|c: char| c == 'Z' || c.is_ascii_alphabetic()))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || mi > 59 {
        return None;
    }
    bo_sheet::numfmt::datetime_to_serial(y, m, d, h, mi, sec, date1904)
}

/// `office:time-value` (xsd:duration, e.g. `PT13H45M00S` or `P1DT2H`) → days.
fn ods_duration_days(t: &str) -> Option<f64> {
    let (neg, t) = t.strip_prefix('-').map_or((false, t), |r| (true, r));
    let t = t.strip_prefix('P')?;
    let (days, time) = t.split_once('T').unwrap_or((t, ""));
    let mut total = 0.0;
    if !days.is_empty() {
        total += days.strip_suffix('D')?.parse::<f64>().ok()? * 86_400.0;
    }
    let mut num = String::new();
    for c in time.chars() {
        let k = match c {
            'H' => 3600.0,
            'M' => 60.0,
            'S' => 1.0,
            _ => {
                num.push(c);
                continue;
            }
        };
        total += num.parse::<f64>().ok()? * k;
        num.clear();
    }
    if !num.is_empty() || !total.is_finite() {
        return None;
    }
    Some(if neg { -total } else { total } / 86_400.0)
}

/// Edges (top, right, bottom, left) and diagonals (up, down) of cell format `xf` as ODF 1.3
/// §20.176 `fo:border-*` values: width, line style and colour.
type OdsBorders = ([Option<String>; 4], [Option<String>; 2]);

fn ods_borders(wb: &Workbook, xf: u32) -> OdsBorders {
    let Some(b) = wb
        .styles
        .xf(xf)
        .and_then(|x| wb.styles.borders.get(x.border_id as usize))
    else {
        return Default::default();
    };
    let edge = |e: &bo_model::sheet::BorderEdge| {
        // §18.18.3 ST_BorderStyle → width and CSS line style.
        let (w, line) = match e.style.as_deref()? {
            "hair" => ("0.25pt", "solid"),
            "thin" => ("0.75pt", "solid"),
            "medium" => ("1.75pt", "solid"),
            "thick" => ("2.5pt", "solid"),
            "double" => ("2.25pt", "double"),
            "dotted" => ("0.75pt", "dotted"),
            "dashed" | "dashDot" | "dashDotDot" => ("0.75pt", "dashed"),
            "mediumDashed" | "mediumDashDot" | "mediumDashDotDot" | "slantDashDot" => {
                ("1.75pt", "dashed")
            }
            _ => return None,
        };
        let color = e
            .color
            .as_ref()
            .and_then(|c| bo_sheet::color::resolve_color(c, wb.theme.as_ref()))
            .map_or_else(
                || "000000".to_owned(),
                |x| bo_sheet::color::hex((x.0, x.1, x.2)),
            );
        Some(format!("{w} {line} #{color}"))
    };
    // §18.8.4 border@diagonalUp / @diagonalDown share the one diagonal edge.
    let diagonal = |on: bool| if on { edge(&b.diagonal) } else { None };
    (
        [edge(&b.top), edge(&b.right), edge(&b.bottom), edge(&b.left)],
        [diagonal(b.diagonal_up), diagonal(b.diagonal_down)],
    )
}

/// An ODF length (§18.3.18: `pt`, `cm`, `mm`, `in`, `pc`, `px`) in points.
fn length_pt(t: &str) -> Option<f64> {
    let at = t.find(|c: char| c.is_ascii_alphabetic())?;
    let n: f64 = t[..at].parse().ok()?;
    let k = match &t[at..] {
        "pt" => 1.0,
        "cm" => 72.0 / 2.54,
        "mm" => 72.0 / 25.4,
        "in" => 72.0,
        "pc" => 12.0,
        "px" => 0.75,
        _ => return None,
    };
    Some(n * k).filter(|v| v.is_finite())
}

/// An ODF `fo:border-*` value (`0.75pt solid #000000`, tokens in any order) → an edge.
fn edge_from_ods(v: &str) -> bo_model::sheet::BorderEdge {
    let mut width = 0.75;
    let mut line = "solid";
    let mut color = None;
    for t in v.split_whitespace() {
        if let Some(h) = t.strip_prefix('#') {
            if h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()) {
                color = Some(h.to_ascii_uppercase());
            }
        } else if let Some(pt) = length_pt(t) {
            width = pt;
        } else {
            line = t;
        }
    }
    let style = match line {
        "none" | "hidden" => return bo_model::sheet::BorderEdge::default(),
        "double" => "double",
        "dotted" => "dotted",
        "dashed" if width > 1.25 => "mediumDashed",
        "dashed" => "dashed",
        _ if width < 0.5 => "hair",
        _ if width < 1.25 => "thin",
        _ if width < 2.25 => "medium",
        _ => "thick",
    };
    bo_model::sheet::BorderEdge {
        style: Some(style.to_owned()),
        color: Some(bo_model::sheet::SheetColor::rgb(
            &color.unwrap_or_else(|| "000000".into()),
        )),
    }
}

/// §18.3.2.3 customFilter operator and value → §19.680 `table:operator` and value; Excel's
/// `*` patterns become the text operators.
fn custom_to_ods(op: Option<&str>, val: &str) -> (&'static str, String) {
    let plain = |s: &str| !s.is_empty() && !s.contains(['*', '?']);
    let negate = op == Some("notEqual");
    let inner = val.strip_prefix('*').and_then(|v| v.strip_suffix('*'));
    let starts = val.strip_suffix('*');
    let ends = val.strip_prefix('*');
    match op {
        None | Some("equal" | "notEqual") => {
            if let Some(v) = inner.filter(|v| plain(v)) {
                (
                    if negate {
                        "does-not-contain"
                    } else {
                        "contains"
                    },
                    v.to_owned(),
                )
            } else if let Some(v) = starts.filter(|v| plain(v)) {
                (
                    if negate {
                        "does-not-begin-with"
                    } else {
                        "begins-with"
                    },
                    v.to_owned(),
                )
            } else if let Some(v) = ends.filter(|v| plain(v)) {
                (
                    if negate {
                        "does-not-end-with"
                    } else {
                        "ends-with"
                    },
                    v.to_owned(),
                )
            } else {
                (if negate { "!=" } else { "=" }, val.to_owned())
            }
        }
        Some("greaterThan") => (">", val.to_owned()),
        Some("greaterThanOrEqual") => (">=", val.to_owned()),
        Some("lessThan") => ("<", val.to_owned()),
        Some("lessThanOrEqual") => ("<=", val.to_owned()),
        Some(_) => ("=", val.to_owned()),
    }
}

/// Inverse of [`custom_to_ods`]; `None` for operators a custom filter cannot express.
fn custom_from_ods(op: &str, val: &str) -> Option<bo_model::sheet::CustomFilter> {
    let (operator, val) = match op {
        "=" => (None, val.to_owned()),
        "!=" => (Some("notEqual"), val.to_owned()),
        ">" => (Some("greaterThan"), val.to_owned()),
        ">=" => (Some("greaterThanOrEqual"), val.to_owned()),
        "<" => (Some("lessThan"), val.to_owned()),
        "<=" => (Some("lessThanOrEqual"), val.to_owned()),
        "contains" => (None, format!("*{val}*")),
        "does-not-contain" => (Some("notEqual"), format!("*{val}*")),
        "begins-with" => (None, format!("{val}*")),
        "does-not-begin-with" => (Some("notEqual"), format!("{val}*")),
        "ends-with" => (None, format!("*{val}")),
        "does-not-end-with" => (Some("notEqual"), format!("*{val}")),
        _ => return None,
    };
    Some(bo_model::sheet::CustomFilter {
        operator: operator.map(str::to_owned),
        val,
    })
}

/// §18.3.2.7 filterColumn criteria → §9.5.2 `table:filter` groups (AND of ORs). Dynamic,
/// colour, icon and date-group filters have no ODF counterpart and are left out.
fn filter_to_ods(af: &bo_model::sheet::AutoFilter) -> Vec<Vec<bo_odf::FilterCondition>> {
    use bo_model::sheet::ColumnFilter;
    let cond = |field: u32, operator: &str, value: &str| bo_odf::FilterCondition {
        field,
        operator: operator.to_owned(),
        value: value.to_owned(),
        numeric: value.trim().parse::<f64>().is_ok(),
        set: Vec::new(),
    };
    let mut out = Vec::new();
    for c in &af.columns {
        let f = c.col_id;
        match &c.filter {
            ColumnFilter::Values { values, blank } => {
                let mut group = Vec::new();
                if let Some(first) = values.first() {
                    group.push(bo_odf::FilterCondition {
                        numeric: false,
                        set: values.clone(),
                        ..cond(f, "=", first)
                    });
                }
                if *blank {
                    group.push(cond(f, "empty", ""));
                }
                out.push(group);
            }
            ColumnFilter::Custom { and, conditions } => {
                let conds: Vec<_> = conditions
                    .iter()
                    .map(|x| {
                        let (op, v) = custom_to_ods(x.operator.as_deref(), &x.val);
                        cond(f, op, &v)
                    })
                    .collect();
                if *and {
                    out.extend(conds.into_iter().map(|c| vec![c]));
                } else {
                    out.push(conds);
                }
            }
            ColumnFilter::Top10 {
                top, percent, val, ..
            } => {
                let op = match (top, percent) {
                    (true, false) => "top values",
                    (true, true) => "top percent",
                    (false, false) => "bottom values",
                    (false, true) => "bottom percent",
                };
                out.push(vec![cond(f, op, &val.to_string())]);
            }
            _ => {}
        }
    }
    out.retain(|g| !g.is_empty());
    out
}

/// §9.5.2 `table:filter` groups → filterColumn criteria (the inverse of [`filter_to_ods`]).
fn filter_from_ods(groups: &[Vec<bo_odf::FilterCondition>]) -> Vec<bo_model::sheet::FilterColumn> {
    use bo_model::sheet::{ColumnFilter, FilterColumn};
    let mut cols: Vec<FilterColumn> = Vec::new();
    for g in groups {
        let Some(field) = g.first().map(|c| c.field) else {
            continue;
        };
        if g.iter().any(|c| c.field != field) {
            continue;
        }
        let filter = if g
            .iter()
            .all(|c| c.operator == "empty" || (c.operator == "=" && !c.set.is_empty()))
        {
            ColumnFilter::Values {
                values: g.iter().flat_map(|c| c.set.iter().cloned()).collect(),
                blank: g.iter().any(|c| c.operator == "empty"),
            }
        } else if let [c] = g.as_slice() {
            let (top, percent) = match c.operator.as_str() {
                "top values" => (true, false),
                "top percent" => (true, true),
                "bottom percent" => (false, true),
                _ => (false, false),
            };
            if c.operator.starts_with("top ") || c.operator.starts_with("bottom ") {
                ColumnFilter::Top10 {
                    top,
                    percent,
                    val: c.value.trim().parse().unwrap_or(10.0),
                    filter_val: None,
                }
            } else {
                let Some(x) = custom_from_ods(&c.operator, &c.value) else {
                    continue;
                };
                // A second single condition on the same column: Excel joins them with AND.
                if let Some(FilterColumn {
                    filter: ColumnFilter::Custom { and, conditions },
                    ..
                }) = cols.iter_mut().find(|k| k.col_id == field)
                {
                    if conditions.len() < 2 {
                        *and = true;
                        conditions.push(x);
                    }
                    continue;
                }
                ColumnFilter::Custom {
                    and: false,
                    conditions: vec![x],
                }
            }
        } else {
            let conditions: Vec<_> = g
                .iter()
                .filter_map(|c| custom_from_ods(&c.operator, &c.value))
                .take(2)
                .collect();
            if conditions.is_empty() {
                continue;
            }
            ColumnFilter::Custom {
                and: false,
                conditions,
            }
        };
        if cols.iter().any(|k| k.col_id == field) || cols.len() >= 16_384 {
            continue;
        }
        cols.push(FilterColumn {
            col_id: field,
            filter,
            ..FilterColumn::default()
        });
    }
    cols
}

/// ECMA-376 Part 1, §18.3.1.63 pageSetup `paperSize` codes with their portrait size in points.
const PAPER_SIZES: [(u32, f64, f64); 8] = [
    (1, 612.0, 792.0),    // Letter 8.5 × 11 in
    (3, 792.0, 1224.0),   // Tabloid 11 × 17 in
    (5, 612.0, 1008.0),   // Legal 8.5 × 14 in
    (7, 522.0, 756.0),    // Executive 7.25 × 10.5 in
    (8, 841.89, 1190.55), // A3 297 × 420 mm
    (9, 595.28, 841.89),  // A4 210 × 297 mm
    (11, 419.53, 595.28), // A5 148 × 210 mm
    (13, 515.91, 728.5),  // B5 (JIS) 182 × 257 mm
];

/// Excel header/footer codes (§18.3.1.46 oddHeader) → ODF regions; formatting codes are
/// dropped.
fn hf_to_ods(code: &str) -> bo_odf::HfRegions {
    use bo_sheet::headerfooter::{parse, HfField, HfPiece};
    let parts = |pieces: &[HfPiece]| -> Vec<bo_odf::HfPart> {
        let mut out: Vec<bo_odf::HfPart> = Vec::new();
        for p in pieces {
            let part = match &p.field {
                HfField::Text(t) => {
                    if let Some(bo_odf::HfPart::Text(last)) = out.last_mut() {
                        last.push_str(t);
                        continue;
                    }
                    bo_odf::HfPart::Text(t.clone())
                }
                HfField::Page => bo_odf::HfPart::Page,
                HfField::Pages => bo_odf::HfPart::Pages,
                HfField::Date => bo_odf::HfPart::Date,
                HfField::Time => bo_odf::HfPart::Time,
                HfField::Path => bo_odf::HfPart::Path,
                HfField::File => bo_odf::HfPart::File,
                HfField::Sheet => bo_odf::HfPart::Sheet,
                HfField::Picture => continue,
            };
            out.push(part);
        }
        out
    };
    let t = parse(code);
    [parts(&t.left), parts(&t.center), parts(&t.right)]
}

/// ODF regions → Excel header/footer codes.
fn hf_from_ods(r: &bo_odf::HfRegions) -> String {
    let mut out = String::new();
    for (code, parts) in ["&L", "&C", "&R"].iter().zip(r) {
        if parts.is_empty() {
            continue;
        }
        out.push_str(code);
        for p in parts {
            match p {
                bo_odf::HfPart::Text(t) => out.push_str(&t.replace('&', "&&")),
                bo_odf::HfPart::Page => out.push_str("&P"),
                bo_odf::HfPart::Pages => out.push_str("&N"),
                bo_odf::HfPart::Date => out.push_str("&D"),
                bo_odf::HfPart::Time => out.push_str("&T"),
                bo_odf::HfPart::Sheet => out.push_str("&A"),
                bo_odf::HfPart::File => out.push_str("&F"),
                bo_odf::HfPart::Path => out.push_str("&Z"),
            }
        }
    }
    out
}

/// §18.3.1.63 pageSetup, §18.3.1.62 pageMargins, §18.3.1.70 printOptions and §18.3.1.46
/// headerFooter → ODF page layout and master page.
fn page_to_ods(ws: &Worksheet) -> Option<bo_odf::PageSetup> {
    let ps = &ws.page_setup;
    let any_hf = [&ps.odd_header, &ps.odd_footer]
        .iter()
        .any(|h| h.as_deref().is_some_and(|t| !t.is_empty()));
    if !ps.has_page_setup && !ps.has_print_options && ps.margins.is_none() && !any_hf {
        return None;
    }
    let hf = |t: &Option<String>| t.as_deref().filter(|t| !t.is_empty()).map(hf_to_ods);
    let fit = ws.props.fit_to_page == Some(true);
    Some(bo_odf::PageSetup {
        paper: ps
            .paper_size
            .and_then(|c| PAPER_SIZES.iter().find(|p| p.0 == c))
            .map(|p| (p.1, p.2)),
        landscape: ps.orientation.as_deref() == Some("landscape"),
        margins: ps.margins.as_ref().map(|m| bo_odf::Margins {
            left: m.left * 72.0,
            right: m.right * 72.0,
            top: m.top * 72.0,
            bottom: m.bottom * 72.0,
            header: m.header * 72.0,
            footer: m.footer * 72.0,
        }),
        scale: if fit {
            None
        } else {
            ps.scale.filter(|&s| s != 100)
        },
        fit: fit.then(|| (ps.fit_to_width.unwrap_or(1), ps.fit_to_height.unwrap_or(1))),
        first_page: {
            let attr = |n: &str| {
                ps.attrs
                    .iter()
                    .find(|(k, _)| k == n)
                    .map(|(_, v)| v.as_str())
            };
            matches!(attr("useFirstPageNumber"), Some("1" | "true"))
                .then(|| attr("firstPageNumber").and_then(|v| v.trim().parse().ok()))
                .flatten()
        },
        grid: ps.print_grid_lines,
        headings: ps.print_headings,
        center_h: ps.horizontal_centered,
        center_v: ps.vertical_centered,
        header: bo_odf::HfSet {
            odd: hf(&ps.odd_header),
            even: if ps.different_odd_even {
                hf(&ps.even_header)
            } else {
                None
            },
            first: if ps.different_first {
                hf(&ps.first_header)
            } else {
                None
            },
        },
        footer: bo_odf::HfSet {
            odd: hf(&ps.odd_footer),
            even: if ps.different_odd_even {
                hf(&ps.even_footer)
            } else {
                None
            },
            first: if ps.different_first {
                hf(&ps.first_footer)
            } else {
                None
            },
        },
    })
}

/// The inverse of [`page_to_ods`].
fn page_from_ods(p: &bo_odf::PageSetup, ws: &mut Worksheet) {
    let ps = &mut ws.page_setup;
    ps.has_page_setup = true;
    ps.paper_size = p.paper.and_then(|(w, h)| {
        PAPER_SIZES
            .iter()
            .find(|s| (s.1 - w).abs() < 2.0 && (s.2 - h).abs() < 2.0)
            .map(|s| s.0)
    });
    ps.orientation = Some(if p.landscape { "landscape" } else { "portrait" }.to_owned());
    // Points → inches, rounded to 1/10 000 in so 21.6 pt reads back as 0.3.
    let inch = |v: f64| (v / 72.0 * 10_000.0).round() / 10_000.0;
    ps.margins = p.margins.map(|m| bo_model::sheet::PageMargins {
        left: inch(m.left),
        right: inch(m.right),
        top: inch(m.top),
        bottom: inch(m.bottom),
        header: inch(m.header),
        footer: inch(m.footer),
    });
    if let Some(n) = p.first_page {
        ps.attrs
            .retain(|(k, _)| k != "firstPageNumber" && k != "useFirstPageNumber");
        ps.attrs.push(("firstPageNumber".into(), n.to_string()));
        ps.attrs.push(("useFirstPageNumber".into(), "1".into()));
    }
    ps.scale = p.scale;
    if let Some((w, h)) = p.fit {
        ws.props.fit_to_page = Some(true);
        ps.fit_to_width = Some(w);
        ps.fit_to_height = Some(h);
    }
    ps.print_grid_lines = p.grid;
    ps.print_headings = p.headings;
    ps.horizontal_centered = p.center_h;
    ps.vertical_centered = p.center_v;
    ps.has_print_options = p.grid || p.headings || p.center_h || p.center_v;
    let code = |r: Option<&bo_odf::HfRegions>| r.map(hf_from_ods);
    ps.odd_header = code(p.header.odd.as_ref());
    ps.odd_footer = code(p.footer.odd.as_ref());
    ps.even_header = code(p.header.even.as_ref());
    ps.even_footer = code(p.footer.even.as_ref());
    ps.first_header = code(p.header.first.as_ref());
    ps.first_footer = code(p.footer.first.as_ref());
    ps.different_odd_even = p.header.even.is_some() || p.footer.even.is_some();
    ps.different_first = p.header.first.is_some() || p.footer.first.is_some();
}

/// Conditional format blocks of a sheet as ODF style maps: (ranges, maps). Index `i` is the
/// block's position in this list.
type CfBlocks = Vec<(
    Vec<bo_model::sheet::CellRange>,
    Vec<(i32, bo_odf::StyleMap)>,
)>;

/// §18.4.4 rich text runs → §6.1.7 `text:span`s, each formatted run naming an automatic text
/// style (shared by runs with the same font).
fn spans_to_ods(
    wb: &Workbook,
    doc: &mut bo_odf::SpreadsheetDoc,
    runs: &[bo_model::sheet::TextRun],
) -> Vec<bo_odf::TextSpan> {
    runs.iter()
        .filter(|r| !r.text.is_empty())
        .map(|r| {
            let style = r.font.as_ref().map(|f| {
                let ts = bo_odf::TextStyle {
                    name: String::new(),
                    bold: Some(f.bold),
                    italic: Some(f.italic),
                    underline: Some(f.underline.as_deref().is_some_and(|u| u != "none")),
                    strike: Some(f.strike),
                    font: f.name.clone(),
                    size: f.size,
                    color: f.color.as_ref().and_then(|c| ods_hex(wb, c)),
                    position: match f.vert_align.as_deref() {
                        Some("superscript") => Some("super".into()),
                        Some("subscript") => Some("sub".into()),
                        _ => None,
                    },
                };
                if let Some(t) = doc.text_styles.iter().find(|t| {
                    bo_odf::TextStyle {
                        name: String::new(),
                        ..(*t).clone()
                    } == ts
                }) {
                    return t.name.clone();
                }
                let name = format!("T{}", doc.text_styles.len() + 1);
                doc.text_styles.push(bo_odf::TextStyle {
                    name: name.clone(),
                    ..ts
                });
                name
            });
            bo_odf::TextSpan {
                text: r.text.clone(),
                style,
            }
        })
        .collect()
}

/// The inverse of [`spans_to_ods`]: a run with a text style gets the cell's font with the
/// style's properties over it.
fn runs_from_ods(
    src: &bo_odf::SpreadsheetDoc,
    wb: &Workbook,
    xf: u32,
    spans: &[bo_odf::TextSpan],
) -> Vec<bo_model::sheet::TextRun> {
    let base = wb
        .styles
        .cell_xfs
        .get(xf as usize)
        .and_then(|x| wb.styles.fonts.get(x.font_id as usize))
        .cloned()
        .unwrap_or_default();
    spans
        .iter()
        .map(|sp| {
            let font = sp
                .style
                .as_deref()
                .and_then(|n| src.text_styles.iter().find(|t| t.name == n))
                .map(|ts| {
                    let mut f = base.clone();
                    if let Some(b) = ts.bold {
                        f.bold = b;
                    }
                    if let Some(i) = ts.italic {
                        f.italic = i;
                    }
                    if let Some(u) = ts.underline {
                        f.underline = u.then(|| "single".to_owned());
                    }
                    if let Some(st) = ts.strike {
                        f.strike = st;
                    }
                    if let Some(n) = ts.font.as_ref().filter(|n| Some(*n) != base.name.as_ref()) {
                        // §18.4.11 scheme would replace the typeface with a theme font.
                        f.name = Some(n.clone());
                        f.scheme = None;
                        f.family = None;
                        f.charset = None;
                    }
                    if let Some(sz) = ts.size {
                        f.size = Some(sz);
                    }
                    if let Some(h) = &ts.color {
                        f.color = Some(bo_model::sheet::SheetColor {
                            rgb: Some(format!("FF{h}")),
                            ..Default::default()
                        });
                    }
                    f.vert_align = match ts.position.as_deref() {
                        Some("super") => Some("superscript".into()),
                        Some("sub") => Some("subscript".into()),
                        _ => None,
                    };
                    f
                });
            bo_model::sheet::TextRun {
                text: sp.text.clone(),
                font,
            }
        })
        .collect()
}

/// A named database range (not LibreOffice's per-sheet `__Anonymous_Sheet_DB__n`) with a
/// header row and data → a table (§18.5) of that name. `false` when it is not one or the
/// `budget` (tables, header cells) is spent.
fn table_from_ods(
    wb: &mut Workbook,
    r: &bo_odf::DatabaseRange,
    names: &[bo_odf::NamedExpression],
    budget: &mut (usize, u32),
) -> bool {
    if r.without_header || r.name.is_empty() || r.name.starts_with("__Anonymous_Sheet_DB__") {
        return false;
    }
    let Some((Some(sheet), range)) = bo_odf::odf_ranges(&r.target).into_iter().next() else {
        return false;
    };
    let (Some(range), Some(si)) = (
        bo_model::sheet::CellRange::parse(&range),
        wb.sheets.iter().position(|w| w.name == sheet),
    ) else {
        return false;
    };
    let width = range.last.col - range.first.col + 1;
    if budget.0 == 0 || width > budget.1 {
        return false;
    }
    let Ok(ti) = bo_sheet::table::create_table(wb, si, range, &Locale::default()) else {
        return false;
    };
    budget.0 -= 1;
    budget.1 -= width;
    // The file's name unless invalid or used by another table or a defined name (read later
    // from `names`); formulas already name it, so nothing is rewritten.
    let lower = r.name.to_lowercase();
    let taken = wb
        .sheets
        .iter()
        .flat_map(|w| &w.tables)
        .any(|t| t.name.to_lowercase() == lower)
        || names.iter().any(|d| d.name.to_lowercase() == lower);
    if bo_sheet::table::valid_table_name(&r.name) && !taken {
        let t = &mut wb.sheets[si].tables[ti];
        t.name.clone_from(&r.name);
        t.display_name.clone_from(&r.name);
    }
    let t = &mut wb.sheets[si].tables[ti];
    if !r.filter_buttons {
        t.auto_filter = None;
    } else if !r.filter.is_empty() {
        // §9.5.2 table:filter → the table's autoFilter criteria (§18.5.1.2).
        if let Some(mut af) = t
            .auto_filter
            .as_deref()
            .and_then(bo_xlsx::parse_auto_filter_xml)
        {
            af.columns = filter_from_ods(&r.filter);
            t.auto_filter = Some(bo_xlsx::auto_filter_xml(&af));
        }
    }
    if r.totals_row {
        ods_extra::totals_from_ods(&mut wb.sheets[si], ti);
    }
    true
}

/// Sheet pictures → `draw:frame`s anchored to their top-left cell, with the bottom-right cell
/// as `table:end-cell-address`: the `xdr:pic`s of the sheet drawing (ECMA-376 Part 1,
/// §20.5.2.25) and inserted pictures (a group filled with one image).
fn pictures_to_ods(
    wb: &Workbook,
    si: usize,
    doc: &mut bo_odf::SpreadsheetDoc,
    sheet: &mut bo_odf::Sheet,
) {
    use bo_model::sheet::ControlPlacement;
    let ws = &wb.sheets[si];
    let pics = bo_xlsx::picture::sheet_pictures(wb, si);
    // Groups of one shape filled with a picture (§20.1.8.14 blipFill naming its image part).
    let groups: Vec<_> = ws
        .shape_groups
        .iter()
        .filter_map(|g| {
            let x = &g.grp_sp;
            // A picture of the file is among `pics`.
            let picture = x.starts_with("<xdr:pic") && !g.in_file;
            if !picture
                && (x.contains("<xdr:pic")
                    || !x.starts_with("<xdr:grpSp")
                    || x.matches("<xdr:sp ").count() != 1
                    || x.contains("<xdr:txBody"))
                || x.matches("<a:blip ").count() != 1
            {
                return None;
            }
            let start = x.find("r:embed=\"")? + "r:embed=\"".len();
            let part = bo_opc::xml::unescape(&x[start..start + x[start..].find('"')?]);
            let data = g
                .images
                .iter()
                .find(|(n, _)| *n == part)
                .map(|(_, d)| d)
                .or_else(|| {
                    wb.opaque
                        .parts
                        .iter()
                        .find(|p| p.name == part)
                        .map(|p| &p.data)
                })?;
            Some((g, part, data))
        })
        .collect();
    if pics.is_empty() && groups.is_empty() {
        return;
    }
    let mut fonts = bo_text::FontManager::new();
    let geo = SheetGeometry::new(ws, &wb.styles, &mut fonts);
    let add_file = |doc: &mut bo_odf::SpreadsheetDoc, part: &str, data: &[u8]| {
        // The same image is stored once.
        if let Some((p, _)) = doc.files.iter().find(|(_, d)| d.as_slice() == data) {
            return p.clone();
        }
        let base = part.rsplit('/').next().unwrap_or("image.png");
        let mut path = format!("Pictures/{base}");
        let mut n = 1;
        while doc.files.iter().any(|(p, _)| *p == path) {
            n += 1;
            path = format!("Pictures/{n}_{base}");
        }
        doc.files.push((path.clone(), data.to_vec()));
        path
    };
    for p in pics {
        let (x, y) = match (p.from, p.pos) {
            (Some((c, dx, dy)), _) => (geo.col_x(c.col) + dx, geo.row_y(c.row) + dy),
            (None, Some(pos)) => pos,
            (None, None) => continue,
        };
        let (w, h) = match p.to {
            Some((c, dx, dy)) => (geo.col_x(c.col) + dx - x, geo.row_y(c.row) + dy - y),
            None => p.size.unwrap_or_default(),
        };
        let placement = match (p.from, p.to) {
            (_, Some(_)) => ControlPlacement::MoveAndSize,
            (Some(_), None) => ControlPlacement::Move,
            (None, None) => ControlPlacement::Fixed,
        };
        let at = bo_sheet::geometry::Rect { x, y, w, h };
        let href = add_file(doc, &p.image, &p.data);
        sheet.images.push(bo_odf::SheetImage {
            href,
            name: (!p.name.is_empty()).then_some(p.name),
            description: p.descr,
            ..frame_to_ods(&geo, ws, at, placement)
        });
    }
    for (g, part, data) in groups {
        let at = bo_sheet::shapes::shape_box(g, &geo);
        let href = add_file(doc, &part, data);
        sheet.images.push(bo_odf::SheetImage {
            href,
            name: shape_attr(&g.grp_sp, "name").filter(|n| !n.is_empty()),
            description: shape_attr(&g.grp_sp, "descr").filter(|d| !d.is_empty()),
            ..frame_to_ods(&geo, ws, at, g.placement)
        });
    }
}

/// DrawingML preset geometries (§20.1.10.56 ST_ShapeType) and the ODF enhanced geometry
/// types drawn the same; other presets travel as `ooxml-<prst>`.
const SHAPE_TYPES: &[(&str, &str)] = &[
    ("rect", "rectangle"),
    ("roundRect", "round-rectangle"),
    ("ellipse", "ellipse"),
    ("triangle", "isosceles-triangle"),
    ("rtTriangle", "right-triangle"),
    ("diamond", "diamond"),
    ("parallelogram", "parallelogram"),
    ("trapezoid", "trapezoid"),
    ("hexagon", "hexagon"),
    ("octagon", "octagon"),
    ("pentagon", "pentagon"),
    ("plus", "cross"),
    ("can", "can"),
    ("cube", "cube"),
    ("donut", "ring"),
    ("smileyFace", "smiley"),
    ("sun", "sun"),
    ("moon", "moon"),
    ("heart", "heart"),
    ("cloud", "cloud"),
    ("star4", "star4"),
    ("star5", "star5"),
    ("star8", "star8"),
    ("star24", "star24"),
    ("rightArrow", "right-arrow"),
    ("leftArrow", "left-arrow"),
    ("upArrow", "up-arrow"),
    ("downArrow", "down-arrow"),
    ("leftRightArrow", "left-right-arrow"),
    ("upDownArrow", "up-down-arrow"),
    ("wedgeRectCallout", "rectangular-callout"),
    ("wedgeRoundRectCallout", "round-rectangular-callout"),
    ("wedgeEllipseCallout", "round-callout"),
    ("flowChartProcess", "flowchart-process"),
    ("flowChartDecision", "flowchart-decision"),
    ("flowChartTerminator", "flowchart-terminator"),
    ("flowChartDocument", "flowchart-document"),
];

/// Theme colour index (§18.8.3 `color@theme`) of a DrawingML scheme colour name.
fn scheme_index(name: &str) -> Option<u32> {
    Some(match name {
        "lt1" | "bg1" => 0,
        "dk1" | "tx1" => 1,
        "lt2" | "bg2" => 2,
        "dk2" | "tx2" => 3,
        "accent1" => 4,
        "accent2" => 5,
        "accent3" => 6,
        "accent4" => 7,
        "accent5" => 8,
        "accent6" => 9,
        "hlink" => 10,
        "folHlink" => 11,
        _ => return None,
    })
}

/// Sheet shapes (preset `xdr:sp` of the drawing and inserted one-shape groups, §20.5.2.29) →
/// `draw:custom-shape`s (ODF 1.3 Part 3, §10.6.1) with their geometry, text, solid fill and
/// line colours (theme colours resolved), name and alternative text.
fn shapes_to_ods(wb: &Workbook, si: usize, sheet: &mut bo_odf::Sheet) {
    use bo_model::sheet::ControlPlacement;
    use bo_xlsx::picture::ShapeColor;
    let ws = &wb.sheets[si];
    let file = bo_xlsx::picture::sheet_shapes(wb, si);
    let groups: Vec<_> = ws
        .shape_groups
        .iter()
        // A shape of the file that is not in a group is in `file`.
        .filter(|g| !g.in_file || g.grp_sp.starts_with("<xdr:grpSp"))
        .filter_map(|g| Some((g, bo_xlsx::picture::group_shape(&g.grp_sp)?)))
        .collect();
    let multi: Vec<_> = ws
        .shape_groups
        .iter()
        .filter_map(|g| Some((g, bo_xlsx::picture::group_shapes(&g.grp_sp)?)))
        .collect();
    if file.is_empty() && groups.is_empty() && multi.is_empty() {
        return;
    }
    let mut fonts = bo_text::FontManager::new();
    let geo = SheetGeometry::new(ws, &wb.styles, &mut fonts);
    let colour = |c: &Option<ShapeColor>| match c {
        None => None,
        Some(ShapeColor::None) => Some("none".to_owned()),
        Some(ShapeColor::Rgb(v)) => Some(format!("{:06X}", v & 0xFF_FFFF)),
        Some(ShapeColor::Scheme(n)) => {
            let sc = bo_model::sheet::SheetColor {
                theme: scheme_index(n),
                ..Default::default()
            };
            sc.theme?;
            ods_hex(wb, &sc)
        }
    };
    let convert = |sh: &bo_xlsx::picture::SheetShapeInfo,
                   at: bo_sheet::geometry::Rect,
                   placement: ControlPlacement| {
        bo_odf::SheetShape {
            frame: bo_odf::SheetImage {
                name: (!sh.name.is_empty()).then(|| sh.name.clone()),
                description: sh.descr.clone(),
                ..frame_to_ods(&geo, ws, at, placement)
            },
            kind: SHAPE_TYPES
                .iter()
                .find(|(o, _)| *o == sh.geom)
                .map_or_else(|| format!("ooxml-{}", sh.geom), |(_, d)| (*d).to_owned()),
            text: sh.text.clone(),
            fill: colour(&sh.fill),
            stroke: colour(&sh.line),
        }
    };
    for sh in &file {
        let (x, y) = match (sh.from, sh.pos) {
            (Some((c, dx, dy)), _) => (geo.col_x(c.col) + dx, geo.row_y(c.row) + dy),
            (None, Some(pos)) => pos,
            (None, None) => continue,
        };
        let (w, h) = match sh.to {
            Some((c, dx, dy)) => (geo.col_x(c.col) + dx - x, geo.row_y(c.row) + dy - y),
            None => sh.size.unwrap_or_default(),
        };
        let placement = match (sh.from, sh.to) {
            (_, Some(_)) => ControlPlacement::MoveAndSize,
            (Some(_), None) => ControlPlacement::Move,
            (None, None) => ControlPlacement::Fixed,
        };
        let at = bo_sheet::geometry::Rect { x, y, w, h };
        sheet.shapes.push(convert(sh, at, placement));
    }
    for (g, sh) in &groups {
        let at = bo_sheet::shapes::shape_box(g, &geo);
        sheet.shapes.push(convert(sh, at, g.placement));
    }
    // §20.5.2.17 groups of several shapes → §10.3.15 draw:g; like the group, its shapes count
    // from the cell that holds it.
    for (g, list) in &multi {
        let r = bo_sheet::shapes::shape_box(g, &geo);
        let frame = frame_to_ods(&geo, ws, r, g.placement);
        let shapes = (list.iter())
            .map(|(sh, [l, t, rr, b])| {
                let at = bo_sheet::geometry::Rect {
                    x: frame.x + l * r.w,
                    y: frame.y + t * r.h,
                    w: (rr - l) * r.w,
                    h: (b - t) * r.h,
                };
                let mut s = convert(sh, at, ControlPlacement::Fixed);
                (s.frame.x, s.frame.y) = (at.x, at.y);
                s
            })
            .collect();
        sheet.groups.push(bo_odf::SheetGroup {
            cell: frame.cell,
            end: frame.end,
            name: bo_xlsx::picture::group_name(&g.grp_sp),
            shapes,
        });
    }
}

/// `draw:custom-shape`s and `draw:g`s → shapes and groups (written to the drawing on save).
fn shapes_from_ods(os: &bo_odf::Sheet, wb: &Workbook, ws: &mut Worksheet, n: &mut usize) {
    if os.shapes.is_empty() && os.groups.is_empty() {
        return;
    }
    let mut fonts = bo_text::FontManager::new();
    let geo = SheetGeometry::new(ws, &wb.styles, &mut fonts);
    let geom_of = |kind: &str| {
        SHAPE_TYPES
            .iter()
            .find(|(_, d)| *d == kind)
            .map(|(o, _)| (*o).to_owned())
            .or_else(|| kind.strip_prefix("ooxml-").map(str::to_owned))
            .unwrap_or_else(|| "rect".to_owned())
    };
    let mut groups = Vec::new();
    // §10.3.15 draw:g → one group of its shapes over their bounding box.
    for g in os.groups.iter().take(1_000) {
        let list: Vec<_> = g.shapes.iter().take(1_000).collect();
        let left = list.iter().map(|s| s.frame.x).fold(f64::INFINITY, f64::min);
        let top = list.iter().map(|s| s.frame.y).fold(f64::INFINITY, f64::min);
        let right = list
            .iter()
            .map(|s| s.frame.x + s.frame.width.max(0.0))
            .fold(f64::NEG_INFINITY, f64::max);
        let bottom = list
            .iter()
            .map(|s| s.frame.y + s.frame.height.max(0.0))
            .fold(f64::NEG_INFINITY, f64::max);
        if !(left.is_finite() && top.is_finite() && right > left && bottom > top) {
            continue;
        }
        let (w, h) = (right - left, bottom - top);
        let geoms: Vec<String> = list.iter().map(|s| geom_of(&s.kind)).collect();
        let specs: Vec<drawing_insert::ShapeSpec<'_>> = list
            .iter()
            .zip(&geoms)
            .map(|(s, geom)| drawing_insert::ShapeSpec {
                geom,
                text: &s.text,
                fill: s.fill.as_deref(),
                line: s.stroke.as_deref(),
                name: s.frame.name.as_deref(),
                descr: s.frame.description.as_deref(),
                bounds: [
                    (s.frame.x - left) / w,
                    (s.frame.y - top) / h,
                    (s.frame.x + s.frame.width.max(0.0) - left) / w,
                    (s.frame.y + s.frame.height.max(0.0) - top) / h,
                ],
            })
            .collect();
        let frame = bo_odf::SheetImage {
            cell: g.cell,
            x: left,
            y: top,
            width: w,
            height: h,
            end: g.end.clone(),
            ..Default::default()
        };
        *n += 1;
        let k = u32::try_from(*n).unwrap_or(u32::MAX);
        let mut xml = drawing_insert::shapes_xml(k, &specs);
        if let Some(name) = g.name.as_deref().filter(|v| !v.trim().is_empty()) {
            xml = xml.replacen(
                &format!(r#" name="Group {k}"/>"#),
                &format!(r#" name="{}"/>"#, bo_opc::xml::escape(name)),
                1,
            );
        }
        groups.extend(object_from_ods(&geo, &frame, &xml, *n, Vec::new()));
        // The shapes take the ids after the group's.
        *n += specs.len();
    }
    for sh in os.shapes.iter().take(1_000) {
        let geom = geom_of(&sh.kind);
        *n += 1;
        let k = u32::try_from(*n).unwrap_or(u32::MAX);
        let xml = drawing_insert::shape_xml(
            k,
            &geom,
            &sh.text,
            sh.fill.as_deref(),
            sh.stroke.as_deref(),
            sh.frame.name.as_deref(),
            sh.frame.description.as_deref(),
        );
        // The shape itself, not a group of one.
        let xml = (xml.find("<xdr:sp ").zip(xml.find("</xdr:sp>")))
            .and_then(|(a, b)| xml.get(a..b + "</xdr:sp>".len()))
            .unwrap_or(&xml);
        groups.extend(object_from_ods(&geo, &sh.frame, xml, *n, Vec::new()));
    }
    ws.shape_groups.extend(groups);
}

/// Attribute `attr` of the `xdr:cNvPr` (§20.1.2.2.8 cNvPr) of the first shape in a group.
fn shape_attr(grp_sp: &str, attr: &str) -> Option<String> {
    let sp = &grp_sp[(grp_sp.find("<xdr:sp ")).or_else(|| grp_sp.find("<xdr:pic"))?..];
    let pr = &sp[sp.find("<xdr:cNvPr ")?..];
    let pr = &pr[..pr.find('>')?];
    let key = format!(" {attr}=\"");
    let start = pr.find(&key)? + key.len();
    let end = pr[start..].find('"')?;
    Some(bo_opc::xml::unescape(&pr[start..start + end]))
}

/// Where the frame of a cell starts along one axis: `at` counts from the cell's edge `cell`, as
/// LibreOffice writes it; files of older BlueSheet versions count from the sheet's, which the
/// frame's `end` tells.
fn frame_start(cell: f64, at: f64, size: f64, end: Option<f64>) -> f64 {
    match end {
        Some(e) if (at + size - e).abs() < (cell + at + size - e).abs() => at,
        _ => cell + at,
    }
}

/// `table:end-cell-address` with `table:end-x` / `-y` as a point of the sheet.
fn frame_end(geo: &SheetGeometry, end: Option<&(String, f64, f64)>) -> Option<(f64, f64)> {
    let (addr, ex, ey) = end?;
    let (_, a1) = bo_odf::odf_ranges(addr).into_iter().next()?;
    let c = CellRef::parse(&a1.replace('$', ""))?;
    Some((geo.col_x(c.col) + ex, geo.row_y(c.row) + ey))
}

/// The box of a frame on the sheet.
fn frame_rect(geo: &SheetGeometry, img: &bo_odf::SheetImage) -> bo_sheet::geometry::Rect {
    let end = frame_end(geo, img.end.as_ref());
    let (x, y) = match img.cell {
        Some((r, c)) => (
            frame_start(geo.col_x(c), img.x, img.width, end.map(|e| e.0)),
            frame_start(geo.row_y(r), img.y, img.height, end.map(|e| e.1)),
        ),
        None => (img.x, img.y),
    };
    let size = |from: f64, end: Option<f64>, size: f64| {
        (end.map(|e| e - from).filter(|v| *v > 0.0)).unwrap_or(size)
    };
    bo_sheet::geometry::Rect {
        x,
        y,
        w: size(x, end.map(|e| e.0), img.width),
        h: size(y, end.map(|e| e.1), img.height),
    }
}

/// Object `xml` where the frame `img` is: it moves and sizes with its cells when the frame names
/// its end cell, only moves with the cell that holds it, or stays where it is on the page.
fn object_from_ods(
    geo: &SheetGeometry,
    img: &bo_odf::SheetImage,
    xml: &str,
    n: usize,
    images: Vec<(String, Vec<u8>)>,
) -> Option<bo_model::sheet::SheetShapeGroup> {
    use bo_model::sheet::ControlPlacement;
    let rect = frame_rect(geo, img);
    let mut e = shape_xml::parse(xml)?;
    shape_arrange::set_frame(&mut e, rect, shape_arrange::Turn::default());
    let mut g = bo_model::sheet::SheetShapeGroup {
        to: Some(CellRef::default()),
        placement: match (img.cell, &img.end) {
            (_, Some(_)) => ControlPlacement::MoveAndSize,
            (Some(_), None) => ControlPlacement::Move,
            (None, None) => ControlPlacement::Fixed,
        },
        key: bo_model::diagram::group_name("/xl", n),
        grp_sp: shape_xml::to_text(&e),
        images,
        ..Default::default()
    };
    if g.placement == ControlPlacement::Fixed {
        g.ext = Some((0, 0));
    }
    bo_sheet::shapes::place_shape(&mut g, geo, rect);
    Some(g)
}

/// The frame of an object of the sheet: its place counts from the cell that holds it, and it
/// names the cell it ends in when it sizes with the cells.
fn frame_to_ods(
    geo: &SheetGeometry,
    ws: &Worksheet,
    r: bo_sheet::geometry::Rect,
    placement: bo_model::sheet::ControlPlacement,
) -> bo_odf::SheetImage {
    use bo_model::sheet::ControlPlacement;
    let (w, h) = (r.w.max(0.0), r.h.max(0.0));
    let at = geo.hit_test(r.x, r.y);
    let fixed = placement == ControlPlacement::Fixed;
    let (ox, oy) = if fixed {
        (0.0, 0.0)
    } else {
        (geo.col_x(at.col), geo.row_y(at.row))
    };
    bo_odf::SheetImage {
        cell: (!fixed).then_some((at.row, at.col)),
        x: r.x - ox,
        y: r.y - oy,
        width: w,
        height: h,
        end: (placement == ControlPlacement::MoveAndSize).then(|| {
            let (x, y) = (r.x + w, r.y + h);
            let c = geo.hit_test(x, y);
            let addr = bo_odf::a1_to_odf_ranges(&c.to_string(), &ws.name);
            (addr, x - geo.col_x(c.col), y - geo.row_y(c.row))
        }),
        ..Default::default()
    }
}

/// ODF `chart:class` of a plot (`None`: a kind ODF 1.3 has no class for).
pub(crate) fn ods_chart_class(p: &bo_model::sheet::ChartPlot) -> Option<&'static str> {
    use bo_model::sheet::ChartKind as K;
    Some(match p.kind {
        K::Bar => "bar",
        K::Line => "line",
        K::Area => "area",
        K::Pie | K::OfPie => "circle",
        K::Doughnut => "ring",
        K::Scatter => "scatter",
        K::Radar if p.style.as_deref() == Some("filled") => "filled-radar",
        K::Radar => "radar",
        K::Bubble => "bubble",
        K::Stock => "stock",
        K::Surface => "surface",
        _ => return None,
    })
}

/// §21.2.2.94 legendPos → chart:legend-position.
pub(crate) fn ods_legend(pos: &str) -> String {
    match pos {
        "l" => "start",
        "t" => "top",
        "b" => "bottom",
        "tr" => "top-end",
        _ => "end",
    }
    .to_owned()
}

/// Sheet charts (§21.2 DrawingML charts) → ODF chart objects (ODF 1.3 Part 3, §11) over the
/// same cell ranges: type, stacking, 3-D, titles, legend position, series names, categories,
/// X / bubble values, secondary axis and solid series colours. Charts ODF has no type for
/// (chartex waterfall, treemap, …) are pictures (`SheetEngine::to_ods`).
fn charts_to_ods(wb: &Workbook, si: usize, sheet: &mut bo_odf::Sheet) {
    let ws = &wb.sheets[si];
    if ws.charts.is_empty() {
        return;
    }
    let mut fonts = bo_text::FontManager::new();
    let geo = SheetGeometry::new(ws, &wb.styles, &mut fonts);
    let odf = |r: &Option<String>| {
        r.as_deref()
            .map(|r| bo_odf::a1_to_odf_ranges(r, &ws.name))
            .filter(|r| !r.is_empty())
    };
    for c in &ws.charts {
        let Some(first) = c.plots.first() else {
            continue;
        };
        let Some(class) = ods_chart_class(first) else {
            continue;
        };
        let placement = match c.anchor {
            bo_model::sheet::ChartAnchor::Absolute => bo_model::sheet::ControlPlacement::Fixed,
            bo_model::sheet::ChartAnchor::OneCell => bo_model::sheet::ControlPlacement::Move,
            bo_model::sheet::ChartAnchor::TwoCell => bo_model::sheet::ControlPlacement::MoveAndSize,
        };
        let mut at = bo_sheet::shapes::chart_rect(ws, c, &geo);
        (at.w, at.h) = (at.w.max(1.0), at.h.max(1.0));
        let xy = matches!(
            first.kind,
            bo_model::sheet::ChartKind::Scatter | bo_model::sheet::ChartKind::Bubble
        );
        let mut series = Vec::new();
        for p in &c.plots {
            let pclass = ods_chart_class(p).unwrap_or(class);
            for s in &p.series {
                let bubble = p.kind == bo_model::sheet::ChartKind::Bubble;
                let (values, domains) = if bubble {
                    (
                        odf(&s.size_ref),
                        [odf(&s.val_ref), odf(&s.cat_ref)]
                            .into_iter()
                            .flatten()
                            .collect(),
                    )
                } else if xy {
                    (odf(&s.val_ref), odf(&s.cat_ref).into_iter().collect())
                } else {
                    (odf(&s.val_ref), Vec::new())
                };
                series.push(bo_odf::OdsChartSeries {
                    values,
                    label: odf(&s.name_ref),
                    class: (pclass != class).then(|| pclass.to_owned()),
                    domains,
                    secondary: p.secondary,
                    color: match s.fill {
                        Some(bo_model::sheet::ChartColor::Rgb(v)) => {
                            Some(format!("{:06X}", v & 0xFF_FFFF))
                        }
                        _ => None,
                    },
                });
            }
        }
        let grouping = first.grouping.as_deref();
        sheet.charts.push(bo_odf::SheetChart {
            frame: frame_to_ods(&geo, ws, at, placement),
            class: class.to_owned(),
            vertical: first.bar_dir.as_deref() == Some("bar"),
            stacked: grouping == Some("stacked"),
            percentage: grouping == Some("percentStacked"),
            three_d: first.three_d,
            title: c.title.clone(),
            legend: c.legend.as_deref().map(ods_legend),
            x_title: c.x_title.clone(),
            y_title: c.y_title.clone(),
            categories: if xy {
                None
            } else {
                first.series.iter().find_map(|s| odf(&s.cat_ref))
            },
            series,
        });
    }
}

/// Series names, categories and values of the charts from the cells; `all`: also of charts that
/// have some.
fn chart_caches(wb: &mut Workbook, all: bool) {
    for si in 0..wb.sheets.len() {
        for ci in 0..wb.sheets[si].charts.len() {
            for pi in 0..wb.sheets[si].charts[ci].plots.len() {
                for k in 0..wb.sheets[si].charts[ci].plots[pi].series.len() {
                    let s = &wb.sheets[si].charts[ci].plots[pi].series[k];
                    if !all && !s.values.is_empty() {
                        continue;
                    }
                    let (name, cats, vals) =
                        bo_sheet::chart::series_data(wb, si, s, &Locale::of_interface());
                    let s = &mut wb.sheets[si].charts[ci].plots[pi].series[k];
                    s.name = name;
                    s.categories = cats;
                    s.values = vals;
                }
            }
        }
    }
}

/// ODF chart objects → sheet charts (written as new chart parts on save).
fn charts_from_ods(os: &bo_odf::Sheet, wb: &Workbook, ws: &mut Worksheet) {
    use bo_model::sheet::{Chart, ChartColor, ChartKind as K, ChartPlot, ChartSeries};
    if os.charts.is_empty() {
        return;
    }
    let mut fonts = bo_text::FontManager::new();
    let geo = SheetGeometry::new(ws, &wb.styles, &mut fonts);
    let a1 = |r: &Option<String>| {
        r.as_deref()
            .map(|r| bo_odf::odf_to_a1_ranges(r, &os.name))
            .filter(|r| !r.is_empty())
    };
    for oc in os.charts.iter().take(1_000) {
        let plot_for = |class: &str| -> Option<ChartPlot> {
            let (kind, style) = match class {
                "bar" => (K::Bar, None),
                "line" => (K::Line, None),
                "area" => (K::Area, None),
                "circle" => (K::Pie, None),
                "ring" => (K::Doughnut, None),
                "scatter" => (K::Scatter, Some("lineMarker")),
                "radar" => (K::Radar, Some("marker")),
                "filled-radar" => (K::Radar, Some("filled")),
                "bubble" => (K::Bubble, None),
                "stock" => (K::Stock, None),
                "surface" => (K::Surface, None),
                _ => return None,
            };
            let grouping = match (&kind, oc.percentage, oc.stacked) {
                (K::Bar | K::Line | K::Area, true, _) => Some("percentStacked"),
                (K::Bar | K::Line | K::Area, false, true) => Some("stacked"),
                (K::Bar, false, false) => Some("clustered"),
                (K::Line | K::Area, false, false) => Some("standard"),
                _ => None,
            };
            let (is_bar, pie_like, flat) = (
                kind == K::Bar,
                matches!(kind, K::Pie | K::Doughnut),
                matches!(kind, K::Bar | K::Line | K::Area | K::Pie),
            );
            Some(ChartPlot {
                kind,
                bar_dir: is_bar.then(|| if oc.vertical { "bar" } else { "col" }.to_owned()),
                grouping: grouping.map(str::to_owned),
                style: style.map(str::to_owned),
                vary_colors: pie_like,
                three_d: oc.three_d && flat,
                ..ChartPlot::default()
            })
        };
        let Some(_) = plot_for(&oc.class) else {
            continue;
        };
        let mut plots: Vec<(String, bool, ChartPlot)> = Vec::new();
        for s in oc.series.iter().take(255) {
            let class = s.class.clone().unwrap_or_else(|| oc.class.clone());
            let Some(fresh) = plot_for(&class) else {
                continue;
            };
            let found = plots
                .iter()
                .position(|(k, sec, _)| *k == class && *sec == s.secondary);
            let i = found.unwrap_or_else(|| {
                plots.push((
                    class.clone(),
                    s.secondary,
                    ChartPlot {
                        secondary: s.secondary,
                        ..fresh
                    },
                ));
                plots.len() - 1
            });
            let plot = &mut plots[i].2;
            let (val_ref, cat_ref, size_ref) = match plot.kind {
                K::Bubble => (
                    s.domains.first().cloned().and_then(|d| a1(&Some(d))),
                    s.domains.get(1).cloned().and_then(|d| a1(&Some(d))),
                    a1(&s.values),
                ),
                K::Scatter => (
                    a1(&s.values),
                    s.domains.first().cloned().and_then(|d| a1(&Some(d))),
                    None,
                ),
                _ => (a1(&s.values), a1(&oc.categories), None),
            };
            plot.series.push(ChartSeries {
                name_ref: a1(&s.label),
                val_ref,
                cat_ref,
                size_ref,
                fill: s
                    .color
                    .as_deref()
                    .and_then(|c| u32::from_str_radix(c, 16).ok())
                    // A pie has a colour for each slice.
                    .filter(|_| !plot.vary_colors)
                    .map(ChartColor::Rgb),
                ..ChartSeries::default()
            });
        }
        if plots.is_empty() {
            continue;
        }
        let at = frame_rect(&geo, &oc.frame);
        let ((from, from_off), (to, to_off)) = bo_sheet::shapes::markers_of(&geo, at);
        let mut chart = Chart {
            from,
            from_off,
            to: Some(to),
            to_off,
            title: oc.title.clone(),
            x_title: oc.x_title.clone(),
            y_title: oc.y_title.clone(),
            // chart:legend-position → §21.2.2.94 legendPos.
            legend: oc.legend.as_deref().map(|l| {
                match l {
                    "start" => "l",
                    "top" => "t",
                    "bottom" => "b",
                    "top-end" => "tr",
                    _ => "r",
                }
                .to_owned()
            }),
            plots: plots.into_iter().map(|(_, _, p)| p).collect(),
            dirty: true,
            ..Chart::default()
        };
        bo_sheet::chart::size_axis_titles(&mut chart, (false, false));
        ws.charts.push(chart);
    }
}

/// `draw:frame` pictures → §20.5.2.25 `xdr:pic`s where the frames are.
fn pictures_from_ods(
    src: &bo_odf::SpreadsheetDoc,
    os: &bo_odf::Sheet,
    wb: &Workbook,
    ws: &mut Worksheet,
    n: &mut usize,
) {
    if os.images.is_empty() {
        return;
    }
    let mut fonts = bo_text::FontManager::new();
    let geo = SheetGeometry::new(ws, &wb.styles, &mut fonts);
    let mut groups = Vec::new();
    for img in &os.images {
        let Some((_, data)) = src.files.iter().find(|(p, _)| *p == img.href) else {
            continue;
        };
        let Some(ext) = drawing_insert::image_ext(data) else {
            continue;
        };
        *n += 1;
        let part = format!("/xl/media/drawing_image{n}.{ext}");
        let k = u32::try_from(*n).unwrap_or(u32::MAX);
        let name = (img.name.clone().filter(|n| !n.trim().is_empty()))
            .unwrap_or_else(|| format!("Picture {k}"));
        // The frame's draw:name and svg:desc → cNvPr name / descr (§20.1.2.2.8).
        let name = bo_opc::xml::escape(&name);
        let descr = img.description.as_deref().filter(|d| !d.is_empty());
        let descr = descr.map(bo_opc::xml::escape);
        let xml = shape_put::picture_xml(k + 1, &name, &part, descr.as_deref());
        let images = vec![(part, data.clone())];
        groups.extend(object_from_ods(&geo, img, &xml, *n, images));
    }
    ws.shape_groups.extend(groups);
}

/// ODF hex colour (`RRGGBB`) of a spreadsheet colour.
fn ods_hex(wb: &Workbook, c: &bo_model::sheet::SheetColor) -> Option<String> {
    bo_sheet::color::resolve_color(c, wb.theme.as_ref())
        .map(|bo_render::Rgba(r, g, b, _)| format!("{r:02X}{g:02X}{b:02X}"))
}

/// §18.3.1.10 cfRule → §19.477 `style:condition`; `None` for rules ODF cannot express
/// (colour scales, data bars, icon sets, top 10, above average, duplicates).
fn cf_condition(rule: &bo_model::sheet::CfRule) -> Option<String> {
    let f = |i: usize| rule.formulas.get(i).map(|x| of_expr(x));
    if rule.kind == "cellIs" {
        let a = f(0)?;
        return Some(match rule.operator.as_deref().unwrap_or("between") {
            "between" => format!("cell-content-is-between({a},{})", f(1)?),
            "notBetween" => format!("cell-content-is-not-between({a},{})", f(1)?),
            "equal" => format!("cell-content()={a}"),
            "notEqual" => format!("cell-content()!={a}"),
            "greaterThan" => format!("cell-content()>{a}"),
            "lessThan" => format!("cell-content()<{a}"),
            "greaterThanOrEqual" => format!("cell-content()>={a}"),
            "lessThanOrEqual" => format!("cell-content()<={a}"),
            _ => return None,
        });
    }
    // Expression rules and the text, blank, error and date rules carry their formula.
    matches!(
        rule.kind.as_str(),
        "expression"
            | "containsText"
            | "notContainsText"
            | "beginsWith"
            | "endsWith"
            | "containsBlanks"
            | "notContainsBlanks"
            | "containsErrors"
            | "notContainsErrors"
            | "timePeriod"
    )
    .then(|| f(0).map(|x| format!("is-true-formula({x})")))
    .flatten()
}

/// The common style (`CF{dxf}`, made once) that applies differential format `dxf`.
fn cf_style_name(
    wb: &Workbook,
    doc: &mut bo_odf::SpreadsheetDoc,
    names: &mut std::collections::HashMap<u32, String>,
    dxf: u32,
) -> Option<String> {
    let d = wb.styles.dxfs.get(dxf as usize)?;
    let name = names.entry(dxf).or_insert_with(|| {
        let name = format!("CF{dxf}");
        let font = d.font.as_ref();
        let background = match &d.fill {
            Some(bo_model::sheet::Fill::Pattern(p)) if p.pattern.as_deref() != Some("none") => {
                p.bg.as_ref().or(p.fg.as_ref()).and_then(|c| ods_hex(wb, c))
            }
            _ => None,
        };
        doc.common_styles.push(bo_odf::CellStyle {
            name: name.clone(),
            bold: font.is_some_and(|f| f.bold),
            italic: font.is_some_and(|f| f.italic),
            underline: font
                .and_then(|f| f.underline.as_deref())
                .is_some_and(|u| u != "none"),
            strike: font.is_some_and(|f| f.strike),
            color: font
                .and_then(|f| f.color.as_ref())
                .and_then(|c| ods_hex(wb, c)),
            background,
            ..bo_odf::CellStyle::default()
        });
        name
    });
    Some(name.clone())
}

/// The conditional formats of a sheet as ODF style maps, adding the formats they apply as
/// common styles.
fn cf_to_ods(
    wb: &Workbook,
    ws: &Worksheet,
    doc: &mut bo_odf::SpreadsheetDoc,
    dxf_names: &mut std::collections::HashMap<u32, String>,
) -> CfBlocks {
    let mut out = Vec::new();
    for block in ws
        .conditional_formats
        .iter()
        .filter(|b| !b.pivot)
        .take(1000)
    {
        let Some(first) = block.sqref.first() else {
            continue;
        };
        let base = format!("'{}'.{}", ws.name.replace('\'', "''"), first.first);
        let mut rules: Vec<&bo_model::sheet::CfRule> = block.rules.iter().collect();
        rules.sort_by_key(|r| r.priority);
        let mut maps = Vec::new();
        for rule in rules {
            let (Some(dxf), Some(condition)) = (rule.dxf_id, cf_condition(rule)) else {
                continue;
            };
            let Some(apply) = cf_style_name(wb, doc, dxf_names, dxf) else {
                continue;
            };
            maps.push((
                rule.priority,
                bo_odf::StyleMap {
                    condition,
                    apply_style: apply,
                    base_cell: Some(base.clone()),
                },
            ));
        }
        if !maps.is_empty() {
            out.push((block.sqref.clone(), maps));
        }
    }
    out
}

/// The style name of a cell in conditional format ranges: a copy of `style` with the maps of
/// every block the cell is in (made once per style and set of blocks).
fn cf_style(
    doc: &mut bo_odf::SpreadsheetDoc,
    cf: &CfBlocks,
    cf_names: &mut std::collections::HashMap<(u32, String), String>,
    style: Option<String>,
    xf: u32,
    row: u32,
    col: u32,
) -> Option<String> {
    let at = bo_model::sheet::CellRef::new(row, col);
    let blocks: Vec<usize> = cf
        .iter()
        .enumerate()
        .filter(|(_, (ranges, _))| ranges.iter().any(|r| r.contains(at)))
        .map(|(i, _)| i)
        .collect();
    if blocks.is_empty() {
        return style;
    }
    // Block indices are per sheet: the key carries the maps' base cell through the blocks.
    let key = blocks
        .iter()
        .map(|&i| {
            format!(
                "{}#{i}",
                cf[i].1[0].1.base_cell.as_deref().unwrap_or_default()
            )
        })
        .collect::<Vec<_>>()
        .join("|");
    let name = cf_names
        .entry((xf, key))
        .or_insert_with(|| {
            let mut cs = style
                .as_deref()
                .and_then(|n| doc.styles.iter().find(|s| s.name == n))
                .cloned()
                .unwrap_or_default();
            cs.name = format!("ce{xf}_cf{}", doc.styles.len());
            // ODF applies the first matching map: order them by rule priority.
            let mut maps: Vec<&(i32, bo_odf::StyleMap)> =
                blocks.iter().flat_map(|&i| cf[i].1.iter()).collect();
            maps.sort_by_key(|(p, _)| *p);
            cs.maps = maps.into_iter().map(|(_, m)| m.clone()).collect();
            let name = cs.name.clone();
            doc.styles.push(cs);
            name
        })
        .clone();
    Some(name)
}

/// Cells (row, column) that use one set of style maps.
type CfGroup<'a> = (&'a [bo_odf::StyleMap], Vec<(u32, u32)>);

/// Splits `s` at top-level `,` or `;` (outside quotes, brackets and parentheses).
fn split_args(s: &str) -> Vec<&str> {
    let (mut depth, mut quoted, mut start) = (0i32, false, 0);
    let mut out = Vec::new();
    for (i, c) in s.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' | '[' | '{' if !quoted => depth += 1,
            ')' | ']' | '}' if !quoted => depth -= 1,
            ',' | ';' if !quoted && depth == 0 => {
                out.push(s[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(s[start..].trim());
    out
}

/// §19.477 `style:condition` → cfRule kind, operator and formulas.
fn cf_rule_from_ods(cond: &str) -> Option<(&'static str, Option<&'static str>, Vec<String>)> {
    let c = cond.trim();
    let c = c.strip_prefix("of:").unwrap_or(c).trim();
    let from = |e: &str| bo_odf::from_openformula(&format!("of:={}", e.trim()));
    if let Some(inner) = c
        .strip_prefix("is-true-formula(")
        .and_then(|x| x.strip_suffix(')'))
    {
        return Some(("expression", None, vec![from(inner)?]));
    }
    for (prefix, op) in [
        ("cell-content-is-between(", "between"),
        ("cell-content-is-not-between(", "notBetween"),
    ] {
        if let Some(inner) = c.strip_prefix(prefix).and_then(|x| x.strip_suffix(')')) {
            let args = split_args(inner);
            let [a, b] = args.as_slice() else {
                return None;
            };
            return Some(("cellIs", Some(op), vec![from(a)?, from(b)?]));
        }
    }
    let rest = c.strip_prefix("cell-content()")?.trim_start();
    let (op, v) = [
        (">=", "greaterThanOrEqual"),
        ("<=", "lessThanOrEqual"),
        ("!=", "notEqual"),
        ("=", "equal"),
        (">", "greaterThan"),
        ("<", "lessThan"),
    ]
    .iter()
    .find_map(|(sym, op)| rest.strip_prefix(sym).map(|v| (*op, v)))?;
    Some(("cellIs", Some(op), vec![from(v)?]))
}

/// The differential format of common style `style`.
fn dxf_from_ods(src: &bo_odf::SpreadsheetDoc, style: &str) -> bo_model::sheet::Dxf {
    use bo_model::sheet::{Dxf, Fill, Font};
    let cs = src.common_styles.iter().find(|s| s.name == style);
    let hex = |h: &Option<String>| {
        h.as_ref().map(|h| bo_model::sheet::SheetColor {
            rgb: Some(format!("FF{h}")),
            ..Default::default()
        })
    };
    Dxf {
        font: cs
            .filter(|s| s.bold || s.italic || s.underline || s.strike || s.color.is_some())
            .map(|s| Font {
                bold: s.bold,
                italic: s.italic,
                underline: s.underline.then(|| "single".to_owned()),
                strike: s.strike,
                color: hex(&s.color),
                ..Font::default()
            }),
        fill: cs.and_then(|s| hex(&s.background)).map(|c| {
            Fill::Pattern(bo_model::sheet::PatternFill {
                bg: Some(c),
                ..Default::default()
            })
        }),
        ..Dxf::default()
    }
}

/// Cells whose style has `style:map` children → conditional format blocks, one per distinct set
/// of maps; the applied common styles become `dxf` formats.
fn cf_from_ods(
    src: &bo_odf::SpreadsheetDoc,
    os: &bo_odf::Sheet,
    ws: &mut Worksheet,
    dxfs: &mut Vec<bo_model::sheet::Dxf>,
) {
    use bo_model::sheet::{CellRange, CellRef, CfRule, ConditionalFormat};
    // A file that has the richer form has every rule in it.
    if src.sheets.iter().any(|s| !s.cond_formats.is_empty()) {
        let mut ids: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
        ods_cond::formats_from_ods(&os.cond_formats, ws, &mut |style| {
            if let Some(&id) = ids.get(style) {
                return Some(id);
            }
            let id = u32::try_from(dxfs.len()).ok()?;
            dxfs.push(dxf_from_ods(src, style));
            ids.insert(style.to_owned(), id);
            Some(id)
        });
        return;
    }
    let styles: std::collections::HashMap<&str, &bo_odf::CellStyle> = src
        .styles
        .iter()
        .filter(|s| !s.maps.is_empty())
        .map(|s| (s.name.as_str(), s))
        .collect();
    if styles.is_empty() {
        return;
    }
    // Cells by the maps they use, in sheet order.
    let mut groups: Vec<CfGroup<'_>> = Vec::new();
    for c in &os.cells {
        let Some(st) = c.style.as_deref().and_then(|n| styles.get(n)) else {
            continue;
        };
        if let Some(i) = groups.iter().position(|(m, _)| *m == st.maps.as_slice()) {
            groups[i].1.push((c.row, c.col));
        } else if groups.len() < 1000 {
            groups.push((&st.maps, vec![(c.row, c.col)]));
        }
    }
    let mut dxf_ids: std::collections::HashMap<&str, u32> = std::collections::HashMap::new();
    let mut priority = 0;
    for (maps, mut cells) in groups {
        cells.sort_unstable();
        // Runs along rows, then runs of rows with the same columns.
        let mut runs: Vec<CellRange> = Vec::new();
        for (r, c) in cells {
            match runs.last_mut() {
                Some(l) if l.first.row == r && l.last.col + 1 == c => l.last.col = c,
                _ => runs.push(CellRange::single(CellRef::new(r, c))),
            }
        }
        let mut sqref: Vec<CellRange> = Vec::new();
        for run in runs {
            match sqref.iter_mut().rev().find(|s| {
                s.first.col == run.first.col
                    && s.last.col == run.last.col
                    && s.last.row + 1 == run.first.row
            }) {
                Some(s) => s.last.row = run.last.row,
                None => sqref.push(run),
            }
        }
        // Relative references count from the base cell: keep it the first cell of the ranges.
        if let Some(base) = maps
            .first()
            .and_then(|m| m.base_cell.as_deref())
            .and_then(|b| bo_odf::odf_ranges(b).into_iter().next())
            .and_then(|(_, r)| CellRef::parse(&r))
        {
            if sqref.first().is_none_or(|f| f.first != base) {
                sqref.insert(0, CellRange::single(base));
            }
        }
        let mut rules = Vec::new();
        for m in maps {
            let Some((kind, operator, formulas)) = cf_rule_from_ods(&m.condition) else {
                continue;
            };
            let dxf_id = if let Some(&id) = dxf_ids.get(m.apply_style.as_str()) {
                id
            } else {
                let dxf = dxf_from_ods(src, &m.apply_style);
                let Ok(id) = u32::try_from(dxfs.len()) else {
                    continue;
                };
                dxfs.push(dxf);
                dxf_ids.insert(&m.apply_style, id);
                id
            };
            priority += 1;
            rules.push(CfRule {
                kind: kind.to_owned(),
                priority,
                dxf_id: Some(dxf_id),
                operator: operator.map(str::to_owned),
                formulas,
                ..CfRule::default()
            });
        }
        // Only the first matching map applies in ODF.
        if rules.len() > 1 {
            for r in &mut rules {
                r.stop_if_true = true;
            }
        }
        if !rules.is_empty() {
            ws.conditional_formats.push(ConditionalFormat {
                sqref,
                rules,
                ..ConditionalFormat::default()
            });
        }
    }
}

/// The workbook in the clear; `None`: it is. An encrypted package, or a `.xls` whose stream is
/// enciphered. Without a password the one built into the format is tried first.
fn decrypt_workbook(bytes: &[u8], password: Option<&str>) -> Result<Option<Vec<u8>>> {
    let password = password.filter(|p| !p.is_empty());
    let pw = password.unwrap_or(bo_crypto::DEFAULT_PASSWORD);
    let out = crate::decrypt_package(bytes, Some(pw)).and_then(|plain| match plain {
        None if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) => bo_crypto::decrypt_xls(bytes, pw)
            .map_err(|e| match e {
                bo_crypto::CryptoError::WrongPassword => EngineError::WrongPassword,
                other => EngineError::Crypto(other.to_string()),
            }),
        plain => Ok(plain),
    });
    match out {
        Err(EngineError::WrongPassword) if password.is_none() => Err(EngineError::PasswordRequired),
        out => out,
    }
}

/// The digest algorithm LibreOffice gives Excel's 16-bit password verifier ([MS-OFFCRYPTO]
/// §2.3.7.1), stored big-endian.
const LEGACY_HASH_URI: &str = "http://docs.oasis-open.org/office/ns/table/legacy-hash-excel";
/// An iterated, salted OOXML password hash (§18.3.1.85 algorithmName / hashValue / saltValue /
/// spinCount) kept as a URN, as ODF has no such digest: `{prefix}{algorithm}:{spin}:{salt}`.
const OOXML_HASH_URN: &str = "urn:x-bluestar:ooxml-password-hash:";

/// Protection attribute names: `algorithmName` or, with `prefix` "workbook",
/// `workbookAlgorithmName`.
fn protection_key(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        return name.to_owned();
    }
    let mut c = name.chars();
    let first = c.next().map(|f| f.to_ascii_uppercase()).unwrap_or_default();
    format!("{prefix}{first}{}", c.as_str())
}

/// The password digest of sheet or workbook protection attributes.
fn protection_to_ods(a: &protect::Attrs, legacy: &str, prefix: &str) -> bo_odf::Protection {
    use base64::Engine as _;
    let get = |n: &str| protect::get(a, &protection_key(prefix, n));
    if let (Some(alg), Some(hash), Some(salt)) =
        (get("algorithmName"), get("hashValue"), get("saltValue"))
    {
        let spin = get("spinCount").unwrap_or("0").trim();
        return bo_odf::Protection {
            key: Some(hash.to_owned()),
            algorithm: Some(format!("{OOXML_HASH_URN}{alg}:{spin}:{salt}")),
        };
    }
    match protect::get(a, legacy).and_then(|h| u16::from_str_radix(h.trim(), 16).ok()) {
        Some(h) => bo_odf::Protection {
            key: Some(base64::engine::general_purpose::STANDARD.encode(h.to_be_bytes())),
            algorithm: Some(LEGACY_HASH_URI.to_owned()),
        },
        None => bo_odf::Protection::default(),
    }
}

/// The inverse of [`protection_to_ods`]; digests of other algorithms are not kept (the
/// protection stays, without a password).
fn protection_from_ods(p: &bo_odf::Protection, legacy: &str, prefix: &str) -> protect::Attrs {
    use base64::Engine as _;
    let (Some(key), Some(alg)) = (p.key.as_deref(), p.algorithm.as_deref()) else {
        return Vec::new();
    };
    if alg == LEGACY_HASH_URI {
        return base64::engine::general_purpose::STANDARD
            .decode(key.trim())
            .ok()
            .and_then(|b| <[u8; 2]>::try_from(b.as_slice()).ok())
            .map(|b| vec![(legacy.to_owned(), format!("{:04X}", u16::from_be_bytes(b)))])
            .unwrap_or_default();
    }
    let Some(rest) = alg.strip_prefix(OOXML_HASH_URN) else {
        return Vec::new();
    };
    let mut parts = rest.splitn(3, ':');
    let (Some(name), Some(spin), Some(salt)) = (parts.next(), parts.next(), parts.next()) else {
        return Vec::new();
    };
    if spin.parse::<u32>().is_err() {
        return Vec::new();
    }
    let k = |n: &str| protection_key(prefix, n);
    vec![
        (k("algorithmName"), name.to_owned()),
        (k("hashValue"), key.to_owned()),
        (k("saltValue"), salt.to_owned()),
        (k("spinCount"), spin.to_owned()),
    ]
}

/// An A1 formula (no `=`) as an OpenFormula expression without the `of:=` prefix.
fn of_expr(f: &str) -> String {
    let of = bo_odf::to_openformula(f.trim().trim_start_matches('='));
    of.strip_prefix("of:=").unwrap_or(&of).to_owned()
}

/// §18.3.1.32 dataValidation rules of sheet `si` → ODF content validations and their cells.
fn validations_to_ods(
    si: usize,
    ws: &Worksheet,
    doc: &mut bo_odf::SpreadsheetDoc,
    sheet: &mut bo_odf::Sheet,
) {
    for (i, dv) in ws.data_validations.iter().enumerate() {
        let Some(first) = dv.sqref.first() else {
            continue;
        };
        let name = format!("val{}_{}", si + 1, i + 1);
        let kind = dv
            .kind
            .clone()
            .filter(|k| k != "none")
            .unwrap_or_else(|| "any".into());
        let (formula1, list_items) = match dv.formula1.as_deref().map(str::trim) {
            // A list given in the rule: "a,b,c".
            Some(f) if kind == "list" && f.starts_with('"') => (
                None,
                f.trim_matches('"').split(',').map(str::to_owned).collect(),
            ),
            Some(f) if !f.is_empty() => (Some(of_expr(f)), Vec::new()),
            _ => (None, Vec::new()),
        };
        let text = |t: &Option<String>| t.clone().unwrap_or_default();
        doc.validations.push(bo_odf::ContentValidation {
            name: name.clone(),
            kind,
            operator: dv.operator.clone().unwrap_or_else(|| "between".into()),
            formula1,
            formula2: dv.formula2.as_deref().map(of_expr),
            list_items,
            allow_empty: dv.allow_blank,
            // §18.3.1.32 showDropDown = true hides the in-cell list.
            show_list: !dv.show_drop_down,
            base: Some(format!("'{}'.{}", ws.name.replace('\'', "''"), first.first)),
            help: (dv.prompt.is_some() || dv.prompt_title.is_some()).then(|| {
                bo_odf::ValidationMessage {
                    title: text(&dv.prompt_title),
                    text: text(&dv.prompt),
                    display: dv.show_input_message,
                    kind: String::new(),
                }
            }),
            error: (dv.error.is_some() || dv.error_title.is_some() || dv.show_error_message).then(
                || bo_odf::ValidationMessage {
                    title: text(&dv.error_title),
                    text: text(&dv.error),
                    display: dv.show_error_message,
                    kind: dv.error_style.clone().unwrap_or_else(|| "stop".into()),
                },
            ),
        });
        for r in &dv.sqref {
            sheet.validations.push(bo_odf::ValidationArea {
                row: r.first.row,
                col: r.first.col,
                rows: r.last.row - r.first.row + 1,
                cols: r.last.col - r.first.col + 1,
                name: name.clone(),
            });
        }
    }
}

/// The cells of an `.ods` sheet that name a content validation → data validation rules.
fn validations_from_ods(src: &bo_odf::SpreadsheetDoc, os: &bo_odf::Sheet, ws: &mut Worksheet) {
    use bo_model::sheet::{CellRange, CellRef, DataValidation};
    let mut order: Vec<&str> = Vec::new();
    let mut ranges: std::collections::HashMap<&str, Vec<CellRange>> =
        std::collections::HashMap::new();
    for a in &os.validations {
        if !ranges.contains_key(a.name.as_str()) {
            order.push(&a.name);
        }
        ranges.entry(&a.name).or_default().push(CellRange::new(
            CellRef::new(a.row, a.col),
            CellRef::new(a.row + a.rows - 1, a.col + a.cols - 1),
        ));
    }
    let from = |e: &str| bo_odf::from_openformula(&format!("of:={e}"));
    for name in order {
        let Some(v) = src.validations.iter().find(|v| v.name == name) else {
            continue;
        };
        let formula1 = if v.list_items.is_empty() {
            v.formula1.as_deref().and_then(from)
        } else {
            Some(format!("\"{}\"", v.list_items.join(",")))
        };
        let help = v.help.as_ref();
        let err = v.error.as_ref();
        let opt = |s: Option<&String>| s.filter(|t| !t.is_empty()).cloned();
        ws.data_validations.push(DataValidation {
            sqref: ranges.remove(name).unwrap_or_default(),
            kind: (v.kind != "any").then(|| v.kind.clone()),
            operator: (v.kind != "list" && v.kind != "custom" && v.operator != "between")
                .then(|| v.operator.clone()),
            allow_blank: v.allow_empty,
            show_input_message: help.is_some_and(|h| h.display),
            show_error_message: err.is_some_and(|e| e.display),
            show_drop_down: !v.show_list,
            error_style: err.map(|e| e.kind.clone()).filter(|k| k != "stop"),
            error_title: opt(err.map(|e| &e.title)),
            error: opt(err.map(|e| &e.text)),
            prompt_title: opt(help.map(|h| &h.title)),
            prompt: opt(help.map(|h| &h.text)),
            formula1,
            formula2: v.formula2.as_deref().and_then(from),
            ..DataValidation::default()
        });
    }
}

/// §18.3.1.47 hyperlinks by cell as ODF `xlink:href` values: the URL, or `#Sheet.A1` for a
/// place in the workbook (at most 10 000 cells a link).
fn ods_links(ws: &Worksheet) -> std::collections::HashMap<(u32, u32), (String, Option<String>)> {
    let mut out = std::collections::HashMap::new();
    for h in &ws.hyperlinks {
        let href = match (&h.target, &h.location) {
            (Some(t), _) if !t.is_empty() => t.clone(),
            (_, Some(l)) if !l.is_empty() => match l.rsplit_once('!') {
                Some((sheet, cell)) => format!("#{sheet}.{cell}"),
                None => format!("#{l}"),
            },
            _ => continue,
        };
        let r = &h.range;
        let mut n = 0;
        'cells: for row in r.first.row..=r.last.row {
            for col in r.first.col..=r.last.col {
                if n >= 10_000 {
                    break 'cells;
                }
                out.entry((row, col))
                    .or_insert_with(|| (href.clone(), h.tooltip.clone()));
                n += 1;
            }
        }
    }
    out
}

/// An ODF `xlink:href` → a hyperlink on one cell.
fn link_from_ods(row: u32, col: u32, href: &str) -> bo_model::sheet::Hyperlink {
    use bo_model::sheet::{CellRange, CellRef};
    let cell = CellRef::new(row, col);
    let (target, location) = match href.strip_prefix('#') {
        Some(place) => (
            None,
            Some(match place.rsplit_once('.') {
                Some((sheet, cell)) => format!("{sheet}!{cell}"),
                None => place.to_owned(),
            }),
        ),
        None => (Some(href.to_owned()), None),
    };
    bo_model::sheet::Hyperlink {
        range: CellRange::new(cell, cell),
        target,
        location,
        display: None,
        tooltip: None,
    }
}

/// Maximum digit width in pixels of the workbook's default font, by its size (§18.3.1.13);
/// the font is not measured here.
fn default_digit_px(wb: &Workbook) -> f64 {
    let size = wb.styles.fonts.first().and_then(|f| f.size).unwrap_or(11.0);
    (size * 7.0 / 11.0).round().max(1.0)
}

/// Most rows given a height or hidden from one `.ods` sheet (rows beyond keep the default).
const ODS_MAX_ROW_INFOS: u32 = 1 << 17;

/// `.ods` column widths, fixed row heights, hidden rows/columns, merged areas, comments,
/// visibility and frozen panes → the sheet.
/// §18.3.1.73 row / §18.3.1.13 col outline: the row below (column right of) a hidden group is
/// its summary and is marked collapsed; `sheetFormatPr` records the deepest levels.
fn outline_from_ods(os: &bo_odf::Sheet, ws: &mut Worksheet) {
    use bo_model::sheet::ColInfo;
    ws.format.outline_level_row = os.rows.iter().map(|r| r.level).max().unwrap_or(0);
    ws.format.outline_level_col = os.columns.iter().map(|c| c.level).max().unwrap_or(0);
    for r in os.rows.iter().filter(|r| r.hidden && r.level > 0) {
        let below = r.first.saturating_add(r.count);
        let next = ws.rows.get(&below).map_or(0, |i| i.outline_level);
        if next < r.level && below < bo_model::sheet::MAX_ROWS {
            ws.rows.entry(below).or_default().collapsed = true;
        }
    }
    let hidden: Vec<(u32, u8)> = os
        .columns
        .iter()
        .filter(|c| c.hidden && c.level > 0)
        .map(|c| (c.first.saturating_add(c.count), c.level))
        .collect();
    for (right, level) in hidden {
        let next = ws
            .cols
            .iter()
            .find(|c| c.min <= right && right <= c.max)
            .map_or(0, |c| c.outline_level);
        if next >= level || right >= bo_model::sheet::MAX_COLS {
            continue;
        }
        if let Some(c) = ws
            .cols
            .iter_mut()
            .find(|c| c.min == right && c.max == right)
        {
            c.collapsed = true;
        } else if !ws.cols.iter().any(|c| c.min <= right && right <= c.max) {
            ws.cols.push(ColInfo {
                min: right,
                max: right,
                collapsed: true,
                ..ColInfo::default()
            });
            ws.cols.sort_by_key(|c| c.min);
        }
    }
}

fn ods_axes_to_sheet(os: &bo_odf::Sheet, ws: &mut Worksheet) {
    use bo_model::sheet::{CellRange, CellRef, ColInfo, RowInfo};
    // §18.3.1.13 widths in characters of a 7 px digit (the 11 pt default font).
    let mdw = 7.0;
    for c in &os.columns {
        ws.cols.push(ColInfo {
            min: c.first,
            max: c.first + c.count - 1,
            width: c
                .width
                .map(|pt| ((pt / 0.75) / mdw * 256.0).trunc() / 256.0),
            custom_width: c.width.is_some(),
            hidden: c.hidden,
            outline_level: c.level,
            ..ColInfo::default()
        });
    }
    let mut budget = ODS_MAX_ROW_INFOS;
    for r in &os.rows {
        let n = r.count.min(budget);
        budget -= n;
        for row in r.first..r.first + n {
            ws.rows.insert(
                row,
                RowInfo {
                    height: r.height,
                    custom_height: r.height.is_some(),
                    hidden: r.hidden,
                    outline_level: r.level,
                    ..RowInfo::default()
                },
            );
        }
    }
    outline_from_ods(os, ws);
    if os.hidden {
        ws.state = bo_model::sheet::SheetState::Hidden;
    }
    if os.zoom.is_some() || os.hide_grid || os.hide_headers || os.active || os.rtl {
        if ws.views.is_empty() {
            ws.views.push(bo_model::sheet::SheetView::default());
        }
        let v = &mut ws.views[0];
        v.zoom_scale = os.zoom;
        v.show_grid_lines = os.hide_grid.then_some(false);
        v.show_headers = os.hide_headers.then_some(false);
        v.tab_selected = os.active;
        v.right_to_left = os.rtl;
    }
    ws.props.tab_color = os.tab_color.as_ref().map(|h| bo_model::sheet::SheetColor {
        rgb: Some(format!("FF{h}")),
        ..Default::default()
    });
    if let Some((cols, rows)) = os.freeze {
        let active = match (cols > 0, rows > 0) {
            (true, true) => "bottomRight",
            (false, true) => "bottomLeft",
            _ => "topRight",
        };
        if ws.views.is_empty() {
            ws.views.push(bo_model::sheet::SheetView::default());
        }
        ws.views[0].pane = Some(bo_model::sheet::Pane {
            x_split: f64::from(cols),
            y_split: f64::from(rows),
            top_left_cell: Some(CellRef::new(rows, cols).to_string()),
            active_pane: Some(active.to_owned()),
            state: bo_model::sheet::PaneState::Frozen,
        });
    }
    ws.merges.extend(os.merges.iter().map(|m| {
        CellRange::new(
            CellRef::new(m.row, m.col),
            CellRef::new(m.row + m.rows - 1, m.col + m.cols - 1),
        )
    }));
}

/// The sheet's custom column widths, fixed row heights, hidden rows/columns, merged areas,
/// comments and visibility.
fn sheet_axes_to_ods(wb: &Workbook, ws: &Worksheet, out: &mut bo_odf::Sheet) {
    let mdw = default_digit_px(wb);
    let mut cols: Vec<_> = ws
        .cols
        .iter()
        .filter(|c| c.min <= c.max && (c.width.is_some() || c.hidden || c.outline_level > 0))
        .collect();
    cols.sort_by_key(|c| c.min);
    let mut next = 0;
    for c in cols {
        let first = c.min.max(next);
        if first > c.max {
            continue;
        }
        // §18.3.1.13: pixels = trunc(((256·width + trunc(128/mdw)) / 256) · mdw).
        let width = c.width.map(|w| {
            (((256.0 * w + (128.0 / mdw).trunc()) / 256.0) * mdw)
                .trunc()
                .max(0.0)
                * 0.75
        });
        out.columns.push(bo_odf::ColumnRange {
            first,
            count: c.max - first + 1,
            width,
            hidden: c.hidden,
            level: c.outline_level,
        });
        next = c.max + 1;
    }
    for (&row, info) in &ws.rows {
        let height = info.height.filter(|_| info.custom_height);
        let level = info.outline_level;
        if height.is_none() && !info.hidden && level == 0 {
            continue;
        }
        match out.rows.last_mut() {
            Some(last)
                if last.first + last.count == row
                    && last.height == height
                    && last.hidden == info.hidden
                    && last.level == level =>
            {
                last.count += 1;
            }
            _ => out.rows.push(bo_odf::RowRange {
                first: row,
                count: 1,
                height,
                hidden: info.hidden,
                level,
            }),
        }
    }
    out.hidden = ws.state != bo_model::sheet::SheetState::Visible;
    // §18.3.1.66 pane with state="frozen": xSplit columns, ySplit rows.
    out.freeze = ws
        .views
        .first()
        .and_then(|v| v.pane.as_ref())
        .filter(|p| p.state == bo_model::sheet::PaneState::Frozen)
        .map(|p| (p.x_split.max(0.0) as u32, p.y_split.max(0.0) as u32))
        .filter(|f| f.0 > 0 || f.1 > 0);
    // §18.3.1.87 sheetView zoomScale, showGridLines, showRowColHeaders, tabSelected and
    // §18.3.1.93 tabColor → view settings.
    if let Some(v) = ws.views.first() {
        out.zoom = v.zoom_scale.filter(|&z| z != 100);
        out.hide_grid = v.show_grid_lines == Some(false);
        out.hide_headers = v.show_headers == Some(false);
        out.active = v.tab_selected;
        out.rtl = v.right_to_left;
    }
    out.tab_color = ws.props.tab_color.as_ref().and_then(|c| ods_hex(wb, c));
    out.merges = ws
        .merges
        .iter()
        .map(|m| bo_odf::MergedRange {
            row: m.first.row,
            col: m.first.col,
            rows: m.last.row - m.first.row + 1,
            cols: m.last.col - m.first.col + 1,
        })
        .collect();
}

/// Maps a workbook to the ODF spreadsheet model: values, formulas in
/// OpenFormula (ODF 1.3 Part 4, `of:` namespace), one automatic cell style
/// per cell format in use (font, colours, fill, alignment, wrapping), column
/// widths, fixed row heights, hidden rows and columns and merged areas.
pub fn workbook_to_ods(wb: &Workbook, locale: &Locale) -> bo_odf::SpreadsheetDoc {
    use bo_odf::CellValue as O;
    let ranges = bo_xlsx::implicit::ranges(wb);
    let mut doc = bo_odf::SpreadsheetDoc::default();
    let mut names: std::collections::HashMap<u32, Option<String>> =
        std::collections::HashMap::new();
    let mut dxf_names: std::collections::HashMap<u32, String> = std::collections::HashMap::new();
    // §18.2.29 workbookProtection lockStructure → table:structure-protected.
    doc.structure_protection = protect::find(&wb.unknown, "workbookProtection")
        .map(|i| protect::parse_attrs(&wb.unknown[i].xml))
        .filter(|a| protect::flag(a, "lockStructure", false))
        .map(|a| protection_to_ods(&a, "workbookPassword", "workbook"));
    let mut cf_names: std::collections::HashMap<(u32, String), String> =
        std::collections::HashMap::new();
    for (si, ws) in wb.sheets.iter().enumerate() {
        let cf = cf_to_ods(wb, ws, &mut doc, &mut dxf_names);
        let mut sheet = bo_odf::Sheet {
            name: ws.name.clone(),
            ..bo_odf::Sheet::default()
        };
        sheet_axes_to_ods(wb, ws, &mut sheet);
        pictures_to_ods(wb, si, &mut doc, &mut sheet);
        charts_to_ods(wb, si, &mut sheet);
        notes_cmd::to_ods(wb, ws, &mut sheet);
        shapes_to_ods(wb, si, &mut sheet);
        validations_to_ods(si, ws, &mut doc, &mut sheet);
        sheet.page = page_to_ods(ws);
        let starts = |list: &[u32]| list.iter().map(|n| n.saturating_add(1)).collect();
        sheet.row_breaks = starts(&ws.page_setup.row_breaks);
        sheet.col_breaks = starts(&ws.page_setup.col_breaks);
        sheet.sparklines = ods_extra::sparklines_to_ods(wb, ws);
        // §18.3.1.85 sheetProtection → table:protected.
        sheet.protection = protect::find(&ws.unknown, "sheetProtection")
            .map(|i| protect::parse_attrs(&ws.unknown[i].xml))
            .filter(|a| protect::flag(a, "sheet", false))
            .map(|a| protection_to_ods(&a, "password", ""));
        // §18.2.6 _xlnm.Print_Titles → §9.1.7 table:table-header-rows / -columns.
        (sheet.title_rows, sheet.title_cols) =
            (ws.print_titles.as_deref()).map_or((None, None), print::parse_titles);
        sheet.cond_formats = ods_cond::formats_to_ods(wb, ws, &mut |dxf| {
            cf_style_name(wb, &mut doc, &mut dxf_names, dxf)
        });
        // §18.2.6 _xlnm.Print_Area → §19.690 table:print-ranges.
        sheet.print_ranges = ws
            .print_area
            .as_deref()
            .map(|p| bo_odf::a1_to_odf_ranges(p, &ws.name))
            .filter(|p| !p.is_empty());
        // §18.3.1.2 autoFilter → §9.4.15 table:database-range with filter buttons.
        if let Some(af) = &ws.auto_filter {
            doc.database_ranges.push(bo_odf::DatabaseRange {
                name: format!("__Anonymous_Sheet_DB__{si}"),
                target: bo_odf::a1_to_odf_ranges(&af.range.to_string(), &ws.name),
                filter_buttons: true,
                filter: filter_to_ods(af),
                // §18.3.1.92 sortState by value on rows → §9.5.7 table:sort.
                sort: af
                    .sort_state
                    .as_ref()
                    .filter(|s| !s.column_sort)
                    .map(|s| {
                        s.conditions
                            .iter()
                            .filter(|c| c.sort_by.as_deref().is_none_or(|b| b == "value"))
                            .filter_map(|c| {
                                let f = c.range.first.col.checked_sub(af.range.first.col)?;
                                Some((f, c.descending))
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                sort_case_sensitive: af.sort_state.as_ref().is_some_and(|s| s.case_sensitive),
                ..Default::default()
            });
        }
        // §18.5 tables → named §9.4.15 table:database-ranges (the totals row stays as cells;
        // ODF has no table styles).
        for t in &ws.tables {
            let totals = t.totals_row_count.unwrap_or(0);
            let mut range = t.range;
            range.last.row = range.last.row.saturating_sub(totals).max(range.first.row);
            doc.database_ranges.push(bo_odf::DatabaseRange {
                name: t.name.clone(),
                target: bo_odf::a1_to_odf_ranges(&range.to_string(), &ws.name),
                filter_buttons: t.auto_filter.is_some(),
                without_header: t.header_row_count == Some(0),
                totals_row: totals == 1,
                // §18.5.1.2 table autoFilter criteria → §9.5.2 table:filter.
                filter: t
                    .auto_filter
                    .as_deref()
                    .and_then(bo_xlsx::parse_auto_filter_xml)
                    .map(|af| filter_to_ods(&af))
                    .unwrap_or_default(),
                ..Default::default()
            });
        }
        let links = ods_links(ws);
        for (&(row, col), c) in &ws.cells {
            let value = match &c.value {
                CellValue::Number(n) => ods_number(wb, c.style, *n, locale),
                CellValue::Bool(b) => O::Boolean(*b),
                CellValue::Empty if c.formula.is_none() && c.style == 0 => continue,
                CellValue::Empty => O::String(String::new()),
                CellValue::Text(t) => O::String(t.clone()),
                CellValue::RichText(_) => O::String(c.value.as_text().unwrap_or_default()),
                // Dates and errors as displayed.
                _ => O::String(format_cell(wb, c, locale).text),
            };
            let style = names
                .entry(c.style)
                .or_insert_with(|| {
                    if c.style == 0 {
                        return None;
                    }
                    let st = bo_sheet::style::format_state(wb, si, row, col, locale);
                    let def = bo_sheet::style::format_state(&Workbook::new(), 0, 0, 0, locale);
                    let (fill, mixed) = ods_extra::fill_to_ods(wb, c.style).unzip();
                    let cs = bo_odf::CellStyle {
                        fill,
                        name: format!("ce{}", c.style),
                        bold: st.bold,
                        italic: st.italic,
                        underline: !st.underline.is_empty() && st.underline != "none",
                        font: (st.font_name != def.font_name).then(|| st.font_name.clone()),
                        size: ((st.font_size - def.font_size).abs() > f64::EPSILON)
                            .then_some(st.font_size),
                        color: (!st.font_color.is_empty()).then(|| st.font_color.clone()),
                        background: mixed
                            .or_else(|| (!st.fill_color.is_empty()).then(|| st.fill_color.clone())),
                        align: match st.h_align.as_str() {
                            "center" | "centerContinuous" => Some("center".into()),
                            "right" => Some("end".into()),
                            "justify" | "distributed" => Some("justify".into()),
                            "left" => Some("start".into()),
                            _ => None,
                        },
                        wrap: st.wrap,
                        v_align: match st.v_align.as_str() {
                            "top" => Some("top".into()),
                            "center" | "justify" | "distributed" => Some("middle".into()),
                            "bottom" => Some("bottom".into()),
                            _ => None,
                        },
                        data_style: {
                            let code = st.num_fmt.trim();
                            (!code.is_empty() && !code.eq_ignore_ascii_case("general")).then(|| {
                                let name = format!("N{}", c.style);
                                doc.number_styles.push(bo_odf::NumberStyle {
                                    name: name.clone(),
                                    code: code.to_owned(),
                                });
                                name
                            })
                        },
                        strike: st.strike,
                        // §18.8.1 textRotation: 1–90 up, 91–180 down (−1…−90°), 255 stacked.
                        rotation: match st.rotation {
                            r @ 1..=90 => Some(r),
                            r @ 91..=180 => Some(360 - (r - 90)),
                            _ => None,
                        },
                        stacked: st.rotation == 255,
                        // One indent level ≈ 10 pt.
                        indent: (st.indent > 0).then(|| f64::from(st.indent) * 10.0),
                        shrink: st.shrink,
                        unlocked: !st.locked,
                        formula_hidden: st.formula_hidden,
                        borders: ods_borders(wb, c.style).0,
                        diagonals: ods_borders(wb, c.style).1,
                        maps: Vec::new(),
                    };
                    let name = cs.name.clone();
                    doc.styles.push(cs);
                    Some(name)
                })
                .clone();
            // Cells in conditional format ranges use a copy of their style with the maps.
            let style = cf_style(&mut doc, &cf, &mut cf_names, style, c.style, row, col);
            let spans = match &c.value {
                CellValue::RichText(runs) => spans_to_ods(wb, &mut doc, runs),
                _ => Vec::new(),
            };
            let formula = (c.formula.as_ref())
                .filter(|f| !f.text.is_empty())
                .map(|f| bo_xlsx::implicit::saved(f, (row, col), &ranges));
            sheet.cells.push(bo_odf::Cell {
                spans,
                row,
                col,
                value,
                formula: formula.as_ref().map(|f| bo_odf::to_openformula(&f.text)),
                matrix: formula.as_ref().and_then(|f| {
                    let FormulaKind::Array { range } = &f.kind else {
                        return None;
                    };
                    let r = CellRange::parse(range)?;
                    Some(bo_odf::Matrix {
                        rows: r.last.row - r.first.row + 1,
                        cols: r.last.col - r.first.col + 1,
                        spills: f.dynamic,
                    })
                }),
                style,
                link: links.get(&(row, col)).map(|l| l.0.clone()),
                link_title: links.get(&(row, col)).and_then(|l| l.1.clone()),
            });
        }
        doc.sheets.push(sheet);
    }
    // §18.2.5 definedName → §9.4.13 table:named-expression (built-in `_xlnm.*` names are not
    // names in ODF).
    doc.names = wb
        .defined_names
        .iter()
        .filter(|n| !n.name.starts_with("_xlnm.") && !n.formula.trim().is_empty())
        .map(|n| bo_odf::NamedExpression {
            name: n.name.clone(),
            expression: bo_odf::to_openformula(n.formula.trim().trim_start_matches('=')),
            sheet: n.local_sheet.map(|i| i as usize),
        })
        .collect();
    doc.data_pilots = pivots_to_ods(wb);
    doc
}

/// Text of a pivot item for `table:selected-page`.
fn pivot_item_text(v: &bo_model::sheet::CellValue) -> String {
    use bo_model::sheet::CellValue as V;
    match v {
        V::Number(n) => n.to_string(),
        V::Text(t) | V::Date(t) => t.clone(),
        V::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        _ => String::new(),
    }
}

/// Pivot tables over a worksheet range (§18.10.1.73, §18.10.1.98 worksheetSource) →
/// DataPilot tables (ODF 1.3 Part 3, §9.6): row, column, value (with the summary function)
/// and report filter fields (the one selected item) by their column labels, grand totals and
/// the data layout field. Calculated and grouping fields, external sources and the report
/// layout are not kept; the report cells themselves are written as cells.
fn pivots_to_ods(wb: &Workbook) -> Vec<bo_odf::DataPilotTable> {
    use bo_odf::DataPilotField as F;
    let mut out = Vec::new();
    for ws in &wb.sheets {
        for p in &ws.pivots {
            let Some(cache) = wb.pivot_caches.iter().find(|c| c.cache_id == p.cache_id) else {
                continue;
            };
            // The source range: `sheet` + `ref`, or a table by name.
            let source = match (&cache.source_sheet, &cache.source_ref, &cache.source_name) {
                (Some(sheet), Some(r), _) => Some((sheet.clone(), r.clone())),
                (_, _, Some(name)) => wb.sheets.iter().find_map(|w| {
                    w.tables
                        .iter()
                        .find(|t| bo_formula::same_name(&t.name, name))
                        .map(|t| (w.name.clone(), t.range.to_string()))
                }),
                _ => None,
            };
            let Some((src_sheet, src_ref)) = source else {
                continue;
            };
            let name_of = |i: u32| {
                cache
                    .fields
                    .get(i as usize)
                    .filter(|f| !f.derived && f.formula.is_none())
                    .map(|f| f.name.clone())
            };
            let mut fields = Vec::new();
            for (list, orientation) in [(&p.rows, "row"), (&p.cols, "column")] {
                fields.extend(list.iter().filter_map(|&i| name_of(i)).map(|n| F {
                    source: n,
                    orientation: orientation.into(),
                    ..F::default()
                }));
            }
            for f in &p.filters {
                if let Some(n) = name_of(f.field) {
                    fields.push(F {
                        source: n,
                        orientation: "page".into(),
                        selected_page: match f.selected.as_slice() {
                            [one] => pivot_item_text(one),
                            _ => String::new(),
                        },
                        ..F::default()
                    });
                }
            }
            let values: Vec<F> = p
                .values
                .iter()
                .filter_map(|v| {
                    Some(F {
                        source: name_of(v.field)?,
                        orientation: "data".into(),
                        // ST_DataConsolidateFunction → §19.643 table:function.
                        function: Some(v.function.as_str().to_ascii_lowercase()),
                        ..F::default()
                    })
                })
                .collect();
            if values.len() > 1 {
                fields.push(F {
                    orientation: if p.data_on_rows { "row" } else { "column" }.into(),
                    data_layout: true,
                    ..F::default()
                });
            }
            fields.extend(values);
            if fields.is_empty() {
                continue;
            }
            let target = bo_sheet::pivot::occupied(p);
            out.push(bo_odf::DataPilotTable {
                name: p.name.clone(),
                target: bo_odf::a1_to_odf_ranges(&target.to_string(), &ws.name),
                source: bo_odf::a1_to_odf_ranges(&src_ref, &src_sheet),
                grand_total: Some(
                    match (p.row_grand_totals, p.col_grand_totals) {
                        (true, true) => "both",
                        (true, false) => "row",
                        (false, true) => "column",
                        (false, false) => "none",
                    }
                    .into(),
                ),
                fields,
            });
        }
    }
    out
}

/// DataPilot tables over a cell range → pivot tables built anew from the source cells at the
/// top-left of their target (at most 100, over at most 2 million source cells in all).
fn pivots_from_ods(src: &bo_odf::SpreadsheetDoc, wb: &mut Workbook) {
    use bo_model::sheet::{CellRange, CellValue, PivotDataField, PivotFilter, PivotFunction};
    let mut cells_left: u64 = 2_000_000;
    let locate = |list: &str, wb: &Workbook| -> Option<(usize, CellRange)> {
        let (Some(sheet), r) = bo_odf::odf_ranges(list).into_iter().next()? else {
            return None;
        };
        let si = wb.sheets.iter().position(|w| w.name == sheet)?;
        Some((si, CellRange::parse(&r)?))
    };
    for dp in src.data_pilots.iter().take(100) {
        let (Some((si, range)), Some((di, target))) =
            (locate(&dp.source, wb), locate(&dp.target, wb))
        else {
            continue;
        };
        let size = u64::from(range.rows()) * u64::from(range.last.col - range.first.col + 1);
        if size > cells_left || range.rows() < 2 {
            continue;
        }
        cells_left -= size;
        // Column labels of the source → 0-based columns.
        let labels: Vec<String> = (range.first.col..=range.last.col)
            .map(|c| {
                wb.sheets[si]
                    .cell(range.first.row, c)
                    .map(|cell| pivot_item_text(&cell.value))
                    .unwrap_or_default()
            })
            .collect();
        let col_of = |name: &str| {
            labels
                .iter()
                .position(|l| !l.is_empty() && l == name)
                .and_then(|i| u32::try_from(i).ok())
        };
        let mut spec = bo_sheet::pivot::PivotSpec {
            row_grand_totals: matches!(dp.grand_total.as_deref(), None | Some("both" | "row")),
            col_grand_totals: matches!(dp.grand_total.as_deref(), None | Some("both" | "column")),
            ..bo_sheet::pivot::PivotSpec::default()
        };
        for f in &dp.fields {
            if f.data_layout {
                spec.data_on_rows = f.orientation == "row";
                continue;
            }
            let Some(col) = col_of(&f.source) else {
                continue;
            };
            match f.orientation.as_str() {
                "row" if !spec.rows.contains(&col) => spec.rows.push(col),
                "column" if !spec.cols.contains(&col) => spec.cols.push(col),
                "page" if spec.filters.iter().all(|p| p.field != col) => {
                    spec.filters.push(PivotFilter {
                        field: col,
                        selected: if f.selected_page.is_empty() {
                            Vec::new()
                        } else {
                            vec![f.selected_page.parse::<f64>().map_or_else(
                                |_| CellValue::Text(f.selected_page.clone()),
                                CellValue::Number,
                            )]
                        },
                    });
                }
                "data" => spec.values.push(PivotDataField {
                    field: col,
                    // §19.643 table:function → ST_DataConsolidateFunction.
                    function: match f.function.as_deref().unwrap_or("sum") {
                        "count" => PivotFunction::Count,
                        "average" => PivotFunction::Average,
                        "max" => PivotFunction::Max,
                        "min" => PivotFunction::Min,
                        "product" => PivotFunction::Product,
                        "countnums" => PivotFunction::CountNums,
                        "stdev" => PivotFunction::StdDev,
                        "stdevp" => PivotFunction::StdDevp,
                        "var" => PivotFunction::Var,
                        "varp" => PivotFunction::Varp,
                        _ => PivotFunction::Sum,
                    },
                    ..PivotDataField::default()
                }),
                _ => {}
            }
        }
        if spec.rows.is_empty() && spec.cols.is_empty() && spec.values.is_empty() {
            continue;
        }
        let labels = bo_sheet::pivot::PivotLabels::default();
        if let Ok(index) =
            bo_sheet::pivot::create_pivot(wb, si, range, di, target.first, &spec, &labels)
        {
            if let Some(p) = wb.sheets[di].pivots.get_mut(index) {
                if !dp.name.trim().is_empty() {
                    p.name.clone_from(&dp.name);
                }
            }
        }
    }
}

/// Turns what the user typed into a cell (keeping the cell's style). Typed
/// dates and times become serial numbers (§18.17.4); the built-in date number
/// format to give the cell is returned with it (applied by the caller when the
/// cell's format is General, see [`date_style`]).
fn input_to_cell_typed(
    input: &str,
    old: Option<&Cell>,
    locale: &Locale,
    date1904: bool,
    now: Option<f64>,
) -> (Option<Cell>, Option<TypedFormat>) {
    if !input.starts_with(['=', '\'']) {
        let number = |n: f64| {
            let mut cell = old.cloned().unwrap_or_default();
            cell.formula = None;
            cell.vm = None;
            cell.image = None;
            cell.value = CellValue::Number(n);
            cell
        };
        // A day and month alone are in the current year (the host's clock).
        let year = now
            .and_then(|n| bo_sheet::numfmt::serial_to_datetime(n, date1904, 0))
            .map(|d| d.year);
        let date = match year {
            Some(y) => bo_sheet::numfmt::parse_typed_date_in_year(input, locale, date1904, y),
            None => bo_sheet::numfmt::parse_typed_date(input, locale, date1904),
        };
        if let Some(t) = date {
            return (
                Some(number(t.serial)),
                Some(TypedFormat::Builtin(t.num_fmt_id)),
            );
        }
        // Percent, grouped thousands, currency, scientific, fractions (Excel-style entry).
        if let Some(t) = bo_sheet::numfmt::parse_typed_number(input, locale) {
            return (Some(number(t.value)), t.format);
        }
    }
    (input_to_cell(input, old, locale), None)
}

/// The number format a newly entered formula gives a General cell, as spreadsheets do:
/// `=TODAY()` / `=DATE(…)` show a date (§18.8.30 id 14), `=NOW()` a date and time
/// (id 22); a formula built on a reference of the same sheet (`=A1`, `=A1+7`, `=A1-B1`,
/// `=SUM(A1:A5)`, `MIN` / `MAX` / `AVERAGE`) takes the format of the first cell it reads
/// when that one has a format (a date, a percentage, a currency).
fn formula_number_format(
    styles: &bo_model::sheet::Stylesheet,
    ws: &bo_model::sheet::Worksheet,
    text: &str,
) -> Option<u32> {
    use bo_formula::{BinaryOp, Expr, Reference};
    fn first_ref(e: &Expr) -> Option<&Reference> {
        match e {
            Expr::Ref(r) => Some(r),
            Expr::Binary(BinaryOp::Add | BinaryOp::Sub, a, _) | Expr::Unary(_, a) => first_ref(a),
            Expr::Call { name, args }
                if matches!(name.as_str(), "SUM" | "MIN" | "MAX" | "AVERAGE") =>
            {
                args.first().and_then(first_ref)
            }
            _ => None,
        }
    }
    let e = bo_formula::parse(text).ok()?;
    match &e {
        Expr::Call { name, .. } if name == "TODAY" || name == "DATE" => return Some(14),
        Expr::Call { name, .. } if name == "NOW" => return Some(22),
        _ => {}
    }
    let r = first_ref(&e).filter(|r| r.sheet.is_none())?;
    let (row, col, _, _) = r.bounds();
    let id = ws
        .cell(row, col)
        .and_then(|c| styles.xf(c.style))
        .map(|x| x.num_fmt_id)?;
    // General and Text are not passed on.
    (id != 0 && id != 49).then_some(id)
}

/// Style index giving `style` the number format a typed entry implies (built-in id,
/// §18.8.30, or a code, §18.8.31), when its current format is General (id 0) or of another
/// kind (see [`edit_text::takes_over`]); any other format is kept.
fn date_style(
    styles: &mut bo_model::sheet::Stylesheet,
    style: u32,
    fmt: &TypedFormat,
    locale: &Locale,
) -> u32 {
    let mut xf = styles.xf(style).cloned().unwrap_or_default();
    if xf.num_fmt_id != 0 && !edit_text::takes_over(styles, xf.num_fmt_id, fmt, locale) {
        return style;
    }
    xf.num_fmt_id = match fmt {
        TypedFormat::Builtin(id) => *id,
        TypedFormat::Code(code) => bo_sheet::style::num_fmt_id(styles, code),
    };
    xf.apply_number_format = Some(true);
    styles.add_xf(xf)
}

/// How texts put into cells came about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entry {
    /// Typed in place of what was there.
    Typed,
    /// The text that was there, changed: its parts keep their fonts.
    Edited,
    /// From elsewhere: none is marked as typed after an apostrophe (`quotePrefix`).
    Pasted,
}

/// Cell `old` holding `text` as it is.
fn text_cell(text: &str, old: Option<&Cell>) -> Cell {
    Cell {
        value: CellValue::Text(text.to_owned()),
        formula: None,
        vm: None,
        image: None,
        ..old.cloned().unwrap_or_default()
    }
}

/// Whether a text has lines of its own (Alt+Enter).
fn has_lines(value: &CellValue) -> bool {
    match value {
        CellValue::Text(t) => t.contains('\n'),
        CellValue::RichText(runs) => runs.iter().any(|r| r.text.contains('\n')),
        _ => false,
    }
}

/// Whether `cell` can make its row higher than the others.
fn may_be_tall(styles: &bo_model::sheet::Stylesheet, cell: &Cell) -> bool {
    matches!(cell.value, CellValue::RichText(_)) || bo_sheet::geometry::is_tall(styles, cell.style)
}

/// `style` with §18.8.1 `wrapText`: a cell that gets a line break shows its lines (measured
/// black-box).
fn wrapped_style(styles: &mut bo_model::sheet::Stylesheet, style: u32) -> u32 {
    let mut xf = styles.xf(style).cloned().unwrap_or_default();
    let mut align = xf.alignment.take().unwrap_or_default();
    if align.wrap_text {
        return style;
    }
    align.wrap_text = true;
    xf.alignment = Some(align);
    xf.apply_alignment = Some(true);
    styles.add_xf(xf)
}

/// `style` with §18.8.45 `quotePrefix`: the text was typed after an apostrophe.
fn quoted_style(styles: &mut bo_model::sheet::Stylesheet, style: u32) -> u32 {
    let xf = styles.xf(style).cloned().unwrap_or_default();
    if xf.quote_prefix {
        return style;
    }
    styles.add_xf(bo_model::sheet::CellXf {
        quote_prefix: true,
        ..xf
    })
}

/// Whether the text of `cell` is edited with its apostrophe. The format keeps the mark when a
/// number is typed over the text; it says something of texts only.
fn is_quoted(styles: &bo_model::sheet::Stylesheet, cell: &Cell) -> bool {
    cell.formula.as_ref().is_none_or(|f| f.text.is_empty())
        && matches!(cell.value, CellValue::Text(_) | CellValue::RichText(_))
        && styles.xf(cell.style).is_some_and(|x| x.quote_prefix)
}

/// Turns what the user typed into a cell (keeping the cell's style).
fn input_to_cell(input: &str, old: Option<&Cell>, locale: &Locale) -> Option<Cell> {
    let mut cell = old.cloned().unwrap_or_default();
    cell.formula = None;
    // Typing replaces a picture / rich value ([MS-XLSX] §2.3.6) with the new value.
    cell.vm = None;
    cell.image = None;
    if input.is_empty() {
        if cell.style == 0 {
            return None;
        }
        cell.value = CellValue::Empty;
        return Some(cell);
    }
    if let Some(f) = input.strip_prefix('=').filter(|f| !f.trim().is_empty()) {
        // `;` argument separators, decimal commas and open parentheses at the end, as
        // typed with a vi-VN regional setting (§18.17 stores `,` and `.`).
        let text = bo_formula::localized_input(f, locale.decimal).unwrap_or_else(|| f.to_owned());
        cell.formula = Some(Formula {
            text,
            ..Formula::default()
        });
        cell.value = CellValue::Empty;
        return Some(cell);
    }
    let upper = input.trim().to_uppercase();
    cell.value = match upper.as_str() {
        "TRUE" | "ĐÚNG" => CellValue::Bool(true),
        "FALSE" | "SAI" => CellValue::Bool(false),
        _ => match parse_number(input, locale) {
            Some(n) => CellValue::Number(n),
            None => CellValue::Text(input.strip_prefix('\'').unwrap_or(input).to_owned()),
        },
    };
    Some(cell)
}

impl SheetEngine {
    /// An engine with no workbook and no fonts.
    #[must_use]
    pub fn new() -> Self {
        // Cells, comments, headers and footers are never kerned (measured black-box on screen and
        // in print, three fonts); shapes only where they ask for it (§21.1.2.3.9 rPr/@kern).
        let mut fonts = FontManager::new();
        fonts.set_kerning(false);
        Self {
            fonts,
            name: String::new(),
            display_ppp: None,
            row_fits: bo_sheet::geometry::RowFits::default(),
            screen_ppp: None,
            print_ppp: None,
            print_geometry: Vec::new(),
            paper: false,
            recalc_on_open: false,
            wb: None,
            geometry: Vec::new(),
            locale: Locale::of_interface(),
            ui_language: false,
            default_paper: None,
            region_paper: false,
            undo: Vec::new(),
            redo: Vec::new(),
            live: LiveCalc::new(),
            adjuster: BoFormula::new(),
            clip: None,
            save_password: None,
            collab: None,
            macros: false,
            lost: Vec::new(),
            vba: None,
            file_variant: None,
            save_variant: None,
            legacy_vba: None,
            legacy_converted: 0,
            drawings: Arc::default(),
            drawings_key: 0,
            typing: None,
            ink_hidden: false,
            scrub: crate::inspect::package::Scrub::default(),
            props: crate::props::PropsState::default(),
            sec: crate::security::FileSecurity::default(),
            signed: None,
            open_ranges: Vec::new(),
            identity: Vec::new(),
            table_auto: table_cmd::TableAuto::default(),
            spell: crate::spell::SpellState::default(),
            web_images: cell_media_cmd::WebImages::default(),
            print_cache: crate::print::PreviewCache::default(),
            pdf_export: bo_pdf::ExportChoices::default(),
            query_sources: query_cmd::QuerySources::default(),
            preview: None,
        }
    }

    /// Engine with the bundled fonts loaded (native hosts).
    #[cfg(feature = "bundled-fonts")]
    #[must_use]
    pub fn with_bundled_fonts() -> Self {
        let mut e = Self::new();
        for f in crate::bundled::FONTS {
            e.add_font(f.to_vec());
        }
        // English spelling (SCOWL en_US, assets/dictionaries); Vietnamese needs no data.
        let _ = e.load_dictionary(crate::bundled::EN_US_AFF, crate::bundled::EN_US_DIC);
        e
    }

    /// Registers a font file (TTF/OTF/TTC); returns the number of faces added.
    pub fn add_font(&mut self, bytes: Vec<u8>) -> usize {
        self.fonts.add_font(bytes).len()
    }

    /// Number of registered font faces.
    #[must_use]
    pub fn face_count(&self) -> usize {
        self.fonts.len()
    }

    /// Installed OS fonts for families that are not bundled (desktop, see `Engine::set_system_fonts`).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_system_fonts(&mut self, index: bo_text::SystemFontIndex) {
        self.fonts.set_system_fonts(index);
    }

    /// Sets the clock used by `NOW()`/`TODAY()`, date filters and printed dates: milliseconds
    /// from 1970-01-01 00:00 on the user's clock to their local time (Unix time plus the
    /// offset of the time zone), as both functions give the local time.
    #[allow(clippy::cast_precision_loss)]
    pub fn set_now_ms(&mut self, local_ms: u64) {
        // 1970-01-01 is serial 25569 in the 1900 date system.
        let mut serial = local_ms as f64 / 86_400_000.0 + 25_569.0;
        if self.wb.as_deref().is_some_and(|w| w.date1904) {
            serial -= 1_462.0;
        }
        self.adjuster.now = Some(serial);
        self.live.set_now(Some(serial));
    }

    /// Enables `WEBSERVICE` with a host fetcher, or disables it again with `None`.
    ///
    /// Web access is **off by default** and only an administrator enables it (deployment
    /// policy); while it is off `WEBSERVICE` returns `#VALUE!`. The web and desktop hosts do
    /// not install a fetcher yet; `bo-formula` itself never opens network connections.
    /// Takes effect at the next recalculation (the function is volatile).
    pub fn set_web_provider(&mut self, provider: Option<Arc<dyn bo_formula::WebProvider>>) {
        self.live.set_web_provider(provider);
    }

    /// The paper (`paperSize` code, 1 = Letter, 9 = A4) sheets without a paper size of their
    /// own are printed and paginated on: the reference takes the default printer's paper,
    /// which follows the region (the desktop host passes the region's paper).
    pub fn set_default_paper(&mut self, size: Option<u32>) {
        self.default_paper = size;
    }

    /// The paper of sheets without a size of their own: the host's, else the default printer's
    /// or the region's ([`crate::set_region_paper`]) for an engine that follows the region.
    /// `None` is A4.
    pub(crate) fn paper_unless_set(&self) -> Option<u32> {
        self.default_paper.or_else(|| {
            self.region_paper
                .then(bo_sheet::numfmt::region_paper)
                .flatten()
        })
    }

    /// Number locale (separators, month names) values are shown with.
    pub fn number_locale(&self) -> &Locale {
        &self.locale
    }

    /// Locale for input parsing and display (`vi-VN` default). Only the language of the tag
    /// counts: a web page names its language `en`, a system `en-US` or `en_GB`.
    pub fn set_locale(&mut self, tag: &str) {
        let names = self.locale;
        self.locale = if tag.get(..2).is_some_and(|t| t.eq_ignore_ascii_case("en")) {
            Locale::EN_US
        } else {
            Locale::VI_VN
        };
        if self.ui_language {
            self.locale = self.locale.with_names_of(&names);
        }
    }

    /// Numbers and dates of the region ([`crate::set_region`]) in this engine too; whether the
    /// host has set one.
    pub fn follow_region(&mut self) -> bool {
        let Some(region) = bo_sheet::numfmt::region_locale() else {
            return false;
        };
        self.locale = region.with_names_of(&self.locale);
        self.region_paper = true;
        true
    }

    /// Language of the interface: the names of new tables and of their columns without a
    /// header follow it, the numbers keep [`Self::set_locale`].
    pub fn set_ui_language(&mut self, tag: &str) {
        let english = tag.get(..2).is_some_and(|t| t.eq_ignore_ascii_case("en"));
        let names = if english {
            Locale::EN_US
        } else {
            Locale::VI_VN
        };
        self.ui_language = true;
        self.locale = self.locale.with_names_of(&names);
    }

    /// Short date and long time of the user's region as Windows patterns (`M/d/yyyy`,
    /// `h:mm:ss tt`): the built-in date formats (§18.8.30 `numFmtId` 14, 22, …) and typed
    /// dates follow them, as a desktop spreadsheet shows dates by the system's region
    /// settings. Native hosts pass the system's values; the web keeps the locale's own.
    pub fn set_region_dates(&mut self, short_date: Option<&str>, long_time: Option<&str>) {
        self.locale = self.locale.with_dates(short_date, None, long_time);
    }

    /// Opens `.xlsx` / `.xlsm` / `.xlsb` / `.xls` / `.ods` / `.csv` bytes
    /// (legacy and ODF files are converted; saving writes `.xlsx`).
    pub fn open(&mut self, bytes: &[u8], name: &str) -> Result<WorkbookInfo> {
        self.open_with_password(bytes, name, None)
    }

    /// [`SheetEngine::open`] for files that may be encrypted ([MS-OFFCRYPTO]
    /// §2.3.4.10 Agile / §2.3.4.5 Standard Encryption, via `bo-crypto`): errors
    /// `password required` / `wrong password` ask the host for a password. An
    /// encrypted workbook is saved again with the same password. One locked with the password
    /// built into the format opens without a question and is saved in the clear.
    pub fn open_with_password(
        &mut self,
        bytes: &[u8],
        name: &str,
        password: Option<&str>,
    ) -> Result<WorkbookInfo> {
        let plain = decrypt_workbook(bytes, password)?;
        let encrypted = plain.is_some();
        let bytes = plain.as_deref().unwrap_or(bytes);
        // Flat OPC (CORE-FMT-003) opens as the package it describes.
        let flat = crate::web_formats::flat_package(bytes)?;
        let bytes = flat.as_deref().unwrap_or(bytes);
        self.open_plain(bytes, name)?;
        self.macros = bo_binary::has_macros(bytes);
        self.vba = crate::vba_view::of_open_file(self.macros, bytes);
        self.file_variant = crate::variant::detect(bytes).or(self.file_variant);
        self.legacy_vba = None;
        // A legacy `.xls` with a VBA project: the project is kept (rebuilt as a
        // `vbaProject.bin`) and the workbook saves as `.xlsm` by default.
        if self.macros && bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
            if let Ok(Some(p)) = bo_binary::vba::legacy_project_bin(bytes) {
                self.legacy_vba = Some(p);
                self.file_variant = Some(crate::variant::Variant::Xlsm);
                self.save_variant = None;
                if !self.name.is_empty() {
                    self.name = crate::with_ext(&self.name, "xlsm");
                }
            }
        }
        self.open_security(bytes);
        self.props = crate::props::PropsState::read(bytes);
        self.save_password = None;
        self.signed = crate::signed_file::SignedFile::new(bytes);
        if self.signed.is_some() {
            let out = self.save("xlsx", 0);
            if let Some(s) = &mut self.signed {
                s.unchanged(&out);
            }
        }
        self.save_password = if encrypted {
            password.map(str::to_owned)
        } else {
            None
        };
        self.info()
    }

    /// Package variant of the next `.xlsx` saves by file extension (`xlsx`, `xlsm`,
    /// `xltx`, `xltm`; CORE-FMT-001): a macro-free variant drops the VBA project; the
    /// workbook name takes the new extension.
    pub fn set_save_format(&mut self, ext: &str) -> Result<()> {
        self.wb()?;
        let v = crate::variant::Variant::from_ext(ext)
            .filter(|v| v.app() == "sheet")
            .ok_or_else(|| EngineError::Unsupported(ext.to_owned()))?;
        self.save_variant = (Some(v) != self.file_variant).then_some(v);
        if !self.name.is_empty() {
            self.name = crate::with_ext(&self.name, v.ext());
        }
        Ok(())
    }

    /// Password for the next `.xlsx` saves (`None` or empty: not encrypted).
    pub fn set_save_password(&mut self, password: Option<&str>) {
        self.save_password = password.filter(|p| !p.is_empty()).map(str::to_owned);
    }

    fn open_plain(&mut self, bytes: &[u8], name: &str) -> Result<()> {
        let (mut wb, lost) = read_workbook_and_losses(bytes, name, &self.locale)?;
        bo_sheet::table::repair_headers(&mut wb, &self.locale);
        wb.sheets.iter_mut().for_each(bo_sheet::formula::unshare);
        self.load_opened(wb, name);
        self.lost = lost;
        self.convert_legacy_text()?;
        Ok(())
    }

    /// Converts cells shown in legacy Vietnamese fonts (TCVN3 `.Vn*`, `VNI-*`)
    /// to Unicode and switches those fonts to a Unicode font
    /// ([`bo_encoding::convert_workbook`]); one undo step. Returns the number
    /// of cells converted (also reported as `legacyConverted`).
    pub fn convert_legacy_text(&mut self) -> Result<usize> {
        if !bo_encoding::workbook_has_legacy_fonts(self.wb()?) {
            // Nothing to convert: no undo snapshot (a full copy of the workbook).
            self.legacy_converted = 0;
            return Ok(0);
        }
        let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
        let before = Box::new(wb.clone());
        let n = bo_encoding::convert_workbook(wb);
        self.legacy_converted = n;
        if n > 0 {
            self.live.rebuild(wb);
            self.invalidate(None);
            self.push_undo(UndoEntry::Workbook(before));
        }
        Ok(n)
    }

    /// [`SheetEngine::load`] for a workbook read from a file: saved formula
    /// results are kept unless the file asks for a full calculation on load
    /// (ECMA-376 Part 1, §18.2.2 `calcPr/@fullCalcOnLoad`).
    fn load_opened(&mut self, mut wb: Workbook, name: &str) {
        let stand = saved_results::stand(&wb);
        if (self.recalc_on_open && !stand) || full_calc_on_load(&wb) {
            self.live.rebuild(&mut wb);
            self.install(wb, name);
            return;
        }
        let calc = self.live.open_from_file(&mut wb);
        if stand {
            self.live.trust_saved_results();
        }
        self.install(wb, name);
        if let Some(slot) = self.wb.as_mut() {
            slot.defer(calc);
        }
    }

    /// Whether the formula engine of the open workbook waits for the first change or for
    /// idle time.
    #[must_use]
    pub fn calculation_waits(&self) -> bool {
        self.wb.as_ref().is_some_and(wb_slot::WbSlot::is_deferred)
    }

    /// Builds the formula engine a file was opened without on a thread, so that the first
    /// change does not have to. For a window to call once the file is on the screen.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn prepare_calculation(&mut self) {
        if let Some(wb) = self.wb.as_mut() {
            wb.build_in_background();
        }
    }

    /// [`SheetEngine::prepare_calculation`] without a thread: builds about `cells` cells;
    /// whether there is more to do.
    pub fn prepare_calculation_slice(&mut self, cells: usize) -> bool {
        (self.wb.as_mut()).is_some_and(|wb| wb.build_slice(cells))
    }

    /// Calculate every formula of files opened from now on whose saved results do not stand
    /// (`sheet/saved_results.rs`: files of other applications and of older engines), as every
    /// BlueSheet application does. Off by default, for conversions: results are kept unless
    /// the file asks for a full calculation (§18.2.2 `calcPr/@fullCalcOnLoad`).
    pub fn set_recalc_on_open(&mut self, on: bool) {
        self.recalc_on_open = on;
    }

    /// Calculate every formula of the open workbook again (Calculate Now). Not an undo
    /// step: only formula results change.
    pub fn recalculate(&mut self) -> Result<()> {
        let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
        self.live.rebuild(wb);
        self.invalidate(None);
        Ok(())
    }

    /// New empty workbook with one sheet.
    pub fn new_workbook(&mut self, name: &str) -> Result<WorkbookInfo> {
        let mut wb = Workbook::new();
        if wb.sheets.is_empty() {
            wb.sheets.push(Worksheet::new("Sheet1"));
        }
        theme_file::add_default_theme(&mut wb);
        self.load(wb, name)
    }

    /// Opens a workbook model as the current document (clears undo, clipboard and collaboration).
    pub fn load(&mut self, mut wb: Workbook, name: &str) -> Result<WorkbookInfo> {
        self.live.rebuild(&mut wb);
        self.install(wb, name);
        self.info()
    }

    /// Makes `wb` (already calculated) the open workbook.
    fn install(&mut self, mut wb: Workbook, name: &str) {
        self.save_password = None;
        self.scrub = crate::inspect::package::Scrub::default();
        self.props = crate::props::PropsState::default();
        self.macros = false;
        self.lost.clear();
        self.vba = None;
        self.file_variant = Some(crate::variant::Variant::Xlsx);
        self.legacy_vba = None;
        self.save_variant = None;
        // One-cell / absolute chart anchors (§20.5.2.24, §20.5.2.1) → cells.
        for si in 0..wb.sheets.len() {
            if wb.sheets[si]
                .charts
                .iter()
                .any(|c| c.anchor != bo_model::sheet::ChartAnchor::TwoCell)
            {
                let g = SheetGeometry::new(&wb.sheets[si], &wb.styles, &mut self.fonts);
                for c in &mut wb.sheets[si].charts {
                    bo_sheet::chart::resolve_anchor(c, &g);
                }
            }
        }
        self.drawings = Arc::new(diagram_overlays(&wb, None, true, &mut self.fonts));
        self.typing = None;
        self.ink_hidden = false;
        self.drawings_key = diagrams_key(&wb);
        self.clip = None;
        self.collab = None;
        self.geometry = (0..wb.sheets.len()).map(|_| None).collect();
        self.wb = Some(wb.into());
        self.name = name.to_owned();
        self.undo.clear();
        self.redo.clear();
        self.legacy_converted = 0;
        self.sec = crate::security::FileSecurity::default();
        self.open_ranges.clear();
    }

    /// The open workbook, if any.
    #[must_use]
    pub fn workbook(&self) -> Option<&Workbook> {
        self.wb.as_deref()
    }

    fn wb(&self) -> Result<&Workbook> {
        self.wb.as_deref().ok_or(EngineError::NoDocument)
    }

    fn sheet(&self, i: usize) -> Result<&Worksheet> {
        self.wb()?
            .sheets
            .get(i)
            .ok_or(EngineError::PageOutOfRange(i))
    }

    /// Summary of the open workbook.
    pub fn info(&self) -> Result<WorkbookInfo> {
        let wb = self.wb()?;
        Ok(WorkbookInfo {
            name: self.name.clone(),
            sheets: wb
                .sheets
                .iter()
                .map(|ws| {
                    let (fr, fc) = bo_sheet::viewport::frozen_counts(ws);
                    let quad = |r: &bo_model::sheet::CellRange| {
                        [r.first.row, r.first.col, r.last.row, r.last.col]
                    };
                    SheetInfo {
                        name: ws.name.clone(),
                        last_row: ws.cells.keys().next_back().map(|k| k.0),
                        last_col: ws.cells.keys().map(|k| k.1).max(),
                        frozen_rows: fr,
                        frozen_cols: fc,
                        rtl: bo_sheet::viewport::right_to_left(ws),
                        no_cells: !matches!(ws.kind, bo_model::sheet::SheetKind::Worksheet),
                        hidden: !matches!(ws.state, bo_model::sheet::SheetState::Visible),
                        hidden_rows: bo_sheet::rowcol::hidden_spans(ws, true),
                        hidden_cols: bo_sheet::rowcol::hidden_spans(ws, false),
                        auto_filter: ws.auto_filter.as_ref().map(|a| quad(&a.range)),
                        // §18.3.1.82 sheetPr@filterMode: rows hidden by an advanced filter.
                        filtered: ws
                            .props
                            .attrs
                            .iter()
                            .any(|(k, v)| k == "filterMode" && v != "0")
                            || ws.auto_filter.iter().any(|a| !a.columns.is_empty())
                            || (ws.tables.iter().filter_map(|t| t.auto_filter.as_ref()))
                                .any(|xml| xml.contains("filterColumn")),
                        merges: ws.merges.iter().take(10_000).map(quad).collect(),
                        charts: ws.charts.len(),
                        shapes: ws.shape_groups.iter().filter(|g| !g.hidden).count(),
                        pivots: ws.pivots.len(),
                        protected: protect::sheet_info(ws).protected,
                        tab_color: ws
                            .props
                            .tab_color
                            .as_ref()
                            .and_then(|c| bo_sheet::color::resolve_color(c, wb.theme.as_ref()))
                            .map(|c| format!("{:02X}{:02X}{:02X}", c.0, c.1, c.2)),
                        manual_breaks: !ws.page_setup.row_breaks.is_empty()
                            || !ws.page_setup.col_breaks.is_empty(),
                        outline: outline_info(ws),
                    }
                })
                .collect(),
            encrypted: self.save_password.is_some(),
            macros: self.macros,
            lost: self.lost.clone(),
            structure_locked: protect::workbook_info(wb).structure,
            shared: protect::is_shared(wb),
            legacy_converted: self.legacy_converted,
            variant: self
                .save_variant
                .or(self.file_variant)
                .map(|v| v.ext().to_owned()),
            links: wb.external_links.len(),
            names: names_cmd::shown(wb).count(),
            threads: (wb.sheets.iter().flat_map(|ws| &ws.threaded_comments))
                .filter(|c| c.parent_id.is_none())
                .count(),
            can_undo: self.can_undo(),
            can_redo: self.can_redo(),
            vba_signature_dropped: self
                .legacy_vba
                .as_ref()
                .is_some_and(|p| p.signature_dropped),
        })
    }

    /// Geometry of a sheet, cached until the sheet changes.
    fn geometry(&mut self, sheet: usize) -> Result<&SheetGeometry> {
        self.made_geometry(sheet)?;
        while self.fit_more(sheet, false) {}
        self.known_geometry(sheet)
    }

    /// The geometry of `sheet` for a view that ends at `bottom` (points of the sheet): rows
    /// below may not be fitted to their content yet, which [`Self::content_step`] goes on with.
    fn view_geometry(&mut self, sheet: usize, bottom: f64) -> Result<&SheetGeometry> {
        self.row_fits.in_slices(true);
        let made = self.made_geometry(sheet);
        self.row_fits.in_slices(false);
        made?;
        while self
            .known_geometry(sheet)
            .is_ok_and(|g| g.unfitted().is_some_and(|r| g.row_y(r) <= bottom))
        {
            self.fit_more(sheet, true);
        }
        self.known_geometry(sheet)
    }

    /// The geometry of `sheet` with the rows down to `row` fitted to their content.
    fn geometry_to(&mut self, sheet: usize, row: u32) -> Result<&SheetGeometry> {
        self.view_geometry(sheet, 0.0)?;
        while self
            .known_geometry(sheet)
            .is_ok_and(|g| g.unfitted().is_some_and(|r| r <= row))
        {
            self.fit_more(sheet, true);
        }
        self.known_geometry(sheet)
    }

    fn known_geometry(&self, sheet: usize) -> Result<&SheetGeometry> {
        let known = self.geometry.get(sheet).and_then(Option::as_ref);
        known.ok_or(EngineError::NoDocument)
    }

    /// Fits the next rows, or all that are left; whether some are left then.
    fn fit_more(&mut self, sheet: usize, slice: bool) -> bool {
        let locale = self.locale;
        let Some(wb) = self.wb.as_deref() else {
            return false;
        };
        let (Some(ws), Some(Some(g))) = (wb.sheets.get(sheet), self.geometry.get_mut(sheet)) else {
            return false;
        };
        if g.unfitted().is_none() {
            return false;
        }
        let text_of = |c: &Cell| format_cell(wb, c, &locale).text;
        self.row_fits.in_slices(slice);
        g.fit_more(
            ws,
            &wb.styles,
            &mut self.fonts,
            &text_of,
            &mut self.row_fits,
        );
        self.row_fits.in_slices(false);
        g.unfitted().is_some()
    }

    fn made_geometry(&mut self, sheet: usize) -> Result<()> {
        let wb = self.wb.as_deref().ok_or(EngineError::NoDocument)?;
        let ws = wb
            .sheets
            .get(sheet)
            .ok_or(EngineError::PageOutOfRange(sheet))?;
        let slot = self
            .geometry
            .get_mut(sheet)
            .ok_or(EngineError::PageOutOfRange(sheet))?;
        if slot.is_none() {
            *slot = Some(match self.display_ppp {
                Some(ppp) => {
                    let locale = self.locale;
                    let text_of = |c: &Cell| format_cell(wb, c, &locale).text;
                    SheetGeometry::for_display(
                        ws,
                        &wb.styles,
                        &mut self.fonts,
                        ppp,
                        &text_of,
                        &mut self.row_fits,
                    )
                }
                None => match self.screen_ppp {
                    Some(ppp) => {
                        let locale = self.locale;
                        let text_of = |c: &Cell| format_cell(wb, c, &locale).text;
                        SheetGeometry::for_screen_rows(
                            ws,
                            &wb.styles,
                            &mut self.fonts,
                            ppp,
                            &text_of,
                            &mut self.row_fits,
                        )
                    }
                    None => SheetGeometry::new(ws, &wb.styles, &mut self.fonts),
                },
            });
        }
        Ok(())
    }

    /// The screen scale at 100 % zoom (device pixels per point): pages are laid out with
    /// the row heights the sheet has at that scale whatever the view's zoom, as the
    /// reference (its row heights in points do not follow the zoom). `None`: the display
    /// geometry.
    pub fn set_print_scale(&mut self, ppp: Option<f64>) {
        if self.print_ppp != ppp {
            self.print_ppp = ppp;
            self.print_geometry.clear();
        }
    }

    /// Runs `f` with the geometry laid out at the print scale (pagination, page views,
    /// printing); the display geometry is kept for after.
    pub(crate) fn printing<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        if self.paper || self.display_ppp.is_none() {
            return f(self);
        }
        let ppp = self.print_ppp.or(self.display_ppp);
        let n = self.wb.as_deref().map_or(0, |w| w.sheets.len());
        std::mem::swap(&mut self.geometry, &mut self.print_geometry);
        self.geometry.resize_with(n, || None);
        let display = std::mem::replace(&mut self.display_ppp, ppp);
        self.paper = true;
        let r = f(self);
        self.paper = false;
        self.display_ppp = display;
        std::mem::swap(&mut self.geometry, &mut self.print_geometry);
        // A change inside `f` cleared the print cache only: the display cache is stale
        // when the sheet count no longer matches.
        if self.geometry.len() != n {
            self.invalidate(None);
        }
        r
    }

    /// Lay sheets out for a screen at `ppp` device pixels per point (zoom × dpi / 72), with
    /// row heights in whole pixels as a desktop spreadsheet shows them
    /// ([`SheetGeometry::for_display`]); `None` restores the file's point sizes. Native
    /// windows set it; printing and the web keep `None`.
    pub fn set_display_scale(&mut self, ppp: Option<f64>) {
        if self.display_ppp != ppp {
            self.display_ppp = ppp;
            self.invalidate(None);
        }
    }

    /// Rows in whole pixels of a screen of `ppp` device pixels a point at 100 % zoom
    /// ([`SheetGeometry::for_screen_rows`]), for the web editor: the zoom moves no row, and
    /// pages keep the heights of the file. Returns whether that is news.
    pub fn set_screen_scale(&mut self, ppp: Option<f64>) -> bool {
        let ppp = ppp.filter(|p| p.is_finite() && *p > 0.0);
        let news = self.screen_ppp != ppp;
        if news {
            self.screen_ppp = ppp;
            self.invalidate(None);
        }
        news
    }

    /// Fits the rows of `cells` after their text changed; the others keep their heights.
    fn refit_rows(&mut self, sheet: usize, cells: &[(u32, u32)]) {
        self.print_geometry.clear();
        let rows: std::collections::BTreeSet<u32> = cells.iter().map(|c| c.0).collect();
        let locale = self.locale;
        let Some(wb) = self.wb.as_deref() else { return };
        if let (Some(ws), Some(Some(g))) = (wb.sheets.get(sheet), self.geometry.get_mut(sheet)) {
            let text_of = |c: &Cell| format_cell(wb, c, &locale).text;
            g.refit(
                ws,
                &wb.styles,
                &mut self.fonts,
                &rows,
                &text_of,
                &mut self.row_fits,
            );
        }
    }

    fn invalidate(&mut self, sheet: Option<usize>) {
        self.preview = None;
        // The print layout follows every change of the display one.
        self.print_geometry.clear();
        if let Some(i) = sheet {
            if let Some(g) = self.geometry.get_mut(i) {
                *g = None;
            }
        } else {
            let n = self.wb.as_deref().map_or(0, |w| w.sheets.len());
            self.geometry = (0..n).map(|_| None).collect();
        }
    }

    /// Draw the SmartArt diagrams again when one was inserted, edited, moved or deleted (or such
    /// an edit was undone).
    pub(crate) fn refresh_drawings(&mut self) {
        let Some(wb) = self.wb.as_deref() else { return };
        let mut key = match &self.typing {
            Some(t) => typing_key(diagrams_key(wb), t),
            None => diagrams_key(wb),
        };
        if self.ink_hidden {
            key = typing_key(key, "/ink");
        }
        if key != self.drawings_key {
            self.drawings = Arc::new(diagram_overlays(
                wb,
                self.typing.as_deref(),
                !self.ink_hidden,
                &mut self.fonts,
            ));
            self.drawings_key = key;
        }
    }

    /// Display list of the visible part of a sheet.
    pub fn render(&mut self, req: &ViewRequest) -> Result<PageList> {
        self.swap_preview();
        let page = self.render_shown(req);
        self.swap_preview();
        page
    }

    fn render_shown(&mut self, req: &ViewRequest) -> Result<PageList> {
        self.refresh_drawings();
        let drawings = self.live_drawings();
        self.view_geometry(req.sheet, req.scroll_y + req.height)?;
        let wb = self.wb.as_deref().ok_or(EngineError::NoDocument)?;
        let geom = self
            .geometry
            .get(req.sheet)
            .and_then(Option::as_ref)
            .ok_or(EngineError::NoDocument)?;
        let opts = RenderOptions {
            locale: self.locale,
            now: self.live.now(),
            drawings,
            images: self.web_images.states(),
            backdrop: look_cmd::backdrop(wb, req.sheet),
            ..RenderOptions::default()
        };
        Ok(render_viewport(
            wb,
            req.sheet,
            geom,
            &req.viewport(),
            &opts,
            &mut self.fonts,
        ))
    }

    /// Display list of viewport `vp` of sheet `sheet` for a native grid (ADR-0018): the
    /// caller chooses header sizes (0 draws no headers), colours and the like through `style`,
    /// which receives the engine's options (locale, clock, drawings) to adjust.
    pub fn render_viewport_with(
        &mut self,
        sheet: usize,
        vp: &Viewport,
        style: impl FnOnce(&mut RenderOptions),
    ) -> Result<PageList> {
        self.refresh_drawings();
        let drawings = self.live_drawings();
        self.view_geometry(sheet, vp.scroll_y + vp.height)?;
        let wb = self.wb.as_deref().ok_or(EngineError::NoDocument)?;
        let geom = self
            .geometry
            .get(sheet)
            .and_then(Option::as_ref)
            .ok_or(EngineError::NoDocument)?;
        let mut opts = RenderOptions {
            locale: self.locale,
            now: self.live.now(),
            drawings,
            images: self.web_images.states(),
            ..RenderOptions::default()
        };
        style(&mut opts);
        Ok(render_viewport(wb, sheet, geom, vp, &opts, &mut self.fonts))
    }

    /// Visible panes of viewport `vp` and the sheet's geometry (column / row offsets, merges),
    /// for a native grid's headers, selection and hit testing.
    pub fn view_layout(
        &mut self,
        sheet: usize,
        vp: &Viewport,
    ) -> Result<(ViewLayout, &SheetGeometry)> {
        self.view_geometry(sheet, vp.scroll_y + vp.height)?;
        let ws = self
            .wb
            .as_deref()
            .and_then(|w| w.sheets.get(sheet))
            .ok_or(EngineError::NoDocument)?;
        let geom = self
            .geometry
            .get(sheet)
            .and_then(Option::as_ref)
            .ok_or(EngineError::NoDocument)?;
        Ok((ViewLayout::for_sheet(geom, ws, vp), geom))
    }

    /// The fonts glyph runs of [`Self::render_viewport_with`] refer to.
    #[must_use]
    pub fn fonts(&self) -> &FontManager {
        &self.fonts
    }

    /// [`Self::render`] as JSON.
    pub fn render_json(&mut self, req: &ViewRequest) -> Result<String> {
        Ok(serde_json::to_string(&self.render(req)?).unwrap_or_default())
    }

    fn layout(&mut self, req: &ViewRequest) -> Result<(ViewLayout, &SheetGeometry)> {
        self.view_geometry(req.sheet, req.scroll_y + req.height)?;
        let ws = self
            .wb
            .as_deref()
            .and_then(|w| w.sheets.get(req.sheet))
            .ok_or(EngineError::NoDocument)?;
        let geom = self
            .geometry
            .get(req.sheet)
            .and_then(Option::as_ref)
            .ok_or(EngineError::NoDocument)?;
        let mut vp = req.viewport();
        // Hidden headings (§18.3.1.87 showRowColHeaders) take no room, as when drawing.
        if ws.views.first().and_then(|v| v.show_headers) == Some(false) {
            vp.header_width = 0.0;
            vp.header_height = 0.0;
        }
        Ok((ViewLayout::for_sheet(geom, ws, &vp), geom))
    }

    /// What is under a viewport point (header edges within 3 pt of a border,
    /// AutoFilter buttons and charts included).
    pub fn hit_test(&mut self, req: &ViewRequest, x: f64, y: f64) -> Result<HitInfo> {
        const EDGE: f64 = 3.0;
        let (objects, shapes, charts, filter) = {
            let ws = self.sheet(req.sheet)?;
            let objects: Vec<_> = ws
                .drawings()
                .into_iter()
                .rev()
                .filter(|(r, _)| !matches!(r.kind, DrawingKind::Slicer | DrawingKind::Timeline))
                .filter_map(|(r, _)| Some((r, drawing_cells(ws, r)?)))
                .collect();
            let shapes: Vec<_> = (ws.shape_groups.iter())
                .map(|g| (!g.hidden).then(|| shapes_cmd::HitArea::new(g)))
                .collect();
            let charts: Vec<_> = ws.charts.iter().map(shapes_cmd::anchor_of).collect();
            (
                objects,
                shapes,
                charts,
                ws.auto_filter.as_ref().map(|a| a.range),
            )
        };
        let (layout, geom) = self.layout(req)?;
        let hit = layout.hit_test(geom, x, y);
        // Charts and SmartArt are drawn above the cells: the topmost one is hit.
        if let Hit::Cell(under) = hit {
            for (r, (from, to)) in objects {
                if r.kind == DrawingKind::ShapeGroup {
                    let index = r.index;
                    let area = shapes.get(index).and_then(Option::as_ref);
                    if let Some(area) = area {
                        let (row, col) = (under.row, under.col);
                        let b = area.frame(geom);
                        let at = layout.box_screen_rect(from.row, from.col, b);
                        // From the corner of the object: what is in it is never mirrored.
                        if at.is_some_and(|at| area.contains(geom, b.x + x - at.x, b.y + y - at.y))
                        {
                            return Ok(HitInfo::Shape { index, row, col });
                        }
                    }
                    continue;
                }
                if let (DrawingKind::Chart, Some(c)) = (r.kind, charts.get(r.index)) {
                    let b = bo_sheet::shapes::chart_box(c, geom);
                    let Some(at) = layout.box_screen_rect(from.row, from.col, b) else {
                        continue;
                    };
                    if (0.0..b.w).contains(&(x - at.x)) && (0.0..b.h).contains(&(y - at.y)) {
                        let (index, row, col) = (r.index, under.row, under.col);
                        return Ok(HitInfo::Chart { index, row, col });
                    }
                    continue;
                }
                let (Some(a), Some(b)) = (
                    layout.cell_screen_rect(geom, from.row, from.col),
                    layout.cell_screen_rect(geom, to.row, to.col),
                ) else {
                    continue;
                };
                let across = if layout.rtl {
                    x > b.x + b.w && x <= a.x + a.w
                } else {
                    x >= a.x && x < b.x
                };
                if across && y >= a.y && y < b.y {
                    let (index, row, col) = (r.index, under.row, under.col);
                    return Ok(HitInfo::SmartArt { index, row, col });
                }
            }
        }
        Ok(match hit {
            Hit::Cell(r) => {
                let button = filter.is_some_and(|f| {
                    f.first.row == r.row && (f.first.col..=f.last.col).contains(&r.col)
                });
                let rect = layout.cell_screen_rect(geom, r.row, r.col);
                match rect {
                    Some(rc)
                        if button && {
                            let size = (rc.h - 3.0).clamp(6.0, 12.0) + 2.0;
                            if layout.rtl {
                                x <= rc.x + size
                            } else {
                                x >= rc.x + rc.w - size
                            }
                        } =>
                    {
                        HitInfo::FilterButton {
                            row: r.row,
                            col: r.col,
                        }
                    }
                    _ => HitInfo::Cell {
                        row: r.row,
                        col: r.col,
                    },
                }
            }
            Hit::ColumnHeader(c) => {
                let rc = layout.cell_screen_rect(geom, layout.frozen_rows, c);
                // Where the column ends and where it starts.
                let ends = rc.map(|rc| {
                    if layout.rtl {
                        (rc.x, rc.x + rc.w)
                    } else {
                        (rc.x + rc.w, rc.x)
                    }
                });
                match ends {
                    Some((end, _)) if (x - end).abs() <= EDGE => HitInfo::ColumnEdge { col: c },
                    Some((_, start)) if (x - start).abs() <= EDGE && c > 0 => {
                        let mut p = c - 1;
                        while p > 0 && geom.col_width(p) <= 0.0 {
                            p -= 1;
                        }
                        HitInfo::ColumnEdge { col: p }
                    }
                    _ => HitInfo::ColumnHeader { col: c },
                }
            }
            Hit::RowHeader(r) => {
                let rc = layout.cell_screen_rect(geom, r, layout.frozen_cols);
                match rc {
                    Some(rc) if (y - (rc.y + rc.h)).abs() <= EDGE => HitInfo::RowEdge { row: r },
                    Some(rc) if (y - rc.y).abs() <= EDGE && r > 0 => {
                        let mut p = r - 1;
                        while p > 0 && geom.row_height(p) <= 0.0 {
                            p -= 1;
                        }
                        HitInfo::RowEdge { row: p }
                    }
                    _ => HitInfo::RowHeader { row: r },
                }
            }
            Hit::Corner => HitInfo::Corner,
            Hit::None => HitInfo::None,
        })
    }

    /// Screen rectangle of a range (for the selection overlay); `None` when off-screen.
    pub fn range_rect(
        &mut self,
        req: &ViewRequest,
        (r0, c0): (u32, u32),
        (r1, c1): (u32, u32),
    ) -> Result<Option<ScreenRect>> {
        let (layout, geom) = self.layout(req)?;
        let a = layout.cell_screen_rect(geom, r0.min(r1), c0.min(c1));
        let b = layout.cell_screen_rect(geom, r0.max(r1), c0.max(c1));
        Ok(match (a, b) {
            (Some(a), Some(b)) if layout.rtl => Some(ScreenRect {
                x: b.x.min(a.x + a.w),
                y: a.y,
                w: (a.x + a.w - b.x).max(0.0),
                h: (b.y + b.h - a.y).max(0.0),
            }),
            (Some(a), Some(b)) => Some(ScreenRect {
                x: a.x,
                y: a.y,
                w: (b.x + b.w - a.x).max(0.0),
                h: (b.y + b.h - a.y).max(0.0),
            }),
            (Some(r), None) | (None, Some(r)) => Some(ScreenRect {
                x: r.x,
                y: r.y,
                w: r.w,
                h: r.h,
            }),
            (None, None) => None,
        })
    }

    /// Sheet-space size of the used range plus a margin (for scrollbars).
    pub fn content_size(&mut self, sheet: usize) -> Result<(f64, f64)> {
        self.geometry(sheet)?;
        self.known_size(sheet)
    }

    /// [`Self::content_size`] as far as the rows are fitted to their content, after fitting
    /// some more of them; whether rows are left: a window asks again when it has nothing to do.
    pub fn content_step(&mut self, sheet: usize) -> Result<(f64, f64, bool)> {
        self.view_geometry(sheet, 0.0)?;
        let more = self.fit_more(sheet, true);
        let (w, h) = self.known_size(sheet)?;
        Ok((w, h, more))
    }

    fn known_size(&self, sheet: usize) -> Result<(f64, f64)> {
        let ws = self.sheet(sheet)?;
        // Cells are ordered by (row, col): the last key is on the last row; one pass for
        // the widest column (was two passes over every cell).
        let last_row = ws.cells.last_key_value().map_or(0, |(k, _)| k.0);
        let last_col = widest_column(ws);
        let geom = self.known_geometry(sheet)?;
        let r = (last_row + 100).min(MAX_ROWS - 1);
        let c = (last_col + 30).min(MAX_COLS - 1);
        Ok((
            geom.col_x(c) + geom.col_width(c),
            geom.row_y(r) + geom.row_height(r),
        ))
    }

    /// Formula-bar contents of a cell.
    pub fn cell(&self, sheet: usize, row: u32, col: u32) -> Result<CellDetails> {
        let wb = self.wb()?;
        let ws = self.sheet(sheet)?;
        let address = CellRef { row, col }.to_string();
        let Some(cell) = ws.cell(row, col) else {
            return Ok(CellDetails {
                address,
                input: String::new(),
                display: String::new(),
                array: None,
            });
        };
        // A cell of a legacy array formula shows the array's formula in braces (indexed:
        // scanning the sheet cost over a millisecond per arrow key on a large sheet).
        let slot = self.wb.as_ref().ok_or(EngineError::NoDocument)?;
        if let Some(((ar, ac), range)) = slot.legacy_array_at(sheet, row, col) {
            let text = ws
                .cell(ar, ac)
                .and_then(|c| c.formula.as_ref())
                .map(|f| f.text.clone())
                .unwrap_or_default();
            return Ok(CellDetails {
                address,
                input: format!("{{{}}}", links_cmd::display_links(wb, &format!("={text}"))),
                display: format_cell(wb, cell, &self.locale).text,
                array: Some(range.to_string()),
            });
        }
        let fmt_id = wb.styles.xf(cell.style).map_or(0, |x| x.num_fmt_id);
        let input = match (&cell.formula, &cell.value) {
            (Some(f), _) if !f.text.is_empty() => {
                links_cmd::display_links(wb, &format!("={}", f.text))
            }
            (_, CellValue::Number(n)) => {
                edit_text::number(*n, &wb.styles, fmt_id, &self.locale, wb.date1904)
            }
            (_, CellValue::Bool(b)) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
            (_, CellValue::Text(t)) => t.clone(),
            (_, CellValue::RichText(runs)) => runs.iter().map(|r| r.text.as_str()).collect(),
            (_, CellValue::Error(e)) => e.as_str().to_owned(),
            (_, _) => String::new(),
        };
        let input = if is_quoted(&wb.styles, cell) {
            format!("'{input}")
        } else {
            input
        };
        Ok(CellDetails {
            address,
            input,
            display: format_cell(wb, cell, &self.locale).text,
            array: None,
        })
    }

    /// Sets what the user typed into a cell (one undo step).
    pub fn set_input(&mut self, sheet: usize, row: u32, col: u32, input: &str) -> Result<()> {
        self.set_inputs(sheet, &[(row, col, input.to_owned())])
    }

    /// Sets several cells as one undo step (paste, fill). Text goes where it shows: one
    /// entry for a cell covered by a merged range to the range's top-left cell, a block
    /// that would put text under one is refused ([`MERGED_PART`]).
    pub fn set_inputs(&mut self, sheet: usize, cells: &[(u32, u32, String)]) -> Result<()> {
        let cells = cmd::shown_inputs(self.sheet(sheet)?, cells.to_vec())?;
        self.set_inputs_checked(sheet, &cells, false).map(|_| ())
    }

    /// Enters `input` (`=FORMULA`, braces allowed) as a legacy array formula over `range`
    /// (Ctrl+Shift+Enter, ECMA-376 Part 1, §18.17.2.4): one formula for the whole range,
    /// stored at its top-left cell (§18.3.1.40 `f` with `t="array"`), whose result fills
    /// exactly the range. A single cell inside an existing array formula re-enters that
    /// whole array. One undo step; returns the range used.
    ///
    /// # Errors
    /// Not a formula, the formula does not parse, the range cuts across another array
    /// formula ([`ARRAY_PART`]) or lies in a table, or the cells are locked.
    pub fn set_array_formula(
        &mut self,
        sheet: usize,
        range: CellRange,
        input: &str,
    ) -> Result<CellRange> {
        self.writable()?;
        let locale = self.locale;
        let input = input.trim();
        let input = input
            .strip_prefix('{')
            .and_then(|t| t.strip_suffix('}'))
            .unwrap_or(input);
        let f = input
            .strip_prefix('=')
            .filter(|f| !f.trim().is_empty())
            .ok_or_else(|| EngineError::BadCommand("an array formula starts with =".into()))?;
        let text = bo_formula::localized_input(f, locale.decimal).unwrap_or_else(|| f.to_owned());
        let text = links_cmd::input_links(self.wb()?, &text);
        bo_formula::parse(&text).map_err(|e| EngineError::BadCommand(e.to_string()))?;
        let ws = self.sheet(sheet)?;
        let range = if range.first == range.last {
            legacy_array_at(ws, range.first.row, range.first.col).map_or(range, |(_, r)| r)
        } else {
            range
        };
        if u64::from(range.rows()) * u64::from(range.cols()) > 1_000_000 {
            return Err(EngineError::BadCommand("too many cells".into()));
        }
        let coords: Vec<(u32, u32)> = (range.first.row..=range.last.row)
            .flat_map(|r| (range.first.col..=range.last.col).map(move |c| (r, c)))
            .collect();
        {
            let wb = self.wb()?;
            let open = self.open_ranges(sheet);
            protect::check_range(
                wb,
                ws,
                &open,
                (range.first.row, range.first.col),
                (range.last.row, range.last.col),
            )?;
            let arrays = self
                .wb
                .as_ref()
                .map(|s| s.arrays_of(sheet))
                .unwrap_or_default();
            check_array_parts(&arrays, coords.iter().copied())?;
            let multi = coords.len() > 1;
            let in_table = ws.tables.iter().any(|t| {
                t.range.first.row <= range.last.row
                    && range.first.row <= t.range.last.row
                    && t.range.first.col <= range.last.col
                    && range.first.col <= t.range.last.col
            });
            if multi && in_table {
                return Err(EngineError::Sheet(
                    "multi-cell array formulas are not allowed in tables".into(),
                ));
            }
        }
        let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
        let ws = &mut wb.sheets[sheet];
        let mut old = Vec::with_capacity(coords.len());
        for &(r, c) in &coords {
            let prev = ws.cells.get(&(r, c)).cloned();
            let style = prev.as_ref().map_or(0, |p| p.style);
            if (r, c) == (range.first.row, range.first.col) {
                ws.cells.insert(
                    (r, c),
                    Cell {
                        style,
                        formula: Some(Formula {
                            text: text.clone(),
                            kind: bo_model::sheet::FormulaKind::Array {
                                range: range.to_string().into(),
                            },
                            ..Formula::default()
                        }),
                        ..Cell::default()
                    },
                );
            } else if style != 0 {
                ws.cells.insert(
                    (r, c),
                    Cell {
                        style,
                        ..Cell::default()
                    },
                );
            } else {
                ws.cells.remove(&(r, c));
            }
            old.push((r, c, prev));
        }
        self.live.update(wb, sheet, &coords);
        self.push_undo(UndoEntry::Cells { sheet, cells: old });
        Ok(range)
    }

    /// [`SheetEngine::set_inputs`] that first checks data validation
    /// (§18.3.1.32) when `validate` is set: a `stop` rule refuses the whole
    /// edit (returned, nothing changes); `warning` / `information` rules are
    /// returned after the edit is applied.
    pub fn set_inputs_checked(
        &mut self,
        sheet: usize,
        cells: &[(u32, u32, String)],
        validate: bool,
    ) -> Result<Option<bo_sheet::validation::Rejection>> {
        self.put_inputs(sheet, cells, validate, Entry::Typed)
    }

    /// Enters the text of a cell that was opened and changed (F2), not typed anew: parts of it
    /// with fonts of their own keep them.
    ///
    /// # Errors
    /// As for [`SheetEngine::set_input`].
    pub fn edit_input(&mut self, sheet: usize, row: u32, col: u32, input: &str) -> Result<()> {
        let cells = cmd::shown_inputs(self.sheet(sheet)?, vec![(row, col, input.to_owned())])?;
        self.put_inputs(sheet, &cells, false, Entry::Edited)
            .map(|_| ())
    }

    /// [`SheetEngine::set_inputs_checked`] for texts that came as `entry` tells.
    fn put_inputs(
        &mut self,
        sheet: usize,
        cells: &[(u32, u32, String)],
        validate: bool,
        entry: Entry,
    ) -> Result<Option<bo_sheet::validation::Rejection>> {
        let pasted = entry == Entry::Pasted;
        self.writable()?;
        // Linked workbooks typed by file name (`'[Prices.xlsx]P'!A1`) become link numbers.
        let mapped: Vec<(u32, u32, String)>;
        let cells = match self.wb.as_deref() {
            Some(wb) if !wb.external_links.is_empty() => {
                mapped = cells
                    .iter()
                    .map(|(r, c, t)| {
                        let t = if t.starts_with('=') {
                            links_cmd::input_links(wb, t)
                        } else {
                            t.clone()
                        };
                        (*r, *c, t)
                    })
                    .collect();
                &mapped[..]
            }
            _ => cells,
        };
        let locale = self.locale;
        let now = self.live.now();
        let mut notice = None;
        if validate {
            for (row, col, input) in cells {
                if let Some(r) = self.refusal(sheet, *row, *col, input)? {
                    if r.blocks() {
                        return Ok(Some(r));
                    }
                    notice = Some(r);
                }
            }
        }
        {
            // §18.3.1.85: locked cells of a protected sheet cannot be edited.
            let wb = self.wb()?;
            let ws = self.sheet(sheet)?;
            let open = self.open_ranges(sheet);
            protect::check_cells(wb, ws, &open, cells.iter().map(|(r, c, _)| (*r, *c)))?;
            let arrays = self
                .wb
                .as_ref()
                .map(|s| s.arrays_of(sheet))
                .unwrap_or_default();
            check_array_parts(&arrays, cells.iter().map(|(r, c, _)| (*r, *c)))?;
        }
        let index = self.wb.as_mut().and_then(wb_slot::WbSlot::take_index);
        let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
        if sheet >= wb.sheets.len() {
            return Err(EngineError::PageOutOfRange(sheet));
        }
        let date1904 = wb.date1904;
        let Workbook { sheets, styles, .. } = &mut *wb;
        let ws = &mut sheets[sheet];
        let mut old = Vec::with_capacity(cells.len());
        for (row, col, input) in cells {
            if *row >= MAX_ROWS || *col >= MAX_COLS {
                continue;
            }
            let prev = ws.cells.get(&(*row, *col)).cloned();
            // Text-formatted cells (§18.8.30 id 49 `@`) keep what was typed.
            let text_fmt = prev
                .as_ref()
                .and_then(|c| styles.xf(c.style))
                .is_some_and(|x| {
                    x.num_fmt_id == 49 || styles.custom_num_fmt(x.num_fmt_id) == Some("@")
                });
            // A leading apostrophe makes a text of anything, whatever the format.
            let as_text = input
                .strip_prefix('\'')
                .or_else(|| (text_fmt && !input.is_empty()).then_some(input.as_str()));
            let (cell, mut date_fmt) = if let Some(text) = as_text {
                (Some(text_cell(text, prev.as_ref())), None)
            } else {
                input_to_cell_typed(input, prev.as_ref(), &locale, date1904, now)
            };
            if date_fmt.is_none() && !text_fmt {
                if let Some(f) = cell.as_ref().and_then(|c| c.formula.as_ref()) {
                    date_fmt = formula_number_format(styles, ws, &f.text).map(TypedFormat::Builtin);
                }
            }
            let mut tall = prev.as_ref().is_some_and(|c| may_be_tall(styles, c));
            match cell {
                Some(mut c) => {
                    if let (Entry::Edited, CellValue::Text(text), Some(CellValue::RichText(runs))) =
                        (entry, &c.value, prev.as_ref().map(|p| &p.value))
                    {
                        if let Some(runs) = bo_sheet::rich::edited(runs, text) {
                            c.value = CellValue::RichText(runs);
                        }
                    }
                    if input.starts_with('\'') && !pasted {
                        c.style = quoted_style(styles, c.style);
                    }
                    if let Some(f) = &date_fmt {
                        c.style = date_style(styles, c.style, f, &locale);
                    }
                    if has_lines(&c.value) && !prev.as_ref().is_some_and(|p| has_lines(&p.value)) {
                        c.style = wrapped_style(styles, c.style);
                    }
                    tall |= may_be_tall(styles, &c);
                    ws.cells.insert((*row, *col), c);
                }
                None => {
                    ws.cells.remove(&(*row, *col));
                }
            }
            if tall {
                if let Some(info) = ws.rows.get_mut(row) {
                    bo_sheet::geometry::follow_content(info);
                }
            }
            old.push((*row, *col, prev));
        }
        let coords: Vec<(u32, u32)> = old.iter().map(|(r, c, _)| (*r, *c)).collect();
        self.live.update(wb, sheet, &coords);
        if let Some(slot) = self.wb.as_mut() {
            slot.restore_index(index, sheet, &coords);
        }
        self.refit_rows(sheet, &coords);
        let depth = self.undo.len();
        self.push_undo(UndoEntry::Cells { sheet, cells: old });
        // Tables: header names, automatic expansion, calculated columns (SHEET-TABLE-001).
        self.tables_after_input(sheet, &coords);
        // One entry (Ctrl+Enter: the same in several cells), not a block of values.
        if !pasted && cells.windows(2).all(|w| w[0].2 == w[1].2) {
            self.widen_for_typed(sheet, &coords, depth);
        }
        Ok(notice)
    }

    /// Widens the columns whose typed numbers do not fit, in the same undo step (the entry
    /// at `depth` of the undo list), see [`bo_sheet::typed_width`].
    fn widen_for_typed(&mut self, sheet: usize, cells: &[(u32, u32)], depth: usize) {
        let Some(wb) = self.wb.as_deref() else { return };
        let Some(ws) = wb.sheets.get(sheet) else {
            return;
        };
        let candidates: Vec<(u32, u32)> = cells
            .iter()
            .copied()
            .filter(|&(r, c)| bo_sheet::typed_width::may_widen(wb, ws, r, c))
            .collect();
        if candidates.is_empty() {
            return;
        }
        let Ok(geometry) = self.geometry(sheet) else {
            return;
        };
        let metrics = geometry.metrics;
        let ppp = geometry.screen.unwrap_or(bo_sheet::fit::PLAIN);
        let shown: Vec<f64> = candidates
            .iter()
            .map(|&(_, c)| geometry.col_width(c))
            .collect();
        let Some(wb) = self.wb.as_deref_mut() else {
            return;
        };
        let mut wider: std::collections::BTreeMap<u32, f64> = std::collections::BTreeMap::new();
        for (&(r, c), &width) in candidates.iter().zip(&shown) {
            let need = bo_sheet::typed_width::needed(
                wb,
                sheet,
                r,
                c,
                &mut self.fonts,
                &self.locale,
                metrics,
                ppp,
            );
            if let Some((need, _)) = need.filter(|(_, shows)| *shows > width + 0.01) {
                let e = wider.entry(c).or_insert(need);
                *e = e.max(need);
            }
        }
        if wider.is_empty() {
            return;
        }
        let ws = &wb.sheets[sheet];
        let cols = ws.cols.clone();
        // Drawings keep their size when a column changes: their anchors are part of the step.
        let drawn = !ws.shape_groups.is_empty();
        let whole = match self.undo.get(depth) {
            Some(UndoEntry::Cells { cells, .. }) if drawn => {
                let mut before = Box::new(wb.clone());
                for (r, c, cell) in cells {
                    match cell {
                        Some(cell) => before.sheets[sheet].cells.insert((*r, *c), cell.clone()),
                        None => before.sheets[sheet].cells.remove(&(*r, *c)),
                    };
                }
                Some(before)
            }
            _ => None,
        };
        bo_sheet::shapes::keeping_sizes(&mut wb.sheets[sheet], metrics, |ws| {
            for (c, w) in &wider {
                bo_sheet::rowcol::set_best_width(ws, &metrics, *c, *w);
            }
        });
        self.invalidate(Some(sheet));
        // A whole-workbook step already holds the widths before.
        if let Some(e) = self.undo.get_mut(depth) {
            if let Some(before) = whole {
                *e = UndoEntry::Workbook(before);
            } else if matches!(e, UndoEntry::Cells { .. }) {
                let typed = std::mem::replace(e, UndoEntry::Group(Vec::new()));
                *e = UndoEntry::Group(vec![typed, UndoEntry::Cols { sheet, cols }]);
            }
        }
    }

    fn push_undo(&mut self, e: UndoEntry) {
        self.preview = None;
        self.undo.push(e);
        self.redo.clear();
    }

    /// Inserts (`count > 0`) rows or columns at `at`, or deletes them (`delete = true`).
    pub fn structural(
        &mut self,
        sheet: usize,
        rows: bool,
        at: u32,
        count: u32,
        delete: bool,
    ) -> Result<()> {
        self.writable()?;
        let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
        if sheet >= wb.sheets.len() || count == 0 {
            return Ok(());
        }
        let action = match (rows, delete) {
            (true, false) => protect::Action::InsertRows,
            (true, true) => protect::Action::DeleteRows,
            (false, false) => protect::Action::InsertColumns,
            (false, true) => protect::Action::DeleteColumns,
        };
        protect::check(&wb.sheets[sheet], action)?;
        let dim = if rows {
            bo_sheet::calc::Dimension::Rows
        } else {
            bo_sheet::calc::Dimension::Cols
        };
        let shift = bo_sheet::shift::RefShift::new(dim, at, count, !delete);
        structure_undo::check(&wb.sheets[sheet], shift.into())?;
        // A table keeps one data row.
        if let Some((kept, rest)) =
            bo_sheet::band::Shift::from(shift).keep_data_row(&wb.sheets[sheet])
        {
            let depth = self.undo.len();
            self.empty_cells(sheet, kept)?;
            if rest.is_some() {
                self.structural(sheet, true, at + 1, count - 1, true)?;
            }
            self.merge_history_since(depth);
            return Ok(());
        }
        let before = structure_undo::Before::new(wb, sheet, shift.into());
        let adj: &dyn FormulaAdjuster = &self.adjuster;
        match (rows, delete) {
            (true, false) => bo_sheet::ops::insert_rows(wb, sheet, at, count, adj),
            (true, true) => bo_sheet::ops::delete_rows(wb, sheet, at, count, adj),
            (false, false) => bo_sheet::ops::insert_cols(wb, sheet, at, count, adj),
            (false, true) => bo_sheet::ops::delete_cols(wb, sheet, at, count, adj),
        }
        .map_err(|e| EngineError::Sheet(e.to_string()))?;
        let step = before.finish(wb);
        self.live.reload_moved(wb, sheet, &shift);
        self.invalidate(Some(sheet));
        self.push_undo(UndoEntry::Structure(Box::new(step)));
        if let Some(c) = self.collab.as_mut() {
            c.pending.push(collab::LocalStruct {
                sheet,
                rows,
                at,
                count,
                delete,
            });
        }
        Ok(())
    }

    fn apply(&mut self, e: UndoEntry) -> Result<UndoEntry> {
        let e = match e {
            // Undone newest first; the inverses replay oldest first.
            UndoEntry::Group(list) => {
                let mut inv = Vec::with_capacity(list.len());
                for e in list.into_iter().rev() {
                    inv.push(self.apply(e)?);
                }
                return Ok(UndoEntry::Group(inv));
            }
            UndoEntry::Cols { sheet, mut cols } => {
                let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
                let ws = wb
                    .sheets
                    .get_mut(sheet)
                    .ok_or(EngineError::PageOutOfRange(sheet))?;
                std::mem::swap(&mut ws.cols, &mut cols);
                self.invalidate(Some(sheet));
                return Ok(UndoEntry::Cols { sheet, cols });
            }
            UndoEntry::Light(step) => {
                let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
                let before = wb.sheets.len();
                let inv = step.apply(wb, &self.adjuster);
                self.invalidate(None);
                self.sync_light(&inv, before);
                return Ok(UndoEntry::Light(Box::new(inv)));
            }
            UndoEntry::Structure(step) => {
                let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
                let (sheet, shift) = step.change();
                let inv = step.apply(wb);
                match shift.band {
                    None => self.live.reload_moved(wb, sheet, &shift.shift),
                    Some(_) => self.live.reload(wb),
                }
                self.invalidate(None);
                return Ok(UndoEntry::Structure(Box::new(inv)));
            }
            e => e,
        };
        let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
        let mut touched: Option<(usize, Vec<(u32, u32)>)> = None;
        let inverse = match e {
            UndoEntry::Cells { sheet, cells } => {
                touched = Some((sheet, cells.iter().map(|(r, c, _)| (*r, *c)).collect()));
                let ws = wb
                    .sheets
                    .get_mut(sheet)
                    .ok_or(EngineError::PageOutOfRange(sheet))?;
                let mut inv = Vec::with_capacity(cells.len());
                for (r, c, cell) in cells.into_iter().rev() {
                    let cur = match cell {
                        Some(cell) => ws.cells.insert((r, c), cell),
                        None => ws.cells.remove(&(r, c)),
                    };
                    inv.push((r, c, cur));
                }
                UndoEntry::Cells { sheet, cells: inv }
            }
            UndoEntry::Workbook(prev) => {
                let cur = std::mem::replace(wb, *prev);
                self.invalidate(None);
                UndoEntry::Workbook(Box::new(cur))
            }
            UndoEntry::Group(_)
            | UndoEntry::Light(_)
            | UndoEntry::Structure(_)
            | UndoEntry::Cols { .. } => return Err(EngineError::Sheet("nested undo group".into())),
        };
        if let Some(wb) = self.wb.as_deref_mut() {
            match touched {
                Some((sheet, cells)) => {
                    self.live.update(wb, sheet, &cells);
                    self.refit_rows(sheet, &cells);
                }
                None => self.live.rebuild(wb),
            }
        }
        Ok(inverse)
    }

    /// Undoes the last edit; `false` when there is nothing to undo.
    pub fn undo(&mut self) -> Result<bool> {
        self.writable()?;
        let Some(e) = self.undo.pop() else {
            return Ok(false);
        };
        self.preview = None;
        let watches = self.watches_by_sheet();
        let inv = self.apply(e)?;
        self.restore_watches(watches);
        self.redo.push(inv);
        Ok(true)
    }

    /// Redoes the last undone edit; `false` when there is nothing to redo.
    pub fn redo(&mut self) -> Result<bool> {
        self.writable()?;
        let Some(e) = self.redo.pop() else {
            return Ok(false);
        };
        self.preview = None;
        let watches = self.watches_by_sheet();
        let inv = self.apply(e)?;
        self.restore_watches(watches);
        self.undo.push(inv);
        Ok(true)
    }

    /// The watched cells of each sheet (by name): the watch window is not part of
    /// the undo history, so undo / redo of a whole-workbook step keeps them.
    fn watches_by_sheet(&self) -> Vec<(String, Vec<bo_model::sheet::CellRef>)> {
        self.wb.as_deref().map_or_else(Vec::new, |wb| {
            wb.sheets
                .iter()
                .map(|ws| (ws.name.clone(), bo_sheet::errcheck::cell_watches(ws)))
                .collect()
        })
    }

    fn restore_watches(&mut self, watches: Vec<(String, Vec<bo_model::sheet::CellRef>)>) {
        if let Some(wb) = self.wb.as_deref_mut() {
            for (name, cells) in watches {
                if let Some(ws) = wb.sheets.iter_mut().find(|s| s.name == name) {
                    bo_sheet::errcheck::set_cell_watches(ws, &cells);
                }
            }
        }
    }

    /// Number of undo steps.
    #[must_use]
    pub fn history_len(&self) -> usize {
        self.undo.len()
    }

    /// Joins the undo steps after the first `depth` into one; returns the length afterwards.
    pub fn merge_history_since(&mut self, depth: usize) -> usize {
        if self.undo.len() > depth + 1 {
            let tail = self.undo.split_off(depth);
            self.undo.push(UndoEntry::Group(tail));
        }
        self.undo.len()
    }

    /// Undo is available.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Redo is available.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Adds a sheet at the end; returns its index.
    pub fn add_sheet(&mut self, name: Option<&str>) -> Result<usize> {
        self.writable()?;
        let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
        protect::check_structure(wb)?;
        let before = Box::new(wb.clone());
        let mut n = wb.sheets.len() + 1;
        let name = match name {
            Some(s) if !s.trim().is_empty() => s.trim().to_owned(),
            _ => loop {
                let cand = format!("Sheet{n}");
                if wb
                    .sheets
                    .iter()
                    .all(|s| !bo_formula::same_name(&s.name, &cand))
                {
                    break cand;
                }
                n += 1;
            },
        };
        if wb
            .sheets
            .iter()
            .any(|s| bo_formula::same_name(&s.name, &name))
        {
            return Err(EngineError::Sheet(format!("sheet '{name}' already exists")));
        }
        let mut ws = Worksheet::new(&name);
        ws.sheet_id = wb.sheets.iter().map(|s| s.sheet_id).max().unwrap_or(0) + 1;
        wb.sheets.push(ws);
        let idx = wb.sheets.len() - 1;
        self.live.rebuild(wb);
        self.geometry.push(None);
        self.push_undo(UndoEntry::Workbook(before));
        Ok(idx)
    }

    /// Renames a sheet (ECMA-376 §18.2.19: ≤ 31 chars, no `[]:*?/\`).
    pub fn rename_sheet(&mut self, sheet: usize, name: &str) -> Result<()> {
        self.writable()?;
        let name = name.trim();
        if name.is_empty()
            || name.chars().count() > 31
            || name.contains(['[', ']', ':', '*', '?', '/', '\\'])
        {
            return Err(EngineError::Sheet(format!("invalid sheet name '{name}'")));
        }
        let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
        protect::check_structure(wb)?;
        if wb
            .sheets
            .iter()
            .enumerate()
            .any(|(i, s)| i != sheet && bo_formula::same_name(&s.name, name))
        {
            return Err(EngineError::Sheet(format!("sheet '{name}' already exists")));
        }
        let before = Box::new(wb.clone());
        let ws = wb
            .sheets
            .get_mut(sheet)
            .ok_or(EngineError::PageOutOfRange(sheet))?;
        let old = std::mem::replace(&mut ws.name, name.to_owned());
        // Pivot caches follow their source sheet (§18.10.1 worksheetSource/@sheet).
        for c in &mut wb.pivot_caches {
            if c.source_sheet
                .as_deref()
                .is_some_and(|s| bo_formula::same_name(s, &old))
            {
                c.source_sheet = Some(name.to_owned());
            }
        }
        // Formulas, names, charts and rules that name the sheet follow.
        bo_sheet::sheets::rename_references(wb, &old, name);
        self.live.rebuild(wb);
        self.push_undo(UndoEntry::Workbook(before));
        Ok(())
    }

    /// Deletes a sheet (a workbook keeps at least one).
    pub fn delete_sheet(&mut self, sheet: usize) -> Result<()> {
        self.writable()?;
        let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
        protect::check_structure(wb)?;
        if wb.sheets.len() <= 1 || sheet >= wb.sheets.len() {
            return Err(EngineError::Sheet("cannot delete the last sheet".into()));
        }
        let before = Box::new(wb.clone());
        bo_sheet::sheets::delete_references(wb, sheet);
        wb.sheets.remove(sheet);
        self.live.rebuild(wb);
        self.invalidate(None);
        self.push_undo(UndoEntry::Workbook(before));
        Ok(())
    }

    /// Serialises the workbook: `xlsx`, `csv` of `sheet`, `ods`, `html` (every sheet
    /// as an HTML table), `html-sheet` (only `sheet`), `mht` (that page as a
    /// single-file web page) or `xml` (Flat OPC of the
    /// `.xlsx` package, not encrypted; CORE-FMT-003), `slk` / `dif` / `prn` of `sheet`
    /// (CORE-FMT-004). Chart caches are refreshed
    /// from their ranges first (§21.2.2.120 `numCache`).
    ///
    /// A file has the shared sheet, not what somebody filters in a view of their own.
    pub fn save(&mut self, format: &str, sheet: usize) -> Result<Vec<u8>> {
        if format == recovery::FORMAT {
            return self.save_recovery_later()?.write();
        }
        self.with_shared_views(|e| e.save_shown(format, sheet))
    }

    /// `f` with the view everybody shares in place of the user's own.
    pub(crate) fn with_shared_views<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let own = self.wb.as_deref().is_some_and(bo_sheet::own_view::any);
        if !own {
            return f(self);
        }
        let swap = |e: &mut Self| e.wb.as_deref_mut().map(bo_sheet::own_view::swap_all);
        swap(self);
        let done = f(self);
        swap(self);
        done
    }

    fn save_shown(&mut self, format: &str, sheet: usize) -> Result<Vec<u8>> {
        if matches!(format, "xlsx" | "xml") {
            self.refresh_for_file();
            let (bytes, packing) = self.shared()?.package()?;
            if format == "xml" {
                return bo_opc::flat::zip_to_flat(&bytes)
                    .map_err(|e| EngineError::Format(e.to_string()));
            }
            return packing.lock(bytes);
        }
        // ODF 1.3 spreadsheet: values, OpenFormula formulas, cell styles.
        if format == "ods" {
            return bo_odf::write_ods(&self.to_ods()?)
                .map_err(|e| EngineError::Sheet(e.to_string()));
        }
        self.save_other(format, sheet)
    }

    /// What a `.xlsx` file keeps of calculated things, brought up to date.
    pub(crate) fn refresh_for_file(&mut self) {
        let locale = self.locale;
        // Without anything to bring up to date the workbook is only read, so that saving a
        // file just opened does not wait for its formula engine.
        let stale = self.wb.as_deref().is_some_and(|wb| {
            self.live.needs_calculation()
                || theme_file::has_own_drawings(wb)
                || query_cmd::has_ecma_parts(wb)
                || wb.sheets.iter().any(|s| {
                    !s.form_controls.is_empty()
                            || s.charts.iter().any(|c| c.dirty || c.part.is_empty())
                            // Linked pictures that are new or changed (`store_linked_pictures`).
                            || s.shape_groups.iter().any(|g| !g.in_file)
                })
        });
        if stale {
            // Manual calculation with calcPr/@calcOnSave (§18.2.2): calculate first, so that the
            // stored pictures and chart values below are those of the saved cells.
            if let Some(wb) = self.wb.as_deref_mut() {
                let calc = bo_sheet::calcopts::CalcSettings::read(wb);
                if calc.calc_on_save && self.live.needs_calculation() {
                    self.live.calculate(wb, None);
                    self.invalidate(None);
                }
            }
            self.store_linked_pictures();
            if let Some(wb) = self.wb.as_deref_mut() {
                if wb
                    .sheets
                    .iter()
                    .any(|s| s.charts.iter().any(|c| c.dirty || c.part.is_empty()))
                {
                    bo_sheet::chart::refresh_caches(wb, &locale);
                }
                // A file of another program without a theme that got shapes here.
                if theme_file::has_own_drawings(wb) {
                    theme_file::add_default_theme(wb);
                }
                // Form controls agree with their linked cells in the saved file.
                bo_sheet::formctl::sync_from_links(wb);
                // Connections and query tables of the Get & Transform queries (§18.12–13).
                query_cmd::sync_ecma_parts(wb);
            }
        }
    }

    pub(crate) fn shared(&self) -> Result<crate::PendingSave> {
        let wb = self.wb.as_ref().ok_or(EngineError::NoDocument)?;
        let app = saved_results::app_to_save(wb, &self.live);
        let packing = crate::later_save::Packing {
            file_variant: self.file_variant,
            save_variant: self.save_variant,
            legacy_vba: self.legacy_vba.clone(),
            props: self.props.clone(),
            scrub: self.scrub.clone(),
            sec: self.sec.clone(),
            signed: self.signed.clone(),
            password: self.save_password.clone(),
            losses: None,
        };
        Ok(crate::PendingSave::workbook(wb.share(), app, packing))
    }

    fn save_other(&self, format: &str, sheet: usize) -> Result<Vec<u8>> {
        let wb = self.wb()?;
        match format {
            "csv" => {
                let opts = csv_options(&self.locale);
                let ws = self.sheet(sheet)?;
                // Every row is written out to the last used column: a few cells far
                // apart would make a file of gigabytes.
                let area = ws.used_range().map_or(0, |r| {
                    (u64::from(r.last.row) + 1) * (u64::from(r.last.col) + 1)
                });
                if area > MAX_CSV_CELLS {
                    return Err(EngineError::Sheet(format!(
                        "the used range has {area} cells (CSV holds at most {MAX_CSV_CELLS})"
                    )));
                }
                Ok(bo_xlsx::write_csv(ws, &opts))
            }
            // HTML tables: displayed text, cell formatting, merged cells.
            // `mht`: the same page of every sheet as a single-file web page (RFC 2557).
            "html" | "html-sheet" | "mht" => {
                let only = (format == "html-sheet").then_some(sheet);
                if only.is_some() {
                    self.sheet(sheet)?;
                }
                let title = self
                    .name
                    .rsplit_once('.')
                    .map_or(self.name.as_str(), |(b, _)| b);
                let html = bo_html::write_workbook_html(wb, only, &self.locale, title);
                if format == "mht" {
                    return Ok(bo_html::write_mht_page(&html, &[]));
                }
                Ok(html.into_bytes())
            }
            // Legacy text formats of one sheet (CORE-FMT-004): SYLK with formulas and
            // basic formatting, DIF values, formatted space-delimited text.
            "slk" | "sylk" => Ok(bo_tabular::write_sylk(wb, self.sheet(sheet)?)),
            "dif" => bo_tabular::write_dif(self.sheet(sheet)?)
                .map_err(|e| EngineError::Sheet(e.to_string())),
            "prn" => bo_tabular::write_prn(wb, self.sheet(sheet)?, &self.locale)
                .map_err(|e| EngineError::Sheet(e.to_string())),
            other => Err(EngineError::Unsupported(other.to_owned())),
        }
    }

    /// Glyph outlines for the canvas (same as the document engine).
    #[must_use]
    pub fn glyph_outlines_json(&self, face: u32, glyphs: &[u16]) -> String {
        serde_json::to_string(&self.glyph_outlines(face, glyphs)).unwrap_or_else(|_| "[]".into())
    }

    /// Outlines as structs (tests, native hosts).
    #[must_use]
    pub fn glyph_outlines(&self, face: u32, glyphs: &[u16]) -> Vec<GlyphOutline> {
        if face as usize >= self.fonts.len() {
            return Vec::new();
        }
        let id = bo_text::FaceId(face);
        let upem = self.fonts.info(id).units_per_em;
        glyphs
            .iter()
            .map(|&g| GlyphOutline {
                face,
                glyph: g,
                units_per_em: upem,
                path: bo_text::outline_svg_path(&self.fonts.outline(id, g)),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> SheetEngine {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("Book1.xlsx").unwrap();
        e
    }

    #[test]
    fn parses_vietnamese_and_english_numbers() {
        let vi = Locale::VI_VN;
        assert_eq!(parse_number("1.234,5", &vi), Some(1234.5));
        assert_eq!(parse_number("12,5%", &vi), Some(0.125));
        assert_eq!(parse_number("-3", &vi), Some(-3.0));
        assert_eq!(parse_number("abc", &vi), None);
        assert_eq!(parse_number("1,234.5", &Locale::EN_US), Some(1234.5));
    }

    #[test]
    fn input_round_trips_through_formula_bar() {
        let mut e = engine();
        e.set_input(0, 0, 0, "1.234,5").unwrap();
        e.set_input(0, 1, 0, "=SUM(A1:A1)").unwrap();
        e.set_input(0, 2, 0, "Hà Nội").unwrap();
        e.set_input(0, 3, 0, "đúng").unwrap();
        assert_eq!(e.cell(0, 0, 0).unwrap().input, "1234,5");
        assert_eq!(e.cell(0, 1, 0).unwrap().input, "=SUM(A1:A1)");
        assert_eq!(e.cell(0, 2, 0).unwrap().display, "Hà Nội");
        assert_eq!(e.cell(0, 3, 0).unwrap().input, "TRUE");
        assert_eq!(e.cell(0, 2, 0).unwrap().address, "A3");
        e.set_input(0, 2, 0, "").unwrap();
        assert_eq!(e.info().unwrap().sheets[0].last_row, Some(3));
        assert!(e.workbook().unwrap().sheets[0].cell(2, 0).is_none());
    }

    #[test]
    fn formulas_recalculate_and_follow_structure() {
        let mut e = engine();
        e.set_input(0, 0, 0, "2").unwrap();
        e.set_input(0, 1, 0, "3").unwrap();
        e.set_input(0, 2, 0, "=SUM(A1:A2)*2").unwrap();
        assert_eq!(e.cell(0, 2, 0).unwrap().display, "10");
        e.set_input(0, 0, 0, "5").unwrap();
        assert_eq!(e.cell(0, 2, 0).unwrap().display, "16");
        e.structural(0, true, 0, 1, false).unwrap();
        assert_eq!(e.cell(0, 3, 0).unwrap().input, "=SUM(A2:A3)*2");
        assert_eq!(e.cell(0, 3, 0).unwrap().display, "16");
        e.set_now_ms(1_793_000_000_000);
        e.set_input(0, 5, 0, "=YEAR(TODAY())").unwrap();
        assert_eq!(e.cell(0, 5, 0).unwrap().display, "2026");
    }

    #[test]
    fn undo_redo_cells_and_structure() {
        let mut e = engine();
        e.set_input(0, 0, 0, "1").unwrap();
        e.set_input(0, 0, 0, "2").unwrap();
        e.structural(0, true, 0, 2, false).unwrap();
        assert_eq!(e.cell(0, 2, 0).unwrap().input, "2");
        assert!(e.undo().unwrap());
        assert_eq!(e.cell(0, 0, 0).unwrap().input, "2");
        assert!(e.undo().unwrap());
        assert_eq!(e.cell(0, 0, 0).unwrap().input, "1");
        assert!(e.redo().unwrap());
        assert!(e.redo().unwrap());
        assert_eq!(e.cell(0, 2, 0).unwrap().input, "2");
        assert!(!e.redo().unwrap());
    }

    #[test]
    fn renders_hit_tests_and_saves() {
        let mut e = engine();
        e.set_input(0, 1, 1, "Xin chào").unwrap();
        let req = ViewRequest {
            sheet: 0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            width: 400.0,
            height: 300.0,
        };
        let page = e.render(&req).unwrap();
        assert_ne!(page.commands.len(), 0);
        let r = e.range_rect(&req, (1, 1), (1, 1)).unwrap().unwrap();
        assert_eq!(
            e.hit_test(&req, r.x + 1.0, r.y + 1.0).unwrap(),
            HitInfo::Cell { row: 1, col: 1 }
        );
        assert_eq!(e.hit_test(&req, 1.0, 1.0).unwrap(), HitInfo::Corner);
        let bytes = e.save("xlsx", 0).unwrap();
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&bytes, "x.xlsx").unwrap();
        assert_eq!(back.cell(0, 1, 1).unwrap().input, "Xin chào");
        let csv = e.save("csv", 0).unwrap();
        assert!(String::from_utf8_lossy(&csv).contains("Xin chào"));
        assert!(e.export_pdf().unwrap().starts_with(b"%PDF"));
    }

    /// (first col, last col, width in px, hidden), (row, height, hidden), merges of sheet 1.
    type Axes = (
        Vec<(u32, u32, Option<i64>, bool)>,
        Vec<(u32, Option<f64>, bool)>,
        Vec<String>,
    );

    fn axes(e: &SheetEngine) -> Axes {
        let ws = &e.workbook().unwrap().sheets[0];
        let cols = ws
            .cols
            .iter()
            .map(|c| {
                // Compared in pixels of a 7 px digit (§18.3.1.13).
                let px = c
                    .width
                    .map(|w| ((256.0 * w + 18.0) / 256.0 * 7.0).trunc() as i64);
                (c.min, c.max, px, c.hidden)
            })
            .collect();
        let rows = ws
            .rows
            .iter()
            .filter(|(_, r)| r.custom_height || r.hidden)
            .map(|(&i, r)| (i, r.height.filter(|_| r.custom_height), r.hidden))
            .collect();
        let mut merges: Vec<String> = ws
            .merges
            .iter()
            .map(|m| {
                format!(
                    "{}:{}-{}:{}",
                    m.first.row, m.first.col, m.last.row, m.last.col
                )
            })
            .collect();
        merges.sort();
        (cols, rows, merges)
    }

    #[test]
    fn ods_keeps_column_widths_row_heights_hidden_and_merges() {
        let bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/corpus/sheet/layout-3.xlsx"
        ))
        .unwrap();
        let mut e = SheetEngine::with_bundled_fonts();
        e.open(&bytes, "layout-3.xlsx").unwrap();
        let want = axes(&e);
        assert!(!want.0.is_empty() && !want.1.is_empty() && want.2.len() == 3);
        let ods = e.save("ods", 0).unwrap();
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&ods, "layout-3.ods").unwrap();
        assert_eq!(axes(&back), want);
    }

    /// Per used cell: edge line styles (dash-dot kinds as the dashes ODF keeps), vertical
    /// alignment and diagonals.
    fn borders(e: &SheetEngine) -> Vec<String> {
        let wb = e.workbook().unwrap();
        let ws = &wb.sheets[0];
        ws.cells
            .iter()
            .map(|(&(r, c), cell)| {
                let st = bo_sheet::style::format_state(wb, 0, r, c, &Locale::VI_VN);
                let edges: Vec<&str> = st
                    .borders
                    .iter()
                    .map(|b| match b.as_str() {
                        "dashDot" | "dashDotDot" => "dashed",
                        "mediumDashDot" | "mediumDashDotDot" | "slantDashDot" => "mediumDashed",
                        o => o,
                    })
                    .collect();
                let b = wb
                    .styles
                    .xf(cell.style)
                    .and_then(|x| wb.styles.borders.get(x.border_id as usize))
                    .cloned()
                    .unwrap_or_default();
                format!(
                    "{r}:{c} {edges:?} {} {} {} strike={} rot={} indent={} shrink={}",
                    st.v_align,
                    b.diagonal_up,
                    b.diagonal_down,
                    st.strike,
                    st.rotation,
                    st.indent,
                    st.shrink
                )
            })
            .collect()
    }

    #[test]
    fn ods_keeps_borders_diagonals_alignment_and_text_layout() {
        let bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/corpus/sheet/styles-3.xlsx"
        ))
        .unwrap();
        let mut e = SheetEngine::with_bundled_fonts();
        e.open(&bytes, "styles-3.xlsx").unwrap();
        let want = borders(&e);
        assert!(want.iter().any(|w| w.contains("double")));
        assert!(want.iter().any(|w| w.contains("true true")));
        for part in ["strike=true", "rot=255", "indent=3", "shrink=true"] {
            assert!(want.iter().any(|w| w.contains(part)), "{part}");
        }
        let ods = e.save("ods", 0).unwrap();
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&ods, "styles-3.ods").unwrap();
        assert_eq!(borders(&back), want);
    }

    /// Every cell of sheet 1 as displayed, with its colour.
    fn shown(e: &SheetEngine) -> Vec<String> {
        let wb = e.workbook().unwrap();
        wb.sheets[0]
            .cells
            .iter()
            .map(|(&(r, c), cell)| {
                let f = format_cell(wb, cell, &Locale::VI_VN);
                format!("{r}:{c} {} {:?}", f.text, f.color)
            })
            .collect()
    }

    #[test]
    fn ods_keeps_number_formats_dates_and_times() {
        let bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/corpus/sheet/styles-3.xlsx"
        ))
        .unwrap();
        let mut e = SheetEngine::with_bundled_fonts();
        e.open(&bytes, "styles-3.xlsx").unwrap();
        // Typed values take date, time and percentage formats.
        for (col, input) in ["13/12/2026", "13:45", "12,5%", "-1234,5"]
            .iter()
            .enumerate()
        {
            e.set_input(0, 40, col as u32, input).unwrap();
        }
        let want = shown(&e);
        assert!(want.iter().any(|w| w.contains("13/12/2026")));
        let ods = e.save("ods", 0).unwrap();
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&ods, "styles-3.ods").unwrap();
        assert_eq!(shown(&back), want);
        let wb = back.workbook().unwrap();
        assert!(matches!(
            wb.sheets[0].cell(40, 0).map(|c| &c.value),
            Some(CellValue::Number(_))
        ));
    }

    #[test]
    fn ods_keeps_comments_and_hidden_sheets() {
        let notes = |e: &SheetEngine| -> Vec<String> {
            let wb = e.workbook().unwrap();
            wb.sheets
                .iter()
                .flat_map(|ws| {
                    let state = format!("{}:{:?}", ws.name, ws.state);
                    std::iter::once(state).chain(ws.comments.iter().map(|c| {
                        let text: String = c.text.iter().map(|r| r.text.as_str()).collect();
                        format!("{:?} {} {text}", c.cell, c.author)
                    }))
                })
                .collect()
        };
        for name in ["comments-3.xlsx", "ext-1.xlsx"] {
            let bytes = std::fs::read(format!(
                "{}/../../tests/corpus/sheet/{name}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let mut e = SheetEngine::with_bundled_fonts();
            e.open(&bytes, name).unwrap();
            let want = notes(&e);
            assert!(want
                .iter()
                .any(|w| w.contains("Hidden") || w.contains("CellRef")));
            let ods = e.save("ods", 0).unwrap();
            let mut back = SheetEngine::with_bundled_fonts();
            back.open(&ods, "a.ods").unwrap();
            assert_eq!(notes(&back), want, "{name}");
        }
    }

    #[test]
    fn ods_keeps_cell_links() {
        // (cell, url, place) of every linked cell.
        let links = |e: &SheetEngine| -> Vec<String> {
            let ws = &e.workbook().unwrap().sheets[0];
            let mut out: Vec<String> = ws
                .hyperlinks
                .iter()
                .flat_map(|h| {
                    let r = h.range;
                    (r.first.row..=r.last.row).flat_map(move |row| {
                        (r.first.col..=r.last.col)
                            .map(move |col| format!("{row}:{col} {:?} {:?}", h.target, h.location))
                    })
                })
                .collect();
            out.sort();
            out
        };
        let bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/corpus/sheet/links-3.xlsx"
        ))
        .unwrap();
        let mut e = SheetEngine::with_bundled_fonts();
        e.open(&bytes, "links-3.xlsx").unwrap();
        let want = links(&e);
        assert!(want.iter().any(|w| w.contains("https://")));
        assert!(want.iter().any(|w| w.contains("!C3")));
        let ods = e.save("ods", 0).unwrap();
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&ods, "links-3.ods").unwrap();
        assert_eq!(links(&back), want);
    }

    #[test]
    fn ods_keeps_frozen_panes() {
        for name in ["panes-1.xlsx", "panes-2.xlsx"] {
            let bytes = std::fs::read(format!(
                "{}/../../tests/corpus/sheet/{name}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let mut e = SheetEngine::with_bundled_fonts();
            e.open(&bytes, name).unwrap();
            let pane = |e: &SheetEngine| e.workbook().unwrap().sheets[0].views[0].pane.clone();
            let want = pane(&e);
            assert!(want.is_some());
            let ods = e.save("ods", 0).unwrap();
            let mut back = SheetEngine::with_bundled_fonts();
            back.open(&ods, "a.ods").unwrap();
            assert_eq!(pane(&back), want, "{name}");
        }
    }

    #[test]
    fn ods_keeps_defined_names() {
        let names = |e: &SheetEngine| -> Vec<String> {
            let mut out: Vec<String> = e
                .workbook()
                .unwrap()
                .defined_names
                .iter()
                .filter(|n| !n.name.starts_with("_xlnm."))
                .map(|n| format!("{} {} {:?}", n.name, n.formula, n.local_sheet))
                .collect();
            out.sort();
            out
        };
        let bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/corpus/sheet/names-3.xlsx"
        ))
        .unwrap();
        let mut e = SheetEngine::with_bundled_fonts();
        e.open(&bytes, "names-3.xlsx").unwrap();
        e.set_input(0, 30, 0, "=TyGia*2").unwrap();
        let want = names(&e);
        assert!(want.iter().any(|w| w.ends_with("Some(1)")));
        let value = |e: &SheetEngine| {
            e.workbook().unwrap().sheets[0]
                .cell(30, 0)
                .map(|c| c.value.clone())
        };
        let v = value(&e);
        let ods = e.save("ods", 0).unwrap();
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&ods, "names-3.ods").unwrap();
        assert_eq!(names(&back), want);
        assert_eq!(value(&back), v);
    }

    #[test]
    fn ods_keeps_data_validation() {
        let rules = |e: &SheetEngine| -> Vec<bo_model::sheet::DataValidation> {
            e.workbook()
                .unwrap()
                .sheets
                .iter()
                .flat_map(|ws| ws.data_validations.iter().cloned())
                .map(|mut v| {
                    // imeMode and other extras have no ODF counterpart.
                    v.attrs.clear();
                    v.kind = v.kind.filter(|k| k != "none");
                    v.operator = v
                        .operator
                        .filter(|o| o != "between")
                        .filter(|_| !matches!(v.kind.as_deref(), Some("list" | "custom")));
                    v
                })
                .collect()
        };
        for name in [
            "validation-1.xlsx",
            "validation-2.xlsx",
            "validation-3.xlsx",
        ] {
            let bytes = std::fs::read(format!(
                "{}/../../tests/corpus/sheet/{name}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let mut e = SheetEngine::with_bundled_fonts();
            e.open(&bytes, name).unwrap();
            let want = rules(&e);
            assert_ne!(want, Vec::new());
            let ods = e.save("ods", 0).unwrap();
            let mut back = SheetEngine::with_bundled_fonts();
            back.open(&ods, "a.ods").unwrap();
            assert_eq!(rules(&back), want, "{name}");
        }
    }

    #[test]
    fn ods_keeps_print_areas_and_autofilters() {
        use bo_model::sheet::ColumnFilter;
        let open = |name: &str| {
            let bytes = std::fs::read(format!(
                "{}/../../tests/corpus/sheet/{name}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let mut e = SheetEngine::with_bundled_fonts();
            e.open(&bytes, name).unwrap();
            let ods = e.save("ods", 0).unwrap();
            let mut back = SheetEngine::with_bundled_fonts();
            back.open(&ods, "a.ods").unwrap();
            (e, back)
        };
        let (e, back) = open("names-3.xlsx");
        let areas = |e: &SheetEngine| -> Vec<Option<String>> {
            e.workbook()
                .unwrap()
                .sheets
                .iter()
                .map(|w| w.print_area.clone())
                .collect()
        };
        assert_eq!(areas(&e)[0].as_deref(), Some("'Sổ 1'!$A$1:$C$30"));
        assert_eq!(areas(&back), areas(&e));
        for name in ["ext-1.xlsx", "ext-2.xlsx"] {
            let (e, back) = open(name);
            let filter = |e: &SheetEngine| {
                let mut af = e.workbook().unwrap().sheets[0].auto_filter.clone().unwrap();
                af.attrs.clear();
                af.unknown.clear();
                for c in &mut af.columns {
                    // filterVal is a cached threshold Excel recomputes.
                    if let ColumnFilter::Top10 { filter_val, .. } = &mut c.filter {
                        *filter_val = None;
                    }
                }
                af
            };
            assert_eq!(filter(&back), filter(&e), "{name}");
            assert_ne!(filter(&e).columns, Vec::new());
        }
    }

    #[test]
    fn ods_keeps_page_setup_headers_and_footers() {
        // What the page looks like: header/footer text and fields (formatting codes are not
        // kept), paper, orientation, margins, scaling and print options.
        let page = |e: &SheetEngine| -> Vec<String> {
            e.workbook()
                .unwrap()
                .sheets
                .iter()
                .map(|ws| {
                    let ps = &ws.page_setup;
                    let fit = ws.props.fit_to_page == Some(true);
                    let hf = |t: &Option<String>| t.as_deref().map(super::hf_to_ods);
                    let m = ps.margins.as_ref().map(|m| {
                        [m.left, m.right, m.top, m.bottom, m.header, m.footer]
                            .map(|v| format!("{v:.3}"))
                    });
                    format!(
                        "{:?} {} {m:?} {:?} {:?} {} {} {} {} {:?} {:?} {:?} {:?} {:?} {:?}",
                        ps.paper_size,
                        ps.orientation.as_deref() == Some("landscape"),
                        if fit { None } else { ps.scale },
                        fit.then_some((ps.fit_to_width, ps.fit_to_height)),
                        ps.print_grid_lines,
                        ps.print_headings,
                        ps.horizontal_centered,
                        ps.vertical_centered,
                        hf(&ps.odd_header),
                        hf(&ps.odd_footer),
                        hf(&ps.even_header).filter(|_| ps.different_odd_even),
                        hf(&ps.even_footer).filter(|_| ps.different_odd_even),
                        hf(&ps.first_header).filter(|_| ps.different_first),
                        hf(&ps.first_footer).filter(|_| ps.different_first),
                    )
                })
                .collect()
        };
        for name in ["page-1.xlsx", "page-2.xlsx", "page-3.xlsx"] {
            let bytes = std::fs::read(format!(
                "{}/../../tests/corpus/sheet/{name}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let mut e = SheetEngine::with_bundled_fonts();
            e.open(&bytes, name).unwrap();
            let ods = e.save("ods", 0).unwrap();
            let mut back = SheetEngine::with_bundled_fonts();
            back.open(&ods, "a.ods").unwrap();
            assert_eq!(page(&back), page(&e), "{name}");
        }
    }

    fn over_ods(e: &mut SheetEngine) -> SheetEngine {
        let ods = e.save("ods", 0).unwrap();
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&ods, "a.ods").unwrap();
        back
    }

    #[test]
    fn ods_keeps_print_titles() {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("Book1.xlsx").unwrap();
        for (rows, cols, want) in [
            (Some((0, 0)), None, Some("'Sheet1'!$1:$1")),
            (
                Some((1, 2)),
                Some((0, 1)),
                Some("'Sheet1'!$A:$B,'Sheet1'!$2:$3"),
            ),
            (None, None, None),
        ] {
            let wb = e.wb.as_deref_mut().unwrap();
            wb.sheets[0].name = "Sheet1".into();
            wb.sheets[0].print_titles = print::titles_text("Sheet1", rows, cols);
            let back = over_ods(&mut e);
            let got = back.workbook().unwrap().sheets[0].print_titles.clone();
            assert_eq!(
                got.as_deref().map(print::parse_titles),
                want.map(print::parse_titles)
            );
            assert_eq!(got.is_some(), rows.is_some() || cols.is_some());
        }
    }

    /// Every kind of rule in the form LibreOffice reads, there and back.
    #[test]
    fn ods_keeps_colour_scales_data_bars_icon_sets_and_the_other_rules() {
        use bo_model::sheet::{
            CellRange, CfRule, Cfvo, ColorScale, ConditionalFormat, DataBar, Dxf, Fill, IconSet,
            PatternFill, SheetColor,
        };
        let rgb = |c: &str| SheetColor {
            rgb: Some(c.into()),
            ..SheetColor::default()
        };
        let cfvo = |kind: &str, val: Option<&str>| Cfvo {
            kind: kind.into(),
            val: val.map(Into::into),
            gte: None,
        };
        let styled = |kind: &str| CfRule {
            kind: kind.into(),
            dxf_id: Some(0),
            ..CfRule::default()
        };
        let pairs = |list: &[(&str, &str)]| -> Vec<(String, String)> {
            (list.iter())
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect()
        };
        let rules = vec![
            CfRule {
                kind: "colorScale".into(),
                color_scale: Some(ColorScale {
                    cfvos: vec![
                        cfvo("min", None),
                        cfvo("percentile", Some("50")),
                        cfvo("max", None),
                    ],
                    colors: vec![rgb("FFF8696B"), rgb("FFFFEB84"), rgb("FF63BE7B")],
                }),
                ..CfRule::default()
            },
            CfRule {
                kind: "colorScale".into(),
                color_scale: Some(ColorScale {
                    cfvos: vec![cfvo("num", Some("2")), cfvo("formula", Some("$A$1+3"))],
                    colors: vec![rgb("FFFFFFFF"), rgb("FF0070C0")],
                }),
                ..CfRule::default()
            },
            CfRule {
                kind: "dataBar".into(),
                data_bar: Some(DataBar {
                    cfvos: vec![cfvo("min", None), cfvo("max", None)],
                    color: Some(rgb("FF638EC6")),
                    ..DataBar::default()
                }),
                ..CfRule::default()
            },
            CfRule {
                kind: "iconSet".into(),
                icon_set: Some(IconSet {
                    icon_set: Some("3Arrows".into()),
                    cfvos: vec![
                        cfvo("percent", Some("0")),
                        cfvo("percent", Some("33")),
                        cfvo("num", Some("5")),
                    ],
                    ..IconSet::default()
                }),
                ..CfRule::default()
            },
            styled("duplicateValues"),
            styled("uniqueValues"),
            CfRule {
                attrs: pairs(&[("percent", "1"), ("bottom", "1"), ("rank", "40")]),
                ..styled("top10")
            },
            CfRule {
                attrs: pairs(&[("aboveAverage", "0"), ("equalAverage", "1")]),
                ..styled("aboveAverage")
            },
            CfRule {
                operator: Some("containsText".into()),
                text: Some("a\"#@".into()),
                formulas: vec!["NOT(ISERROR(SEARCH(\"a\"\"#@\",A1)))".into()],
                ..styled("containsText")
            },
            CfRule {
                attrs: pairs(&[("timePeriod", "today")]),
                formulas: vec!["FLOOR(A1,1)=TODAY()".into()],
                ..styled("timePeriod")
            },
            CfRule {
                operator: Some("between".into()),
                formulas: vec!["2".into(), "MAX(1,4)".into()],
                ..styled("cellIs")
            },
            CfRule {
                formulas: vec!["MOD(A1,2)=0".into()],
                ..styled("expression")
            },
        ];
        for rule in rules {
            let mut e = SheetEngine::with_bundled_fonts();
            e.new_workbook("Book1.xlsx").unwrap();
            for (i, v) in ["1", "2", "2", "5", "8", "xa\"#@y"].iter().enumerate() {
                let cmd =
                    serde_json::json!({ "cmd": "setInputs", "sheet": 0, "cells": [[i, 0, v]] });
                e.exec_json(&cmd.to_string()).unwrap();
            }
            let wb = e.wb.as_deref_mut().unwrap();
            wb.styles.dxfs = vec![Dxf {
                fill: Some(Fill::Pattern(PatternFill {
                    pattern: Some("solid".into()),
                    bg: Some(rgb("FFFFC7CE")),
                    ..PatternFill::default()
                })),
                ..Dxf::default()
            }];
            wb.sheets[0].conditional_formats = vec![ConditionalFormat {
                sqref: CellRange::parse_sqref("A1:A6 C1:C6"),
                rules: vec![CfRule {
                    priority: 1,
                    ..rule.clone()
                }],
                ..ConditionalFormat::default()
            }];
            let look = |e: &SheetEngine| {
                let wb = e.workbook().unwrap();
                let mut v: Vec<_> = bo_sheet::cf::evaluate(wb, 0, 0..8, 0..4, Some(46_000.0))
                    .into_iter()
                    .map(|(k, f)| (k, format!("{f:?}")))
                    .collect();
                v.sort();
                v
            };
            let back = over_ods(&mut e);
            let cf = &back.workbook().unwrap().sheets[0].conditional_formats;
            assert_eq!(cf.len(), 1, "{}", rule.kind);
            assert_eq!(cf[0].sqref, CellRange::parse_sqref("A1:A6 C1:C6"));
            let got = &cf[0].rules[0];
            assert_eq!(cf[0].rules.len(), 1);
            assert_eq!(got.kind, rule.kind);
            assert_eq!(got.formulas, rule.formulas, "{}", rule.kind);
            assert_eq!(got.attrs, rule.attrs);
            assert_eq!(got.text, rule.text);
            assert_eq!(got.color_scale, rule.color_scale);
            assert_eq!(got.icon_set, rule.icon_set);
            assert_eq!(look(&back), look(&e), "{}", rule.kind);
        }
    }

    /// Pictures and shapes stay where they are, to the pixel, with how they move with the cells.
    #[test]
    fn ods_keeps_objects_where_they_are() {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("Book1.xlsx").unwrap();
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        for cmd in [
            serde_json::json!({ "cmd": "putDrawing", "sheet": 0, "rect": [70.5, 40.25, 91.0, 33.5], "image": png, "name": "Picture" }),
            serde_json::json!({ "cmd": "putDrawing", "sheet": 0, "rect": [203.25, 101.0, 60.0, 47.25], "shape": "ellipse", "name": "Oval" }),
        ] {
            e.exec_json(&cmd.to_string()).unwrap();
        }
        let boxes = |e: &mut SheetEngine| {
            let geo = e.geometry(0).unwrap().clone();
            let wb = e.workbook().unwrap();
            (wb.sheets[0].shape_groups.iter())
                .map(|g| {
                    let b = bo_sheet::shapes::shape_box(g, &geo);
                    let px = |v: f64| (v * 4.0).round() / 4.0;
                    let kind = g.grp_sp.split([' ', '>']).next().unwrap_or("").to_owned();
                    (kind, g.placement, [px(b.x), px(b.y), px(b.w), px(b.h)])
                })
                .collect::<Vec<_>>()
        };
        let want = boxes(&mut e);
        assert_eq!(want.len(), 2);
        assert_eq!(want[0].0, "<xdr:pic");
        assert_eq!(want[0].2, [70.5, 40.25, 91.0, 33.5]);
        let mut back = over_ods(&mut e);
        let mut got = boxes(&mut back);
        got.sort_by(|a, b| a.2[0].total_cmp(&b.2[0]));
        assert_eq!(got, want);
        // LibreOffice counts svg:x and svg:y from the cell that holds the object.
        let ods = back.save("ods", 0).unwrap();
        let img = &bo_odf::read_ods(&ods).unwrap().sheets[0].images[0];
        let geo = back.geometry(0).unwrap().clone();
        let (r, c) = img.cell.unwrap();
        assert!((geo.col_x(c) + img.x - 70.5).abs() < 0.1, "{img:?}");
        assert!((geo.row_y(r) + img.y - 40.25).abs() < 0.1, "{img:?}");
        // Files of older versions counted from the sheet: the end cell, which they always
        // named, tells.
        let c = geo.hit_test(161.5, 73.75);
        let old = bo_odf::SheetImage {
            x: 70.5,
            y: 40.25,
            end: Some((
                bo_odf::a1_to_odf_ranges(&c.to_string(), "Sheet1"),
                161.5 - geo.col_x(c.col),
                73.75 - geo.row_y(c.row),
            )),
            ..img.clone()
        };
        let at = frame_rect(&geo, &old);
        assert!((at.x - 70.5).abs() < 0.1 && (at.y - 40.25).abs() < 0.1);
        // A picture again in .xlsx.
        let xlsx = back.save("xlsx", 0).unwrap();
        let mut again = SheetEngine::with_bundled_fonts();
        again.open(&xlsx, "a.xlsx").unwrap();
        let pics = bo_xlsx::picture::sheet_pictures(again.workbook().unwrap(), 0);
        assert_eq!(pics.len(), 1);
    }

    #[test]
    fn ods_keeps_conditional_formats_that_compare_or_test_a_formula() {
        // How the cells look.
        let look = |e: &SheetEngine, cols: std::ops::Range<u32>| {
            let wb = e.workbook().unwrap();
            let mut v: Vec<_> = bo_sheet::cf::evaluate(wb, 0, 0..40, cols, Some(46_000.0))
                .into_iter()
                .map(|(k, f)| {
                    (
                        k,
                        f.fill,
                        f.font_color,
                        f.bold,
                        f.italic,
                        f.strike,
                        f.underline,
                    )
                })
                .filter(|(_, fill, color, ..)| fill.is_some() || color.is_some())
                .collect();
            v.sort_by_key(|x| x.0);
            v
        };
        for (name, cols) in [
            ("cf-1.xlsx", 0..2),
            ("writer-cf-custom-1.xlsx", 0..4),
            ("writer-cf-custom-2.xlsx", 0..4),
        ] {
            let bytes = std::fs::read(format!(
                "{}/../../tests/corpus/sheet/{name}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let mut e = SheetEngine::with_bundled_fonts();
            e.open(&bytes, name).unwrap();
            let want = look(&e, cols.clone());
            assert_ne!(want, Vec::new(), "{name}");
            let ods = e.save("ods", 0).unwrap();
            let mut back = SheetEngine::with_bundled_fonts();
            back.open(&ods, "a.ods").unwrap();
            assert_eq!(look(&back, cols), want, "{name}");
        }
    }

    /// A formula whose result is an error stays one (Excel took the string for text).
    #[test]
    fn ods_keeps_errors_of_formulas() {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("a.xlsx").unwrap();
        e.set_input(0, 0, 0, "=1/0").unwrap();
        e.set_input(0, 1, 0, "=NA()").unwrap();
        let ods = e.save("ods", 0).unwrap();
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&ods, "a.ods").unwrap();
        for engine in [&e, &back] {
            let cells = &engine.workbook().unwrap().sheets[0].cells;
            let kinds: Vec<bool> = (cells.values())
                .map(|c| matches!(c.value, CellValue::Error(_)))
                .collect();
            assert_eq!(kinds, [true, true]);
        }
    }

    #[test]
    fn ods_keeps_zoom_gridlines_headings_tab_colour_active_sheet_and_direction() {
        let view = |e: &SheetEngine| -> Vec<String> {
            e.workbook()
                .unwrap()
                .sheets
                .iter()
                .map(|ws| {
                    let v = ws.views.first().cloned().unwrap_or_default();
                    format!(
                        "{:?} {:?} {:?} {} {} {:?}",
                        v.zoom_scale.filter(|&z| z != 100),
                        v.show_grid_lines.filter(|g| !g),
                        v.show_headers.filter(|h| !h),
                        v.tab_selected,
                        v.right_to_left,
                        ws.props.tab_color.as_ref().and_then(|c| c.rgb.clone()),
                    )
                })
                .collect()
        };
        for name in ["panes-2.xlsx", "panes-3.xlsx"] {
            let bytes = std::fs::read(format!(
                "{}/../../tests/corpus/sheet/{name}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let mut e = SheetEngine::with_bundled_fonts();
            e.open(&bytes, name).unwrap();
            // A tab colour and a second sheet that is the one shown.
            let wb = e.wb.as_deref_mut().unwrap();
            wb.sheets.push(Worksheet::new("Hai"));
            wb.sheets[0].props.tab_color = Some(bo_model::sheet::SheetColor {
                rgb: Some("FF00B050".into()),
                ..Default::default()
            });
            for (i, ws) in wb.sheets.iter_mut().enumerate() {
                if ws.views.is_empty() {
                    ws.views.push(bo_model::sheet::SheetView::default());
                }
                ws.views[0].tab_selected = i == 1;
            }
            let want = view(&e);
            let ods = e.save("ods", 0).unwrap();
            let mut back = SheetEngine::with_bundled_fonts();
            back.open(&ods, "a.ods").unwrap();
            assert_eq!(view(&back), want, "{name}");
        }
    }

    #[test]
    fn ods_keeps_row_and_column_outlines() {
        let outline = |e: &SheetEngine| {
            let ws = &e.workbook().unwrap().sheets[0];
            let rows: Vec<_> = ws
                .rows
                .iter()
                .filter(|(_, i)| i.outline_level > 0 || i.collapsed)
                .map(|(r, i)| (*r, i.outline_level, i.hidden, i.collapsed))
                .collect();
            let cols: Vec<_> = ws
                .cols
                .iter()
                .filter(|c| c.outline_level > 0 || c.collapsed)
                .map(|c| (c.min, c.max, c.outline_level, c.hidden, c.collapsed))
                .collect();
            (
                rows,
                cols,
                ws.format.outline_level_row,
                ws.format.outline_level_col,
            )
        };
        let bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/corpus/sheet/layout-1.xlsx"
        ))
        .unwrap();
        let mut e = SheetEngine::with_bundled_fonts();
        e.open(&bytes, "layout-1.xlsx").unwrap();
        let want = outline(&e);
        assert_eq!(want.2, 2);
        let ods = e.save("ods", 0).unwrap();
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&ods, "a.ods").unwrap();
        assert_eq!(outline(&back), want);
    }

    #[test]
    fn ods_keeps_sheet_workbook_and_cell_protection_with_passwords() {
        use super::protect;
        let mut e = SheetEngine::with_bundled_fonts();
        let bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/corpus/sheet/ext-1.xlsx"
        ))
        .unwrap();
        e.open(&bytes, "ext-1.xlsx").unwrap();
        {
            let wb = e.wb.as_deref_mut().unwrap();
            // Sheet 1 keeps its SHA-512 hash; a second sheet gets the legacy 16-bit verifier.
            let mut ws = Worksheet::new("Cũ");
            ws.unknown.push(bo_model::sheet::RawXml {
                after: "sheetProtection".into(),
                xml: r#"<sheetProtection password="CBEB" sheet="1"/>"#.into(),
            });
            wb.sheets.push(ws);
            protect::protect_workbook(wb, "sổ").unwrap();
            bo_sheet::style::apply_patch(
                wb,
                0,
                CellRange::parse("B2:C3").unwrap(),
                &bo_sheet::style::StylePatch {
                    locked: Some(false),
                    formula_hidden: Some(true),
                    ..Default::default()
                },
            );
        }
        let state = |e: &SheetEngine| {
            let wb = e.workbook().unwrap();
            let cell = |r, c| {
                let st = bo_sheet::style::format_state(wb, 0, r, c, &Locale::default());
                (st.locked, st.formula_hidden)
            };
            (
                wb.sheets
                    .iter()
                    .map(|ws| {
                        protect::find(&ws.unknown, "sheetProtection")
                            .map(|i| ws.unknown[i].xml.clone())
                    })
                    .collect::<Vec<_>>(),
                protect::workbook_info(wb),
                cell(1, 1),
                cell(0, 0),
            )
        };
        let want = state(&e);
        assert_eq!(want.2, (false, true));
        let ods = e.save("ods", 0).unwrap();
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&ods, "a.ods").unwrap();
        let got = state(&back);
        assert_eq!((&got.1, got.2, got.3), (&want.1, want.2, want.3));
        // The same password verifiers, attribute order aside.
        for (g, w) in got.0.iter().zip(&want.0) {
            let attrs = |x: &Option<String>| {
                let mut a = protect::parse_attrs(x.as_deref().unwrap_or_default());
                a.retain(|(k, _)| k != "objects" && k != "scenarios");
                a.sort();
                a
            };
            assert_eq!(attrs(g), attrs(w));
        }
        // The workbook password still unlocks the structure, a wrong one does not.
        let wb = back.wb.as_deref_mut().unwrap();
        assert!(protect::unprotect_workbook(wb, "sai").is_err());
        protect::unprotect_workbook(wb, "sổ").unwrap();
        let last = wb.sheets.last_mut().unwrap();
        assert!(protect::unprotect_sheet(last, "x").is_err());
    }

    #[test]
    fn ods_keeps_rich_text_runs() {
        let runs = |e: &SheetEngine| {
            let wb = e.workbook().unwrap();
            let mut out: Vec<_> = wb.sheets[0]
                .cells
                .iter()
                .filter_map(|(k, c)| match &c.value {
                    CellValue::RichText(r) => Some((
                        *k,
                        r.iter()
                            .map(|r| {
                                let f = r.font.as_ref().map(|f| {
                                    let color = f.color.as_ref().and_then(|c| ods_hex(wb, c));
                                    let u = f.underline.as_deref().is_some_and(|u| u != "none");
                                    (
                                        f.name.clone(),
                                        f.size.map(|s| (s * 100.0).round() as i64),
                                        (f.bold, f.italic, u, f.strike),
                                        color,
                                        f.vert_align.clone().filter(|v| v != "baseline"),
                                        f.scheme.is_some() && f.name.as_deref() != Some("Calibri"),
                                    )
                                });
                                (r.text.clone(), f)
                            })
                            .collect::<Vec<_>>(),
                    )),
                    _ => None,
                })
                .collect();
            out.sort_by_key(|(k, _)| *k);
            out
        };
        for name in ["sst-1", "sst-3"] {
            let bytes = std::fs::read(format!(
                "{}/../../tests/corpus/sheet/{name}.xlsx",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let mut e = SheetEngine::with_bundled_fonts();
            e.open(&bytes, "a.xlsx").unwrap();
            {
                // A subscript run as well.
                let ws = &mut e.wb.as_deref_mut().unwrap().sheets[0];
                ws.cells.insert(
                    (20, 0),
                    Cell::new(CellValue::RichText(vec![
                        bo_model::sheet::TextRun {
                            text: "H".into(),
                            font: None,
                        },
                        bo_model::sheet::TextRun {
                            text: "2".into(),
                            font: Some(bo_model::sheet::Font {
                                name: Some("Calibri".into()),
                                size: Some(11.0),
                                vert_align: Some("subscript".into()),
                                ..Default::default()
                            }),
                        },
                        bo_model::sheet::TextRun {
                            text: "O\ndòng".into(),
                            font: None,
                        },
                    ])),
                );
            }
            let want = runs(&e);
            assert!(want.len() >= 2, "{name}");
            let ods = e.save("ods", 0).unwrap();
            let mut back = SheetEngine::with_bundled_fonts();
            back.open(&ods, "a.ods").unwrap();
            assert_eq!(runs(&back), want, "{name}");
        }
    }

    #[test]
    fn ods_keeps_tables_as_named_database_ranges() {
        let tables = |e: &SheetEngine| {
            let wb = e.workbook().unwrap();
            wb.sheets
                .iter()
                .flat_map(|ws| {
                    ws.tables.iter().map(|t| {
                        let mut r = t.range;
                        r.last.row -= t.totals_row_count.unwrap_or(0);
                        (
                            ws.name.clone(),
                            t.name.clone(),
                            r.to_string(),
                            // Names come from the header cells (a file whose header cells are not
                            // its column names is invalid).
                            (t.range.first.col..=t.range.last.col)
                                .all(|c| {
                                    matches!(
                                        ws.cells.get(&(t.range.first.row, c)).map(|x| &x.value),
                                        Some(CellValue::Text(_))
                                    )
                                })
                                .then(|| {
                                    t.columns.iter().map(|c| c.name.clone()).collect::<Vec<_>>()
                                }),
                            t.auto_filter.is_some(),
                        )
                    })
                })
                .collect::<Vec<_>>()
        };
        for name in ["tables-3", "datamodel-1"] {
            let bytes = std::fs::read(format!(
                "{}/../../tests/corpus/sheet/{name}.xlsx",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let mut e = SheetEngine::with_bundled_fonts();
            e.open(&bytes, "a.xlsx").unwrap();
            let want = tables(&e);
            assert!(want.len() >= 2, "{name}");
            let ods = e.save("ods", 0).unwrap();
            let mut back = SheetEngine::with_bundled_fonts();
            back.open(&ods, "a.ods").unwrap();
            assert_eq!(tables(&back), want, "{name}");
            assert!(back
                .workbook()
                .unwrap()
                .sheets
                .iter()
                .all(|w| w.auto_filter.is_none()));
        }
        // The filter criteria of a table survive.
        {
            let bytes = std::fs::read(format!(
                "{}/../../tests/corpus/sheet/tables-3.xlsx",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let mut e = SheetEngine::with_bundled_fonts();
            e.open(&bytes, "a.xlsx").unwrap();
            let wb = e.wb.as_deref_mut().unwrap();
            let t = wb
                .sheets
                .iter_mut()
                .flat_map(|w| &mut w.tables)
                .find(|t| t.auto_filter.is_some())
                .unwrap();
            let mut af = bo_xlsx::parse_auto_filter_xml(t.auto_filter.as_deref().unwrap()).unwrap();
            af.columns = vec![bo_model::sheet::FilterColumn {
                col_id: 0,
                filter: bo_model::sheet::ColumnFilter::Values {
                    values: vec!["An".into(), "Bình".into()],
                    blank: false,
                },
                ..Default::default()
            }];
            let want = af.columns.clone();
            t.auto_filter = Some(bo_xlsx::auto_filter_xml(&af));
            let name = t.name.clone();
            let ods = e.save("ods", 0).unwrap();
            let mut back = SheetEngine::with_bundled_fonts();
            back.open(&ods, "a.ods").unwrap();
            let t = back
                .workbook()
                .unwrap()
                .sheets
                .iter()
                .flat_map(|w| &w.tables)
                .find(|t| t.name == name)
                .unwrap();
            let got = bo_xlsx::parse_auto_filter_xml(t.auto_filter.as_deref().unwrap()).unwrap();
            assert_eq!(got.columns, want);
        }
        // A range named like a defined name keeps a generated table name; one without a header
        // row is not a table.
        let mut doc = workbook_to_ods(&Workbook::new(), &Locale::default());
        doc.sheets[0].cells.push(bo_odf::Cell {
            link_title: None,
            row: 0,
            col: 0,
            value: bo_odf::CellValue::String("Tên".into()),
            formula: None,
            matrix: None,
            style: None,
            link: None,
            spans: Vec::new(),
        });
        doc.names.push(bo_odf::NamedExpression {
            name: "Trùng".into(),
            expression: "of:=1".into(),
            sheet: None,
        });
        let sheet = doc.sheets[0].name.clone();
        for (name, without_header) in [("Trùng", false), ("KhôngTiêuĐề", true)] {
            doc.database_ranges.push(bo_odf::DatabaseRange {
                name: name.into(),
                target: bo_odf::a1_to_odf_ranges(
                    if without_header { "C1:C3" } else { "A1:A3" },
                    &sheet,
                ),
                without_header,
                ..Default::default()
            });
        }
        let wb = from_ods(&doc);
        let t: Vec<_> = wb.sheets[0]
            .tables
            .iter()
            .map(|t| (t.name.clone(), t.auto_filter.is_some()))
            .collect();
        assert_eq!(t.len(), 1);
        assert_ne!(t[0].0, "Trùng");
        assert!(!t[0].1);
    }

    #[test]
    fn ods_keeps_sheet_pictures() {
        use base64::Engine as _;
        use bo_model::sheet::{OpaquePart, OpaqueRel};
        let png = base64::engine::general_purpose::STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==")
            .unwrap();
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("Book1.xlsx").unwrap();
        {
            // A picture of the file's drawing part: B3 + 1 pt … E10.
            let wb = e.wb.as_deref_mut().unwrap();
            wb.sheets[0].rels.push(OpaqueRel {
                id: "rId9".into(),
                rel_type:
                    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing"
                        .into(),
                target: "/xl/drawings/drawing1.xml".into(),
                external: false,
            });
            let drawing = r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><xdr:twoCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>12700</xdr:colOff><xdr:row>2</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>4</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>9</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:pic><xdr:nvPicPr><xdr:cNvPr id="2" name="Logo" descr="Biểu trưng"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="rId1"/></xdr:blipFill><xdr:spPr/></xdr:pic><xdr:clientData/></xdr:twoCellAnchor></xdr:wsDr>"#;
            let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/></Relationships>"#;
            for (name, data) in [
                ("/xl/drawings/drawing1.xml", drawing.as_bytes().to_vec()),
                (
                    "/xl/drawings/_rels/drawing1.xml.rels",
                    rels.as_bytes().to_vec(),
                ),
                ("/xl/media/image1.png", png.clone()),
            ] {
                wb.opaque.parts.push(OpaquePart {
                    name: name.into(),
                    content_type: None,
                    data,
                });
            }
        }
        let cmd = serde_json::json!({ "cmd": "insertDrawing", "sheet": 0, "from": [12, 0],
            "to": [15, 2], "image": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==" });
        e.exec_json(&cmd.to_string()).unwrap();
        let ods = e.save("ods", 0).unwrap();
        if let Ok(path) = std::env::var("BO_ODS_PICTURE_SAMPLE") {
            std::fs::write(path, &ods).unwrap();
        }
        let doc = bo_odf::read_ods(&ods).unwrap();
        let imgs = &doc.sheets[0].images;
        assert_eq!(imgs.len(), 2);
        assert_eq!(imgs[0].cell, Some((2, 1)));
        assert_eq!(imgs[0].name.as_deref(), Some("Logo"));
        assert_eq!(imgs[0].description.as_deref(), Some("Biểu trưng"));
        assert_eq!(imgs[1].cell, Some((12, 0)));
        // Both pictures are the same image: one file.
        assert_eq!(doc.files.len(), 1);
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&ods, "a.ods").unwrap();
        let anchors = |e: &SheetEngine| {
            e.workbook().unwrap().sheets[0]
                .shape_groups
                .iter()
                .map(|g| {
                    (
                        g.from,
                        g.to,
                        g.images.iter().map(|i| i.1.clone()).collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let got = anchors(&back);
        assert_eq!(
            got,
            [
                (
                    CellRef::new(2, 1),
                    Some(CellRef::new(9, 4)),
                    vec![png.clone()]
                ),
                (
                    CellRef::new(12, 0),
                    Some(CellRef::new(15, 2)),
                    vec![png.clone()]
                ),
            ]
        );
        // They are drawn, and saved to .xlsx as pictures of the sheet drawing.
        let xlsx = back.save("xlsx", 0).unwrap();
        let mut again = SheetEngine::with_bundled_fonts();
        again.open(&xlsx, "a.xlsx").unwrap();
        assert_eq!(again.workbook().unwrap().sheets[0].shape_groups.len(), 2);
        let ods2 = again.save("ods", 0).unwrap();
        let imgs2 = &bo_odf::read_ods(&ods2).unwrap().sheets[0].images;
        assert_eq!(imgs2.len(), 2);
        // The name and alternative text survive both round trips.
        let logo = imgs2.iter().find(|i| i.cell == Some((2, 1))).unwrap();
        assert_eq!(logo.name.as_deref(), Some("Logo"));
        assert_eq!(logo.description.as_deref(), Some("Biểu trưng"));
    }

    #[test]
    fn ods_keeps_sheet_shapes() {
        use bo_model::sheet::{OpaquePart, OpaqueRel};
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("Book1.xlsx").unwrap();
        {
            // A star of the file's drawing part with theme colours from its style.
            let wb = e.wb.as_deref_mut().unwrap();
            wb.sheets[0].rels.push(OpaqueRel {
                id: "rId9".into(),
                rel_type:
                    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing"
                        .into(),
                target: "/xl/drawings/drawing1.xml".into(),
                external: false,
            });
            let drawing = r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><xdr:twoCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>2</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>4</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>9</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="2" name="Sao" descr="Ngôi sao"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:prstGeom prst="star5"><a:avLst/></a:prstGeom></xdr:spPr><xdr:style><a:lnRef idx="2"><a:schemeClr val="accent1"/></a:lnRef><a:fillRef idx="1"><a:schemeClr val="accent2"/></a:fillRef><a:effectRef idx="0"><a:schemeClr val="accent1"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></xdr:style><xdr:txBody><a:bodyPr/><a:p><a:r><a:t>Tốt</a:t></a:r></a:p></xdr:txBody></xdr:sp><xdr:clientData/></xdr:twoCellAnchor></xdr:wsDr>"#;
            wb.opaque.parts.push(OpaquePart {
                name: "/xl/drawings/drawing1.xml".into(),
                content_type: None,
                data: drawing.as_bytes().to_vec(),
            });
        }
        let cmd = serde_json::json!({ "cmd": "insertDrawing", "sheet": 0, "from": [12, 0],
            "to": [15, 2], "shape": "flowChartMagneticDisk", "text": "Hi & bye" });
        e.exec_json(&cmd.to_string()).unwrap();
        let ods = e.save("ods", 0).unwrap();
        let doc = bo_odf::read_ods(&ods).unwrap();
        let shapes = &doc.sheets[0].shapes;
        assert_eq!(shapes.len(), 2);
        let star = shapes.iter().find(|s| s.kind == "star5").unwrap();
        assert_eq!(star.text, "Tốt");
        assert_eq!(star.frame.cell, Some((2, 1)));
        assert_eq!(star.frame.name.as_deref(), Some("Sao"));
        // accent2 / accent1 of the workbook's theme.
        let theme = |i: u32| {
            ods_hex(
                e.workbook().unwrap(),
                &bo_model::sheet::SheetColor {
                    theme: Some(i),
                    ..Default::default()
                },
            )
        };
        assert_eq!(star.fill, theme(5));
        assert_eq!(star.stroke, theme(4));
        let disk = shapes
            .iter()
            .find(|s| s.frame.cell == Some((12, 0)))
            .unwrap();
        assert_eq!(disk.kind, "ooxml-flowChartMagneticDisk");
        assert_eq!(disk.text, "Hi & bye");
        // Back as one-shape groups with the same geometry, text, colours and anchors.
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&ods, "a.ods").unwrap();
        let read = |e: &SheetEngine| {
            let mut v: Vec<_> = e.workbook().unwrap().sheets[0]
                .shape_groups
                .iter()
                .map(|g| {
                    let s = bo_xlsx::picture::group_shape(&g.grp_sp).unwrap();
                    (g.from, g.to, s.geom, s.text, s.fill, s.name, s.descr)
                })
                .collect();
            v.sort_by_key(|x| x.0);
            v
        };
        let got = read(&back);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].0, CellRef::new(2, 1));
        assert_eq!(got[0].1, Some(CellRef::new(9, 4)));
        assert_eq!(got[0].2, "star5");
        assert_eq!(
            got[0].4,
            theme(5)
                .and_then(|h| u32::from_str_radix(&h, 16).ok())
                .map(bo_xlsx::picture::ShapeColor::Rgb)
        );
        assert_eq!(got[0].6.as_deref(), Some("Ngôi sao"));
        assert_eq!(got[1].2, "flowChartMagneticDisk");
        assert_eq!(got[1].3, "Hi & bye");
        let xlsx = back.save("xlsx", 0).unwrap();
        let mut again = SheetEngine::with_bundled_fonts();
        again.open(&xlsx, "a.xlsx").unwrap();
        assert_eq!(read(&again), got);
        if let Ok(path) = std::env::var("BO_ODS_SHAPE_SAMPLE") {
            std::fs::write(format!("{path}.ods"), &ods).unwrap();
            std::fs::write(format!("{path}.xlsx"), &xlsx).unwrap();
        }
    }

    #[test]
    fn ods_keeps_groups_of_shapes() {
        // (anchor, [(geometry, text, fill, box in points rounded)])
        let groups = |e: &SheetEngine| {
            let wb = e.workbook().unwrap();
            let ws = &wb.sheets[0];
            let mut fonts = bo_text::FontManager::new();
            let geo = SheetGeometry::new(ws, &wb.styles, &mut fonts);
            ws.shape_groups
                .iter()
                .filter_map(|g| {
                    let list = bo_xlsx::picture::group_shapes(&g.grp_sp)?;
                    // OpenDocument has no box of a group but that of its shapes.
                    let at = bo_sheet::shapes::shape_box(g, &geo);
                    let (x, y, w, h) = (at.x, at.y, at.w, at.h);
                    #[allow(clippy::cast_possible_truncation)]
                    let r = |v: f64| v.round() as i64;
                    Some((
                        g.from,
                        list.into_iter()
                            .map(|(s, [l, t, rr, b])| {
                                (
                                    s.geom,
                                    s.text,
                                    s.fill,
                                    [r(x + l * w), r(y + t * h), r(x + rr * w), r(y + b * h)],
                                )
                            })
                            .collect::<Vec<_>>(),
                    ))
                })
                .collect::<Vec<_>>()
        };
        for name in ["shapegroup-1", "shapegroup-2", "shapegroup-3"] {
            let bytes = std::fs::read(format!(
                "{}/../../tests/corpus/sheet/{name}.xlsx",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let mut e = SheetEngine::with_bundled_fonts();
            e.open(&bytes, "a.xlsx").unwrap();
            let want = groups(&e);
            assert_eq!(want.len(), 1, "{name}");
            let ods = e.save("ods", 0).unwrap();
            let mut back = SheetEngine::with_bundled_fonts();
            back.open(&ods, "a.ods").unwrap();
            assert_eq!(groups(&back), want, "{name}");
            let xlsx = back.save("xlsx", 0).unwrap();
            let mut again = SheetEngine::with_bundled_fonts();
            again.open(&xlsx, "a.xlsx").unwrap();
            assert_eq!(groups(&again), want, "{name} xlsx");
        }
    }

    #[test]
    fn ods_keeps_charts_as_chart_objects() {
        let charts = |e: &SheetEngine| {
            let wb = e.workbook().unwrap();
            let norm = |r: &Option<String>| r.as_deref().map(|r| r.replace('\'', ""));
            wb.sheets
                .iter()
                .flat_map(|ws| &ws.charts)
                .map(|c| {
                    (
                        bo_sheet::chart::type_name(c),
                        c.title.clone(),
                        c.legend.clone(),
                        c.x_title.clone(),
                        c.y_title.clone(),
                        c.from,
                        c.plots
                            .iter()
                            .flat_map(|p| &p.series)
                            .map(|s| {
                                (
                                    norm(&s.name_ref),
                                    norm(&s.cat_ref),
                                    norm(&s.val_ref),
                                    norm(&s.size_ref),
                                )
                            })
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>()
        };
        for name in ["charts-1", "charts-2", "charts-3", "chart-anchors-2"] {
            let bytes = std::fs::read(format!(
                "{}/../../tests/corpus/sheet/{name}.xlsx",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let mut e = SheetEngine::with_bundled_fonts();
            e.open(&bytes, "a.xlsx").unwrap();
            let want = charts(&e);
            assert!(!want.is_empty(), "{name}");
            let ods = e.save("ods", 0).unwrap();
            let mut back = SheetEngine::with_bundled_fonts();
            back.open(&ods, "a.ods").unwrap();
            assert_eq!(charts(&back), want, "{name}");
            // Saved to .xlsx as chart parts and read back the same.
            let xlsx = back.save("xlsx", 0).unwrap();
            let mut again = SheetEngine::with_bundled_fonts();
            again.open(&xlsx, "a.xlsx").unwrap();
            assert_eq!(charts(&again), want, "{name} xlsx");
        }
    }

    #[test]
    fn ods_keeps_pivot_tables_as_data_pilot_tables() {
        // (sheet, name, top-left, rows, cols, values, filters, data on rows, grand totals)
        let pivots = |e: &SheetEngine| {
            let wb = e.workbook().unwrap();
            let mut out = Vec::new();
            for ws in &wb.sheets {
                for p in &ws.pivots {
                    let cache = wb
                        .pivot_caches
                        .iter()
                        .find(|c| c.cache_id == p.cache_id)
                        .unwrap();
                    let name = |i: u32| cache.fields[i as usize].name.clone();
                    out.push((
                        ws.name.clone(),
                        p.name.clone(),
                        bo_sheet::pivot::occupied(p).first,
                        p.rows.iter().map(|&i| name(i)).collect::<Vec<_>>(),
                        p.cols.iter().map(|&i| name(i)).collect::<Vec<_>>(),
                        p.values
                            .iter()
                            .map(|v| (name(v.field), v.function))
                            .collect::<Vec<_>>(),
                        p.filters
                            .iter()
                            .map(|f| (name(f.field), f.selected.len().min(1)))
                            .collect::<Vec<_>>(),
                        p.data_on_rows && p.values.len() > 1,
                        (p.row_grand_totals, p.col_grand_totals),
                    ));
                }
            }
            out
        };
        for name in [
            "writer-pivots-1",
            "writer-pivots-2",
            "writer-pivot-datarows-1",
            "writer-pivot-totals-1",
            "writer-cf-pivot-1",
        ] {
            let bytes = std::fs::read(format!(
                "{}/../../tests/corpus/sheet/{name}.xlsx",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let mut e = SheetEngine::with_bundled_fonts();
            e.open(&bytes, "a.xlsx").unwrap();
            let want = pivots(&e);
            assert!(!want.is_empty(), "{name}");
            let ods = e.save("ods", 0).unwrap();
            let mut back = SheetEngine::with_bundled_fonts();
            back.open(&ods, "a.ods").unwrap();
            assert_eq!(pivots(&back), want, "{name}");
            let xlsx = back.save("xlsx", 0).unwrap();
            let mut again = SheetEngine::with_bundled_fonts();
            again.open(&xlsx, "a.xlsx").unwrap();
            assert_eq!(pivots(&again), want, "{name} xlsx");
        }
    }

    #[test]
    fn opens_ods_and_rejects_garbage() {
        let mut e = engine();
        e.set_input(0, 0, 0, "Hà Nội").unwrap();
        e.set_input(0, 0, 1, "1,5").unwrap();
        let ods = bo_odf::write_ods(&bo_odf::SpreadsheetDoc {
            sheets: vec![bo_odf::Sheet {
                name: "Bảng 1".into(),
                cells: vec![
                    bo_odf::Cell {
                        link_title: None,
                        row: 0,
                        col: 0,
                        value: bo_odf::CellValue::String("Hà Nội".into()),
                        formula: None,
                        matrix: None,
                        style: None,
                        link: None,
                        spans: Vec::new(),
                    },
                    bo_odf::Cell {
                        link_title: None,
                        row: 1,
                        col: 1,
                        value: bo_odf::CellValue::Float(2.5),
                        formula: None,
                        matrix: None,
                        style: None,
                        link: None,
                        spans: Vec::new(),
                    },
                ],
                ..bo_odf::Sheet::default()
            }],
            styles: Vec::new(),
            number_styles: Vec::new(),
            names: Vec::new(),
            validations: Vec::new(),
            database_ranges: Vec::new(),
            data_pilots: Vec::new(),
            structure_protection: None,
            text_styles: Vec::new(),
            files: Vec::new(),
            common_styles: Vec::new(),
        })
        .unwrap();
        let info = e.open(&ods, "a.ods").unwrap();
        assert_eq!(info.sheets[0].name, "Bảng 1");
        assert_eq!(e.cell(0, 0, 0).unwrap().input, "Hà Nội");
        assert_eq!(e.cell(0, 1, 1).unwrap().input, "2,5");
        assert!(e.open(b"not a workbook", "x.xls").is_err());
    }

    #[test]
    fn sheets_add_rename_delete() {
        let mut e = engine();
        assert_eq!(e.add_sheet(None).unwrap(), 1);
        e.rename_sheet(1, "Doanh thu").unwrap();
        assert!(e.rename_sheet(0, "doanh thu").is_err());
        assert!(e.rename_sheet(0, "a/b").is_err());
        e.delete_sheet(0).unwrap();
        assert_eq!(e.info().unwrap().sheets[0].name, "Doanh thu");
        assert!(e.delete_sheet(0).is_err());
        assert!(e.undo().unwrap());
        assert_eq!(e.info().unwrap().sheets.len(), 2);
    }
}
