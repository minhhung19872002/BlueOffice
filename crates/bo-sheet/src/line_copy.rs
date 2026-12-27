//! Whole columns and rows on the clipboard (ECMA-376 Part 1, §18.3.1.13 `col`, §18.3.1.73
//! `row`): their widths, heights, formats and whether they are hidden go with the cells, the
//! empty cells do not have to be copied one by one.

use bo_model::sheet::{CellRange, ColInfo, RowInfo, Worksheet};

use crate::rowcol::update_cols;
use crate::style_area::{col_style, row_style};

pub use crate::style_area::whole;

/// Records of the copied columns and rows, by offset from the first one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lines {
    /// Whole columns were copied: runs of them with a record of their own.
    pub cols: Option<Vec<ColInfo>>,
    /// Whole rows were copied: those with a record of their own.
    pub rows: Option<Vec<(u32, RowInfo)>>,
}

impl Lines {
    /// The records of the whole columns and rows of `range`, `None` for a block of cells.
    #[must_use]
    pub fn of(ws: &Worksheet, range: &CellRange) -> Option<Lines> {
        let (cols, rows) = whole(range);
        (cols || rows).then(|| Lines {
            cols: cols.then(|| {
                let (a, b) = (range.first.col, range.last.col);
                ws.cols
                    .iter()
                    .filter(|c| c.min <= b && c.max >= a)
                    .map(|c| ColInfo {
                        min: c.min.max(a) - a,
                        max: c.max.min(b) - a,
                        ..c.clone()
                    })
                    .collect()
            }),
            rows: rows.then(|| {
                ws.rows
                    .range(range.first.row..=range.last.row)
                    .map(|(r, i)| (r - range.first.row, i.clone()))
                    .collect()
            }),
        })
    }

    /// Format of an empty cell of the copied block (offsets).
    #[must_use]
    pub fn style(&self, row: u32, col: u32) -> u32 {
        let of_row = self.rows.as_ref().and_then(|rows| {
            let i = rows.binary_search_by_key(&row, |r| r.0).ok()?;
            rows[i].1.style
        });
        of_row
            .or_else(|| {
                let cols = self.cols.as_ref()?;
                cols.iter().find(|c| c.min <= col && col <= c.max)?.style
            })
            .unwrap_or(0)
    }

    /// Gives the columns and rows of `target` the records of the copied ones, repeated;
    /// `formats` only their formats. Outline levels stay as they are.
    pub fn paste(&self, ws: &mut Worksheet, target: &CellRange, size: (u32, u32), formats: bool) {
        let (h, w) = (size.0.max(1), size.1.max(1));
        if let Some(cols) = &self.cols {
            let mut set = |a: u32, b: u32, from: &ColInfo| {
                update_cols(ws, a, b, |c| {
                    c.style = from.style;
                    if !formats {
                        c.width = from.width;
                        c.custom_width = from.custom_width;
                        c.best_fit = from.best_fit;
                        c.hidden = from.hidden;
                    }
                });
            };
            let (first, last) = (target.first.col, target.last.col);
            set(first, last, &ColInfo::default());
            for c in cols {
                if c.max - c.min + 1 == w {
                    set(first, last, c);
                    continue;
                }
                for at in (first..=last).step_by(w as usize) {
                    set(at + c.min, (at + c.max).min(last), c);
                }
            }
        }
        if let Some(rows) = &self.rows {
            // A format of the row wins over those of the columns, "none" too, unless the
            // columns came along.
            let styled =
                self.cols.is_none() && ws.cols.iter().any(|c| c.style.is_some_and(|s| s != 0));
            let plain = RowInfo {
                style: styled.then_some(0),
                ..RowInfo::default()
            };
            for top in (target.first.row..=target.last.row).step_by(h as usize) {
                let mut next = rows.iter().peekable();
                for d in 0..h.min(target.last.row - top + 1) {
                    let from = next.next_if(|r| r.0 == d).map(|r| &r.1);
                    if from.is_none() && !styled && !ws.rows.contains_key(&(top + d)) {
                        continue;
                    }
                    let from = from.unwrap_or(&plain);
                    let to = ws.rows.entry(top + d).or_default();
                    to.style = from.style.or(plain.style);
                    if !formats {
                        to.height = from.height;
                        to.custom_height = from.custom_height;
                        to.hidden = from.hidden;
                        to.thick_top = from.thick_top;
                        to.thick_bot = from.thick_bot;
                    }
                }
            }
        }
    }

    /// The columns and rows of `range` were cut: they are as new ones.
    pub fn reset(&self, ws: &mut Worksheet, range: &CellRange) {
        let none = Lines {
            cols: self.cols.as_ref().map(|_| Vec::new()),
            rows: None,
        };
        none.paste(ws, range, (range.rows(), range.cols()), false);
        if self.rows.is_some() {
            let gone: Vec<u32> = ws
                .rows
                .range(range.first.row..=range.last.row)
                .map(|(r, _)| *r)
                .collect();
            for r in gone {
                ws.rows.remove(&r);
            }
        }
    }
}

