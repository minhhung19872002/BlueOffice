//! Formatting of cell areas that knows row and column formats (ECMA-376 Part 1, §18.3.1.73
//! `row/@s`, §18.3.1.13 `col/@style`): an empty cell without a record has the format of its
//! row, else of its column, and whole columns or rows are formatted through those records
//! instead of a million cells.

use bo_model::sheet::{CellRange, Worksheet, MAX_COLS, MAX_ROWS};

use crate::style::MAX_FORMAT_CELLS;

/// Style index that formats (`row`, `col`): the cell's, else the row's, else the column's.
pub fn style_at(ws: &Worksheet, row: u32, col: u32) -> u32 {
    if let Some(c) = ws.cell(row, col) {
        return c.style;
    }
    row_style(ws, row).unwrap_or_else(|| col_style(ws, col))
}

pub(crate) fn row_style(ws: &Worksheet, row: u32) -> Option<u32> {
    ws.rows.get(&row).and_then(|r| r.style)
}

pub(crate) fn col_style(ws: &Worksheet, col: u32) -> u32 {
    ws.cols
        .iter()
        .find(|c| c.min <= col && col <= c.max)
        .and_then(|c| c.style)
        .unwrap_or(0)
}

/// Whether `range` is whole columns, whole rows of a sheet.
#[must_use]
pub fn whole(range: &CellRange) -> (bool, bool) {
    (
        range.first.row == 0 && range.last.row >= MAX_ROWS - 1,
        range.first.col == 0 && range.last.col >= MAX_COLS - 1,
    )
}

fn set_style(ws: &mut Worksheet, r: u32, c: u32, old: u32, new: u32) {
    if new != old {
        ws.cells.entry((r, c)).or_default().style = new;
    }
}

/// Runs of columns of `range` with the same column format: `(first, last, style)`; the first
/// and the last column stand alone because their outer edges can differ.
fn col_runs(ws: &Worksheet, c0: u32, c1: u32) -> Vec<(u32, u32, u32)> {
    let mut cuts = vec![c0, c0 + 1, c1, c1 + 1];
    for c in &ws.cols {
        cuts.extend([c.min, c.max.saturating_add(1)]);
    }
    cuts.retain(|x| (c0..=c1 + 1).contains(x));
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2)
        .map(|w| (w[0], w[1] - 1, col_style(ws, w[0])))
        .collect()
}

/// Gives every cell of `range` the style `f(old, row, col)`. `f` may look at the row and
/// column only to tell the first and the last ones of the range from the others. Returns
/// `false` (nothing changed) when the range has too many cells of its own.
pub(crate) fn restyle_area(
    ws: &mut Worksheet,
    range: CellRange,
    mut f: impl FnMut(u32, u32, u32) -> u32,
) -> bool {
    let (r0, c0) = (range.first.row, range.first.col);
    let (r1, c1) = (range.last.row, range.last.col);
    let (cols, rows) = whole(&range);
    if !cols && !rows {
        let cells = u64::from(range.rows()) * u64::from(range.cols());
        if cells > MAX_FORMAT_CELLS {
            return false;
        }
        for r in r0..=r1 {
            for c in c0..=c1 {
                let old = style_at(ws, r, c);
                set_style(ws, r, c, old, f(old, r, c));
            }
        }
        return true;
    }
    let stored: Vec<(u32, u32)> = ws
        .cells
        .range((r0, 0)..=(r1, u32::MAX))
        .map(|(&k, _)| k)
        .filter(|&(_, c)| c >= c0 && c <= c1)
        .collect();
    let runs = col_runs(ws, c0, c1);
    // A row in the middle: what the cells of a whole column have in common.
    let mid = |a: u32, b: u32| a + (b - a) / 2;
    if cols {
        // Empty cells of the first row can get an outer edge the column does not have.
        let first_row: Vec<(u32, u32, u32)> = (c0..=c1)
            .filter(|&c| !rows && ws.cell(r0, c).is_none())
            .map(|c| {
                let old = style_at(ws, r0, c);
                (c, f(old, r0, c), f(old, mid(r0, r1), c))
            })
            .filter(|(_, top, inner)| top != inner)
            .collect();
        let styled_rows: Vec<(u32, u32)> = ws
            .rows
            .iter()
            .filter_map(|(&r, i)| i.style.map(|s| (r, s)))
            .collect();
        for (r, s) in styled_rows {
            if rows {
                let new = f(s, mid(r0, r1), mid(c0, c1));
                if let Some(i) = ws.rows.get_mut(&r) {
                    i.style = Some(new);
                }
                continue;
            }
            for c in c0..=c1 {
                if ws.cell(r, c).is_none() {
                    let new = f(s, r, c);
                    ws.cells.entry((r, c)).or_default().style = new;
                }
            }
        }
        for (a, b, old) in runs {
            let new = f(old, mid(r0, r1), mid(a, b));
            if new != old {
                crate::rowcol::update_cols(ws, a, b, |c| c.style = (new != 0).then_some(new));
            }
        }
        for (c, top, _) in first_row {
            ws.cells.entry((r0, c)).or_default().style = top;
        }
    } else {
        for r in r0..=r1 {
            let base = row_style(ws, r);
            let old = base.unwrap_or(0);
            let new = f(old, r, mid(c0, c1));
            if base.is_none() {
                // The row's format now wins over the columns': their cells keep what they had.
                for &(a, b, s) in runs.iter().filter(|x| x.2 != 0) {
                    for c in a..=b {
                        if ws.cell(r, c).is_none() {
                            let own = f(s, r, c);
                            ws.cells.entry((r, c)).or_default().style = own;
                        }
                    }
                }
            }
            if new != old || base.is_some() {
                ws.rows.entry(r).or_default().style = (new != 0 || base.is_some()).then_some(new);
            }
            if ws.cell(r, c0).is_none() {
                let left = f(old, r, c0);
                if left != new {
                    ws.cells.entry((r, c0)).or_default().style = left;
                }
            }
        }
    }
    for (r, c) in stored {
        if let Some(cell) = ws.cells.get_mut(&(r, c)) {
            cell.style = f(cell.style, r, c);
        }
    }
    true
}
