//! Cells and rows pasted into a table, as measured on the reference: copied cells take the place
//! of the cells from the one with the caret on, and the table grows where they reach beyond it;
//! selected cells are filled with the copy over and over; whole rows go above the row of the
//! caret when that is in the first column.

use crate::clip::unmark;
use crate::table::{cell_at, mark_blocks_deleted, span, starts, table_of, CellAt};
use crate::{EditError, Op, Pos, Result, Selection, Session, Tx};
use bo_model::index::body_paragraphs;
use bo_model::{Block, Cell, Paragraph, RevMark, Row, RowProps, Table, TableWidth, Twips, VMerge};

/// Most columns of a table (the limit of desktop word processors).
const MAX_COLS: usize = 63;

/// The cells a paste goes to.
struct Target {
    at: CellAt,
    /// Last selected row and the selected grid columns, when several cells are.
    range: Option<(usize, usize, usize)>,
}

/// A cell without content that is formatted as `like`.
fn empty_cell(like: Option<&Cell>, width: Twips) -> Cell {
    let mut c = like.cloned().unwrap_or_default();
    c.props.grid_span = 1;
    c.props.v_merge = None;
    c.props.width = Some(TableWidth::Dxa(width));
    c.props.controls.clear();
    c.props.controls_end = 0;
    c.props.ins = None;
    c.props.del = None;
    c.blocks = vec![Block::Paragraph(Paragraph::default())];
    c
}

/// Width of grid column `g` of `t`.
fn width(t: &Table, g: usize) -> Twips {
    (t.grid.get(g).or(t.grid.last()).copied()).unwrap_or(Twips(1440))
}

/// A payload can hold anything: rows with cells, no wider than a table can be.
pub(crate) fn is_sound(t: &Table) -> bool {
    let wide = |r: &Row| {
        let spans = r.cells.iter().map(|c| u64::from(c.props.grid_span.max(1)));
        spans.sum::<u64>() > MAX_COLS as u64
    };
    !t.rows.is_empty() && !t.rows.iter().any(|r| r.cells.is_empty() || wide(r))
}

/// Makes the grid cover `cols` columns, new ones as wide as those of `like` from `from` on.
fn grow(t: &mut Table, cols: usize, like: &Table, from: usize) {
    while t.grid.len() < cols {
        let g = t.grid.len();
        t.grid.push(width(like, g.saturating_sub(from)));
    }
}

impl Session {
    /// Where cells or text pasted now go to cells.
    fn cell_target(&self) -> Option<Target> {
        let (a, b) = self.selection.ordered();
        let at = cell_at(&self.doc, a.para)?;
        if a.para == b.para {
            return Some(Target { at, range: None });
        }
        // Both ends in cells of one table, perhaps one of them in a table inside a cell.
        let (pa, pb) = (
            bo_model::index::para_path(&self.doc, a.para)?,
            bo_model::index::para_path(&self.doc, b.para)?,
        );
        let common = pa.iter().zip(&pb).take_while(|(x, y)| x == y).count();
        let most = common.min(pa.len() - 1).min(pb.len() - 1);
        if most == 0 {
            return None;
        }
        let d = most - (most - 1) % 3;
        if pa[d] != pb[d] {
            // Blocks of one cell, the first perhaps in a table inside it.
            let at = (d > 1).then(|| CellAt {
                container: pa[..d - 3].to_vec(),
                index: pa[d - 3],
                row: pa[d - 2],
                cell: pa[d - 1],
            })?;
            return Some(Target { at, range: None });
        }
        let (r0, c0) = (*pa.get(d + 1)?, *pa.get(d + 2)?);
        let (r1, c1) = (*pb.get(d + 1)?, *pb.get(d + 2)?);
        let at = CellAt {
            container: pa[..d].to_vec(),
            index: pa[d],
            row: r0,
            cell: c0,
        };
        let t = table_of(&self.doc, &at)?;
        let cols = |r: usize, c: usize| {
            let row = t.rows.get(r)?;
            let s = *starts(row).get(c)?;
            Some((s, s + span(row.cells.get(c)?) - 1))
        };
        let (x, y) = (cols(r0, c0)?, cols(r1, c1)?);
        Some(Target {
            at,
            range: Some((r1, x.0.min(y.0), x.1.max(y.1))),
        })
    }

    /// The selected cells leave out columns of their rows.
    pub(crate) fn part_of_rows(&self) -> bool {
        let Some(Target {
            at,
            range: Some((r1, g0, g1)),
        }) = self.cell_target()
        else {
            return false;
        };
        table_of(&self.doc, &at).is_some_and(|t| {
            let width = |r: &Row| r.cells.iter().map(span).sum::<usize>();
            let rows = t.rows.iter().take(r1 + 1).skip(at.row);
            g0 > 0 || rows.map(width).any(|w| w > g1 + 1)
        })
    }

