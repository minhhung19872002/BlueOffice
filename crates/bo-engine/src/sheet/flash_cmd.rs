//! Flash Fill over the cells of a sheet (SHEET-FLASH-001): which cells are examples, which
//! are filled, and in which direction. The patterns come from [`bo_sheet::flashfill`].

use super::cmd::{current_region, non_empty, region_within};
use bo_model::sheet::{CellRange, CellRef, Workbook, Worksheet, MAX_COLS, MAX_ROWS};
use bo_sheet::flashfill::{Budget, Lines, Program};
use bo_sheet::numfmt::Locale;

/// Sources read for one line, the nearest ones: a table filled along a row has every other
/// row as a source.
const MAX_SOURCES: u32 = 100;
/// What a suggestion looks at while something is typed: rows above and below the cell, and
/// columns on both sides. It is asked for after every pause in the typing, so it must cost the
/// same in a sheet of a million cells.
const ROWS_ABOVE: u32 = 100;
const ROWS_BELOW: u32 = 200;
const COLS_BESIDE: u32 = 32;
/// Steps a suggestion may take (some 50 ms at most).
const SUGGESTION_STEPS: u64 = 150_000;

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
/// — the suggestion shown while typing; the cells to fill exclude it. There is one only for
/// text typed in an empty cell with an empty cell after it, from the cells near it.
pub(super) fn fills(
    wb: &Workbook,
    ws: &Worksheet,
    (row, col): (u32, u32),
    locale: &Locale,
    typing: Option<&str>,
    across: Option<bool>,
) -> Option<Fills> {
    let at = CellRef::new(row.min(MAX_ROWS - 1), col.min(MAX_COLS - 1));
    let own = CellRange::new(at, at);
    let region = match typing {
        None => current_region(ws, own),
        Some(t) if super::parse_number(t, locale).is_some() => return None,
        Some(_) if ws.cell(at.row, at.col).is_some_and(non_empty) => return None,
        Some(_) => region_within(
            ws,
            own,
            CellRange::new(
                CellRef::new(
                    at.row.saturating_sub(ROWS_ABOVE),
                    at.col.saturating_sub(COLS_BESIDE),
                ),
                CellRef::new(
                    (at.row + ROWS_BELOW).min(MAX_ROWS - 1),
                    (at.col + COLS_BESIDE).min(MAX_COLS - 1),
                ),
            ),
        ),
    };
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
    let sources = nearest(other, line);
    if sources.is_empty() {
        return None;
    }
    // A suggestion fills an empty stretch: not a single gap in a full line.
    let after = if across {
        ws.cell(line, own + 1)
    } else {
        ws.cell(own + 1, line)
    };
    if typing.is_some() && after.is_some_and(non_empty) {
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
    let mut examples: Vec<u32> = Vec::new();
    let mut targets: Vec<u32> = Vec::new();
    for i in along.0..=along.1 {
        if typing.is_some() && i == own {
            targets.push(i);
        } else if !text(i, line).is_empty() {
            examples.push(i);
        } else if !examples.is_empty() && sources.iter().any(|&x| !text(i, x).is_empty()) {
            targets.push(i);
        }
    }
    let typed = typing.map(str::to_lowercase);
    // A suggestion is for the other cells: nothing to learn when they are all filled.
    if typed.is_some() && targets == [own] {
        return None;
    }
    let lines = Lines {
        sources: sources.len(),
        source: &|i, k| text(i, sources[k]),
        output: &|i| text(i, line),
        budget: Budget::new(typing.map_or(u64::MAX, |_| SUGGESTION_STEPS)),
    };
    // The typed text must begin what the pattern gives for its cell.
    let begins = |typed: &str, v: Option<&String>| {
        !typed.is_empty() && v.is_some_and(|v| v.to_lowercase().starts_with(typed))
    };
    let possible = |programs: &Option<Vec<Program>>| {
        let own = programs.as_ref().and_then(|p| lines.result(p, own));
        (typed.as_ref()).is_none_or(|t| begins(t, own.flatten().as_ref()))
    };
    let all = lines.learn(&examples);
    // The first one may be a header ("Họ tên" | "Tên") rather than an example.
    let header = examples.len() >= 2 && examples[0] == along.0;
    let without_header = || {
        header
            .then(|| lines.learn(&examples[1..]))
            .flatten()
            .filter(|p| possible(&Some(p.clone())))
    };
    let mut result = None;
    if possible(&all) {
        result = all.and_then(|p| lines.fill(&p, &targets));
        if result.is_none() {
            result = without_header().and_then(|p| lines.fill(&p, &targets));
        }
    } else if let Some(p) = without_header() {
        // Not what the first pattern gives, unless that one fails on another line.
        if all.and_then(|p| lines.fill(&p, &targets)).is_none() {
            result = lines.fill(&p, &targets);
        }
    }
    let fills = (targets.iter().zip(result?)).filter_map(|(&i, v)| v.map(|t| (i, t)));
    Some(match typed {
        Some(_) => fills.filter(|(i, _)| *i != own).collect(),
        None => fills.collect(),
    })
}

/// The lines of `first..=last` other than `line`, the [`MAX_SOURCES`] nearest to it.
fn nearest((first, last): (u32, u32), line: u32) -> Vec<u32> {
    let near = line.saturating_sub(MAX_SOURCES)..=line.saturating_add(MAX_SOURCES);
    let mut v: Vec<u32> = near
        .filter(|x| (first..=last).contains(x) && *x != line)
        .collect();
    v.sort_by_key(|x| x.abs_diff(line));
    v.truncate(MAX_SOURCES as usize);
    v.sort_unstable();
    v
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
