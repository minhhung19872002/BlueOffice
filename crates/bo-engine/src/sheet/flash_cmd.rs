//! Flash Fill over the cells of a sheet (SHEET-FLASH-001): which cells are examples, which
//! are filled, and in which direction. The patterns come from [`bo_sheet::flashfill`].

use super::cmd::{current_region, non_empty};
use bo_model::sheet::{CellRange, CellRef, Workbook, Worksheet, MAX_COLS, MAX_ROWS};
use bo_sheet::flashfill::{flash_fill, Example};
use bo_sheet::numfmt::Locale;

/// Cells to fill along one line: a column, or a row when `across`.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Fills {
    pub across: bool,
    /// Row (column when `across`) and text.
    pub cells: Vec<(u32, String)>,
}

/// Flash Fill over the block of data around `row`, `col`: the cells of its column, or of its
/// row, to fill; `None` when no pattern fits the examples.
///
/// Without `across` the direction is chosen: the one that fills more cells, the column when
/// both fill as many. The row counts only when it has more cells left to fill than the
/// column: a table filled downwards never gets values made from the rows above.
///
/// With `typing` (text being typed in the cell), the cell is not an example yet: the pattern
/// is learned from the others and kept only when its result there starts with the typed text
/// — the suggestion shown while typing; the cells to fill exclude it.
pub(super) fn fills(
    wb: &Workbook,
    ws: &Worksheet,
    (row, col): (u32, u32),
    locale: &Locale,
    typing: Option<&str>,
    across: Option<bool>,
) -> Option<Fills> {
    let at = CellRef::new(row.min(MAX_ROWS - 1), col.min(MAX_COLS - 1));
    let region = current_region(ws, CellRange::new(at, at));
    let line = |across| {
        let cells = line_fills(wb, ws, region, at, across, locale, typing)?;
        Some(Fills {
            across,
            cells: before_merges(ws, at, across, cells),
        })
    };
    if let Some(across) = across {
        return line(across);
    }
    let blank = |r: u32, c: u32| {
        (typing.is_some() && (r, c) == (at.row, at.col)) || !ws.cell(r, c).is_some_and(non_empty)
    };
    let in_column = (region.first.row..=region.last.row)
        .filter(|&r| blank(r, at.col))
        .count();
    let in_row = (region.first.col..=region.last.col)
        .filter(|&c| blank(at.row, c))
        .count();
    let down = line(false);
    if in_row <= in_column {
        return down;
    }
    match (down, line(true)) {
        (Some(d), Some(a)) if a.cells.len() <= d.cells.len() => Some(d),
        (d, a) => a.or(d),
    }
}

fn line_fills(
    wb: &Workbook,
    ws: &Worksheet,
    region: CellRange,
    at: CellRef,
    across: bool,
    locale: &Locale,
    typing: Option<&str>,
) -> Option<Vec<(u32, String)>> {
    let (rows, cols) = (
        (region.first.row, region.last.row),
        (region.first.col, region.last.col),
    );
    // Examples are taken along `along`; each has its sources on the other lines.
    let (along, other, own, line) = if across {
        (cols, rows, at.col, at.row)
    } else {
        (rows, cols, at.row, at.col)
    };
    let sources: Vec<u32> = (other.0..=other.1).filter(|&x| x != line).collect();
    if sources.is_empty() {
        return None;
    }
    // What the user sees in a cell (numbers and dates as formatted).
    let text = |i: u32, x: u32| {
        let (r, c) = if across { (x, i) } else { (i, x) };
        ws.cell(r, c)
            .filter(|cell| non_empty(cell))
            .map(|cell| bo_sheet::render::format_cell(wb, cell, locale).text)
            .unwrap_or_default()
    };
    let mut examples: Vec<(u32, Example)> = Vec::new();
    let mut targets: Vec<(u32, Vec<String>)> = Vec::new();
    for i in along.0..=along.1 {
        let inputs: Vec<String> = sources.iter().map(|&x| text(i, x)).collect();
        if typing.is_some() && i == own {
            targets.push((i, inputs));
            continue;
        }
        let output = text(i, line);
        if !output.is_empty() {
            examples.push((i, Example { inputs, output }));
        } else if !examples.is_empty() && inputs.iter().any(|s| !s.is_empty()) {
            targets.push((i, inputs));
        }
    }
    let rows: Vec<Vec<String>> = targets.iter().map(|(_, i)| i.clone()).collect();
    let learn = |ex: &[(u32, Example)]| {
        let ex: Vec<Example> = ex.iter().map(|(_, e)| e.clone()).collect();
        flash_fill(&ex, &rows)
    };
    let mut result = learn(&examples);
    // The first one may be a header ("Họ tên" | "Tên") rather than an example.
    if result.is_none() && examples.len() >= 2 && examples[0].0 == along.0 {
        result = learn(&examples[1..]);
    }
    let fills: Vec<(u32, String)> = targets
        .iter()
        .zip(result?)
        .filter_map(|((i, _), v)| v.map(|t| (*i, t)))
        .collect();
    let Some(typed) = typing else {
        return Some(fills);
    };
    // The typed text must begin what the pattern gives for its cell.
    let typed = typed.to_lowercase();
    let result = fills.iter().find(|(i, _)| *i == own)?;
    if typed.is_empty() || !result.1.to_lowercase().starts_with(&typed) {
        return None;
    }
    Some(fills.into_iter().filter(|(i, _)| *i != own).collect())
}

/// Flash Fill stops at the first merged range of the line on either side of `at`.
fn before_merges(
    ws: &Worksheet,
    at: CellRef,
    across: bool,
    fills: Vec<(u32, String)>,
) -> Vec<(u32, String)> {
    let (own, line) = if across {
        (at.col, at.row)
    } else {
        (at.row, at.col)
    };
    let (mut start, mut end) = (0, u32::MAX);
    for m in &ws.merges {
        let (rows, cols) = ((m.first.row, m.last.row), (m.first.col, m.last.col));
        let (along, other) = if across { (cols, rows) } else { (rows, cols) };
        if !(other.0..=other.1).contains(&line) {
            continue;
        }
        if along.0 > own {
            end = end.min(along.0);
        } else if along.1 < own {
            start = start.max(along.1 + 1);
        }
    }
    fills
        .into_iter()
        .filter(|(i, _)| (start..end).contains(i))
        .collect()
}