/// Gives column `col` the width of the column with record `from`, exactly as it is stored.
pub fn set_width(ws: &mut Worksheet, col: u32, from: &ColInfo) {
    update_cols(ws, col, col, |c| {
        c.width = from.width;
        c.custom_width = from.custom_width || from.width.is_some();
        c.best_fit = from.best_fit;
        c.hidden = from.hidden;
    });
}

/// Format of an empty cell without a record of its own.
#[must_use]
pub fn line_style(ws: &Worksheet, row: u32, col: u32) -> u32 {
    row_style(ws, row).unwrap_or_else(|| col_style(ws, col))
}

/// Cells of `range` without a record of their own that look other than plain ones: in rows
/// (`rows`) or columns (`cols`) with a format, with that format. `None`: more than `max`.
#[must_use]
pub fn styled_blanks(
    ws: &Worksheet,
    range: &CellRange,
    cols: bool,
    rows: bool,
    max: usize,
) -> Option<Vec<(u32, u32, u32)>> {
    let mut out = Vec::new();
    let (r0, c0) = (range.first.row, range.first.col);
    let (r1, c1) = (range.last.row, range.last.col);
    let mut add = |r: u32, c: u32, s: u32| {
        if ws.cell(r, c).is_none() {
            out.push((r, c, s));
        }
        out.len() <= max
    };
    if rows {
        for (&r, i) in ws.rows.range(r0..=r1) {
            let Some(s) = i.style else { continue };
            for c in c0..=c1 {
                if !add(r, c, s) {
                    return None;
                }
            }
        }
    }
    if cols {
        for i in &ws.cols {
            let Some(s) = i.style.filter(|s| *s != 0) else {
                continue;
            };
            for c in i.min.max(c0)..=i.max.min(c1) {
                for r in r0..=r1 {
                    if row_style(ws, r).is_none() && !add(r, c, s) {
                        return None;
                    }
                }
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::sheet::{CellRef, MAX_ROWS};

    fn col(min: u32, max: u32, width: f64, style: u32) -> ColInfo {
        ColInfo {
            min,
            max,
            width: Some(width),
            custom_width: true,
            style: Some(style),
            ..ColInfo::default()
        }
    }

    #[test]
    fn columns_are_repeated_with_their_records() {
        let mut ws = Worksheet::new("S");
        ws.cols = vec![col(1, 1, 20.0, 3), col(5, 9, 30.0, 4)];
        let from = CellRange::new(CellRef::new(0, 0), CellRef::new(MAX_ROWS - 1, 1));
        let lines = Lines::of(&ws, &from).unwrap();
        assert_eq!((lines.style(7, 0), lines.style(7, 1)), (0, 3));
        let to = CellRange::new(CellRef::new(0, 4), CellRef::new(MAX_ROWS - 1, 7));
        lines.paste(&mut ws, &to, (MAX_ROWS, 2), false);
        let seen: Vec<(u32, u32, Option<f64>)> =
            ws.cols.iter().map(|c| (c.min, c.max, c.width)).collect();
        assert_eq!(
            seen,
            [
                (1, 1, Some(20.0)),
                (5, 5, Some(20.0)),
                (7, 7, Some(20.0)),
                (8, 9, Some(30.0))
            ]
        );
        lines.reset(&mut ws, &from);
        assert_eq!(ws.cols[0].min, 5);
    }

    #[test]
    fn rows_win_over_formatted_columns() {
        let mut ws = Worksheet::new("S");
        ws.cols = vec![col(1, 1, 20.0, 3)];
        ws.rows.insert(
            2,
            RowInfo {
                height: Some(40.0),
                style: Some(5),
                ..RowInfo::default()
            },
        );
        let rows = |a: u32, b: u32| CellRange::parse(&format!("A{a}:XFD{b}")).unwrap();
        let lines = Lines::of(&ws, &rows(2, 3)).unwrap();
        lines.paste(&mut ws, &rows(11, 14), (2, 16_384), false);
        assert_eq!(ws.rows[&11].height, Some(40.0));
        assert_eq!(ws.rows[&13].style, Some(5));
        assert_eq!(ws.rows[&10].style, Some(0));
        let range = CellRange::parse("A1:C4").unwrap();
        let seen = styled_blanks(&ws, &range, true, true, 100).unwrap();
        // Three cells of row 3, and column B but for that row.
        assert_eq!(seen.len(), 6);
        assert!(styled_blanks(&ws, &range, true, true, 5).is_none());
    }
}
