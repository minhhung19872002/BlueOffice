//! What copy, cut and paste carry besides text: whole tables or the selected part of one,
//! equations, content controls and fields.
//!
//! A selection is taken as blocks of the container both of its ends are in (the body or a table
//! cell). Selected cells of one table are a table of their own; a selection that starts or ends
//! inside a table takes the rows it touches, as desktop word processors select them. Marks that
//! come in pairs (ECMA-376 Part 1, §17.5.2 sdt, §17.16.18 fldChar, §17.16.17 ffData) are kept
//! only with both halves.
//!
//! Clipboard content may come from anywhere: [`tidy`] brings it into a shape the document can
//! hold before it is pasted.

use crate::clip_cells::{self, How, Marker};
use crate::fields::{mark_of, Mark};
use crate::para::{self, Atom};
use crate::row_controls::{drain_rows_keep_controls, renumber, ControlIds};
use crate::table::{span, starts};
use crate::{split_path, EditError, Op, Pos, Result, Selection, Session, Tx};
use bo_model::index::{blocks_at, body_paragraphs, is_math_xml, para_path};
use bo_model::{
    Block, ParaProps, Paragraph, RevMark, Row, RunContent, Table, TableWidth, Twips, VMerge,
};

/// Most columns of a table (the limit of desktop word processors).
pub(crate) const MAX_COLS: usize = 63;
/// Deepest nesting of pasted tables.
const MAX_DEPTH: usize = 20;
/// Widest a pasted column gets, in twips (22 inches, the widest page).
const MAX_WIDTH: i32 = 31_680;

/// One end of the copied range inside a container: the block and what is cut there.
struct End<'a> {
    /// Path below the container: the block, and in a table the row, the cell, ….
    path: &'a [usize],
    offset: usize,
}

/// Atoms of `p` from `a` to `b` with the marks at both ends.
fn cut_para(p: &Paragraph, a: usize, b: usize) -> Paragraph {
    let mut atoms = para::flatten(p);
    let (i, j) = bounds(&mut atoms, a, b);
    Paragraph {
        props: ParaProps {
            unknown: Vec::new(),
            ..p.props.clone()
        },
        runs: para::rebuild(atoms.drain(i..j).collect()),
        src: None,
    }
}

/// Atom range of the text `a..b`, the marks without width at both ends included: all of a
/// paragraph that is there from its start to its end, also when nothing in it has a width.
fn bounds(atoms: &mut Vec<Atom>, a: usize, b: usize) -> (usize, usize) {
    if a == 0 && b >= para::len(atoms) {
        return (0, atoms.len());
    }
    let i = para::split_at(atoms, a);
    let mut j = para::split_at(atoms, b).max(i);
    while b > a && atoms.get(j).is_some_and(|x| para::atom_len(&x.1) == 0) {
        j += 1;
    }
    (i, j)
}

/// Rows `r0..=r1` and grid columns `cols` (`None`: all) of `t` as a table of their own.
fn cut_table(t: &Table, r0: usize, r1: usize, cols: Option<(usize, usize)>) -> Table {
    let mut t = t.clone();
    t.src = None;
    t.grid_change = None;
    if r1 + 1 < t.rows.len() {
        let last = t.rows.len() - 1;
        drain_rows_keep_controls(&mut t, r1 + 1, last);
    }
    if r0 > 0 {
        drain_rows_keep_controls(&mut t, 0, r0 - 1);
    }
    if let Some((g0, g1)) = cols {
        cut_columns(&mut t, g0, g1);
    }
    // A merged cell whose first row is not copied starts in the first one that is
    // (§17.4.85 vMerge).
    if let Some(r) = t.rows.first_mut().filter(|_| r0 > 0) {
        for c in &mut r.cells {
            if c.props.v_merge == Some(VMerge::Continue) {
                c.props.v_merge = Some(VMerge::Restart);
            }
        }
    }
    t
}

