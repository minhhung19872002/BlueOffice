//! Expanding and collapsing the items of a pivot table (ECMA-376 Part 1, §18.10.1.45
//! `item/@sd`) and the small + / − buttons in front of the outer items (§18.10.1.73
//! `pivotTableDefinition/@showDrill`).
//!
//! The label positions are read from the axis lines of the report (`rowItems`, `colItems`), so
//! a report just opened has them too.

use super::{axis_values, DrillState};
use bo_model::sheet::{
    CellValue, PivotAxisItem, PivotCache, PivotItemKey, PivotLayout, PivotTable, Workbook,
};
use std::collections::HashSet;
use std::ops::Range;

/// `x/@v` standing for the levels a collapsed item leaves out in a line that names a value
/// field too (written by the reference: 0x100100).
pub(crate) const NO_ITEM: u32 = 1_048_832;

/// How far the text of an item moves for the button, in points (measured black-box: 18 px at
/// 125 %).
pub(crate) const SHIFT: f64 = 10.8;
/// Left edge of the button from the edge of the cell, before the indent (7 px).
pub(crate) const BUTTON_X: f64 = 4.2;
/// Side of the button (11 px).
pub(crate) const BUTTON: f64 = 6.6;

/// The + / − button of an outer item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Button {
    /// Cache field.
    pub field: u32,
    /// Index into the field's items.
    pub item: u32,
    /// The item shows only its own line.
    pub collapsed: bool,
}

/// An item label of a report whose text leaves room for a button.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Label {
    /// Sheet row of the label.
    pub row: u32,
    /// Sheet column of the label.
    pub col: u32,
    /// Points the text moves beyond the indent of its cell; 0 when the report shows no buttons.
    pub shift: f64,
    /// The outer item the label stands for.
    pub button: Option<Button>,
}

/// One axis line with its whole path: the items it repeats from the line above filled in, the
/// levels a collapsed item leaves out as [`NO_ITEM`].
fn step(path: &mut Vec<u32>, item: &PivotAxisItem) {
    path.resize(item.repeat as usize, NO_ITEM);
    path.extend_from_slice(&item.items);
}

/// The whole path of every line of an axis.
pub(crate) fn paths(items: &[PivotAxisItem]) -> Vec<Vec<u32>> {
    let mut path = Vec::new();
    items
        .iter()
        .map(|i| {
            step(&mut path, i);
            path.clone()
        })
        .collect()
}

/// The level of the row axis that holds the value names (§18.10.1.73 `dataOnRows`,
/// `dataPosition`), `None` when they are not on the rows.
pub(crate) fn values_level(
    rows: &[u32],
    values: usize,
    on_rows: bool,
    place: Option<u32>,
) -> Option<usize> {
    let m = rows.len();
    (on_rows && values > 1).then(|| place.map_or(m, |p| (p as usize).min(m)))
}

/// [`values_level`] of a report.
pub(crate) fn values_level_of(pt: &PivotTable) -> Option<usize> {
    values_level(&pt.rows, pt.values.len(), pt.data_on_rows, pt.data_position)
}

/// The items of a line's path without the value field, and that value field.
pub(crate) fn split_values(path: &[u32], values: Option<usize>) -> (Vec<u32>, Option<u32>) {
    let mut items = path.to_vec();
    let value = values.filter(|p| *p < items.len()).map(|p| items.remove(p));
    (items, value)
}

/// Levels of `path` that name an item, of `levels` fields.
pub(crate) fn depth(path: &[u32], levels: usize) -> usize {
    path.iter()
        .take(levels)
        .position(|x| *x == NO_ITEM)
        .unwrap_or_else(|| path.len().min(levels))
}

