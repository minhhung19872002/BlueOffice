//! What editing commands do with merged cells (ECMA-376 Part 1, §18.3.1.55 `mergeCell`).
//!
//! Only the top-left cell of a merged range shows. The others are *covered*: a value
//! written there would be saved and counted by formulas but seen nowhere, so commands
//! either skip those cells, write to the top-left one, or refuse. Files may hold values
//! in covered cells; they are kept and show again once the range is split.

use bo_model::sheet::{Cell, CellRange, CellRef, CellValue, Worksheet};

/// Do two ranges share a cell?
pub fn overlaps(a: &CellRange, b: &CellRange) -> bool {
    a.first.row <= b.last.row
        && b.first.row <= a.last.row
        && a.first.col <= b.last.col
        && b.first.col <= a.last.col
}

/// Is `inner` completely inside `outer`?
pub fn within(inner: &CellRange, outer: &CellRange) -> bool {
    outer.contains(inner.first) && outer.contains(inner.last)
}

/// Merged ranges sharing a cell with `range`.
pub fn touching(ws: &Worksheet, range: &CellRange) -> Vec<CellRange> {
    ws.merges
        .iter()
        .filter(|m| overlaps(m, range))
        .copied()
        .collect()
}

/// The top-left cell of the merged range that covers `(row, col)`; `None` for a cell
/// that shows (one outside every merge, or itself the top-left one).
pub fn covering(merges: &[CellRange], row: u32, col: u32) -> Option<CellRef> {
    let at = CellRef::new(row, col);
    merges
        .iter()
        .find(|m| m.first != at && m.contains(at))
        .map(|m| m.first)
}

/// `range` moved by whole rows / columns; `None` when it leaves the sheet's start.
pub fn shifted(range: &CellRange, rows: i64, cols: i64) -> Option<CellRange> {
    let at = |c: CellRef| {
        Some(CellRef::new(
            u32::try_from(i64::from(c.row) + rows).ok()?,
            u32::try_from(i64::from(c.col) + cols).ok()?,
        ))
    };
    Some(CellRange::new(at(range.first)?, at(range.last)?))
}

/// Empties the covered cells of `merge`; their formatting stays.
pub fn clear_covered(ws: &mut Worksheet, merge: &CellRange) {
    let keys: Vec<(u32, u32)> = ws
        .cells
        .range((merge.first.row, 0)..=(merge.last.row, u32::MAX))
        .map(|(&k, _)| k)
        .filter(|&(r, c)| {
            let at = CellRef::new(r, c);
            merge.contains(at) && at != merge.first
        })
        .collect();
    for k in keys {
        if let Some(cell) = ws.cells.get_mut(&k) {
            cell.value = CellValue::Empty;
            cell.formula = None;
            if cell.style == 0 {
                ws.cells.remove(&k);
            }
        }
    }
}

/// Has the cell content (a value or a formula)?
pub fn filled(cell: &Cell) -> bool {
    cell.formula.is_some() || cell.value != CellValue::Empty
}

/// Filled cells of `range`, row by row.
pub fn filled_cells(ws: &Worksheet, range: &CellRange) -> Vec<CellRef> {
    ws.cells
        .range((range.first.row, 0)..=(range.last.row, u32::MAX))
        .filter(|(&(r, c), cell)| range.contains(CellRef::new(r, c)) && filled(cell))
        .map(|(&(r, c), _)| CellRef::new(r, c))
        .collect()
}

/// Can the rows (`by_columns`: the columns) of `range` be put in another order without
/// a merged range being torn apart or hiding a moved value? True without merges, and
/// when every line holds the same merges, each one line thick.
pub fn sortable(ws: &Worksheet, range: &CellRange, by_columns: bool) -> bool {
    let merges = touching(ws, range);
    if merges.is_empty() {
        return true;
    }
    if merges.iter().any(|m| !within(m, range)) {
        return false;
    }
    let line = |m: &CellRange| {
        if by_columns {
            (m.first.col, m.last.col, m.first.row, m.last.row)
        } else {
            (m.first.row, m.last.row, m.first.col, m.last.col)
        }
    };
    let lines = if by_columns {
        range.cols()
    } else {
        range.rows()
    };
    let mut spans: std::collections::BTreeMap<(u32, u32), u32> = std::collections::BTreeMap::new();
    for m in &merges {
        let (l0, l1, a, b) = line(m);
        if l0 != l1 {
            return false;
        }
        *spans.entry((a, b)).or_default() += 1;
    }
    spans.values().all(|&n| n == lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(s: &str) -> CellRange {
        CellRange::parse(s).unwrap()
    }

    #[test]
    fn covered_cells_know_their_top_left_one() {
        let m = [r("A17:C18")];
        assert_eq!(covering(&m, 16, 1), Some(CellRef::new(16, 0)));
        assert_eq!(covering(&m, 17, 0), Some(CellRef::new(16, 0)));
        assert_eq!(covering(&m, 16, 0), None);
        assert_eq!(covering(&m, 16, 3), None);
    }

    #[test]
    fn only_lines_with_the_same_merges_can_be_sorted() {
        let mut ws = Worksheet::default();
        assert!(sortable(&ws, &r("A1:C3"), false));
        ws.merges = vec![r("A1:B1"), r("A2:B2"), r("A3:B3")];
        assert!(sortable(&ws, &r("A1:C3"), false));
        assert!(
            !sortable(&ws, &r("A1:C4"), false),
            "a row without the merge"
        );
        assert!(!sortable(&ws, &r("B1:C3"), false), "cut by the range");
        assert!(!sortable(&ws, &r("A1:C3"), true));
        ws.merges = vec![r("A1:A2")];
        assert!(!sortable(&ws, &r("A1:C2"), false));
    }
}
