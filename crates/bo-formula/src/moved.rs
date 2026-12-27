//! Which results stand after rows or columns were inserted or deleted.
//!
//! A formula reads the same cells as before when each of its references is beside the change or
//! moved as a whole. Its result stands then, unless it tells where cells are ([`tells_places`])
//! or one of the cells it reads is calculated again (the dependency graph sees to that).

use crate::ast::{BinaryOp, Expr, UnaryOp};
use crate::reference::{MAX_COLS, MAX_ROWS};
use crate::value::Area;
use crate::workbook::CellId;

/// Whole rows or columns inserted into or deleted from a sheet; the formulas are those after it.
#[derive(Clone, Copy, Debug)]
pub struct LinesMoved {
    /// The sheet.
    pub sheet: usize,
    /// Columns, not rows.
    pub columns: bool,
    /// The first row or column inserted or deleted.
    pub at: u32,
    /// How many.
    pub count: u32,
    /// Inserted, not deleted.
    pub insert: bool,
}

/// Where an area is.
#[derive(PartialEq, Eq)]
enum Side {
    /// It holds new cells, may have lost some, or ends at the edge of the sheet.
    Changed,
    Moved,
    Stayed,
}

impl LinesMoved {
    fn side(&self, a: &Area) -> Side {
        let (first, last, max) = if self.columns {
            (a.c1, a.c2, MAX_COLS)
        } else {
            (a.r1, a.r2, MAX_ROWS)
        };
        // The new lines; or the lines the deleted ones were between, where a range that lost
        // lines ends or begins.
        let (from, to) = if self.insert {
            (self.at, self.at.saturating_add(self.count - 1))
        } else {
            (self.at.saturating_sub(1), self.at)
        };
        if a.sheet != self.sheet || last < from {
            Side::Stayed
        } else if first > to && last < max.saturating_sub(self.count) {
            Side::Moved
        } else {
            Side::Changed
        }
    }

    /// Whether the formula `expr` of cell `id`, which reads `areas`, has the result it had
    /// before, as long as the cells it reads have theirs. `area` gives the cells of a reference.
    pub(crate) fn keeps(
        &self,
        id: CellId,
        expr: &Expr,
        areas: &[Area],
        area: &dyn Fn(&Expr) -> Option<Area>,
    ) -> bool {
        if self.count == 0 {
            return true;
        }
        let own = self.side(&Area::cell(id.sheet, id.row, id.col));
        let same = |a: &Area| {
            let side = self.side(a);
            // A range used where one value is wanted gives the cell beside the formula.
            side != Side::Changed && (a.is_single() || side == own)
        };
        if own == Side::Changed || !areas.iter().all(same) {
            return false;
        }
        let mut keeps = true;
        expr.walk(&mut |e| keeps &= !tells_places(e, area));
        keeps
    }
}

/// Whether the result of `e` can depend on where cells are, or on more cells than its references
/// name.
fn tells_places(e: &Expr, area: &dyn Fn(&Expr) -> Option<Area>) -> bool {
    match e {
        // Names can hold anything of this, lambdas too.
        Expr::Name { .. } | Expr::Structured(_) | Expr::Invoke { .. } | Expr::Error(_) => true,
        Expr::Unary(op, _) => matches!(op, UnaryOp::ImplicitIntersection | UnaryOp::SpillRange),
        // Ranges between calculated corners.
        Expr::Binary(op, ..) => matches!(
            op,
            BinaryOp::Range
                | BinaryOp::RangeTrimLeading
                | BinaryOp::RangeTrimTrailing
                | BinaryOp::RangeTrimBoth
                | BinaryOp::Intersect
        ),
        Expr::Call { name, args } => match name.as_str() {
            "ROW" | "COLUMN" | "CELL" | "INFO" | "FORMULATEXT" | "ISFORMULA" | "GETPIVOTDATA"
            | "WEBSERVICE" | "IMAGE" | "RTD" | "INDIRECT" | "OFFSET" | "PHONETIC" => true,
            // The cells added up are as many as those compared, from the first one named.
            "SUMIF" | "AVERAGEIF" => args.get(2).is_some_and(|sum| {
                let size = |e: &Expr| area(e).map(|a| (a.rows(), a.cols()));
                size(sum).is_none() || size(sum) != args.first().and_then(size)
            }),
            _ => name.starts_with("CUBE") || crate::functions::lookup(name).is_none(),
        },
        _ => false,
    }
}
