//! Selections that reach over the cells of a table, as on the reference: between two cells of
//! one table the block of cells they are the corners of is selected, whole cells each; a
//! selection that goes from the text into a table takes its rows as a whole.

use crate::table::{cell_covering, span, starts};
use crate::table_delete::common_depth;
use crate::{Pos, Selection, Session};
use bo_model::index::{blocks_at, body_paragraphs, para_at, para_path, ParaPath};
use bo_model::{Block, Document};

/// What a selection takes, in document order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parts {
    /// The stretches of text; cells that follow each other are one.
    pub ranges: Vec<Selection>,
    /// They are whole cells of one table.
    pub cells: bool,
}

fn end_of(doc: &Document, paths: &[ParaPath], id: usize) -> Pos {
    let len = paths
        .get(id)
        .and_then(|p| para_at(doc, p))
        .map_or(0, |p| crate::para::len(&crate::para::flatten(p)));
    Pos::new(id, len)
}

/// A step from cell to cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellStep {
    /// The cell before; from the first one the row above.
    Left,
    /// The cell after; from the last one the row below.
    Right,
    /// The row above, or the text above the table.
    Up,
    /// The row below, or the text below the table.
    Down,
}

/// Depth of the table both paragraphs are in, in different cells of it.
fn shared_table(pa: &[usize], pb: &[usize]) -> Option<usize> {
    let d = common_depth(pa, pb);
    let same = pa.get(..=d)? == pb.get(..=d)?;
    (same && pa.len() > d + 2 && pb.len() > d + 2).then_some(d)
}

/// The cells of the block with its corners at the paragraphs `a` and `b`, each from its start to
/// its end; `None`: they are not in different cells of one table.
pub(crate) fn block_cells(doc: &Document, a: usize, b: usize) -> Option<Vec<Selection>> {
    if a == b {
        return None;
    }
    let d = shared_table(&para_path(doc, a)?, &para_path(doc, b)?)?;
    let paths = body_paragraphs(doc);
    let (pa, pb) = (paths.get(a)?, paths.get(b)?);
    let Block::Table(t) = blocks_at(doc, &pa[..d])?.get(pa[d])? else {
        return None;
    };
    let columns = |r: usize, c: usize| {
        let row = t.rows.get(r)?;
        let s = *starts(row).get(c)?;
        Some((s, s + span(row.cells.get(c)?) - 1))
    };
    let (x, y) = (
        columns(pa[d + 1], pa[d + 2])?,
        columns(pb[d + 1], pb[d + 2])?,
    );
    let (g0, g1) = (x.0.min(y.0), x.1.max(y.1));
    let (r0, r1) = (pa[d + 1].min(pb[d + 1]), pa[d + 1].max(pb[d + 1]));
    let in_rows =
        |p: &ParaPath| p.len() > d + 2 && p[..=d] == pa[..=d] && (r0..=r1).contains(&p[d + 1]);
    let mut first = a.min(b);
    while first > 0 && in_rows(&paths[first - 1]) {
        first -= 1;
    }
    let mut out: Vec<Selection> = Vec::new();
    // The cell of the last one, and whether it is taken.
    let mut at = None;
    for (id, p) in paths.iter().enumerate().skip(first) {
        if !in_rows(p) {
            break;
        }
        let cell = (p[d + 1], p[d + 2]);
        let taken = columns(cell.0, cell.1).is_some_and(|(s, e)| s <= g1 && e >= g0);
        if taken {
            let end = end_of(doc, &paths, id);
            match out.last_mut().filter(|_| at == Some(cell)) {
                Some(c) => c.focus = end,
                None => out.push(Selection {
                    anchor: Pos::new(id, 0),
                    focus: end,
                }),
            }
        }
        at = Some(cell);
    }
    Some(out)
}

/// `a..b` with whole rows where an end of it is in a table the other one is not in.
fn whole_rows(doc: &Document, a: Pos, b: Pos) -> Option<Selection> {
    let (pa, pb) = (para_path(doc, a.para)?, para_path(doc, b.para)?);
    let d = common_depth(&pa, &pb);
    let (in_a, in_b) = (pa.len() > d + 2, pb.len() > d + 2);
    if !(in_a || in_b) || pa.get(..=d) == pb.get(..=d) {
        return None;
    }
    let paths = body_paragraphs(doc);
    let row = |p: &[usize], id: usize| paths.get(id).is_some_and(|q| q.starts_with(&p[..d + 2]));
    let mut s = Selection {
        anchor: a,
        focus: b,
    };
    if in_a {
        let mut id = a.para;
        while id > 0 && row(&pa, id - 1) {
            id -= 1;
        }
        s.anchor = Pos::new(id, 0);
    }
    if in_b {
        let mut id = b.para;
        while row(&pb, id + 1) {
            id += 1;
        }
        s.focus = end_of(doc, &paths, id);
    }
    Some(s)
}