fn cut_columns(t: &mut Table, g0: usize, g1: usize) {
    let width = |r: &Row| r.cells.iter().map(span).sum::<usize>();
    if g0 == 0 && t.rows.iter().all(|r| width(r) <= g1 + 1) {
        return;
    }
    for r in &mut t.rows {
        let at = starts(r);
        let mut k = 0;
        r.cells.retain_mut(|c| {
            let (s, e) = (at[k], at[k] + span(c));
            k += 1;
            let (from, to) = (s.max(g0), e.min(g1 + 1));
            if from >= to {
                return false;
            }
            c.props.grid_span = u32::try_from(to - from).unwrap_or(1);
            true
        });
        // §17.4.15 gridBefore and §17.4.14 gridAfter count columns of the whole table.
        r.props.unknown.retain(|x| {
            !["<w:gridBefore", "<w:gridAfter", "<w:wBefore", "<w:wAfter"]
                .iter()
                .any(|n| x.xml.trim_start().starts_with(n))
        });
    }
    t.rows.retain(|r| !r.cells.is_empty());
    let end = (g1 + 1).min(t.grid.len());
    t.grid = t.grid.get(g0..end).unwrap_or_default().to_vec();
    if !t.grid.is_empty() && matches!(t.props.width, Some(TableWidth::Dxa(_))) {
        t.props.width = Some(TableWidth::Dxa(Twips(t.grid.iter().map(|w| w.0).sum())));
    }
}

/// The blocks between two ends in one container (`None`: from its start, to its end).
fn between(blocks: &[Block], from: Option<&End<'_>>, to: Option<&End<'_>>) -> Vec<Block> {
    let first = from.and_then(|e| e.path.first().copied()).unwrap_or(0);
    let last = (to.and_then(|e| e.path.first().copied()))
        .unwrap_or(usize::MAX)
        .min(blocks.len().saturating_sub(1));
    let mut out = Vec::new();
    for (i, b) in blocks.iter().enumerate().take(last + 1).skip(first) {
        let start = from.filter(|_| i == first);
        let end = to.filter(|_| i == last);
        match b {
            Block::Paragraph(p) => {
                let len = crate::para_len(p);
                let s = start.map_or(0, |e| e.offset);
                let e = end.map_or(len, |e| e.offset);
                out.push(Block::Paragraph(cut_para(p, s, e)));
            }
            Block::Table(t) if !t.rows.is_empty() => {
                let row = |e: Option<&End<'_>>| e.and_then(|e| e.path.get(1).copied());
                let r1 = row(end).unwrap_or(usize::MAX).min(t.rows.len() - 1);
                out.push(Block::Table(cut_table(
                    t,
                    row(start).unwrap_or(0),
                    r1,
                    None,
                )));
            }
            Block::Table(_) | Block::Opaque(_) => {}
        }
    }
    out
}

/// Which atoms of consecutive paragraphs of one container stay: a control, field or form field
/// mark only with its other half.
fn paired(paras: &[&[Atom]]) -> Vec<Vec<bool>> {
    type At = (usize, usize);
    let mut keep: Vec<Vec<bool>> = paras.iter().map(|a| vec![true; a.len()]).collect();
    let mut drop: Vec<At> = Vec::new();
    let mut controls: Vec<At> = Vec::new();
    let mut fields: Vec<Vec<At>> = Vec::new();
    for (pi, atoms) in paras.iter().enumerate() {
        let mut inline: Vec<At> = Vec::new();
        let mut forms: Vec<At> = Vec::new();
        for (ai, (_, c)) in atoms.iter().enumerate() {
            let at = (pi, ai);
            match c {
                RunContent::ControlStart(cc) if cc.block => controls.push(at),
                RunContent::ControlStart(_) => inline.push(at),
                RunContent::FormField(_) => forms.push(at),
                RunContent::ControlEnd(block) => {
                    let open = if *block { &mut controls } else { &mut inline };
                    if open.pop().is_none() {
                        drop.push(at);
                    }
                }
                RunContent::FormEnd => {
                    if forms.pop().is_none() {
                        drop.push(at);
                    }
                }
                other => match mark_of(other) {
                    Some(Mark::Begin) => fields.push(vec![at]),
                    Some(Mark::End) => {
                        if fields.pop().is_none() {
                            drop.push(at);
                        }
                    }
                    Some(_) => match fields.last_mut() {
                        Some(f) => f.push(at),
                        None => drop.push(at),
                    },
                    None => {}
                },
            }
        }
        drop.append(&mut inline);
        drop.append(&mut forms);
    }
    drop.append(&mut controls);
    drop.extend(fields.into_iter().flatten());
    for (p, a) in drop {
        keep[p][a] = false;
    }
    keep
}