/// The collapsed items of each of `fields`, as indexes into their items.
fn collapsed(pt: &PivotTable, cache: &PivotCache, fields: &[u32]) -> Vec<HashSet<u32>> {
    fields
        .iter()
        .map(|f| {
            let keys: HashSet<PivotItemKey> = pt
                .field(*f)
                .collapsed
                .iter()
                .map(PivotItemKey::of)
                .collect();
            if keys.is_empty() {
                return HashSet::new();
            }
            (0u32..)
                .zip(axis_values(cache, *f))
                .filter(|(_, v)| keys.contains(&PivotItemKey::of(v)))
                .map(|(i, _)| i)
                .collect()
        })
        .collect()
}

/// The item labels of `pt` within `rows` × `cols` that have a button, or leave room for one.
pub fn labels(
    pt: &PivotTable,
    cache: &PivotCache,
    rows: &Range<u32>,
    cols: &Range<u32>,
) -> Vec<Label> {
    let mut out = Vec::new();
    let area = pt.location;
    if area.first.row >= rows.end
        || area.last.row < rows.start
        || area.first.col >= cols.end
        || area.last.col < cols.start
    {
        return out;
    }
    let shown = pt.options.show_drill;
    let mut push = |row: u32, col: u32, extra: f64, button: Option<Button>| {
        if rows.contains(&row) && cols.contains(&col) {
            let shift = if shown { SHIFT + extra } else { 0.0 };
            out.push(Label {
                row,
                col,
                shift,
                button,
            });
        }
    };
    let m = pt.rows.len();
    let top = area.first.row + pt.first_data_row;
    let lines = (area.last.row + 1).saturating_sub(top);
    if m > 1 && pt.row_items.len() == lines as usize {
        let closed = collapsed(pt, cache, &pt.rows);
        let values = values_level_of(pt);
        // The button of axis level `l`: none for the value names and the innermost field.
        let button = |path: &[u32], l: usize| {
            let f = match values {
                Some(p) if l == p => return None,
                Some(p) if l > p => l - 1,
                _ => l,
            };
            (f + 1 < m).then(|| Button {
                field: pt.rows[f],
                item: path[l],
                collapsed: closed[f].contains(&path[l]),
            })
        };
        // One character of indent takes as much room as a button (measured: 18 px instead of
        // 12; two and three characters take what they take without buttons).
        let wider = if pt.options.indent == 1 {
            SHIFT - 7.2
        } else {
            0.0
        };
        let mut path: Vec<u32> = Vec::new();
        let mut before: Vec<u32> = Vec::new();
        for (row, item) in (top..).zip(&pt.row_items) {
            if row >= rows.end {
                break;
            }
            step(&mut path, item);
            if !item.kind.is_empty() {
                continue;
            }
            // A line names the item of its last level; a collapsed item leaves levels out
            // before the value name below it.
            let n = path.len();
            match pt.layout {
                PivotLayout::Tabular => {
                    // Every item that starts on this line.
                    for l in 0..n {
                        if path[l] != NO_ITEM && before.get(..=l) != path.get(..=l) {
                            if let Some(b) = button(&path, l) {
                                push(row, area.first.col + l as u32, 0.0, Some(b));
                            }
                        }
                    }
                }
                PivotLayout::Compact if n > 0 => {
                    push(
                        row,
                        area.first.col,
                        wider * (n - 1) as f64,
                        button(&path, n - 1),
                    );
                }
                PivotLayout::Outline if n > 0 => {
                    if let Some(b) = button(&path, n - 1) {
                        push(row, area.first.col + n as u32 - 1, 0.0, Some(b));
                    }
                }
                _ => {}
            }
            before.clone_from(&path);
        }
    }
    let n = pt.cols.len();
    let left = area.first.col + pt.first_data_col;
    let columns = (area.last.col + 1).saturating_sub(left);
    // The column items stand in the lines above the values (and above the value names).
    let names = u32::from(pt.values.len() > 1 && !pt.data_on_rows);
    let head = pt.first_data_row.checked_sub(n as u32 + names);
    if let (true, Some(head)) = (n > 1 && pt.col_items.len() == columns as usize, head) {
        let closed = collapsed(pt, cache, &pt.cols);
        let mut path: Vec<u32> = Vec::new();
        let mut before: Vec<u32> = Vec::new();
        for (col, item) in (left..).zip(&pt.col_items) {
            step(&mut path, item);
            if !item.kind.is_empty() {
                continue;
            }
            for l in 0..depth(&path, n).min(n - 1) {
                if before.get(..=l) != path.get(..=l) {
                    let b = Button {
                        field: pt.cols[l],
                        item: path[l],
                        collapsed: closed[l].contains(&path[l]),
                    };
                    push(area.first.row + head + l as u32, col, 0.0, Some(b));
                }
            }
            before.clone_from(&path);
        }
    }
    out
}