    /// Paste into cells what goes there: a table, or text over selected cells. `None`: it goes
    /// into the text.
    pub(crate) fn paste_in_cells(
        &mut self,
        blocks: &[Block],
        how: How,
        keep_para_props: bool,
    ) -> Option<Result<Selection>> {
        if matches!(blocks, [Block::Table(src)] if !is_sound(src)) {
            return None;
        }
        let target = self.cell_target()?;
        let t = table_of(&self.doc, &target.at)?;
        let paras = blocks.iter().all(|b| matches!(b, Block::Paragraph(_)));
        let new = match (blocks, target.range) {
            ([Block::Table(src)], None) if !how.cells && target.at.cell == 0 => {
                let row = target.at.row;
                let old = t.clone();
                return Some(self.replace_table(&target.at, old, false, |t, m| {
                    insert_rows(t, row, src, m);
                    (row + src.rows.len() - 1, 0)
                }));
            }
            ([Block::Table(src)], _) => src.clone(),
            (_, Some((r1, ..))) if paras => {
                // A paragraph for each selected row, or all of the text in every cell.
                let mut paras = blocks;
                if let [rest @ .., Block::Paragraph(p)] = paras {
                    if p.runs.is_empty() && !rest.is_empty() {
                        paras = rest;
                    }
                }
                let cell = |blocks: &[Block]| Row {
                    props: RowProps::default(),
                    cells: vec![Cell {
                        props: bo_model::CellProps::default(),
                        blocks: blocks.to_vec(),
                    }],
                };
                Table {
                    rows: if paras.len() == r1 - target.at.row + 1 {
                        paras.chunks(1).map(cell).collect()
                    } else {
                        vec![cell(paras)]
                    },
                    ..Table::default()
                }
            }
            _ => return None,
        };
        let (at, range) = (target.at, target.range);
        let (r0, c0) = (at.row, at.cell);
        let old = t.clone();
        Some(self.replace_table(&at, old, keep_para_props, |t, m| {
            overwrite(t, (r0, c0), range, &new, m)
        }))
    }

    /// Replaces the table at `at`; `change` returns the cell the caret goes to.
    fn replace_table(
        &mut self,
        at: &CellAt,
        old: Table,
        keep_para_props: bool,
        change: impl FnOnce(&mut Table, &Marker<'_>) -> (usize, usize),
    ) -> Result<Selection> {
        let (container, index) = (at.container.clone(), at.index);
        self.leave_floating_object();
        self.edit(|tx, _| {
            let mut t = old.clone();
            t.src = None;
            let (r, c) = change(&mut t, &Marker::new(tx, keep_para_props));
            let last = (t.rows.get(r))
                .and_then(|r| r.cells.get(c))
                .map_or(0, |c| c.blocks.len().saturating_sub(1));
            let end = match (t.rows.get(r))
                .and_then(|r| r.cells.get(c))
                .and_then(|c| c.blocks.last())
            {
                Some(Block::Paragraph(p)) => crate::para_len(p),
                _ => 0,
            };
            tx.push(Op::Blocks {
                path: container.clone(),
                index,
                remove: vec![Block::Table(old)],
                insert: vec![Block::Table(t)],
            })?;
            let mut path = container;
            path.extend([index, r, c, last]);
            let id = body_paragraphs(tx.doc)
                .iter()
                .position(|p| *p == path)
                .ok_or(EditError::BadPath)?;
            Ok(Selection::caret(Pos::new(id, end)))
        })
    }
}

/// What is known of copied content.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct How {
    /// Its last paragraph was copied from its start to its end.
    pub(crate) whole: bool,
    /// Its table is cells of a table, not whole rows.
    pub(crate) cells: bool,
}

/// Marks what a paste replaces and adds while changes are tracked.
pub(crate) struct Marker<'a> {
    tracker: Option<(&'a crate::Tracker, RevMark)>,
    /// Paragraphs are formatted as those they replace.
    keep_para_props: bool,
}

impl<'a> Marker<'a> {
    pub(crate) fn new(tx: &'a mut Tx<'_>, keep_para_props: bool) -> Marker<'a> {
        Marker {
            tracker: tx.track.as_mut().map(|t| {
                let mark = t.mark();
                (&*t, mark)
            }),
            keep_para_props,
        }
    }

    fn mark(&self) -> Option<&RevMark> {
        self.tracker.as_ref().map(|t| &t.1)
    }

    /// `new` instead of the content of `cell`.
    fn replace(&self, cell: &mut Cell, new: &[Block]) {
        let mut new = new.to_vec();
        if let (true, Some(p)) = (
            self.keep_para_props,
            cell.blocks.iter().find_map(Block::as_paragraph),
        ) {
            for b in &mut new {
                if let Block::Paragraph(q) = b {
                    q.props = p.props.clone();
                }
            }
        }
        unmark(&mut new, self.mark());
        // §17.4.66 tc: a cell ends with a paragraph.
        if !matches!(new.last(), Some(Block::Paragraph(_))) {
            new.push(Block::Paragraph(Paragraph::default()));
        }
        if let Some((tr, mark)) = &self.tracker {
            let mut old = std::mem::take(&mut cell.blocks);
            mark_blocks_deleted(&mut old, tr, mark);
            let shown = |b: &Block| !matches!(b, Block::Paragraph(p) if p.runs.is_empty());
            if old.iter().any(shown) {
                // The mark between what was there and what is.
                if let Some(Block::Paragraph(p)) = old.last_mut() {
                    p.props.mark_ins = Some(mark.clone());
                }
                new.splice(0..0, old);
            }
        }
        cell.blocks = new;
    }
}

