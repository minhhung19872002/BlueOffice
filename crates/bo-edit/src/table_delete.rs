//! Deleting a selection that leaves a table: the rows it touches go as a whole, with the text
//! beside the table (black-box: Delete, Backspace and typing over such a selection agree).
//! With changes tracked the rows are marked (ECMA-376 Part 1, §17.13.5.12 del in trPr).

use bo_model::index::{blocks_at, ParaPath};
use bo_model::write::{Block, Document, Paragraph, RevMark};

use crate::revisions::Tracker;
use crate::{id_of, para, table, EditError, Op, Pos, Result, Tx};

/// An end of the deleted range, at this offset of a paragraph.
#[derive(Clone, Copy)]
pub(crate) enum End {
    Start(usize),
    Stop(usize),
}

pub(crate) fn is_para(b: Option<&Block>) -> bool {
    matches!(b, Some(Block::Paragraph(_)))
}

/// What remains of the block one end of the range is in; `row`: the row of a table.
pub(crate) fn rest_of(block: &Block, row: Option<&usize>, end: End) -> Result<Option<Block>> {
    match block {
        Block::Table(t) => {
            let row = *row.ok_or(EditError::BadPath)?;
            let (r0, r1) = match end {
                End::Start(_) => (row, t.rows.len().saturating_sub(1)),
                End::Stop(_) => (0, row),
            };
            Ok(table::without_rows(t, r0, r1).map(Block::Table))
        }
        Block::Paragraph(p) => {
            let mut atoms = para::flatten(p);
            let (from, to) = match end {
                End::Start(o) => (o, para::len(&atoms)),
                End::Stop(o) => (0, o),
            };
            para::delete(&mut atoms, from, to);
            Ok(Some(Block::Paragraph(para::with_atoms(p, atoms))))
        }
        Block::Opaque(_) => Err(EditError::BadPath),
    }
}

/// The two remains one after the other and the index of the paragraph for the caret: the one
/// that remains, or an empty one between (or in place of) tables.
pub(crate) fn join(first: Option<Block>, last: Option<Block>) -> (Vec<Block>, usize) {
    let at = usize::from(first.is_some() && !is_para(first.as_ref()));
    let between = !is_para(first.as_ref()) && !is_para(last.as_ref());
    let mut out: Vec<Block> = first.into_iter().collect();
    if between {
        out.push(Block::Paragraph(Paragraph::default()));
    }
    out.extend(last);
    (out, at)
}

/// Rows `from..=to` of the table at `table` (path of its block).
pub(crate) struct Rows {
    table: ParaPath,
    from: usize,
    to: usize,
}

impl Rows {
    /// Whether the paragraph at `path` is in these rows.
    pub(crate) fn holds(&self, path: &[usize]) -> bool {
        let d = self.table.len();
        path.len() > d && path[..d] == self.table[..] && (self.from..=self.to).contains(&path[d])
    }
}

/// Depth of the innermost block list that holds both ends (`table, row, cell` a step).
pub(crate) fn common_depth(pa: &[usize], pb: &[usize]) -> usize {
    let mut d = 1;
    while pa.len() > d + 3 && pb.len() > d + 3 && pa[..d + 3] == pb[..d + 3] {
        d += 3;
    }
    d
}

/// The rows a range between the paragraphs at `pa` and `pb` takes as a whole; none when both
/// are in the same table (only its text goes then).
pub(crate) fn rows_left(doc: &Document, pa: &[usize], pb: &[usize]) -> Vec<Rows> {
    let d = common_depth(pa, pb);
    let lists: Vec<(ParaPath, usize, usize)> = if pa[..d] == pb[..d] {
        if pa[d] >= pb[d] {
            return Vec::new();
        }
        vec![(pa[..d].to_vec(), pa[d], pb[d])]
    } else if pa[0] < pb[0] {
        (pa[0]..=pb[0])
            .map(|s| {
                let from = if s == pa[0] { pa[1] } else { 0 };
                let to = if s == pb[0] { pb[1] } else { usize::MAX };
                (vec![s], from, to)
            })
            .collect()
    } else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (list, from, to) in lists {
        let blocks = blocks_at(doc, &list);
        for (i, b) in blocks.into_iter().flatten().enumerate().skip(from) {
            if i > to {
                break;
            }
            let Block::Table(t) = b else { continue };
            let mut table = list.clone();
            table.push(i);
            let row = |p: &[usize]| {
                let own = p.len() > table.len() && p[..table.len()] == table[..];
                own.then(|| p[table.len()])
            };
            let (from, to) = (row(pa), row(pb));
            if t.rows.is_empty() {
                continue;
            }
            out.push(Rows {
                from: from.unwrap_or(0),
                to: to.unwrap_or(t.rows.len() - 1),
                table,
            });
        }
    }
    out
}