/// Marks that point outside the copied content: permissions (§17.13.7). Equations are content,
/// comments and bookmarks are looked after in [`crate::marks`].
fn points_outside(c: &RunContent) -> bool {
    matches!(c, RunContent::Markup(r) if !is_math_xml(&r.xml)) && !crate::marks::is_mark(c)
}

/// Content of its own: no tracked deletions, no marks that point outside, only whole pairs, no
/// source XML, cells that end with a paragraph, sizes within what a table can have.
pub(crate) fn tidy(blocks: &mut Vec<Block>) {
    tidy_in(blocks, 0);
}

fn tidy_in(blocks: &mut Vec<Block>, depth: usize) {
    blocks.retain_mut(|b| match b {
        Block::Paragraph(_) => true,
        Block::Table(t) => tidy_table(t, depth),
        Block::Opaque(_) => false,
    });
    let atoms: Vec<Vec<Atom>> = (blocks.iter())
        .filter_map(Block::as_paragraph)
        .map(|p| {
            let mut a = crate::text_moves::without_deleted(p);
            a.retain(|a| !points_outside(&a.1));
            a
        })
        .collect();
    let keep = paired(&atoms.iter().map(Vec::as_slice).collect::<Vec<_>>());
    let mut kept = atoms.into_iter().zip(keep);
    for b in blocks {
        let Block::Paragraph(p) = b else { continue };
        p.props.mark_ins = None;
        p.props.mark_del = None;
        p.props.change = None;
        if let Some((atoms, keep)) = kept.next() {
            let atoms = atoms.into_iter().zip(keep).filter(|x| x.1).map(|x| x.0);
            p.runs = para::rebuild(atoms.collect());
            p.src = None;
        }
    }
}

/// Brings a table into shape; `false` when nothing of it is left.
fn tidy_table(t: &mut Table, depth: usize) -> bool {
    if depth >= MAX_DEPTH {
        return false;
    }
    t.src = None;
    t.grid_change = None;
    t.props.change = None;
    while let Some(i) = t.rows.iter().position(|r| r.props.del.is_some()) {
        drain_rows_keep_controls(t, i, i);
    }
    for r in &mut t.rows {
        r.props.ins = None;
        r.props.change = None;
        r.cells.retain(|c| c.props.del.is_none());
        let mut left = MAX_COLS;
        r.cells.retain_mut(|c| {
            let n = span(c).min(left);
            left -= n;
            c.props.grid_span = u32::try_from(n).unwrap_or(1);
            c.props.ins = None;
            c.props.merge = None;
            c.props.change = None;
            tidy_in(&mut c.blocks, depth + 1);
            // §17.4.66 tc: a cell ends with a paragraph.
            if !matches!(c.blocks.last(), Some(Block::Paragraph(_))) {
                c.blocks.push(Block::Paragraph(Paragraph::default()));
            }
            n > 0
        });
    }
    t.rows.retain(|r| !r.cells.is_empty());
    t.grid.truncate(MAX_COLS);
    for w in &mut t.grid {
        w.0 = w.0.clamp(0, MAX_WIDTH);
    }
    !t.rows.is_empty()
}

/// Visit the paragraphs of `blocks` and of the tables in them (`true`: inside a table).
pub(crate) fn each_paragraph(
    blocks: &mut [Block],
    in_table: bool,
    f: &mut dyn FnMut(&mut Paragraph, bool),
) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => f(p, in_table),
            Block::Table(t) => {
                for c in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
                    each_paragraph(&mut c.blocks, true, f);
                }
            }
            Block::Opaque(_) => {}
        }
    }
}

/// Give every note reference (ECMA-376 Part 1, §17.11.14 footnoteReference, §17.11.7
/// endnoteReference) the note `make` returns for the id it had; one without a note goes.
pub(crate) fn own_notes(blocks: &mut [Block], make: &mut dyn FnMut(bool, i32) -> Option<i32>) {
    each_paragraph(blocks, false, &mut |p, _| {
        for r in &mut p.runs {
            r.content.retain_mut(|c| match c {
                RunContent::FootnoteRef(id) => make(false, *id).map(|n| *id = n).is_some(),
                RunContent::EndnoteRef(id) => make(true, *id).map(|n| *id = n).is_some(),
                _ => true,
            });
        }
        p.runs.retain(|r| !r.content.is_empty());
    });
}

