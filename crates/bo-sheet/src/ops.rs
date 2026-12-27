//! Structural edits on the workbook model: insert / delete rows and columns.
//!
//! Everything addressed by cell position moves with the cells: cell data, row
//! and column properties (§18.3.1.73 / §18.3.1.13), merges, hyperlinks, comments,
//! data validations, conditional formats, tables, the AutoFilter and manual page
//! breaks. Formula text is rewritten through a [`FormulaAdjuster`]
//! (see [`crate::calc`]); with [`crate::calc::NoFormulas`] it is left unchanged.

use crate::band::{Blocked, Shift};
use crate::calc::{Dimension, FormulaAdjuster, StructuralChange};
use crate::shift::{lost_ref, AnchorMode, RefShift};
use bo_model::sheet::{
    AutoFilter, Cell, CellRef, ChartAnchor, ColInfo, ControlAnchor, ControlPlacement, PaneState,
    TableColumn, Workbook, Worksheet, MAX_COLS, MAX_ROWS,
};
use std::collections::BTreeMap;

/// Errors of structural edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    /// The sheet index (or name) does not exist in the workbook.
    NoSuchSheet,
    /// Index or count outside the sheet limits.
    OutOfRange,
    /// Cells of an array formula or a table would be torn apart.
    Blocked(Blocked),
}

impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EditError::NoSuchSheet => f.write_str("no such sheet"),
            EditError::OutOfRange => f.write_str("row/column index out of range"),
            EditError::Blocked(Blocked::Array) => f.write_str("part of an array"),
            EditError::Blocked(Blocked::Table) => f.write_str("part of a table"),
        }
    }
}

impl std::error::Error for EditError {}

/// Insert `count` empty rows before zero-based row `at` of sheet `sheet`.
pub fn insert_rows(
    wb: &mut Workbook,
    sheet: usize,
    at: u32,
    count: u32,
    adj: &dyn FormulaAdjuster,
) -> Result<(), EditError> {
    structural(wb, sheet, Dimension::Rows, at, count, true, adj)
}

/// Delete `count` rows starting at zero-based row `at`.
pub fn delete_rows(
    wb: &mut Workbook,
    sheet: usize,
    at: u32,
    count: u32,
    adj: &dyn FormulaAdjuster,
) -> Result<(), EditError> {
    structural(wb, sheet, Dimension::Rows, at, count, false, adj)
}

/// Insert `count` empty columns before zero-based column `at`.
pub fn insert_cols(
    wb: &mut Workbook,
    sheet: usize,
    at: u32,
    count: u32,
    adj: &dyn FormulaAdjuster,
) -> Result<(), EditError> {
    structural(wb, sheet, Dimension::Cols, at, count, true, adj)
}

/// Delete `count` columns starting at zero-based column `at`.
pub fn delete_cols(
    wb: &mut Workbook,
    sheet: usize,
    at: u32,
    count: u32,
    adj: &dyn FormulaAdjuster,
) -> Result<(), EditError> {
    structural(wb, sheet, Dimension::Cols, at, count, false, adj)
}

fn structural(
    wb: &mut Workbook,
    sheet: usize,
    dim: Dimension,
    at: u32,
    count: u32,
    insert: bool,
    adj: &dyn FormulaAdjuster,
) -> Result<(), EditError> {
    let max = match dim {
        Dimension::Rows => MAX_ROWS,
        Dimension::Cols => MAX_COLS,
    };
    if count == 0 {
        return Ok(());
    }
    if at >= max || count > max || (!insert && at + count > max) {
        return Err(EditError::OutOfRange);
    }
    let name = wb
        .sheets
        .get(sheet)
        .ok_or(EditError::NoSuchSheet)?
        .name
        .clone();
    let m = RefShift::new(dim, at, count, insert);
    crate::table::lose_columns(wb, sheet, m.into());
    if let Some(ws) = wb.sheets.get_mut(sheet) {
        move_sheet_content(ws, m.into(), adj);
    }
    let change = StructuralChange {
        sheet: name,
        dimension: dim,
        at,
        count,
        insert,
    };
    bo_formula::lap("move content");
    adjust_formulas(wb, &change, adj);
    bo_formula::lap("adjust formulas");
    Ok(())
}

/// Cells by position.
pub type PlacedCells = Vec<((u32, u32), Cell)>;

/// Rows deleted from a sheet and new rows put in, as one change (Subtotal): what is needed
/// to go back, and to do it again.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RowsChange {
    /// Rows deleted (sorted, numbers before the change).
    pub deleted: Vec<u32>,
    /// New rows (sorted, numbers after the change).
    pub inserted: Vec<u32>,
    /// Cells of the deleted rows and of rows pushed off the sheet, where they were before
    /// the change.
    pub removed: PlacedCells,
}

impl RowsChange {
    /// Where row `r` is after the change (`None`: deleted, or pushed off the sheet).
    #[must_use]
    pub fn moved(&self, r: u32) -> Option<u32> {
        let gone = self.deleted.partition_point(|&d| d < r);
        if self.deleted.get(gone) == Some(&r) {
            return None;
        }
        Some(nth_free(&self.inserted, r - gone as u32)).filter(|&n| n < MAX_ROWS)
    }

