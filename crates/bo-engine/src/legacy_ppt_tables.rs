//! Tables of a `.ppt`: groups marked as such ([MS-ODRAW] §2.3.4.37 `fIsTable`) whose rectangles
//! are the cells and whose lines are the borders.

use bo_binary::{PptFill, PptShape};
use bo_pptx::build::{CellSpec, LineSpec, Paint, RowSpec, ShapeSpec, TableSpec};

use super::Conv;
use crate::legacy_slides::rgb;

/// msosptLine ([MS-ODRAW] §2.4.24).
const LINE: u16 = 20;
/// The most columns or rows of a table.
const MOST: usize = 1000;

/// Whether two shapes in a row are parts of one table.
pub(super) fn same(a: &PptShape, b: &PptShape) -> bool {
    a.table.is_some() && a.table == b.table
}

/// The `n`-th shape of the slide from the parts of a table; `None`: they make no table.
pub(super) fn table(conv: &Conv<'_>, n: usize, parts: &[PptShape]) -> Option<ShapeSpec> {
    parts.first()?.table?;
    let (lines, cells): (Vec<&PptShape>, Vec<&PptShape>) =
        parts.iter().partition(|s| s.shape_type == LINE);
    let xs = edges(cells.iter().flat_map(|c| [c.x, c.x + c.cx]));
    let ys = edges(cells.iter().flat_map(|c| [c.y, c.y + c.cy]));
    let (cols, rows) = (xs.len().checked_sub(1)?, ys.len().checked_sub(1)?);
    if !(1..=MOST).contains(&cols) || !(1..=MOST).contains(&rows) {
        return None;
    }
    let mut grid = vec![vec![None; cols]; rows];
    for c in cells {
        let (c0, c1) = (at(&xs, c.x), at(&xs, c.x + c.cx));
        let (r0, r1) = (at(&ys, c.y), at(&ys, c.y + c.cy));
        let own = cell(conv, c, c1 - c0, r1 - r0);
        for (r, row) in grid.iter_mut().enumerate().take(r1).skip(r0) {
            for (i, slot) in row.iter_mut().enumerate().take(c1).skip(c0) {
                // Cells over one another are no table.
                if slot.is_some() {
                    return None;
                }
                *slot = Some(if (r, i) == (r0, c0) {
                    own.clone()
                } else {
                    CellSpec {
                        // §21.1.3.18: the cells beside the first keep its rows, those below it
                        // its columns.
                        grid_span: if i == c0 { own.grid_span } else { 1 },
                        row_span: if r == r0 { own.row_span } else { 1 },
                        h_merge: i > c0,
                        v_merge: r > r0,
                        text: Vec::new(),
                        ..own.clone()
                    }
                });
            }
        }
    }
    let mut spec = TableSpec {
        columns: xs.windows(2).map(|w| w[1] - w[0]).collect(),
        rows: grid
            .into_iter()
            .zip(ys.windows(2))
            .map(|(cells, y)| RowSpec {
                height: y[1] - y[0],
                cells: cells.into_iter().map(Option::unwrap_or_default).collect(),
            })
            .collect(),
        ..TableSpec::default()
    };
    for l in lines {
        border(&mut spec, l, &xs, &ys);
    }
    Some(ShapeSpec {
        name: format!("Table {n}"),
        x: xs[0],
        y: ys[0],
        cx: xs[cols] - xs[0],
        cy: ys[rows] - ys[0],
        table: Some(spec),
        ..ShapeSpec::default()
    })
}

/// The grid lines at these places; those less than two of the file's units (1/576 inch) apart are
/// one.
fn edges(places: impl Iterator<Item = i64>) -> Vec<i64> {
    let mut all: Vec<i64> = places.collect();
    all.sort_unstable();
    all.dedup_by(|b, a| *b - *a < 3_000);
    all
}

/// The grid line nearest to a place.
fn at(edges: &[i64], v: i64) -> usize {
    (0..edges.len())
        .min_by_key(|i| (edges[*i] - v).abs())
        .unwrap_or(0)
}

