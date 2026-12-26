//! INCLUDETEXT and INCLUDEPICTURE (ECMA-376 Part 1, §17.16.5): content of a file the user
//! picked, kept as the result of the field. The field names the file only; nothing here (or
//! anywhere in the engine) opens it again, so updating fields keeps the result.

use crate::blocks::BlockTarget;
use crate::fields::{bookmark_marks, field_kind, mark_of, para_fields, Mark};
use crate::merge::rules::{complex_field, RulePart};
use crate::{para, EditError, Pos, Result, Selection, Session};
use bo_model::index::{body_paragraphs, para_at};
use bo_model::{Block, Document, Paragraph, RunContent, RunProps};

/// A field instruction's file argument.
fn file_arg(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    format!("\"{}\"", base.replace('"', "'"))
}

/// The range of bookmark `name` in the main text of `doc` (§17.13.6.2).
pub fn bookmark_range(doc: &Document, name: &str) -> Option<Selection> {
    let mut open: Option<(String, Pos)> = None;
    for (id, path) in body_paragraphs(doc).iter().enumerate() {
        let atoms = para::flatten(para_at(doc, path)?);
        for (at, start, mark) in bookmark_marks(&atoms) {
            let pos = Pos::new(id, para::len(&atoms[..at]));
            match (&open, start) {
                (None, Some(n)) if n.eq_ignore_ascii_case(name) => open = Some((mark, pos)),
                (Some((id, from)), None) if *id == mark => {
                    return Some(Selection {
                        anchor: *from,
                        focus: pos,
                    })
                }
                _ => {}
            }
        }
    }
    None
}

impl Session {
    /// The included content around the caret: its kind and range.
    fn include_at_caret(&self, kind: &str) -> Option<Selection> {
        let caret = self.selection().focus;
        // Open fields: (is an include of `kind`, start).
        let mut open: Vec<(String, Pos)> = Vec::new();
        for (id, path) in body_paragraphs(self.doc()).iter().enumerate() {
            if id > caret.para && open.is_empty() {
                return None;
            }
            let atoms = para::flatten(para_at(self.doc(), path)?);
            let mut at = 0;
            for (_, c) in &atoms {
                match mark_of(c) {
                    Some(Mark::Begin) => open.push((String::new(), Pos::new(id, at))),
                    Some(Mark::Instr(t)) => {
                        if let Some(o) = open.last_mut() {
                            o.0.push_str(&t);
                        }
                    }
                    Some(Mark::End) => {
                        if let Some((instr, start)) = open.pop() {
                            let end = Pos::new(id, at);
                            if field_kind(&instr) == kind && start <= caret && caret <= end {
                                return Some(Selection {
                                    anchor: start,
                                    focus: end,
                                });
                            }
                        }
                    }
                    _ => {}
                }
                at += para::atom_len(c);
            }
        }
        None
    }

    /// Takes the included content around the caret away: content picked again replaces it.
    fn remove_include(&mut self, kind: &str) -> Result<()> {
        let Some(range) = self.include_at_caret(kind) else {
            return Ok(());
        };
        let start = range.anchor;
        self.set_selection(range);
        if range.anchor != range.focus {
            self.delete_backward()?;
        }
        self.edit(|tx, _| {
            let (path, p, mut atoms) = tx.atoms(start.para)?;
            // Deleting text keeps the marks: they are one paragraph's field now.
            let marks = para_fields(&atoms).into_iter().find(|(instr, a, _)| {
                field_kind(instr) == kind && para::len(&atoms[..*a]) == start.offset
            });
            if let Some((_, a, b)) = marks {
                atoms.drain(a..=b);
                tx.replace_para(&path, para::with_atoms(&p, atoms))?;
            }
            Ok(Selection::caret(start))
        })?;
        Ok(())
    }

    fn as_one_step<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.end_typing();
        let depth = self.history_len();
        let r = f(self);
        if r.is_err() {
            while self.history_len() > depth {
                self.undo();
            }
        } else {
            self.merge_history_since(depth);
        }
        r
    }

    /// Insert the text of `from` — all of it, or its bookmark — as the result of an
    /// `INCLUDETEXT "name" [bookmark]` field; included text around the caret is replaced.
    pub fn include_text(
        &mut self,
        from: &Document,
        name: &str,
        bookmark: Option<&str>,
    ) -> Result<Selection> {
        let part = match bookmark {
            Some(b) => {
                let range = bookmark_range(from, b)
                    .ok_or_else(|| EditError::Unsupported("noBookmark".into()))?;
                Session::new(from.clone()).range_document(range)
            }
            None => Some(from.clone()),
        };
        let mut blocks: Vec<Block> = part
            .into_iter()
            .flat_map(|d| d.sections)
            .flat_map(|s| s.blocks)
            .filter(|b| !matches!(b, Block::Opaque(_)))
            .collect();
        if blocks.is_empty() {
            return Err(EditError::Unsupported("emptyFile".into()));
        }
        let arg = bookmark.map_or(String::new(), |b| format!(" {b}"));
        let instr = format!(" INCLUDETEXT {}{arg} ", file_arg(name));
        let mut marks = complex_field(&[RulePart::Text(instr)], "", &RunProps::default());
        let end = marks.pop().ok_or(EditError::BadPosition)?;
        // The marks go in paragraphs: a table at an end gets one before or after it.
        if !matches!(blocks.first(), Some(Block::Paragraph(_))) {
            blocks.insert(0, Block::Paragraph(Paragraph::default()));
        }
        if !matches!(blocks.last(), Some(Block::Paragraph(_))) {
            blocks.push(Block::Paragraph(Paragraph::default()));
        }
        if let Some(Block::Paragraph(p)) = blocks.first_mut() {
            marks.extend(para::flatten(p));
            *p = para::with_atoms(p, marks);
        }
        if let Some(Block::Paragraph(p)) = blocks.last_mut() {
            let mut atoms = para::flatten(p);
            atoms.push(end);
            *p = para::with_atoms(p, atoms);
        }
        let from = from.clone();
        self.as_one_step(move |s| {
            s.remove_include("INCLUDETEXT")?;
            s.insert_building_block(&from, &blocks, "content", BlockTarget::Caret)
        })
    }

    /// Takes the included picture around the caret away (before the one picked again).
    pub fn remove_included_picture(&mut self) -> Result<()> {
        self.end_typing();
        self.remove_include("INCLUDEPICTURE")
    }

    /// Makes the picture just inserted before the caret the result of an
    /// `INCLUDEPICTURE "name"` field.
    pub fn wrap_included_picture(&mut self, name: &str) -> Result<Selection> {
        let at = self.selection().ordered().1;
        let instr = format!(" INCLUDEPICTURE {} ", file_arg(name));
        self.edit(|tx, sel| {
            let (path, p, mut atoms) = tx.atoms(at.para)?;
            let k = (0..atoms.len())
                .rev()
                .find(|&i| {
                    matches!(atoms[i].1, RunContent::Image(_))
                        && para::len(&atoms[..=i]) <= at.offset
                })
                .ok_or(EditError::BadPosition)?;
            let mut marks = complex_field(&[RulePart::Text(instr)], "", &RunProps::default());
            let end = marks.pop().ok_or(EditError::BadPosition)?;
            atoms.insert(k + 1, end);
            atoms.splice(k..k, marks);
            tx.replace_para(&path, para::with_atoms(&p, atoms))?;
            Ok(sel)
        })
    }
}