impl Session {
    /// What `sel` takes: the block of cells between two cells of a table, whole rows of a table
    /// it reaches into from outside, else itself.
    pub fn selected_parts(&self, sel: Selection) -> Parts {
        let (a, b) = sel.ordered();
        let plain = Selection {
            anchor: a,
            focus: b,
        };
        if a.para == b.para {
            return Parts {
                ranges: vec![plain],
                cells: false,
            };
        }
        let Some(cells) = block_cells(&self.doc, a.para, b.para) else {
            return Parts {
                ranges: vec![whole_rows(&self.doc, a, b).unwrap_or(plain)],
                cells: false,
            };
        };
        let mut ranges: Vec<Selection> = Vec::new();
        for c in cells {
            match ranges.last_mut() {
                Some(l) if l.focus.para + 1 == c.anchor.para => l.focus = c.focus,
                _ => ranges.push(c),
            }
        }
        Parts {
            ranges,
            cells: true,
        }
    }

    /// Where the end of a selection goes with Shift and an arrow, `to` being the place in the
    /// text: from cell to cell once `sel` takes whole cells or rows, or when the step to the
    /// side leaves the cell; the column stays when the row changes.
    pub fn extended_to(&self, sel: Selection, step: CellStep, to: Pos) -> Pos {
        self.cell_beside(sel, step, to).unwrap_or(to)
    }

    fn cell_beside(&self, sel: Selection, step: CellStep, to: Pos) -> Option<Pos> {
        let doc = &self.doc;
        let from = para_path(doc, sel.focus.para)?;
        let over = |id: usize| {
            let p = para_path(doc, id)?;
            let d = common_depth(&from, &p);
            let out = from.get(..=d) != p.get(..=d);
            ((out && from.len() > d + 2) || shared_table(&from, &p).is_some()).then_some(d)
        };
        let side = matches!(step, CellStep::Left | CellStep::Right);
        let d = over(sel.anchor.para).or_else(|| {
            let d = side.then(|| over(to.para)).flatten()?;
            // Out of the table by a step to the side: into the text.
            (para_path(doc, to.para)?.get(..=d) == from.get(..=d)).then_some(d)
        })?;
        let Block::Table(t) = blocks_at(doc, &from[..d])?.get(from[d])? else {
            return None;
        };
        // Rows as a whole: a step to the side is one up or down.
        let rows = para_path(doc, sel.anchor.para)?.get(..=d) != from.get(..=d);
        let step = match step {
            CellStep::Left if rows => CellStep::Up,
            CellStep::Right if rows => CellStep::Down,
            step => step,
        };
        let (r, c) = (from[d + 1], from[d + 2]);
        let column = *starts(t.rows.get(r)?).get(c)?;
        let row = |r: usize| {
            let cells = &t.rows.get(r)?.cells;
            Some((
                r,
                cell_covering(&t.rows[r], column).unwrap_or(cells.len().checked_sub(1)?),
            ))
        };
        let up = |r: usize| r.checked_sub(1).and_then(row);
        let cell = match step {
            CellStep::Left if c > 0 => Some((r, c - 1)),
            CellStep::Right if c + 1 < t.rows[r].cells.len() => Some((r, c + 1)),
            CellStep::Left | CellStep::Up => up(r),
            CellStep::Right | CellStep::Down => row(r + 1),
        };
        let paths = body_paragraphs(doc);
        if let Some((r, c)) = cell {
            let mut at = from[..=d].to_vec();
            at.extend([r, c]);
            let id = paths.iter().position(|p| p.starts_with(&at))?;
            return Some(Pos::new(id, 0));
        }
        if side && !rows {
            return Some(sel.focus);
        }
        let table = |p: &ParaPath| p.starts_with(&from[..=d]);
        let first = paths.iter().position(table)?;
        if step == CellStep::Up {
            return Some(
                first
                    .checked_sub(1)
                    .map_or(sel.focus, |id| end_of(doc, &paths, id)),
            );
        }
        let next = paths.iter().rposition(table)? + 1;
        Some(if next < paths.len() {
            Pos::new(next, 0)
        } else {
            sel.focus
        })
    }

    /// Where the caret goes when an arrow key lets go of a block of cells: the start of the
    /// first one, or the cell after the block in its first row. `None`: no block.
    pub fn block_edge(&self, sel: Selection, forward: bool) -> Option<Pos> {
        let (a, b) = sel.ordered();
        let cells = block_cells(&self.doc, a.para, b.para)?;
        if !forward {
            return Some(cells.first()?.anchor);
        }
        let last = cells
            .windows(2)
            .find(|w| w[0].focus.para + 1 != w[1].anchor.para)
            .map_or(cells.last(), |w| Some(&w[0]))?;
        Some(self.char_step(last.focus, true))
    }

    /// The first cell of the block between `a` and `b`; without a block, what they are.
    pub(crate) fn first_cell(doc: &Document, a: Pos, b: Pos) -> (Pos, Pos) {
        if a.para == b.para {
            return (a, b);
        }
        block_cells(doc, a.para.min(b.para), a.para.max(b.para))
            .and_then(|c| c.first().map(|c| (c.anchor, c.focus)))
            .unwrap_or((a, b))
    }

    /// The paragraphs `sel` touches.
    pub(crate) fn selected_ids(&self, sel: Selection) -> Vec<usize> {
        let parts = self.selected_parts(sel).ranges;
        parts
            .iter()
            .flat_map(|r| r.anchor.para..=r.focus.para)
            .collect()
    }
}

#[cfg(test)]
#[path = "cells_tests.rs"]
mod tests;
