//! The Borders menu on some cells of a table: the lines of the selected cells change, and the
//! facing lines of the cells beside them with them (ECMA-376 Part 1, §17.4.66 tcBorders). Two
//! cells that share a line never disagree about it.

use crate::table::{cell_covering, nil_border, span, starts, BorderPreset};
use bo_model::{Border, Borders, StyleSheet, Table};

/// A side of a cell.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Top,
    Left,
    Bottom,
    Right,
}

impl Side {
    const ALL: [Side; 4] = [Side::Top, Side::Left, Side::Bottom, Side::Right];

    fn of(self, b: &Borders) -> Option<&Border> {
        match self {
            Side::Top => b.top.as_ref(),
            Side::Left => b.left.as_ref(),
            Side::Bottom => b.bottom.as_ref(),
            Side::Right => b.right.as_ref(),
        }
    }

    fn set(self, b: &mut Borders, line: Border) {
        let slot = match self {
            Side::Top => &mut b.top,
            Side::Left => &mut b.left,
            Side::Bottom => &mut b.bottom,
            Side::Right => &mut b.right,
        };
        *slot = Some(line);
    }

    fn facing(self) -> Side {
        match self {
            Side::Top => Side::Bottom,
            Side::Left => Side::Right,
            Side::Bottom => Side::Top,
            Side::Right => Side::Left,
        }
    }
}

/// Whether `preset` is about side `side` of a cell; `outer`: it is an edge of the selection.
fn concerns(preset: BorderPreset, side: Side, outer: bool) -> bool {
    let level = matches!(side, Side::Top | Side::Bottom);
    match preset {
        BorderPreset::All | BorderPreset::None => true,
        BorderPreset::Outside | BorderPreset::Paint => outer,
        BorderPreset::Inside => !outer,
        BorderPreset::InsideH => !outer && level,
        BorderPreset::InsideV => !outer && !level,
        BorderPreset::Top => outer && side == Side::Top,
        BorderPreset::Bottom => outer && side == Side::Bottom,
        BorderPreset::Left => outer && side == Side::Left,
        BorderPreset::Right => outer && side == Side::Right,
    }
}

/// Columns the widest row of `t` reaches.
fn columns(t: &Table) -> usize {
    (t.rows.iter())
        .map(|r| {
            starts(r)
                .last()
                .map_or(0, |g| g + r.cells.last().map_or(1, span))
        })
        .max()
        .unwrap_or(0)
}

/// Whether the cells of `rows` × `cols` (grid columns, both inclusive) are the whole table.
pub(crate) fn is_whole(t: &Table, rows: (usize, usize), cols: (usize, usize)) -> bool {
    rows.0 == 0 && rows.1 + 1 >= t.rows.len() && cols.0 == 0 && cols.1 + 1 >= columns(t)
}

/// The line cell `i` of row `r` shows on `side`: its own, else the table's, else its style's.
fn shown(t: &Table, sheet: &StyleSheet, r: usize, i: usize, side: Side) -> Option<Border> {
    let row = &t.rows[r];
    let first = starts(row).get(i).copied().unwrap_or(0);
    let cell = &row.cells[i];
    if let Some(b) = cell
        .props
        .borders
        .as_ref()
        .and_then(|b| side.of(b).cloned())
    {
        return Some(b);
    }
    let edge = match side {
        Side::Top => r == 0,
        Side::Bottom => r + 1 == t.rows.len(),
        Side::Left => first == 0,
        Side::Right => first + span(cell) >= columns(t),
    };
    let line = |b: &Borders| match (edge, side) {
        (true, _) => side.of(b).cloned(),
        (false, Side::Top | Side::Bottom) => b.inside_h.clone(),
        (false, _) => b.inside_v.clone(),
    };
    (t.props.borders.as_ref().and_then(line)).or_else(|| {
        // The nearest style that has borders (§17.7.6), as the layout reads them.
        let chain = sheet.chain(t.props.style.as_deref()?);
        let borders = |s: &&bo_model::Style| s.tblpr.as_ref().and_then(|p| p.borders.clone());
        line(&chain.iter().rev().find_map(borders)?)
    })
}

/// Applies `preset` with the line `on` to the cells of `rows` × `cols`. The borders of one kind
/// (Outside, Top…) go when all of them are there already with this line; All, None and Paint do not
/// toggle, as in the reference.
pub(crate) fn apply(
    t: &mut Table,
    sheet: &StyleSheet,
    rows: (usize, usize),
    cols: (usize, usize),
    preset: BorderPreset,
    on: &Border,
) {
    let mut sides = Vec::new();
    for r in rows.0..=rows.1.min(t.rows.len().saturating_sub(1)) {
        let row = &t.rows[r];
        for (i, first) in starts(row).into_iter().enumerate() {
            let last = first + span(&row.cells[i]) - 1;
            if last < cols.0 || first > cols.1 {
                continue;
            }
            for side in Side::ALL {
                let outer = match side {
                    Side::Top => r == rows.0,
                    Side::Bottom => r == rows.1,
                    Side::Left => first <= cols.0,
                    Side::Right => last >= cols.1,
                };
                if concerns(preset, side, outer) {
                    sides.push((r, i, first, last, side));
                }
            }
        }
    }
    let same = |b: Option<Border>| {
        b.is_some_and(|b| (&b.style, b.size, b.color) == (&on.style, on.size, on.color))
    };
    let off = match preset {
        BorderPreset::None => true,
        BorderPreset::All | BorderPreset::Paint => false,
        _ => (sides.iter()).all(|&(r, i, _, _, side)| same(shown(t, sheet, r, i, side))),
    };
    let line = if off { nil_border() } else { on.clone() };
    let set = |t: &mut Table, r: usize, i: usize, side: Side| {
        let b = &mut t.rows[r].cells[i].props.borders;
        side.set(b.get_or_insert_with(Borders::default), line.clone());
    };
    for (r, i, first, last, side) in sides {
        set(t, r, i, side);
        let beside = match side {
            Side::Top => r.checked_sub(1),
            Side::Bottom => Some(r + 1).filter(|n| *n < t.rows.len()),
            Side::Left | Side::Right => Some(r),
        };
        let Some(n) = beside else { continue };
        // The facing cells: several narrow ones above or below a wide one. A cell that reaches
        // further than this one keeps its line.
        let from = match side {
            Side::Top | Side::Bottom => first..=last,
            Side::Left if first > 0 => first - 1..=first - 1,
            Side::Right => last + 1..=last + 1,
            Side::Left => continue,
        };
        let mut g = *from.start();
        while g <= *from.end() {
            let Some(k) = cell_covering(&t.rows[n], g) else {
                g += 1;
                continue;
            };
            let a = starts(&t.rows[n]).get(k).copied().unwrap_or(g);
            let z = a + span(&t.rows[n].cells[k]) - 1;
            if matches!(side, Side::Left | Side::Right) || (a >= first && z <= last) {
                set(t, n, k, side.facing());
            }
            g = z + 1;
        }
    }
}