/// [`labels`] of the reports of a sheet that show buttons, on screen or printed.
pub fn sheet_labels(
    wb: &Workbook,
    sheet: usize,
    rows: &Range<u32>,
    cols: &Range<u32>,
    screen: bool,
) -> Vec<Label> {
    let Some(ws) = wb.sheets.get(sheet) else {
        return Vec::new();
    };
    ws.pivots
        .iter()
        .filter(|pt| pt.options.show_drill && (screen || pt.options.print_drill))
        .filter_map(|pt| {
            let cache = wb.pivot_caches.iter().find(|c| c.cache_id == pt.cache_id)?;
            Some(labels(pt, cache, rows, cols))
        })
        .flatten()
        .collect()
}

/// The first `most` buttons `pt` shows: sheet row, column and the left edge of the button in
/// points from the edge of the cell.
pub fn buttons(pt: &PivotTable, cache: &PivotCache, most: usize) -> Vec<(u32, u32, f64)> {
    if !pt.options.show_drill {
        return Vec::new();
    }
    let compact = pt.layout == PivotLayout::Compact;
    let all = 0..u32::MAX;
    labels(pt, cache, &all, &all)
        .into_iter()
        .filter_map(|l| Some((l, l.button?)))
        .take(most)
        .map(|(l, b)| {
            // The indent of the cell: characters of 7.2 pt for each level of the compact form.
            let level = pt.rows.iter().position(|f| *f == b.field).unwrap_or(0);
            let indent = if compact {
                7.2 * f64::from(pt.options.indent) * level as f64
            } else {
                0.0
            };
            (l.row, l.col, BUTTON_X + indent + l.shift - SHIFT)
        })
        .collect()
}

/// Expands or collapses items of `pt`: the one whose label is at a cell of the sheet, or every
/// item of an outer field. `None`: there is nothing to expand there.
pub fn change(
    pt: &PivotTable,
    cache: &PivotCache,
    target: DrillTarget,
    state: DrillState,
) -> Option<(u32, Vec<CellValue>)> {
    match target {
        DrillTarget::Item { row, col } => {
            let b = labels(pt, cache, &(row..row + 1), &(col..col + 1))
                .into_iter()
                .find_map(|l| l.button)?;
            let value = axis_values(cache, b.field).get(b.item as usize)?;
            let key = PivotItemKey::of(value);
            let mut list = pt.field(b.field).collapsed.clone();
            list.retain(|v| PivotItemKey::of(v) != key);
            let close = match state {
                DrillState::Expand => false,
                DrillState::Collapse => true,
                DrillState::Toggle => !b.collapsed,
            };
            if close {
                list.push(value.clone());
            }
            Some((b.field, list))
        }
        DrillTarget::Field(f) => {
            let outer = |axis: &[u32]| axis.iter().rev().skip(1).any(|x| *x == f);
            if !outer(&pt.rows) && !outer(&pt.cols) {
                return None;
            }
            let all = axis_values(cache, f);
            let close = match state {
                DrillState::Expand => false,
                DrillState::Collapse => true,
                DrillState::Toggle => pt.field(f).collapsed.is_empty(),
            };
            Some((f, if close { all.to_vec() } else { Vec::new() }))
        }
    }
}

/// What [`change`] expands or collapses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrillTarget {
    /// The item with its label in this cell of the sheet.
    Item {
        /// Sheet row.
        row: u32,
        /// Sheet column.
        col: u32,
    },
    /// Every item of a cache field.
    Field(u32),
}
