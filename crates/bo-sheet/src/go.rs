//! What a text typed in the name box or in Go To stands for: cells (`B7`, `A:A`, `3:7`), several
//! ranges (`A1,C1:D4`), cells two ranges share (`A1:C5 B2:D9`), cells of another sheet
//! (`'Other sheet'!B5`), a defined name (ECMA-376 Part 1, §18.2.5), a table or a part of one
//! (§18.5.1.2), or a function giving a reference (`OFFSET(…)`).

use crate::cells::ModelCells;
use bo_formula::{parse, parse_with, Expr, ParseOptions, RefStyle};
use bo_model::sheet::{CellRange, CellRef, SheetState, Workbook};

/// What a typed text stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Ranges of one sheet, the first one holds the active cell.
    Cells(usize, Vec<CellRange>),
    /// Cells of a sheet that is hidden.
    Hidden,
    /// A name that does not stand for cells (a number, a lost reference).
    NotCells,
    /// Nothing the workbook has.
    Unknown,
}

/// Lists are separated by `,` or, as where the comma is the decimal sign, by `;`.
fn separators(text: &str) -> String {
    let (mut quoted, mut string, mut depth) = (false, false, 0_u32);
    text.chars()
        .map(|c| {
            match c {
                '\'' if !string => quoted = !quoted,
                '"' if !quoted => string = !string,
                '[' | '{' if !quoted && !string => depth += 1,
                ']' | '}' if !quoted && !string => depth = depth.saturating_sub(1),
                ';' if !quoted && !string && depth == 0 => return ',',
                _ => {}
            }
            c
        })
        .collect()
}

/// The ranges of `expr`, all of one sheet. A range without a sheet behind one with a sheet
/// (`Sheet2!A1,C3`) is on that sheet too.
fn one_sheet(
    m: &ModelCells<'_>,
    sheet: usize,
    expr: &Expr,
    at: CellRef,
) -> Option<(usize, Vec<CellRange>)> {
    let on = |s: usize| {
        let areas = m.areas_of(s, expr, at.row, at.col)?;
        let first = areas.first()?.0;
        Some((
            first,
            areas.iter().all(|a| a.0 == first),
            areas.into_iter().map(|a| a.1).collect::<Vec<_>>(),
        ))
    };
    let (first, same, ranges) = on(sheet)?;
    if same {
        return Some((first, ranges));
    }
    let (to, same, ranges) = on(first)?;
    same.then_some((to, ranges))
}

/// What `text` typed on `sheet` with the active cell `at` stands for.
pub fn target(wb: &Workbook, sheet: usize, text: &str, at: CellRef, now: Option<f64>) -> Target {
    let text = separators(text.trim());
    let m = ModelCells::new(wb, now);
    let r1c1 = ParseOptions {
        style: RefStyle::R1C1,
        origin_row: at.row,
        origin_col: at.col,
    };
    // Names of the application, as the print area.
    let builtin = format!("_xlnm.{text}");
    let a1 = parse(&text).ok();
    let found = a1
        .as_ref()
        .and_then(|e| one_sheet(&m, sheet, e, at))
        .or_else(|| one_sheet(&m, sheet, &parse_with(&text, &r1c1).ok()?, at))
        .or_else(|| {
            wb.defined_names
                .iter()
                .find(|d| {
                    d.local_sheet == u32::try_from(sheet).ok()
                        && bo_formula::same_name(&d.name, &builtin)
                })
                .and_then(|d| one_sheet(&m, sheet, &parse(&d.formula).ok()?, at))
        })
        // A sheet name with spaces but without its quotes.
        .or_else(|| {
            let (s, r) = crate::cells::resolve_ref(wb, sheet, &text)?;
            Some((s, vec![r]))
        });
    match found {
        Some((s, _))
            if wb
                .sheets
                .get(s)
                .is_none_or(|w| w.state != SheetState::Visible) =>
        {
            Target::Hidden
        }
        Some((s, ranges)) => Target::Cells(s, ranges),
        None => {
            let named = matches!(&a1, Some(Expr::Name { .. }))
                && wb.defined_names.iter().any(|d| {
                    d.local_sheet
                        .is_none_or(|l| usize::try_from(l) == Ok(sheet))
                        && bo_formula::same_name(&d.name, &text)
                });
            if named {
                Target::NotCells
            } else {
                Target::Unknown
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::sheet::{DefinedName, Worksheet};

    fn book() -> Workbook {
        let mut wb = Workbook::default();
        for name in ["Data", "Other sheet", "Secret"] {
            wb.sheets.push(Worksheet {
                name: name.into(),
                ..Worksheet::default()
            });
        }
        wb.sheets[2].state = SheetState::Hidden;
        for (name, formula) in [
            ("Sales", "Data!$B$2:$B$9"),
            ("Both", "Data!$A$1,Data!$C$1:$D$4"),
            ("Moving", "OFFSET(Data!$A$1,2,1,3,1)"),
            ("Rate", "0.1"),
            ("Old", "Secret!$A$1"),
        ] {
            wb.defined_names.push(DefinedName {
                name: name.into(),
                formula: formula.into(),
                local_sheet: None,
                hidden: false,
                attrs: Vec::new(),
            });
        }
        wb
    }

    fn go(text: &str) -> String {
        match target(&book(), 0, text, CellRef::new(4, 1), None) {
            Target::Cells(s, r) => format!("{s} {}", bo_model::sheet::sqref_to_string(&r)),
            t => format!("{t:?}"),
        }
    }

    #[test]
    fn every_way_to_name_cells() {
        for (text, cells) in [
            ("b7", "0 B7"),
            ("$B$7:d9", "0 B7:D9"),
            ("A:A", "0 A1:A1048576"),
            ("c:e", "0 C1:E1048576"),
            ("3:7", "0 A3:XFD7"),
            ("A1,C1:D4", "0 A1 C1:D4"),
            ("A1;C1:D4", "0 A1 C1:D4"),
            ("A:A,3:7", "0 A1:A1048576 A3:XFD7"),
            ("A1:C5 B2:D9", "0 B2:C5"),
            ("'Other sheet'!B5", "1 B5"),
            ("'other sheet'!A:A", "1 A1:A1048576"),
            ("Other sheet!B5", "1 B5"),
            ("'Other sheet'!A1,C3", "1 A1 C3"),
            ("sales", "0 B2:B9"),
            ("=Sales", "0 B2:B9"),
            ("Both", "0 A1 C1:D4"),
            ("Moving", "0 B3:B5"),
            ("R7C2", "0 B7"),
            ("R[1]C[-1]", "0 A6"),
            ("R", "0 A5:XFD5"),
            ("C", "0 B1:B1048576"),
        ] {
            assert_eq!(go(text), cells, "{text}");
        }
    }

    #[test]
    fn what_is_not_cells_says_why() {
        for (text, why) in [
            ("Rate", "NotCells"),
            ("Old", "Hidden"),
            ("Secret!A1", "Hidden"),
            ("Nowhere", "Unknown"),
            ("Missing!A1", "Unknown"),
            ("'Other sheet'!A1,Data!B2", "Unknown"),
            ("A1:B2 D9", "Unknown"),
            ("12", "Unknown"),
            ("two words", "Unknown"),
            ("", "Unknown"),
        ] {
            assert_eq!(go(text), why, "{text}");
        }
    }
}