/// The content of a copied note or comment in shape: [`tidy`], and they hold no notes, comments
/// or bookmarks.
pub(crate) fn tidy_note(blocks: &mut Vec<Block>) {
    tidy(blocks);
    own_notes(blocks, &mut |_, _| None);
    crate::marks::strip(blocks);
    if blocks.is_empty() {
        blocks.push(Block::Paragraph(Paragraph::default()));
    }
}

/// A block-level control starts or ends in `p`.
fn has_block_mark(p: &Paragraph) -> bool {
    p.runs.iter().flat_map(|r| &r.content).any(|c| {
        matches!(c, RunContent::ControlEnd(true))
            || matches!(c, RunContent::ControlStart(cc) if cc.block)
    })
}

/// An equation in the linear form (Unicode Technical Note #28), as other programs read it.
pub(crate) fn math_text(xml: &str) -> String {
    bo_math::read::from_omml(xml).map_or_else(String::new, |n| bo_math::linear::to_linear(&n))
}

/// Text of a paragraph, its equations in the linear form.
fn para_text(p: &Paragraph) -> String {
    let mut out = String::new();
    for r in p.runs.iter().filter(|r| r.props.del.is_none()) {
        for c in &r.content {
            match c {
                RunContent::Markup(m) if is_math_xml(&m.xml) => out.push_str(&math_text(&m.xml)),
                c => c.push_text(&mut out),
            }
        }
    }
    out
}

/// Text of blocks: a line per paragraph and per table row, the cells of a row between tabs.
pub(crate) fn plain(blocks: &[Block]) -> String {
    let mut lines: Vec<String> = Vec::new();
    for b in blocks {
        match b {
            Block::Paragraph(p) => lines.push(para_text(p)),
            Block::Table(t) => lines.extend(t.rows.iter().map(|r| {
                let cells: Vec<String> = r.cells.iter().map(|c| plain(&c.blocks)).collect();
                cells.join("\t")
            })),
            Block::Opaque(_) => {}
        }
    }
    lines.join("\n").replace('\u{FFFC}', "")
}

impl Session {
    /// The content of `range` as copied: see the module.
    pub(crate) fn clip_content(&self, range: Selection) -> Vec<Block> {
        let (a, b) = range.ordered();
        let (Some(pa), Some(pb)) = (para_path(&self.doc, a.para), para_path(&self.doc, b.para))
        else {
            return Vec::new();
        };
        let mut out = self.range_blocks(&pa, a.offset, &pb, b.offset);
        // Part of one paragraph goes into other text: its control is one around text there.
        if let [Block::Paragraph(p)] = out.as_mut_slice() {
            for c in p.runs.iter_mut().flat_map(|r| &mut r.content) {
                match c {
                    RunContent::ControlStart(cc) => cc.block = false,
                    RunContent::ControlEnd(block) => *block = false,
                    _ => {}
                }
            }
        }
        tidy(&mut out);
        out
    }

    fn range_blocks(&self, pa: &[usize], a: usize, pb: &[usize], b: usize) -> Vec<Block> {
        // The innermost container of both ends: the section, then a cell every three steps.
        let common = pa.iter().zip(pb).take_while(|(x, y)| x == y).count();
        let most = common.min(pa.len() - 1).min(pb.len() - 1);
        if most == 0 {
            // Across sections.
            let (sa, sb) = (pa[0], pb[0]);
            let mut out = Vec::new();
            for (i, s) in self.doc.sections.iter().enumerate().take(sb + 1).skip(sa) {
                let from = End {
                    path: &pa[1..],
                    offset: a,
                };
                let to = End {
                    path: &pb[1..],
                    offset: b,
                };
                out.extend(between(
                    &s.blocks,
                    (i == sa).then_some(&from),
                    (i == sb).then_some(&to),
                ));
            }
            return out;
        }
        let d = most - (most - 1) % 3;
        let Some(blocks) = blocks_at(&self.doc, &pa[..d]) else {
            return Vec::new();
        };
        if let (true, Some(Block::Table(t))) = (pa[d] == pb[d], blocks.get(pa[d])) {
            // Cells of one table: the rectangle between them.
            let (Some(&[r0, c0]), Some(&[r1, c1])) = (
                pa.get(d + 1..d + 3).and_then(<[usize]>::first_chunk::<2>),
                pb.get(d + 1..d + 3).and_then(<[usize]>::first_chunk::<2>),
            ) else {
                return Vec::new();
            };
            let cols = |r: usize, c: usize| {
                let row = t.rows.get(r)?;
                let s = *starts(row).get(c)?;
                Some((s, s + span(row.cells.get(c)?) - 1))
            };
            let (Some(x), Some(y)) = (cols(r0, c0), cols(r1, c1)) else {
                return Vec::new();
            };
            return vec![Block::Table(cut_table(
                t,
                r0,
                r1,
                Some((x.0.min(y.0), x.1.max(y.1))),
            ))];
        }
        between(
            blocks,
            Some(&End {
                path: &pa[d..],
                offset: a,
            }),
            Some(&End {
                path: &pb[d..],
                offset: b,
            }),
        )
    }