impl Tx<'_> {
    /// Delete a range that starts or ends in a table and leaves it. `None`: both ends are in
    /// the same table.
    pub(crate) fn delete_leaving_tables(
        &mut self,
        a: Pos,
        b: Pos,
        pa: &[usize],
        pb: &[usize],
    ) -> Result<Option<Pos>> {
        let d = common_depth(pa, pb);
        let (ia, ib) = (pa[d], pb[d]);
        if pa[..d] != pb[..d] || ia >= ib {
            return Ok(None);
        }
        let container = pa[..d].to_vec();
        let blocks = blocks_at(self.doc, &container).ok_or(EditError::BadPath)?;
        let block = |i: usize| blocks.get(i).ok_or(EditError::BadPath);
        let first = rest_of(block(ia)?, pa.get(d + 1), End::Start(a.offset))?;
        let last = rest_of(block(ib)?, pb.get(d + 1), End::Stop(b.offset))?;
        let (insert, at) = join(first, last);
        let remove = blocks[ia..=ib].to_vec();
        self.push(Op::Blocks {
            path: container.clone(),
            index: ia,
            remove,
            insert,
        })?;
        let mut path = container;
        path.push(ia + at);
        let id = id_of(self.doc, &path).ok_or(EditError::BadPath)?;
        let offset = if pa.len() == d + 1 { a.offset } else { 0 };
        Ok(Some(Pos::new(id, offset)))
    }

    /// Marks `rows` deleted with all their text; rows the author inserted are removed. Answers
    /// the places before and after the range `a..b` (`pb`: the path of `b`).
    pub(crate) fn mark_rows_deleted(
        &mut self,
        rows: &[Rows],
        tr: &Tracker,
        mark: &RevMark,
        a: Pos,
        b: Pos,
        mut pb: ParaPath,
    ) -> Result<(Pos, Pos)> {
        // From the last to the first: the paths before stay as they are.
        for r in rows.iter().rev() {
            let (&index, list) = r.table.split_last().ok_or(EditError::BadPath)?;
            let blocks = blocks_at(self.doc, list).ok_or(EditError::BadPath)?;
            let Some(Block::Table(old)) = blocks.get(index) else {
                return Err(EditError::BadPath);
            };
            let old = old.clone();
            let mut new = Some(old.clone());
            for i in (r.from..=r.to.min(old.rows.len() - 1)).rev() {
                let Some(t) = new.as_mut() else { break };
                let row = &mut t.rows[i];
                let own = |m: &RevMark| m.info.author == mark.info.author;
                if row.props.del.is_none() && row.props.ins.as_ref().is_some_and(own) {
                    new = table::without_rows(t, i, i);
                    continue;
                }
                for c in &mut row.cells {
                    table::mark_blocks_deleted(&mut c.blocks, tr, mark);
                }
                if row.props.del.is_none() {
                    row.props.del = Some(mark.clone());
                }
                t.src = None;
            }
            let gone = new.is_none();
            self.push(Op::Blocks {
                path: list.to_vec(),
                index,
                remove: vec![Block::Table(old)],
                insert: new.map(Block::Table).into_iter().collect(),
            })?;
            // What follows the table in its list moves up.
            let d = list.len();
            if gone && pb.len() > d && pb[..d] == *list && pb[d] > index {
                pb[d] -= 1;
            }
        }
        // An end in a row that was removed: the other end, or the start of the text.
        let last = id_of(self.doc, &pb).map(|id| Pos::new(id, b.offset));
        let fit = |tx: &Self, p: Pos| {
            let end = tx.atoms(p.para).ok().map(|(_, _, x)| para::len(&x))?;
            Some(Pos::new(p.para, p.offset.min(end)))
        };
        let end = last.and_then(|p| fit(self, p));
        let start = fit(self, a).or(end).unwrap_or(Pos::new(0, 0));
        let end = end.unwrap_or(start);
        Ok((start.min(end), end))
    }
}