    /// `self` (rows deleted only) followed by `next` (rows inserted only).
    pub(crate) fn then_insert(&mut self, next: RowsChange) {
        debug_assert!(self.inserted.is_empty() && next.deleted.is_empty());
        self.inserted = next.inserted;
        let deleted = &self.deleted;
        self.removed.extend(
            next.removed
                .into_iter()
                .map(|((r, c), cell)| ((nth_free(deleted, r), c), cell)),
        );
        self.removed.sort_unstable_by_key(|(k, _)| *k);
    }

    /// The change that goes back, putting `cells` in the rows deleted.
    #[must_use]
    pub fn inverse(self) -> (RowsChange, PlacedCells) {
        (
            RowsChange {
                deleted: self.inserted,
                inserted: self.deleted,
                removed: Vec::new(),
            },
            self.removed,
        )
    }

    /// Moves the cells of a sheet; those with no place any more go to `removed`. Formula
    /// texts stay as they are.
    pub fn move_cells(&mut self, cells: &mut BTreeMap<(u32, u32), Cell>) {
        let first = self.deleted.iter().chain(&self.inserted).min();
        let Some(&first) = first else { return };
        let below = cells.split_off(&(first, 0));
        let mut kept = Vec::with_capacity(below.len());
        let mut last: Option<(u32, Option<u32>)> = None;
        for ((r, c), cell) in below {
            let to = match last {
                Some((row, to)) if row == r => to,
                _ => self.moved(r),
            };
            last = Some((r, to));
            match to {
                Some(n) => kept.push(((n, c), cell)),
                None => self.removed.push(((r, c), cell)),
            }
        }
        cells.append(&mut kept.into_iter().collect());
    }
}

