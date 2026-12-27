//! Section breaks that are copied and pasted (ECMA-376 Part 1, §17.6.18 sectPr), as measured on
//! the reference: a break ends its section, so the text before it brings its page setup, columns,
//! headers and footers, and the text after the last break keeps those of the place it is pasted.
//! The first section goes on where the section it is pasted into started.

use crate::clip_cells::How;
use crate::row_controls::{renumber, ControlIds};
use crate::section::{effective_hf, hf_slot_mut, HfVariant};
use crate::table_delete::{is_para, join, rest_of, End};
use crate::{id_of, ClipBlocks, EditError, Op, Pos, Result, Selection, Session, Tx};
use bo_model::index::para_path;
use bo_model::{Block, Document, HfParts, Paragraph, Section};
use serde::{Deserialize, Serialize};

const VARIANTS: [HfVariant; 3] = [HfVariant::Default, HfVariant::First, HfVariant::Even];

/// A copied section break.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ClipSection {
    /// Paragraphs of the content up to and with the one that holds the break.
    paras: usize,
    /// The section it ends, without its text.
    pub(crate) section: Section,
    /// Parts its headers and footers were read from, for a copy within the document.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    parts: Vec<(bool, String, String)>,
}

impl ClipSection {
    /// Every header and footer.
    pub(crate) fn lists(&mut self) -> impl Iterator<Item = &mut Vec<Block>> {
        let s = &mut self.section;
        [&mut s.headers, &mut s.footers]
            .into_iter()
            .flat_map(|h| [&mut h.default, &mut h.first, &mut h.even])
            .flatten()
    }

    /// Its headers and footers go on using the parts they were read from.
    pub(crate) fn keep_parts(&mut self) {
        self.section.hf_parts = HfParts(std::mem::take(&mut self.parts));
    }
}

/// Gives `s` the headers and footers section `si` of `doc` shows (§17.10.5: one that is not
/// there is that of the section before), so that they stay when others come before it.
fn own_headers(doc: &Document, si: usize, s: &mut Section) {
    for header in [true, false] {
        for v in VARIANTS {
            let set = if header {
                &mut s.headers
            } else {
                &mut s.footers
            };
            let slot = hf_slot_mut(set, v);
            if slot.is_none() {
                *slot = effective_hf(doc, si, header, v);
            }
        }
    }
}

/// Deletes from `a` in section `pa[0]` to `b` in a later one: the text left is in the later
/// section, as the breaks between them are gone; of a table at an end the rows from (or up to)
/// that end go. `None`: both ends are in one section.
pub(crate) fn delete_across(
    tx: &mut Tx<'_>,
    a: Pos,
    pa: &[usize],
    b: Pos,
    pb: &[usize],
) -> Result<Option<Pos>> {
    let (&[sa, ia, ..], &[sb, ib, ..]) = (pa, pb) else {
        return Err(EditError::BadPath);
    };
    if sa >= sb {
        return Ok(None);
    }
    let old = tx.doc.sections.get(sa..=sb).ok_or(EditError::BadPath)?;
    let (first, last) = (&old[0], &old[old.len() - 1]);
    let block = |s: &Section, i: usize| s.blocks.get(i).cloned().ok_or(EditError::BadPath);
    let mut head = rest_of(&block(first, ia)?, pa.get(2), End::Start(a.offset))?;
    let tail = rest_of(&block(last, ib)?, pb.get(2), End::Stop(b.offset))?;
    if a.offset == 0 && is_para(head.as_ref()) {
        // Text before a break stays a paragraph of its own; without any, none does.
        head = None;
    }
    let mut blocks = first.blocks.get(..ia).ok_or(EditError::BadPath)?.to_vec();
    let (middle, at) = join(head, tail);
    let at = ia + at;
    blocks.extend(middle);
    blocks.extend(
        last.blocks
            .get(ib + 1..)
            .unwrap_or_default()
            .iter()
            .cloned(),
    );
    let mut new = Section {
        blocks,
        ..last.clone()
    };
    own_headers(tx.doc, sb, &mut new);
    let remove = old.to_vec();
    tx.push(Op::Sections {
        index: sa,
        remove,
        insert: vec![new],
    })?;
    let id = id_of(tx.doc, &vec![sa, at]).ok_or(EditError::BadPath)?;
    Ok(Some(Pos::new(id, if pa.len() == 2 { a.offset } else { 0 })))
}