    /// Take the marks of the controls and fields that are cut as a whole out of the range: their
    /// text goes with the deletion that follows, and a cut control is not left behind empty.
    /// Controls that may not be deleted (§17.5.2.23 lock) stay.
    pub(crate) fn drop_cut_marks(&mut self) -> Result<()> {
        let (a, b) = self.selection.ordered();
        let (Some(pa), Some(pb)) = (para_path(&self.doc, a.para), para_path(&self.doc, b.para))
        else {
            return Ok(());
        };
        let (container, _) = split_path(&pa);
        if container != split_path(&pb).0 {
            return Ok(());
        }
        self.edit(|tx, sel| {
            let paths = tx.paths();
            let mut found = Vec::new();
            for id in a.para..=b.para {
                if paths.get(id).is_none_or(|p| split_path(p).0 != container) {
                    continue;
                }
                let (path, p, mut atoms) = tx.atoms(id)?;
                let s = if id == a.para { a.offset } else { 0 };
                let e = if id == b.para {
                    b.offset
                } else {
                    para::len(&atoms)
                };
                let (i, j) = bounds(&mut atoms, s, e);
                found.push((path, p, atoms, i, j));
            }
            let parts: Vec<&[Atom]> = found.iter().map(|f| &f.2[f.3..f.4]).collect();
            let keep = paired(&parts);
            // Nested locks: with a control that stays, the ends are counted off again.
            let mut gone: Vec<Vec<bool>> = keep;
            let mut open: Vec<bool> = Vec::new();
            for (atoms, gone) in parts.iter().zip(&mut gone) {
                for ((_, c), g) in atoms.iter().zip(gone.iter_mut()) {
                    let whole = *g;
                    *g = match c {
                        RunContent::ControlStart(cc) if whole => {
                            let free = !matches!(
                                cc.lock.as_deref(),
                                Some("sdtLocked" | "sdtContentLocked")
                            );
                            open.push(free);
                            free
                        }
                        RunContent::ControlEnd(_) if whole => open.pop().unwrap_or(false),
                        c => whole && mark_of(c).is_some(),
                    };
                }
            }
            for ((path, p, atoms, i, _), gone) in found.iter().zip(gone) {
                if !gone.contains(&true) {
                    continue;
                }
                let left = atoms
                    .iter()
                    .enumerate()
                    .filter(|(k, _)| {
                        !k.checked_sub(*i)
                            .and_then(|k| gone.get(k).copied())
                            .unwrap_or(false)
                    })
                    .map(|(_, a)| a.clone())
                    .collect();
                tx.replace_para(path, para::with_atoms(p, left))?;
            }
            Ok(sel)
        })?;
        Ok(())
    }

    /// `blocks` ready to go into this document: in shape, the controls with ids of their own.
    pub(crate) fn ready_to_paste(&self, mut blocks: Vec<Block>) -> Vec<Block> {
        tidy(&mut blocks);
        let mut next = ControlIds::new(&self.doc, self.id_seed);
        renumber(&mut blocks, &mut next, true);
        blocks
    }
}

/// Paragraphs only, none of them the start or end of a block-level control: they join the text
/// at the caret.
pub(crate) fn flows(blocks: &[Block]) -> bool {
    blocks
        .iter()
        .all(|b| b.as_paragraph().is_some_and(|p| !has_block_mark(p)))
}

