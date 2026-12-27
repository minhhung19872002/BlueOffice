//! Array formulas among copied cells (ECMA-376 Part 1, §18.3.1.40 `f` of type `array`): they
//! stay array formulas, and what a formula spills is not copied beside it.

use super::cmd::Clip;
use bo_model::sheet::{Cell, CellRange, CellRef, CellValue, Formula, FormulaKind, Worksheet};

/// What formula `f`, copied from `from`, is at `to`; `None`: only its value goes there.
pub(super) fn kind_at(
    f: &Formula,
    block: &CellRange,
    from: CellRef,
    to: CellRef,
    transpose: bool,
) -> Option<FormulaKind> {
    let range = match &f.kind {
        FormulaKind::Normal | FormulaKind::Shared { .. } => return Some(FormulaKind::Normal),
        FormulaKind::DataTable { .. } => return None,
        FormulaKind::Array { range } => CellRange::parse(range),
    };
    let Some(range) = range.filter(|r| r.first == from) else {
        return Some(FormulaKind::Normal);
    };
    let one = range.first == range.last;
    if transpose && !one {
        return None;
    }
    if f.dynamic {
        // It spills again from its new place.
        return Some(FormulaKind::Normal);
    }
    // As much of it as was copied.
    let rows = range.last.row.min(block.last.row) - from.row;
    let cols = range.last.col.min(block.last.col) - from.col;
    let last = CellRef::new(to.row + rows, to.col + cols);
    Some(FormulaKind::Array {
        range: CellRange::new(to, last).to_string().into(),
    })
}

/// The block without what its array formulas filled: they fill it again, and values set there
/// would be in their way.
pub(super) fn without_spilled(clip: &mut Clip) {
    let first = clip.range.first;
    let spills: Vec<CellRange> = (clip.cells.iter())
        .filter_map(|(r, c, cell)| {
            let f = cell.formula.as_ref()?;
            let FormulaKind::Array { range } = &f.kind else {
                return None;
            };
            let at = CellRef::new(first.row + r, first.col + c);
            CellRange::parse(range).filter(|x| x.first == at && x.first != x.last)
        })
        .collect();
    if spills.is_empty() {
        return;
    }
    for (r, c, cell) in &mut clip.cells {
        let at = CellRef::new(first.row + *r, first.col + *c);
        if cell.formula.is_none() && spills.iter().any(|s| s.contains(at)) {
            cell.value = CellValue::Empty;
        }
    }
}

/// Whether writing over `range` of `ws` changes a part of an array formula only.
pub(super) fn cuts_array(
    arrays: &[((u32, u32), CellRange)],
    ws: &Worksheet,
    range: &CellRange,
) -> bool {
    let live = |at: &(u32, u32)| (ws.cells.get(at)).is_some_and(|c: &Cell| c.formula.is_some());
    arrays.iter().any(|(at, r)| {
        r.first != r.last
            && bo_sheet::merged::overlaps(r, range)
            && !bo_sheet::merged::within(r, range)
            && live(at)
    })
}
