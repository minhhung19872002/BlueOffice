//! Cut and paste, and drag and drop, as tracked moves (DOC-REVIEW-002).
//!
//! In track-changes mode cutting text marks it deleted (ECMA-376 Part 1, §17.13.5.14 del) and
//! pasting marks it inserted (§17.13.5.18 ins). When what is pasted is what was cut, the two are
//! one move: the text at its old place becomes moveFrom (§17.13.5.22), the pasted text moveTo
//! (§17.13.5.25), tied by a pair of named ranges (§17.13.5.23–27) as in [`crate::moves`]. Only
//! the first paste of a cut is its move; later ones are insertions.

use crate::moves::{move_groups, range_end, range_start};
use crate::para::{self, Atom};
use crate::{Pos, Result, Selection, Session};
use bo_model::index::{body_paragraphs, item_text, para_at};
use bo_model::{Block, Paragraph, RevMark, RunProps};

/// Text cut in track-changes mode: its clipboard content and the revision that deletes it.
#[derive(Debug, Clone)]
pub(crate) struct TrackedCut {
    internal: String,
    id: i32,
}

/// Text of atoms, objects included.
fn text_of<'a>(atoms: impl IntoIterator<Item = &'a Atom>) -> String {
    atoms
        .into_iter()
        .filter(|a| para::atom_len(&a.1) > 0)
        .map(|a| item_text(&a.1))
        .collect()
}

fn deleted_as(props: &RunProps, id: i32) -> bool {
    props
        .del
        .as_ref()
        .is_some_and(|m| m.info.id == id && !m.moved)
}

/// The paragraphs of clipboard blocks without what was already deleted in them.
fn live_paras(blocks: Vec<Block>) -> Vec<Vec<Atom>> {
    blocks
        .into_iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(without_deleted(&p)),
            _ => None,
        })
        .collect()
}

/// The content of `p` that is not a tracked deletion: pasting never brings deleted text back.
pub(crate) fn without_deleted(p: &Paragraph) -> Vec<Atom> {
    para::flatten(p)
        .into_iter()
        .filter(|a| a.0.del.is_none())
        .collect()
}

impl Session {
    /// Remember the cut that made the revisions above `before` (none when the text cut was the
    /// author's own insertion, which is really removed).
    pub(crate) fn remember_cut(&mut self, internal: &str, before: i32) {
        self.last_cut = None;
        if !self.track {
            return;
        }
        let id = body_paragraphs(&self.doc)
            .iter()
            .filter_map(|path| para_at(&self.doc, path))
            .flat_map(|p| {
                p.runs
                    .iter()
                    .filter_map(|r| r.props.del.as_ref())
                    .chain(&p.props.mark_del)
            })
            .map(|m| m.info.id)
            .find(|id| *id > before);
        self.last_cut = id.map(|id| TrackedCut {
            internal: internal.to_owned(),
            id,
        });
    }

    /// The text of the deletion `id`, paragraph marks as `\n`, while all of it is still there.
    fn deletion_text(&self, id: i32) -> String {
        let mut out = String::new();
        for path in body_paragraphs(&self.doc) {
            let Some(p) = para_at(&self.doc, &path) else {
                continue;
            };
            out.push_str(&text_of(
                para::flatten(p).iter().filter(|a| deleted_as(&a.0, id)),
            ));
            if p.props
                .mark_del
                .as_ref()
                .is_some_and(|m| m.info.id == id && !m.moved)
            {
                out.push('\n');
            }
        }
        out
    }

    /// `internal` was just pasted, ending at the caret: when it is the last cut, the deletion
    /// and the insertion become one tracked move, in the undo step of the paste (`depth`: the
    /// history before it).
    pub(crate) fn link_paste_to_cut(&mut self, internal: &str, depth: usize) -> Result<()> {
        let Some(cut) = self
            .last_cut
            .as_ref()
            .filter(|c| self.track && c.internal == internal)
        else {
            return Ok(());
        };
        let id = cut.id;
        let blocks = crate::paste::clip_blocks(internal)?;
        // Tables and whole controls are a deletion and an insertion.
        if !crate::clip::flows(&blocks) {
            return Ok(());
        }
        let clip = live_paras(blocks);
        let text = clip.iter().map(text_of).collect::<Vec<_>>().join("\n");
        if text.is_empty() || self.deletion_text(id) != text {
            return Ok(());
        }
        let end = self.selection.focus;
        let last = clip.len() - 1;
        let Some(first_para) = end.para.checked_sub(last) else {
            return Ok(());
        };
        // The first pasted paragraph ends its paragraph, unless it is the only one.
        let first_end = if last == 0 {
            end.offset
        } else {
            self.para_text(first_para).map_or(0, |t| t.len())
        };
        let Some(offset) = first_end.checked_sub(para::len(&clip[0])) else {
            return Ok(());
        };
        let start = Pos::new(first_para, offset);
        self.link_move(id, start, end)?;
        self.merge_history_since(depth);
        Ok(())
    }

