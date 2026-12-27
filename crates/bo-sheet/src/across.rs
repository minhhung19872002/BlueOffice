//! Alignments that take the empty cells after a cell with them (ECMA-376 Part 1, §18.18.40
//! `ST_HorizontalAlignment`): `centerContinuous` centres the content over the cell and the
//! empty cells of the same alignment that follow it, `fill` repeats it over them. Measured
//! black-box: the block ends at the first cell with something in it (also an empty text), with
//! another alignment, or in a merged area; row and column formats count as the cell's own.

use bo_model::sheet::{CellRange, CellRef, CellValue, Stylesheet, Worksheet, MAX_COLS};

use crate::style_area::style_at;

/// Most repeats of a filled content (a thin character over all columns of a wide sheet).
const MAX_REPEATS: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Across {
    Center,
    Fill,
}

impl Across {
    pub(crate) fn of(horizontal: Option<&str>) -> Option<Across> {
        match horizontal {
            Some("centerContinuous") => Some(Across::Center),
            Some("fill") => Some(Across::Fill),
            _ => None,
        }
    }
}

fn across_at(ws: &Worksheet, styles: &Stylesheet, at: CellRef) -> Option<Across> {
    let xf = styles.xf(style_at(ws, at.row, at.col))?;
    Across::of(xf.alignment.as_ref()?.horizontal.as_deref())
}

/// The cells the content of `at` is laid out in: `at` alone, or its block of one of the two
/// alignments. `merges` are the merged areas that can reach into the row.
pub(crate) fn block(
    ws: &Worksheet,
    styles: &Stylesheet,
    merges: &[CellRange],
    at: CellRef,
) -> CellRange {
    let merged = |c: CellRef| merges.iter().any(|m| m.contains(c));
    let mut last = at;
    if let (Some(kind), false) = (across_at(ws, styles, at), merged(at)) {
        // Nothing after the next cell with a content belongs to the block.
        let end = ws
            .cells
            .range((at.row, at.col + 1)..(at.row + 1, 0))
            .find(|(_, c)| !matches!(c.value, CellValue::Empty))
            .map_or(MAX_COLS, |((_, c), _)| *c);
        for col in at.col + 1..end {
            let next = CellRef::new(at.row, col);
            if across_at(ws, styles, next) != Some(kind) || merged(next) {
                break;
            }
            last = next;
        }
    }
    CellRange::new(at, last)
}

/// Whether the content of `at` is centred over more cells than its own: the column of such a
/// cell is not fitted to it (measured black-box; a repeated content counts as usual).
pub fn is_centred_over(
    ws: &Worksheet,
    styles: &Stylesheet,
    merges: &[CellRange],
    at: CellRef,
) -> bool {
    across_at(ws, styles, at) == Some(Across::Center)
        && block(ws, styles, merges, at).last.col > at.col
}

/// Width in which the text of `at` is wrapped: its column, all the columns it is centred over,
/// or no end for a repeated text, which stays on one line.
pub fn wrap_width(
    ws: &Worksheet,
    styles: &Stylesheet,
    merges: &[CellRange],
    at: CellRef,
    col_width: &dyn Fn(u32) -> f64,
) -> f64 {
    match across_at(ws, styles, at) {
        Some(Across::Fill) => f64::INFINITY,
        Some(Across::Center) => {
            let b = block(ws, styles, merges, at);
            (b.first.col..=b.last.col).map(col_width).sum()
        }
        None => col_width(at.col),
    }
}

/// How many times a content `width` wide is drawn in `room`: whole ones only, at least one.
/// `slack`: what the last one may lack, for the margin after it.
pub(crate) fn repeats(width: f64, room: f64, slack: f64) -> usize {
    if width <= 0.0 {
        return 1;
    }
    (((room + slack) / width).floor() as usize).clamp(1, MAX_REPEATS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::sheet::{CellXf, Workbook};

    fn workbook() -> (Workbook, u32, u32) {
        let mut wb = Workbook::new();
        let mut style = |h: &str| {
            wb.styles.cell_xfs.push(CellXf {
                alignment: Some(bo_model::sheet::CellAlignment {
                    horizontal: Some(h.into()),
                    ..Default::default()
                }),
                ..CellXf::default()
            });
            wb.styles.cell_xfs.len() as u32 - 1
        };
        let (center, fill) = (style("centerContinuous"), style("fill"));
        (wb, center, fill)
    }

    #[test]
    fn a_block_takes_the_empty_cells_of_its_alignment() {
        use bo_model::sheet::Cell;
        let (mut wb, center, fill) = workbook();
        let styles = wb.styles.clone();
        let ws = &mut wb.sheets[0];
        let text = |s: &str, style| Cell::new(CellValue::Text(s.into())).with_style(style);
        let empty = |style| Cell::new(CellValue::Empty).with_style(style);
        let end =
            |ws: &Worksheet, r, c| block(ws, &styles, &ws.merges, CellRef::new(r, c)).last.col;
        ws.set_cell(0, 1, text("a", center));
        for c in 2..=4 {
            ws.set_cell(0, c, empty(center));
        }
        assert_eq!(end(ws, 0, 1), 4);
        // Another alignment, a content (also an empty text) and a merged area end it.
        ws.set_cell(0, 4, empty(fill));
        assert_eq!(end(ws, 0, 1), 3);
        ws.set_cell(0, 3, text("", center));
        assert_eq!(end(ws, 0, 1), 2);
        ws.merges
            .push(CellRange::new(CellRef::new(0, 2), CellRef::new(1, 2)));
        assert_eq!(end(ws, 0, 1), 1);
        // Formats of rows and columns.
        ws.rows.entry(5).or_default().style = Some(center);
        ws.set_cell(5, 0, text("a", center));
        ws.set_cell(5, 9, text("b", center));
        assert_eq!(end(ws, 5, 0), 8);
        assert_eq!(end(ws, 5, 9), MAX_COLS - 1);
        // Columns are not fitted to it; it is wrapped in all of them.
        let (at, width) = (CellRef::new(5, 0), |c| {
            wrap_width(ws, &styles, &[], c, &|_| 10.0)
        });
        assert!(is_centred_over(ws, &styles, &[], at));
        assert!((width(at) - 90.0).abs() < 1e-9);
        assert!((width(CellRef::new(6, 0)) - 10.0).abs() < 1e-9);
        assert!(width(CellRef::new(0, 4)).is_infinite());
        ws.set_cell(6, 0, text("a", 0));
        assert_eq!(end(ws, 6, 0), 0);
    }

    #[test]
    fn only_whole_repeats_are_drawn() {
        assert_eq!(repeats(10.0, 45.0, 0.0), 4);
        assert_eq!(repeats(11.0, 43.0, 1.0), 4);
        assert_eq!(repeats(100.0, 45.0, 1.0), 1);
        assert_eq!(repeats(0.0, 45.0, 1.0), 1);
        assert_eq!(repeats(1e-9, 45.0, 1.0), MAX_REPEATS);
    }
}