/// The `n`-th row (from 0) that is not in `taken` (sorted, distinct).
fn nth_free(taken: &[u32], n: u32) -> u32 {
    // `taken[i] - i` rows are free above `taken[i]`.
    let (mut lo, mut hi) = (0, taken.len());
    while lo < hi {
        let mid = usize::midpoint(lo, hi);
        if taken[mid] - mid as u32 <= n {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    n + lo as u32
}

/// Inserts one empty row in front of each of `rows` (sorted row numbers before the change;
/// a row named twice gets two): what [`insert_rows`] does for each of them from the last
/// to the first, with one pass over the cells and the formulas. Returns the change.
pub fn insert_row_set(
    wb: &mut Workbook,
    sheet: usize,
    rows: &[u32],
    adj: &dyn FormulaAdjuster,
) -> Result<RowsChange, EditError> {
    row_set(wb, sheet, rows, true, adj)
}

/// Deletes `rows` (sorted, distinct): [`delete_rows`] for each of them, in one pass.
/// Returns the change.
pub fn delete_row_set(
    wb: &mut Workbook,
    sheet: usize,
    rows: &[u32],
    adj: &dyn FormulaAdjuster,
) -> Result<RowsChange, EditError> {
    row_set(wb, sheet, rows, false, adj)
}

fn row_set(
    wb: &mut Workbook,
    sheet: usize,
    rows: &[u32],
    insert: bool,
    adj: &dyn FormulaAdjuster,
) -> Result<RowsChange, EditError> {
    let mut change = RowsChange::default();
    let Some(&last) = rows.last() else {
        return Ok(change);
    };
    if last >= MAX_ROWS {
        return Err(EditError::OutOfRange);
    }
    let ws = wb.sheets.get_mut(sheet).ok_or(EditError::NoSuchSheet)?;
    let name = ws.name.clone();
    // Cells and row settings, the large part, move once; the rest one row at a time.
    let mut cells = std::mem::take(&mut ws.cells);
    let mut infos = std::mem::take(&mut ws.rows);
    for &at in rows.iter().rev() {
        move_sheet_content(
            ws,
            RefShift::new(Dimension::Rows, at, 1, insert).into(),
            adj,
        );
    }
    if insert {
        change.inserted = rows.iter().enumerate().map(|(i, r)| r + i as u32).collect();
    } else {
        change.deleted = rows.to_vec();
    }
    change.move_cells(&mut cells);
    // Rows above the first changed one keep their place.
    let below = infos.split_off(&rows[0]);
    infos.append(
        &mut below
            .into_iter()
            .filter_map(|(r, info)| Some((change.moved(r)?, info)))
            .collect(),
    );
    ws.cells = cells;
    ws.rows = infos;
    move_formula_ranges(ws, true, &|mut r| {
        r.first.row = change.moved(r.first.row)?;
        r.last.row = change.moved(r.last.row)?;
        Some(r)
    });
    adjust_formulas_with(wb, &name, &|text, host| {
        adj.adjust_rows(text, host, &name, rows, insert)
    });
    Ok(change)
}

/// Shared (and with `arrays` array) formulas state their cells (§18.3.1.40 `f/@ref`): the
/// ranges move with them.
fn move_formula_ranges(
    ws: &mut Worksheet,
    arrays: bool,
    f: &dyn Fn(bo_model::sheet::CellRange) -> Option<bo_model::sheet::CellRange>,
) {
    use bo_model::sheet::{CellRange, FormulaKind};
    for formula in ws.cells.values_mut().filter_map(|c| c.formula.as_mut()) {
        let text = match &mut formula.kind {
            FormulaKind::Array { range } if arrays => range,
            FormulaKind::Shared { range: Some(r), .. } => r,
            _ => continue,
        };
        if let Some(new) = CellRange::parse(text).and_then(f) {
            *text = new.to_string().into();
        }
    }
}

#[allow(clippy::too_many_lines)]
fn move_sheet_content(ws: &mut Worksheet, m: Shift, adj: &dyn FormulaAdjuster) {
    let dim = m.shift.dim;
    crate::spill_cells::shift_arrays(ws, m);
    bo_formula::lap("arrays");
    let cells = std::mem::take(&mut ws.cells);
    ws.cells = cells
        .into_iter()
        .filter_map(|((r, c), cell)| {
            let n = m.cell(CellRef::new(r, c))?;
            Some(((n.row, n.col), cell))
        })
        .collect();
    bo_formula::lap("cells moved");
    crate::whatif::move_data_tables(ws, m);
    // Array formulas moved before the cells did.
    move_formula_ranges(ws, false, &|r| m.range(r));
    // Row / column properties.
    if m.band.is_none() {
        move_lines(ws, m.shift);
    }
    ws.merges = ws.merges.iter().filter_map(|r| m.range(*r)).collect();
    ws.merges.retain(|r| r.first != r.last);
    ws.hyperlinks = std::mem::take(&mut ws.hyperlinks)
        .into_iter()
        .flat_map(|h| {
            (m.parts(h.range).into_iter())
                .map(|range| bo_model::sheet::Hyperlink { range, ..h.clone() })
                .collect::<Vec<_>>()
        })
        .collect();
    ws.comments = std::mem::take(&mut ws.comments)
        .into_iter()
        .filter_map(|mut c| {
            c.move_to(m.cell(c.cell)?);
            Some(c)
        })
        .collect();
    for dv in &mut ws.data_validations {
        if let Some((rows, cols)) = m.rule(&mut dv.sqref) {
            rebase(
                [&mut dv.formula1, &mut dv.formula2].into_iter().flatten(),
                (rows, cols),
                adj,
            );
        }
    }
    ws.data_validations.retain(|d| !d.sqref.is_empty());
    for cf in &mut ws.conditional_formats {
        if let Some(by) = m.rule(&mut cf.sqref) {
            rebase(cf.rules.iter_mut().flat_map(|r| &mut r.formulas), by, adj);
        }
    }
    ws.conditional_formats.retain(|c| !c.sqref.is_empty());
    // Tables: columns inside the table are added / removed with the sheet columns.
    let tables = std::mem::take(&mut ws.tables);
    for mut t in tables {
        let old = t.range;
        let Some(new) = m.range(old) else { continue };
        // Cells moved right or left beside the table leave it alone.
        if dim == Dimension::Cols && m.whole(old) {
            let s = m.shift;
            let mut cols = Vec::with_capacity(t.columns.len());
            let mut next_id = t.columns.iter().map(|c| c.id).max().unwrap_or(0) + 1;
            let originals = t.columns.clone();
            for (i, col) in t.columns.into_iter().enumerate() {
                let abs = old.first.col + i as u32;
                if s.insert && abs == s.at && abs > old.first.col {
                    // The header cells hold the names of the columns (§18.5.1.2).
                    let row = new.first.row;
                    let style = (ws.cells.get(&(row, abs - 1))).map_or(0, |c| c.style);
                    for k in 0..s.count {
                        cols.push(new_table_column(next_id, &originals));
                        if t.header_row_count.unwrap_or(1) > 0 {
                            let mut cell = Cell::new(bo_model::sheet::CellValue::Text(
                                cols.last().map(|c| c.name.clone()).unwrap_or_default(),
                            ));
                            cell.style = style;
                            ws.cells.insert((row, abs + k), cell);
                        }
                        next_id += 1;
                    }
                }
                if !s.insert && abs >= s.at && abs < s.at + s.count {
                    continue;
                }
                cols.push(col);
            }
            t.columns = cols;
        }
        // A deleted totals row is gone for the table too.
        if dim == Dimension::Rows
            && crate::table::has_totals(&t)
            && m.cell(old.last).is_none()
            && old.last.row > old.first.row
        {
            t.totals_row_count = None;
            for c in &mut t.columns {
                c.totals_row_function = None;
                c.totals_row_formula = None;
                c.totals_row_label = None;
            }
        }
        t.range = new;
        crate::table::move_filter(&mut t, old, m);
        ws.tables.push(t);
    }
    for af in filters(ws) {
        move_filter(af, m);
    }
    // Pivot table reports (§18.10.1.49 location) move with their cells.
    for pt in &mut ws.pivots {
        if let Some(r) = m.range(pt.location) {
            pt.location = r;
        }
    }
    // Sparklines ([MS-XLSX] `x14:sparkline` `xm:sqref`): drawn in one cell, gone with it;
    // a group left without sparklines is removed. Data ranges: `adjust_formulas`.
    for g in &mut ws.sparkline_groups {
        g.sparklines = std::mem::take(&mut g.sparklines)
            .into_iter()
            .filter_map(|mut sp| {
                sp.location = m.cell(sp.location)?;
                Some(sp)
            })
            .collect();
    }
    ws.sparkline_groups.retain(|g| !g.sparklines.is_empty());
    // Threaded comments ([MS-XLSX] `CT_ThreadedComment/@ref`) follow their cell, like notes.
    ws.threaded_comments = std::mem::take(&mut ws.threaded_comments)
        .into_iter()
        .filter_map(|mut c| {
            c.cell = m.cell(c.cell)?;
            Some(c)
        })
        .collect();
    // Scenarios (§18.3.1 `scenarios`): changing cells follow their cells; a deleted one
    // leaves the scenario, a scenario without changing cells is removed.
    if let Some(sc) = &mut ws.scenarios {
        sc.sqref = sc.sqref.iter().flat_map(|r| m.parts(*r)).collect();
        for s in &mut sc.items {
            s.cells = std::mem::take(&mut s.cells)
                .into_iter()
                .filter_map(|mut ic| {
                    ic.cell = m.cell(ic.cell)?;
                    Some(ic)
                })
                .collect();
        }
        sc.items.retain(|s| !s.cells.is_empty());
        let n = sc.items.len() as u32;
        sc.current = sc.current.filter(|&i| i < n);
        sc.show = sc.show.filter(|&i| i < n);
        if sc.items.is_empty() {
            ws.scenarios = None;
        }
    }
}

/// The AutoFilter of the sheet, and the shared one that waits behind an own view.
fn filters(ws: &mut Worksheet) -> impl Iterator<Item = &mut Option<AutoFilter>> {
    let kept = ws.own_view.as_mut().map(|v| &mut v.auto_filter);
    std::iter::once(&mut ws.auto_filter).chain(kept)
}

/// An AutoFilter follows its cells: its range, its columns and its sort state (§18.3.1.92
/// `sortState`, §18.3.1.91 `sortCondition`).
fn move_filter(filter: &mut Option<AutoFilter>, m: Shift) {
    let Some(af) = filter else { return };
    let Some(new) = m.range(af.range) else {
        *filter = None;
        return;
    };
    if m.shift.dim == Dimension::Cols && m.whole(af.range) {
        let base_old = af.range.first.col;
        let base_new = new.first.col;
        af.columns = std::mem::take(&mut af.columns)
            .into_iter()
            .filter_map(|mut fc| {
                let abs = m.shift.index(base_old + fc.col_id)?;
                fc.col_id = abs.checked_sub(base_new)?;
                Some(fc)
            })
            .collect();
    }
    af.range = new;
    if let Some(ss) = &mut af.sort_state {
        match m.range(ss.range) {
            Some(r) => {
                ss.range = r;
                ss.conditions = std::mem::take(&mut ss.conditions)
                    .into_iter()
                    .filter_map(|mut sc| {
                        sc.range = m.range(sc.range)?;
                        Some(sc)
                    })
                    .collect();
            }
            None => af.sort_state = None,
        }
    }
}

/// Row and column properties, frozen panes, page breaks and the objects anchored to the sheet:
/// they belong to whole rows and columns, and stay when only the cells of a band move.
fn move_lines(ws: &mut Worksheet, m: RefShift) {
    match m.dim {
        Dimension::Rows => {
            let rows = std::mem::take(&mut ws.rows);
            ws.rows = rows
                .into_iter()
                .filter_map(|(r, info)| Some((m.index(r)?, info)))
                .collect::<BTreeMap<_, _>>();
            if let Some(v) = &mut ws.own_view {
                v.rows = std::mem::take(&mut v.rows)
                    .into_iter()
                    .filter_map(|(r, state)| Some((m.index(r)?, state)))
                    .collect();
            }
        }
        Dimension::Cols => {
            let cols = std::mem::take(&mut ws.cols);
            ws.cols = cols
                .into_iter()
                .filter_map(|c| {
                    let (min, max) = m.span(c.min, c.max)?;
                    Some(ColInfo { min, max, ..c })
                })
                .collect();
        }
    }
    // Frozen panes (§18.3.1.66 pane, state frozen / frozenSplit): the split is
    // the first unfrozen row / column, so rows inserted above it or deleted
    // from the frozen area change the number of frozen rows; the bottom-right
    // pane's top-left cell moves with its cell.
    for v in &mut ws.views {
        let Some(p) = v.pane.as_mut() else { continue };
        if p.state == PaneState::Split {
            continue;
        }
        let split = match m.dim {
            Dimension::Rows => &mut p.y_split,
            Dimension::Cols => &mut p.x_split,
        };
        if *split >= 1.0 {
            let n = *split as u32;
            // Frozen indices 0..n that survive, plus those inserted before n.
            let kept = (0..n).filter(|&i| m.index(i).is_some()).count() as u32;
            let added = if m.insert && m.at < n { m.count } else { 0 };
            *split = f64::from(kept + added);
        }
        if let Some(c) = p.top_left_cell.as_deref().and_then(CellRef::parse) {
            if let Some(n) = m.cell(c) {
                p.top_left_cell = Some(n.to_string());
            }
        }
    }
    // Chart anchors (§20.5.2.33 twoCellAnchor: moves and sizes with the cells;
    // §20.5.2.24 oneCellAnchor: its top-left cell moves; an absolute anchor stays).
    for ch in &mut ws.charts {
        let mode = match ch.anchor {
            ChartAnchor::TwoCell => AnchorMode::MoveAndSize,
            ChartAnchor::OneCell => AnchorMode::Move,
            ChartAnchor::Absolute => AnchorMode::Fixed,
        };
        let a = m.anchor(
            &ControlAnchor {
                from: ch.from,
                from_off: ch.from_off,
                to: ch.to.unwrap_or(ch.from),
                to_off: ch.to_off,
            },
            mode,
        );
        (ch.from, ch.from_off, ch.to_off) = (a.from, a.from_off, a.to_off);
        ch.to = ch.to.map(|_| a.to);
    }
    // Slicer, timeline and SmartArt frames (§20.5.2.33 twoCellAnchor; [MS-XLSX]
    // `sle:slicer` / `tsle:timeslicer` frames): moved and sized with their cells.
    let frame = |from: &mut CellRef, to: &mut Option<CellRef>| {
        (*from, *to) = m.cells_anchor(*from, *to, AnchorMode::MoveAndSize);
    };
    for s in &mut ws.slicers {
        frame(&mut s.from, &mut s.to);
    }
    for t in &mut ws.timelines {
        frame(&mut t.from, &mut t.to);
    }
    for d in &mut ws.diagrams {
        frame(&mut d.from, &mut d.to);
    }
    // Pictures, shapes and groups, each as its anchor says (§20.5.3.2 ST_EditAs).
    for g in &mut ws.shape_groups {
        crate::shapes::shift_shape(g, m);
    }
    // Form controls ([MS-XLSX] `controlPr/anchor` `moveWithCells` / `sizeWithCells`): by
    // default they move with their top-left cell and keep their size; "move and size"
    // controls stretch with their cells, "fixed" ones stay. Their linked cell and input
    // range are formulas, rewritten in `adjust_formulas`.
    for c in &mut ws.form_controls {
        let mode = match c.placement {
            ControlPlacement::Move => AnchorMode::Move,
            ControlPlacement::MoveAndSize => AnchorMode::MoveAndSize,
            ControlPlacement::Fixed => AnchorMode::Fixed,
        };
        c.anchor = m.anchor(&c.anchor, mode);
    }
    let breaks = match m.dim {
        Dimension::Rows => &mut ws.page_setup.row_breaks,
        Dimension::Cols => &mut ws.page_setup.col_breaks,
    };
    *breaks = breaks.iter().filter_map(|&b| m.index(b)).collect();
}

/// Offset the relative references of a rule's formulas: the cell they were written for goes
/// away, and the next one takes its place.
fn rebase<'a>(
    formulas: impl Iterator<Item = &'a mut String>,
    (rows, cols): (i64, i64),
    adj: &dyn FormulaAdjuster,
) {
    for f in formulas {
        if let Some(n) = adj.translate(f, rows, cols) {
            *f = n;
        }
    }
}

fn new_table_column(id: u32, existing: &[TableColumn]) -> TableColumn {
    let mut n = id as usize;
    let mut name = format!("Column{n}");
    while existing.iter().any(|c| c.name.eq_ignore_ascii_case(&name)) {
        n += 1;
        name = format!("Column{n}");
    }
    TableColumn {
        id,
        name,
        ..TableColumn::default()
    }
}

fn adjust_formulas(wb: &mut Workbook, change: &StructuralChange, adj: &dyn FormulaAdjuster) {
    adjust_formulas_with(wb, &change.sheet, &|text, host| {
        adj.adjust(text, host, change)
    });
}

/// Inserts empty cells over `range` of sheet `sheet`, pushing the cells below it down
/// (`down`) or those on its right to the right; with `insert = false` deletes the cells of
/// `range`, pulling the cells below up (`down`) or those on the right to the left.
///
/// Only the band of columns (rows) of `range` moves, like the spreadsheet "Insert / Delete
/// cells" with "shift cells down / right / up / left". References whose band lies within
/// the moved band follow (a reference to deleted cells becomes `#REF!`); the others are
/// kept. Everything on the cells of the band moves too (merges, links, notes, comments, rules,
/// tables, pivot reports, sparklines); a rule or link reaching out of it is split.
///
/// # Errors
/// Cells outside the sheet, or an array formula, table or pivot report would be torn apart.
pub fn shift_cells(
    wb: &mut Workbook,
    sheet: usize,
    range: bo_model::sheet::CellRange,
    down: bool,
    insert: bool,
    adj: &dyn FormulaAdjuster,
) -> Result<(), EditError> {
    let name = wb
        .sheets
        .get(sheet)
        .ok_or(EditError::NoSuchSheet)?
        .name
        .clone();
    if range.first.row.max(range.last.row) >= MAX_ROWS
        || range.first.col.max(range.last.col) >= MAX_COLS
    {
        return Err(EditError::OutOfRange);
    }
    let m = Shift::cells(range, down, insert);
    if let Some(ws) = wb.sheets.get_mut(sheet) {
        if let Some(b) = m.blocked(ws) {
            return Err(EditError::Blocked(b));
        }
    }
    crate::table::lose_columns(wb, sheet, m);
    if let Some(ws) = wb.sheets.get_mut(sheet) {
        move_sheet_content(ws, m, adj);
    }
    let band = m.band.unwrap_or((0, u32::MAX));
    let change = m.shift.change(&name);
    adjust_formulas_with(wb, &change.sheet, &|text, host| {
        adj.adjust_band(text, host, &change, band)
    });
    Ok(())
}

/// Rewrites every formula of the workbook (cells, names, validations, charts, …) with
/// `adjust` (`None` keeps the text) after a change of sheet `changed`.
pub(crate) fn adjust_formulas_with(
    wb: &mut Workbook,
    changed: &str,
    adjust: &(dyn Fn(&str, Option<&str>) -> Option<String> + Sync),
) {
    let apply = |text: &mut String, host: Option<&str>| {
        if let Some(n) = adjust(text, host) {
            *text = n;
        }
    };
    let sheet_names: Vec<String> = wb.sheets.iter().map(|s| s.name.clone()).collect();
    // Pivot cache sources on the changed sheet (§18.10.1.98 worksheetSource ref).
    for c in &mut wb.pivot_caches {
        if let (Some(sheet), Some(r)) = (c.source_sheet.as_deref(), c.source_ref.as_mut()) {
            if bo_formula::same_name(sheet, changed) {
                apply(r, Some(sheet));
            }
        }
    }
    for dn in &mut wb.defined_names {
        let host = dn
            .local_sheet
            .and_then(|i| sheet_names.get(i as usize))
            .map(String::as_str);
        apply(&mut dn.formula, host);
    }
    for ws in &mut wb.sheets {
        adjust_sheet_formulas(ws, adjust);
    }
}

/// The part of [`adjust_formulas_with`] for the formulas a sheet holds.
pub(crate) fn adjust_sheet_formulas(
    ws: &mut Worksheet,
    adjust: &(dyn Fn(&str, Option<&str>) -> Option<String> + Sync),
) {
    let apply = |text: &mut String, host: Option<&str>| {
        if let Some(n) = adjust(text, host) {
            *text = n;
        }
    };
    let host = ws.name.clone();
    let host = Some(host.as_str());
    let mut texts: Vec<&mut String> = (ws.cells.values_mut())
        .filter_map(|cell| cell.formula.as_mut())
        .map(|f| &mut f.text)
        .filter(|text| !text.is_empty())
        .collect();
    let new = crate::formula::map_in_parts(&texts, |text| adjust(text, host));
    for (text, new) in texts.iter_mut().zip(new) {
        if let Some(new) = new {
            **text = new;
        }
    }
    for s in [&mut ws.print_area, &mut ws.print_titles]
        .into_iter()
        .flatten()
    {
        apply(s, host);
    }
    for dv in &mut ws.data_validations {
        for s in [&mut dv.formula1, &mut dv.formula2].into_iter().flatten() {
            apply(s, host);
        }
    }
    // Chart series references (§21.2.2.215 f of tx / cat / val).
    for s in ws
        .charts
        .iter_mut()
        .flat_map(|c| &mut c.plots)
        .flat_map(|p| &mut p.series)
    {
        for r in [&mut s.name_ref, &mut s.cat_ref, &mut s.val_ref]
            .into_iter()
            .flatten()
        {
            apply(r, host);
        }
    }
    for cf in &mut ws.conditional_formats {
        for r in &mut cf.rules {
            for s in &mut r.formulas {
                apply(s, host);
            }
        }
    }
    // The cells a linked picture shows ([MS-ODRAWXML] `cameraTool@cellRange`).
    for g in &mut ws.shape_groups {
        crate::camera::adjust(g, &|text| adjust(text, host));
    }
    // Form control linked cells and input ranges ([MS-XLSX] `fmlaLink`, `fmlaRange`):
    // a reference to deleted cells unlinks the control (no `#REF!` link is kept).
    for c in &mut ws.form_controls {
        for s in [&mut c.link, &mut c.input_range] {
            let Some(text) = s.as_deref() else { continue };
            if let Some(n) = adjust(text, host) {
                *s = (!lost_ref(&n)).then_some(n);
                c.dirty = true;
            }
        }
    }
    // Sparkline data and date ranges ([MS-XLSX] `x14:sparkline/xm:f`,
    // `x14:sparklineGroup/xm:f`): a range whose cells are all deleted is dropped
    // (the sparkline then draws nothing).
    for g in &mut ws.sparkline_groups {
        let ranges = g
            .sparklines
            .iter_mut()
            .map(|sp| &mut sp.formula)
            .chain(std::iter::once(&mut g.date_range));
        for s in ranges {
            let Some(text) = s.as_deref() else { continue };
            if let Some(n) = adjust(text, host) {
                *s = (!lost_ref(&n)).then_some(n);
            }
        }
    }
    for t in &mut ws.tables {
        for c in &mut t.columns {
            for s in [&mut c.calculated_formula, &mut c.totals_row_formula]
                .into_iter()
                .flatten()
            {
                apply(s, host);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calc::NoFormulas;
    use bo_model::sheet::{
        AutoFilter, CellRange, CellValue, Comment, DataValidation, FilterColumn, Hyperlink,
        RowInfo, Table,
    };

    fn r(s: &str) -> CellRange {
        CellRange::parse(s).unwrap()
    }

    fn wb() -> Workbook {
        let mut wb = Workbook::new();
        let ws = &mut wb.sheets[0];
        for row in 0..5 {
            for col in 0..4 {
                ws.set_cell(
                    row,
                    col,
                    Cell::new(CellValue::Number(f64::from(row * 10 + col))),
                );
            }
        }
        ws.rows.insert(
            2,
            RowInfo {
                height: Some(30.0),
                ..RowInfo::default()
            },
        );
        ws.cols.push(ColInfo {
            min: 1,
            max: 2,
            width: Some(20.0),
            ..ColInfo::default()
        });
        ws.merges.push(r("B2:C3"));
        ws.hyperlinks.push(Hyperlink {
            range: r("D5"),
            location: Some("A1".into()),
            ..Hyperlink::default()
        });
        ws.comments.push(Comment {
            cell: CellRef::new(3, 0),
            ..Comment::default()
        });
        ws.data_validations.push(DataValidation {
            sqref: vec![r("A1:A5"), r("C3")],
            ..DataValidation::default()
        });
        ws.tables.push(Table {
            name: "T".into(),
            range: r("A1:D5"),
            columns: (0..4)
                .map(|i| TableColumn {
                    id: i + 1,
                    name: format!("C{i}"),
                    ..TableColumn::default()
                })
                .collect(),
            ..Table::default()
        });
        ws.auto_filter = Some(AutoFilter {
            range: r("A1:D5"),
            columns: vec![FilterColumn {
                col_id: 3,
                ..FilterColumn::default()
            }],
            ..AutoFilter::default()
        });
        ws.page_setup.row_breaks = vec![3];
        wb
    }

    fn num(wb: &Workbook, a1: &str) -> Option<f64> {
        match wb.sheets[0].cell_a1(a1)?.value {
            CellValue::Number(n) => Some(n),
            _ => None,
        }
    }

    #[test]
    fn insert_rows_moves_everything_below() {
        let mut wb = wb();
        insert_rows(&mut wb, 0, 1, 2, &NoFormulas).unwrap();
        let ws = &wb.sheets[0];
        assert_eq!(num(&wb, "A1"), Some(0.0));
        assert_eq!(num(&wb, "A2"), None);
        assert_eq!(num(&wb, "A4"), Some(10.0));
        assert_eq!(num(&wb, "D7"), Some(43.0));
        assert!(ws.rows.contains_key(&4), "row 3 properties moved to row 5");
        assert_eq!(ws.merges, vec![r("B4:C5")]);
        assert_eq!(ws.hyperlinks[0].range, r("D7"));
        assert_eq!(ws.comments[0].cell, CellRef::new(5, 0));
        assert_eq!(ws.data_validations[0].sqref, vec![r("A1:A7"), r("C5")]);
        assert_eq!(
            ws.tables[0].range,
            r("A1:D7"),
            "insertion inside a table grows it"
        );
        assert_eq!(ws.auto_filter.as_ref().unwrap().range, r("A1:D7"));
        assert_eq!(ws.page_setup.row_breaks, vec![5]);
    }

    #[test]
    fn delete_rows_shrinks_and_drops() {
        let mut wb = wb();
        delete_rows(&mut wb, 0, 1, 2, &NoFormulas).unwrap();
        let ws = &wb.sheets[0];
        assert_eq!(num(&wb, "A2"), Some(30.0));
        assert_eq!(ws.cells.len(), 12);
        // B2:C3 lies entirely inside the deleted rows.
        assert_eq!(ws.merges.len(), 0);
        assert_eq!(ws.data_validations[0].sqref, vec![r("A1:A3")], "C3 deleted");
        assert_eq!(ws.comments[0].cell, CellRef::new(1, 0));
        assert_eq!(ws.tables[0].range, r("A1:D3"));
        assert!(!ws.rows.contains_key(&2));
    }

    #[test]
    fn insert_and_delete_cols_update_tables_and_filters() {
        let mut wb = wb();
        insert_cols(&mut wb, 0, 2, 1, &NoFormulas).unwrap();
        {
            let ws = &wb.sheets[0];
            assert_eq!(num(&wb, "D1"), Some(2.0));
            assert_eq!(ws.cols[0].min, 1);
            assert_eq!(ws.cols[0].max, 3, "column span B:C grows to B:D");
            let t = &ws.tables[0];
            assert_eq!(t.range, r("A1:E5"));
            assert_eq!(t.columns.len(), 5);
            assert_eq!(t.columns[2].name, "Column5");
            assert_eq!(ws.auto_filter.as_ref().unwrap().columns[0].col_id, 4);
        }
        delete_cols(&mut wb, 0, 0, 2, &NoFormulas).unwrap();
        let ws = &wb.sheets[0];
        assert_eq!(num(&wb, "B1"), Some(2.0));
        let t = &ws.tables[0];
        assert_eq!(t.range, r("A1:C5"));
        assert_eq!(
            t.columns
                .iter()
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>(),
            ["Column5", "C2", "C3"]
        );
        assert_eq!(ws.auto_filter.as_ref().unwrap().columns[0].col_id, 2);
        assert_eq!((ws.cols[0].min, ws.cols[0].max), (0, 1));
    }

    #[test]
    fn adjuster_is_called_for_formulas() {
        struct Upper;
        impl FormulaAdjuster for Upper {
            fn adjust(&self, f: &str, host: Option<&str>, c: &StructuralChange) -> Option<String> {
                assert!(c.insert);
                Some(format!("{}@{}", f.to_uppercase(), host.unwrap_or("-")))
            }
        }
        let mut wb = wb();
        wb.sheets[0].set_cell(
            9,
            0,
            Cell::new(CellValue::Number(1.0)).with_formula("sum(a1:a5)"),
        );
        insert_rows(&mut wb, 0, 0, 1, &Upper).unwrap();
        let f = wb.sheets[0].cell(10, 0).unwrap().formula.as_ref().unwrap();
        assert_eq!(f.text, "SUM(A1:A5)@Sheet1");
        // The default keeps formulas.
        insert_rows(&mut wb, 0, 0, 1, &NoFormulas).unwrap();
        let f = wb.sheets[0].cell(11, 0).unwrap().formula.as_ref().unwrap();
        assert_eq!(f.text, "SUM(A1:A5)@Sheet1");
    }

    #[test]
    fn limits() {
        let mut wb = wb();
        assert_eq!(
            insert_rows(&mut wb, 3, 0, 1, &NoFormulas),
            Err(EditError::NoSuchSheet)
        );
        assert_eq!(
            delete_cols(&mut wb, 0, MAX_COLS - 1, 2, &NoFormulas),
            Err(EditError::OutOfRange)
        );
        // Cells pushed past the last row are dropped.
        wb.sheets[0].set_cell(MAX_ROWS - 1, 0, Cell::new(CellValue::Bool(true)));
        insert_rows(&mut wb, 0, 0, 1, &NoFormulas).unwrap();
        assert!(wb.sheets[0].cell(MAX_ROWS - 1, 0).is_none());
        assert!(insert_rows(&mut wb, 0, 0, 0, &NoFormulas).is_ok());
    }

    // source: [MS-XLSX] CT_ThreadedComment/@ref; ECMA-376 Part 1, §18.3.1 scenarios,
    // §18.3.1.92 sortState
    #[test]
    fn threaded_comments_scenarios_and_sort_state_follow_rows() {
        use bo_model::sheet::{
            Scenario, ScenarioCell, Scenarios, SortCondition, SortState, ThreadedComment,
        };
        let mut wb = wb();
        let ws = &mut wb.sheets[0];
        ws.threaded_comments = vec![
            ThreadedComment {
                cell: CellRef::new(1, 0),
                ..ThreadedComment::default()
            },
            ThreadedComment {
                cell: CellRef::new(3, 0),
                ..ThreadedComment::default()
            },
        ];
        let sc = |r: u32| ScenarioCell {
            cell: CellRef::new(r, 1),
            ..ScenarioCell::default()
        };
        ws.scenarios = Some(Scenarios {
            current: Some(1),
            sqref: vec![r("C1:C5")],
            items: vec![
                Scenario {
                    name: "A".into(),
                    cells: vec![sc(0), sc(3)],
                    ..Scenario::default()
                },
                Scenario {
                    name: "B".into(),
                    cells: vec![sc(1)],
                    ..Scenario::default()
                },
            ],
            ..Scenarios::default()
        });
        if let Some(af) = ws.auto_filter.as_mut() {
            af.sort_state = Some(SortState {
                range: r("A2:D5"),
                conditions: vec![SortCondition {
                    range: r("B2:B5"),
                    ..SortCondition::default()
                }],
                ..SortState::default()
            });
        }
        // Delete row 2.
        delete_rows(&mut wb, 0, 1, 1, &NoFormulas).unwrap();
        let ws = &wb.sheets[0];
        let cells: Vec<String> = ws
            .threaded_comments
            .iter()
            .map(|c| c.cell.to_string())
            .collect();
        assert_eq!(cells, ["A3"]);
        let s = ws.scenarios.as_ref().unwrap();
        assert_eq!(s.items.len(), 1);
        assert_eq!(s.current, None);
        assert_eq!(s.sqref, vec![r("C1:C4")]);
        let moved: Vec<String> = s.items[0]
            .cells
            .iter()
            .map(|c| c.cell.to_string())
            .collect();
        assert_eq!(moved, ["B1", "B3"]);
        let ss = ws
            .auto_filter
            .as_ref()
            .unwrap()
            .sort_state
            .as_ref()
            .unwrap();
        assert_eq!((ss.range, ss.conditions[0].range), (r("A2:D4"), r("B2:B4")));
    }
}