impl Session {
    /// The section breaks in the selection go into `out`, whose blocks are its content.
    pub(crate) fn copy_sections(&self, out: &mut ClipBlocks) {
        let (a, b) = self.selection.ordered();
        let (Some(pa), Some(pb)) = (para_path(&self.doc, a.para), para_path(&self.doc, b.para))
        else {
            return;
        };
        let mut paras = 0;
        for si in pa[0]..pb[0] {
            let Some(s) = self.doc.sections.get(si) else {
                return;
            };
            let from = if si == pa[0] { pa[1] } else { 0 };
            let whole = s.blocks.iter().skip(from);
            paras += whole.filter(|b| b.as_paragraph().is_some()).count();
            let mut section = Section {
                blocks: Vec::new(),
                src: None,
                change: None,
                ..s.clone()
            };
            own_headers(&self.doc, si, &mut section);
            let mut c = ClipSection {
                paras,
                parts: s.hf_parts.0.clone(),
                section,
            };
            for b in c.lists() {
                crate::clip::tidy_note(b);
            }
            out.sections.push(c);
        }
    }

    /// Paste `blocks` with the section breaks in them; within a table or a header the text
    /// goes in without them.
    pub(crate) fn paste_sections(
        &mut self,
        mut blocks: Vec<Block>,
        sections: Vec<ClipSection>,
        merge: bool,
        how: How,
    ) -> Result<Selection> {
        let at = self.selection.ordered().0;
        let in_body = |s: &Session, p: Pos| para_path(&s.doc, p.para).is_some_and(|p| p.len() == 2);
        if sections.is_empty()
            || self.main_names.is_some()
            || !in_body(self, at)
            || !in_body(self, self.selection.ordered().1)
        {
            return self.paste_as(blocks, merge, how);
        }
        self.leave_floating_object();
        let depth = self.history_len();
        let res = (|| {
            self.edit(|tx, sel| {
                let (a, b) = sel.ordered();
                Ok(Selection::caret(tx.delete_range(a, b)?))
            })?;
            let mut done = 0;
            for mut c in sections {
                let mut seen = done;
                let end = blocks.iter().position(|b| {
                    seen += usize::from(b.as_paragraph().is_some());
                    seen >= c.paras
                });
                let Some(end) = end else { break };
                done = seen;
                let rest = blocks.split_off(end + 1);
                let part = std::mem::replace(&mut blocks, rest);
                let mut ids = ControlIds::new(&self.doc, self.id_seed);
                for b in c.lists() {
                    crate::clip::tidy_note(b);
                    renumber(b, &mut ids, true);
                }
                self.end_section(c.section)?;
                let whole = How { whole: true, ..how };
                self.paste_as(part, merge, whole)?;
                // On to the text after the break.
                let id = self.selection.focus.para + 1;
                self.set_selection(Selection::caret(Pos::new(id, 0)));
            }
            if blocks.is_empty() {
                return Ok(self.selection);
            }
            self.paste_as(blocks, merge, how)
        })();
        self.merge_history_since(depth);
        if res.is_err() && self.history_len() > depth {
            self.undo();
            self.redo.clear();
        }
        res
    }

    /// Ends the section at the caret there: the text before it gets the setup of `new`. The
    /// caret stays before the break.
    fn end_section(&mut self, new: Section) -> Result<Selection> {
        self.edit(|tx, sel| {
            let at = sel.focus;
            tx.split(at)?;
            let path = para_path(tx.doc, at.para).ok_or(EditError::BadPath)?;
            let &[si, bi] = path.as_slice() else {
                return Err(EditError::BadPath);
            };
            let old = tx.doc.sections.get(si).cloned().ok_or(EditError::BadPath)?;
            let mut first = Section {
                blocks: old.blocks[..=bi].to_vec(),
                break_type: old.break_type,
                src: None,
                change: None,
                ..new
            };
            let mut second = Section {
                blocks: old.blocks[bi + 1..].to_vec(),
                ..old.clone()
            };
            own_headers(tx.doc, si, &mut second);
            // One that is not there is not that of the section before either.
            for header in [true, false] {
                for v in VARIANTS {
                    let before = si.checked_sub(1);
                    let before = before.and_then(|i| effective_hf(tx.doc, i, header, v));
                    let empty = || Some(vec![Block::Paragraph(Paragraph::default())]);
                    let (a, b) = if header {
                        (&mut first.headers, &mut second.headers)
                    } else {
                        (&mut first.footers, &mut second.footers)
                    };
                    let (a, b) = (hf_slot_mut(a, v), hf_slot_mut(b, v));
                    if a.is_none() && before.is_some() {
                        *a = empty();
                    }
                    if b.is_none() && a.is_some() {
                        *b = empty();
                    }
                }
            }
            tx.push(Op::Sections {
                index: si,
                remove: vec![old],
                insert: vec![first, second],
            })?;
            Ok(Selection::caret(at))
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "clip_sections_tests.rs"]
mod tests;