/// `src` over the cells of `t` from `at` on, over and over in the selected `range` (last row and
/// grid columns). Returns the last cell written.
fn overwrite(
    t: &mut Table,
    at: (usize, usize),
    range: Option<(usize, usize, usize)>,
    src: &Table,
    m: &Marker<'_>,
) -> (usize, usize) {
    let mut last = at;
    if let Some((r1, g0, g1)) = range {
        for r in at.0..=r1.min(t.rows.len().saturating_sub(1)) {
            let from = &src.rows[(r - at.0) % src.rows.len()];
            let row = &mut t.rows[r];
            let mut k = 0;
            for (c, s) in starts(row).into_iter().enumerate() {
                let cell = &mut row.cells[c];
                if s > g1 || s + span(cell) <= g0 || cell.props.v_merge == Some(VMerge::Continue) {
                    continue;
                }
                put(cell, &from.cells[k % from.cells.len()], m);
                k += 1;
                last = (r, c);
            }
        }
        return last;
    }
    // The column of the caret's cell stays the first one in every row.
    let first = starts(&t.rows[at.0]).get(at.1).copied().unwrap_or(0);
    for (i, from) in src.rows.iter().enumerate() {
        let r = at.0 + i;
        if r == t.rows.len() {
            // As the row above, empty.
            let above = t.rows[r - 1].clone();
            let mut row = Row {
                props: RowProps {
                    height: above.props.height,
                    ins: m.mark().cloned(),
                    ..RowProps::default()
                },
                cells: Vec::new(),
            };
            for g in 0..t.grid.len() {
                let like = crate::table::cell_covering(&above, g).map(|c| &above.cells[c]);
                row.cells.push(empty_cell(like, width(t, g)));
            }
            t.rows.push(row);
        }
        let c0 = if i == 0 {
            at.1
        } else {
            crate::table::cell_covering(&t.rows[r], first).unwrap_or(t.rows[r].cells.len())
        };
        for (j, cell) in from.cells.iter().enumerate() {
            let c = c0 + j;
            let row = &mut t.rows[r];
            if c < row.cells.len() {
                put(&mut row.cells[c], cell, m);
            } else {
                let used: usize = row.cells.iter().map(span).sum();
                if used + span(cell) > MAX_COLS {
                    break;
                }
                let mut new = cell.clone();
                new.props.v_merge = None;
                new.props.ins = m.mark().cloned();
                unmark(&mut new.blocks, m.mark());
                row.cells.push(new);
                grow(t, used + span(cell), src, used.saturating_sub(j));
            }
            last = (r, c);
        }
    }
    last
}

/// The content of `from` in `cell`; the cell keeps its place and takes the shading.
fn put(cell: &mut Cell, from: &Cell, m: &Marker<'_>) {
    m.replace(cell, &from.blocks);
    if from.props.shading.is_some() {
        cell.props.shading = from.props.shading;
        cell.props
            .shading_theme
            .clone_from(&from.props.shading_theme);
        cell.props
            .shading_pattern
            .clone_from(&from.props.shading_pattern);
    }
}

/// The rows of `src` above row `r` of `t` (at its end for the number of rows).
pub(crate) fn insert_rows(t: &mut Table, r: usize, src: &Table, m: &Marker<'_>) {
    let mut rows = src.rows.clone();
    let mut cols = 0;
    for row in &mut rows {
        // §17.4.49 tblHeader repeats the first rows only.
        row.props.header &= t.rows.get(r).is_some_and(|x| x.props.header);
        row.props.ins = m.mark().cloned();
        for c in &mut row.cells {
            unmark(&mut c.blocks, m.mark());
        }
        cols = cols.max(row.cells.iter().map(span).sum::<usize>());
    }
    grow(t, cols, src, 0);
    // A cell merged over the place starts again below it (§17.4.85 vMerge).
    if let Some(row) = t.rows.get_mut(r) {
        for c in &mut row.cells {
            if c.props.v_merge == Some(VMerge::Continue) {
                c.props.v_merge = Some(VMerge::Restart);
            }
        }
    }
    let r = r.min(t.rows.len());
    t.rows.splice(r..r, rows);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "clip_cells_tests.rs"]
mod tests;