fn cell(conv: &Conv<'_>, s: &PptShape, columns: usize, rows: usize) -> CellSpec {
    CellSpec {
        grid_span: u32::try_from(columns).unwrap_or(1).max(1),
        row_span: u32::try_from(rows).unwrap_or(1).max(1),
        fill: match &s.fill {
            Some(PptFill::Solid(c, 100_000)) => Some(rgb(*c)),
            _ => None,
        },
        paint: s
            .fill
            .as_ref()
            .filter(|f| !matches!(f, PptFill::Solid(_, 100_000)))
            .and_then(|f| conv.paint(f))
            .filter(|p| !matches!(p, Paint::Picture { .. })),
        vertical: s.vertical.map(str::to_owned),
        margins: s
            .insets
            .map_or([91_440, 91_440, 45_720, 45_720], |[l, t, r, b]| {
                [l, r, t, b]
            }),
        anchor: s.anchor.map(str::to_owned),
        text: s
            .text
            .iter()
            .flat_map(|t| &t.paragraphs)
            .map(|p| conv.paragraph(p, None))
            .collect(),
        ..CellSpec::default()
    }
}

/// Gives the cells on both sides of a line their border.
fn border(t: &mut TableSpec, l: &PptShape, xs: &[i64], ys: &[i64]) {
    let Some(own) = &l.line else {
        return;
    };
    let own = LineSpec {
        head: None,
        tail: None,
        ..super::line(own)
    };
    let (c0, c1) = (at(xs, l.x), at(xs, l.x + l.cx));
    let (r0, r1) = (at(ys, l.y), at(ys, l.y + l.cy));
    // Sides of a cell: left, right, top, bottom.
    let mut give = |r: Option<usize>, c: Option<usize>, side: usize| {
        let cell = r
            .zip(c)
            .and_then(|(r, c)| t.rows.get_mut(r)?.cells.get_mut(c));
        if let Some(cell) = cell {
            cell.borders[side] = Some(own.clone());
        }
    };
    if c0 == c1 {
        for r in r0..r1 {
            give(Some(r), Some(c0), 0);
            give(Some(r), c0.checked_sub(1), 1);
        }
    } else if r0 == r1 {
        for c in c0..c1 {
            give(Some(r0), Some(c), 2);
            give(r0.checked_sub(1), Some(c), 3);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_binary::{PptDeck, PptLine};

    fn part(shape_type: u16, [x, y, cx, cy]: [i64; 4]) -> PptShape {
        PptShape {
            shape_type,
            x: x * 1_587_500,
            y: y * 1_587_500,
            cx: cx * 1_587_500,
            cy: cy * 1_587_500,
            table: Some(3),
            fill: (shape_type != LINE).then_some(PptFill::Solid(0x00FF_0000, 100_000)),
            line: (shape_type == LINE).then_some(PptLine {
                color: 0,
                width: 12_700,
                dash: None,
                start: None,
                end: None,
            }),
            ..PptShape::default()
        }
    }

    #[test]
    fn cells_and_lines_make_a_table() {
        let deck = PptDeck::default();
        let conv = Conv {
            deck: &deck,
            master: None,
        };
        // A cell over two columns, two below it, and a line between the rows.
        let mut parts = vec![
            part(1, [1, 1, 2, 1]),
            part(1, [1, 2, 1, 1]),
            part(1, [2, 2, 1, 1]),
            part(LINE, [1, 2, 2, 0]),
        ];
        let s = table(&conv, 1, &parts).unwrap();
        assert_eq!((s.x, s.cx, s.cy), (1_587_500, 3_175_000, 3_175_000));
        let t = s.table.unwrap();
        assert_eq!(t.columns, [1_587_500, 1_587_500]);
        assert_eq!(t.rows.len(), 2);
        let c = |r: usize, i: usize| &t.rows[r].cells[i];
        assert_eq!((c(0, 0).grid_span, c(0, 1).h_merge), (2, true));
        assert!(c(0, 1).borders[3].is_some() && c(1, 1).borders[2].is_some());
        assert!(c(1, 0).borders[0].is_none() && c(1, 0).borders[1].is_none());
        // Cells over one another stay shapes, and a group that is no table too.
        parts.push(part(1, [1, 1, 1, 1]));
        assert_eq!(table(&conv, 1, &parts), None);
        parts[0].table = None;
        assert_eq!(table(&conv, 1, &parts[..1]), None);
    }
}