    /// Make the deletion `id` and the insertion `start..end` the two halves of a move.
    fn link_move(&mut self, id: i32, start: Pos, end: Pos) -> Result<Selection> {
        let names = move_groups(&self.doc);
        self.edit(|tx, sel| {
            let Some(tr) = tx.track.as_mut() else {
                return Ok(sel);
            };
            tr.next_id = tr.next_id.max(names.max_marker_id());
            let to = RevMark {
                moved: true,
                ..tr.mark()
            };
            let from_range = tr.mark().info.id;
            let to_range = tr.mark().info.id;
            let mut name = format!("move{id}");
            while names.by_name.contains_key(&name) {
                name.push('_');
            }
            let paths = tx.paths();
            let bare = RunProps::default;

            // The new place.
            for pid in start.para..=end.para {
                let (path, p, mut atoms) = tx.atoms(pid)?;
                let l = para::len(&atoms);
                let a = if pid == start.para { start.offset } else { 0 };
                let b = if pid == end.para { end.offset } else { l };
                let i = para::split_at(&mut atoms, a);
                let mut j = para::split_at(&mut atoms, b).max(i);
                for (props, item) in &mut atoms[i..j] {
                    if para::atom_len(item) > 0 {
                        props.ins = Some(to.clone());
                    }
                }
                if pid == end.para {
                    atoms.insert(j, (bare(), range_end("moveToRangeEnd", to_range)));
                    j += 1;
                }
                debug_assert!(j <= atoms.len());
                if pid == start.para {
                    atoms.insert(
                        i,
                        (
                            bare(),
                            range_start("moveToRangeStart", to_range, &name, &to),
                        ),
                    );
                }
                let mut q = para::with_atoms(&p, atoms);
                if pid < end.para {
                    q.props.mark_ins = Some(to.clone());
                }
                tx.replace_para(&path, q)?;
            }

            // The old place: from the first paragraph with a part of the deletion to the last.
            let mut touched = Vec::new();
            for path in &paths {
                let Some(p) = para_at(tx.doc, path) else {
                    continue;
                };
                let hit = p.runs.iter().any(|r| deleted_as(&r.props, id))
                    || p.props.mark_del.as_ref().is_some_and(|m| m.info.id == id);
                if hit {
                    touched.push(path.clone());
                }
            }
            let n = touched.len();
            for (k, path) in touched.iter().enumerate() {
                let p = crate::para_clone(tx.doc, path)?;
                let mut atoms = para::flatten(&p);
                let mut from: Option<RevMark> = p.props.mark_del.clone();
                for a in &mut atoms {
                    if deleted_as(&a.0, id) {
                        if let Some(m) = a.0.del.as_mut() {
                            m.moved = true;
                            from = Some(m.clone());
                        }
                    }
                }
                let is_ours = |a: &Atom| a.0.del.as_ref().is_some_and(|m| m.info.id == id);
                let i = atoms.iter().position(is_ours).unwrap_or(atoms.len());
                let mark = p.props.mark_del.as_ref().is_some_and(|m| m.info.id == id);
                if k + 1 == n {
                    // With its paragraph mark moved too, the range ends with the paragraph.
                    let at = if mark {
                        atoms.len()
                    } else {
                        atoms.iter().rposition(is_ours).map_or(i, |x| x + 1)
                    };
                    atoms.insert(at, (bare(), range_end("moveFromRangeEnd", from_range)));
                }
                if let (0, Some(m)) = (k, &from) {
                    let m = range_start("moveFromRangeStart", from_range, &name, m);
                    atoms.insert(i, (bare(), m));
                }
                let mut q = para::with_atoms(&p, atoms);
                if mark {
                    if let Some(m) = q.props.mark_del.as_mut() {
                        m.moved = true;
                    }
                }
                tx.replace_para(path, q)?;
            }
            Ok(sel)
        })
    }
}

#[cfg(test)]
#[path = "text_moves_tests.rs"]
mod tests;
