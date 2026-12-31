//! Compare the open document with another one (prompt §7.1 "So sánh"): the other one's content is
//! made ready for this document as a paste is (its styles, lists and pictures come along), then
//! the document takes the differences as tracked changes, in one undo step.

use crate::blocks::for_each_paragraph_mut;
use crate::compare::{compare, CompareOptions};
use crate::parcel::Added;
use crate::{revisions, ClipBlocks, Op, Result, Selection, Session};
use bo_model::{Block, Document, NumRef, Numbering};

/// Every list of blocks of `d`, always in the same order.
fn lists(d: &mut Document) -> Vec<&mut Vec<Block>> {
    let mut out = Vec::new();
    for s in &mut d.sections {
        out.push(&mut s.blocks);
        for h in [&mut s.headers, &mut s.footers] {
            out.extend(
                [&mut h.default, &mut h.first, &mut h.even]
                    .into_iter()
                    .flatten(),
            );
        }
    }
    out.extend(d.footnotes.values_mut());
    out.extend(d.endnotes.values_mut());
    out.extend(d.comments.iter_mut().map(|c| &mut c.blocks));
    out
}

/// `d` with every tracked change accepted, in the notes, headers and comments too.
fn accepted(d: &Document) -> Document {
    let mut out = d.clone();
    if !revisions::list(d).is_empty() {
        for l in lists(&mut out) {
            *l = revisions::resolve_blocks(l, &|_| true, true);
        }
    }
    out
}

/// The numbers of the paragraphs in `d`, in order.
fn numbers(d: &mut Document) -> Vec<Option<NumRef>> {
    let mut out = Vec::new();
    for l in lists(d) {
        for_each_paragraph_mut(l, &mut |p| out.push(p.props.num));
    }
    out
}

/// Both documents have the same list under `id`.
fn same_list(a: &Numbering, b: &Numbering, id: i32) -> bool {
    let of = |n: &Numbering| {
        let num = n.nums.iter().find(|x| x.id == id)?.clone();
        let def = n.abstracts.iter().find(|x| x.id == num.abstract_id)?;
        let levels: Vec<_> = (def.levels.iter())
            .map(|l| (l.format.clone(), l.text.clone(), l.start))
            .collect();
        Some((num.start_overrides, levels))
    };
    of(a).is_some_and(|x| of(b) == Some(x))
}

impl Session {
    /// `other` with its content as this document would have it, and what that adds to this one.
    fn brought_here(&self, other: &Document) -> (Document, Added) {
        let mut doc = other.clone();
        let was = numbers(&mut doc);
        let mut from = Session::new(Document::default());
        from.doc = other.clone();
        from.set_clip_key("compared");
        // A clip keeps lists of blocks apart as its notes.
        let mut clip = ClipBlocks::default();
        for (i, l) in (0..).zip(lists(&mut doc)) {
            clip.footnotes.insert(i, std::mem::take(l));
        }
        from.pack(&mut clip);
        let mut added = self.unpack(&mut clip, false);
        self.take_pasted_other();
        self.take_left_out();
        for (l, new) in lists(&mut doc)
            .into_iter()
            .zip(clip.footnotes.into_values())
        {
            *l = new;
        }
        // A list both documents have is one list.
        let mut was = was.into_iter();
        let mut own = false;
        let numbering = &self.doc.numbering;
        for l in lists(&mut doc) {
            for_each_paragraph_mut(l, &mut |p| {
                let old = was.next().flatten();
                match old {
                    Some(n) if same_list(numbering, &other.numbering, n.num_id) => {
                        p.props.num = Some(n);
                    }
                    Some(n) => own |= n.num_id != 0,
                    None => {}
                }
            });
        }
        own |= added.styles.is_some();
        added.numbering = added.numbering.filter(|_| own);
        (doc, added)
    }

    /// Compare with `other`, the original, or with `revised` the later version: this document
    /// becomes the later one with its differences from the original as tracked changes by the
    /// session's author (one undo step). Changes that are tracked already count as accepted.
    /// Returns the number of revisions made.
    pub fn compare_with(
        &mut self,
        other: &Document,
        revised: bool,
        options: &CompareOptions,
    ) -> Result<usize> {
        let (other, added) = self.brought_here(&accepted(other));
        let here = accepted(&self.doc);
        let (old, new) = if revised {
            (&here, &other)
        } else {
            (&other, &here)
        };
        let first = revisions::max_id(&self.doc).max(self.id_floor);
        let author = self.author.clone();
        let mut out = compare(old, new, &author, self.clock.clone(), first, options);
        let made = revisions::list(&out).len();
        let caret = self.selection.ordered().0;
        // Page set-up and columns stay those of this document.
        for (s, own) in out.sections.iter_mut().zip(&self.doc.sections) {
            let kept = own.clone();
            let new = std::mem::replace(s, kept);
            s.blocks = new.blocks;
            s.headers = new.headers;
            s.footers = new.footers;
        }
        let same = out.sections == self.doc.sections
            && out.footnotes == self.doc.footnotes
            && out.endnotes == self.doc.endnotes
            && out.comments == self.doc.comments;
        if same {
            return Ok(made);
        }
        self.edit(|tx, _| {
            added.push(tx)?;
            for (endnote, new) in [(false, out.footnotes), (true, out.endnotes)] {
                let old = if endnote {
                    tx.doc.endnotes.clone()
                } else {
                    tx.doc.footnotes.clone()
                };
                if old != new {
                    tx.push(Op::Notes { endnote, old, new })?;
                }
            }
            if out.comments != tx.doc.comments {
                let old = tx.doc.comments.clone();
                tx.push(Op::Comments {
                    old,
                    new: out.comments,
                })?;
            }
            let heads = |s: &[bo_model::Section]| -> Vec<_> {
                s.iter()
                    .map(|s| (s.headers.clone(), s.footers.clone()))
                    .collect()
            };
            if heads(&out.sections) == heads(&tx.doc.sections) {
                for (si, s) in out.sections.iter().enumerate() {
                    tx.set_section_blocks(si, &s.blocks)?;
                }
            } else {
                let remove = tx.doc.sections.clone();
                tx.push(Op::Sections {
                    index: 0,
                    remove,
                    insert: out.sections,
                })?;
            }
            Ok(Selection::caret(caret))
        })?;
        let c = self.clamp(caret);
        self.selection = Selection::caret(c);
        if let Some(t) = self.undo.last_mut() {
            t.after = self.selection;
        }
        Ok(made)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "compare_with_tests.rs"]
mod tests;