/// Puts blocks with tables or block-level controls at `at`, which splits its paragraph: a first
/// and a last paragraph join the text around them, everything else stands on its own.
pub(crate) fn insert(
    tx: &mut Tx<'_>,
    at: Pos,
    mut blocks: Vec<Block>,
    keep_para_props: bool,
    how: How,
) -> Result<Selection> {
    let (path, p, mut left) = tx.atoms(at.para)?;
    let i = para::split_at(&mut left, at.offset);
    let right = left.split_off(i);
    let (container, index) = split_path(&path);
    if let ([Block::Table(new)], true, Some(before)) =
        (blocks.as_slice(), left.is_empty(), index.checked_sub(1))
    {
        // Right after a table its rows go on with those of `new` (as measured).
        let old = blocks_at(tx.doc, &container).and_then(|b| b.get(before));
        if let (true, Some(Block::Table(old))) = (clip_cells::is_sound(new), old.cloned()) {
            let mut t = old.clone();
            t.src = None;
            let end = t.rows.len();
            clip_cells::insert_rows(&mut t, end, new, &Marker::new(tx, false));
            tx.push(Op::Blocks {
                path: container,
                index: before,
                remove: vec![Block::Table(old)],
                insert: vec![Block::Table(t)],
            })?;
            let paths = body_paragraphs(tx.doc);
            let id = paths.iter().position(|p| *p == path);
            return Ok(Selection::caret(Pos::new(id.ok_or(EditError::BadPath)?, 0)));
        }
    }
    let joins = |b: Option<&Block>| {
        b.and_then(Block::as_paragraph)
            .is_some_and(|q| !has_block_mark(q))
    };
    let head = joins(blocks.first()).then(|| blocks.remove(0));
    let tail = joins(blocks.last()).then(|| blocks.pop()).flatten();
    let mark = tx.track.as_mut().map(crate::Tracker::mark);
    let mut out = Vec::with_capacity(blocks.len() + 2);
    let own = |q: &ParaProps| ParaProps {
        unknown: Vec::new(),
        num: q.num.or(p.props.num),
        ..p.props.clone()
    };
    if head.is_some() || !left.is_empty() {
        if let Some(h) = head.as_ref().and_then(Block::as_paragraph) {
            let new = tx.mark_new(&left, at.offset, para::flatten(h));
            left.extend(new);
        }
        let mut q = para::with_atoms(&p, left);
        if let (false, Some(h)) = (keep_para_props, head.as_ref().and_then(Block::as_paragraph)) {
            q.props = h.props.clone();
        }
        tx.new_mark(&mut q.props);
        out.push(Block::Paragraph(q));
    }
    for mut b in blocks {
        if let (Block::Paragraph(q), true) = (&mut b, keep_para_props) {
            q.props = own(&q.props);
        }
        unmark(std::slice::from_mut(&mut b), mark.as_ref());
        out.push(b);
    }
    let mut caret = 0;
    if let Some(t) = tail.as_ref().and_then(Block::as_paragraph) {
        let mut last = tx.mark_new(&[], 0, para::flatten(t));
        caret = para::len(&last);
        let props = if keep_para_props {
            own(&t.props)
        } else if how.whole && para::len(&right) == 0 {
            t.props.clone()
        } else {
            p.props.clone()
        };
        last.extend(right);
        out.push(Block::Paragraph(Paragraph {
            props,
            runs: para::rebuild(last),
            src: None,
        }));
    } else {
        // Also an empty rest: a paragraph follows (as measured on the reference).
        out.push(Block::Paragraph(para::with_atoms(&p, right)));
    }
    let mut to = container.clone();
    to.push(index + out.len() - 1);
    tx.push(Op::Blocks {
        path: container,
        index,
        remove: vec![Block::Paragraph(p)],
        insert: out,
    })?;
    let id = body_paragraphs(tx.doc)
        .iter()
        .position(|p| *p == to)
        .ok_or(EditError::BadPath)?;
    Ok(Selection::caret(Pos::new(id, caret)))
}

/// Pasted blocks are nobody's old revision; with `mark` they are inserted by it (§17.13.5.18 ins,
/// §17.13.5.16 on paragraph marks, §17.13.5.19 on rows).
pub(crate) fn unmark(blocks: &mut [Block], mark: Option<&RevMark>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                p.props.mark_ins = mark.cloned();
                p.props.mark_del = None;
                p.props.change = None;
                for r in &mut p.runs {
                    r.props = r.props.clone().without_revisions();
                    r.props.ins = mark.cloned();
                }
            }
            Block::Table(t) => {
                for r in &mut t.rows {
                    r.props.ins = mark.cloned();
                    for c in &mut r.cells {
                        unmark(&mut c.blocks, mark);
                    }
                }
            }
            Block::Opaque(_) => {}
        }
    }
}

#[cfg(test)]
#[path = "clip_tests.rs"]
mod tests;
