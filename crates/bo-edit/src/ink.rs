//! Drawing objects put into, replaced in and taken out of the text at given places, whatever is
//! selected: hand drawing (ink, [`bo_model::ink`]) goes on while the caret stays where it was.
//! Drawing is not text: it is not recorded as a tracked change.

use crate::ops::Op;
use crate::para::{self, Atom};
use crate::{Pos, Result, Selection, Session};
use bo_model::{Image, RunContent, RunProps};
use std::sync::Arc;

/// What becomes of the object at a place of the text.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawingChange {
    /// Its body paragraph and index-text offset.
    pub at: (usize, usize),
    /// The objects in its place; none takes it out.
    pub to: Vec<Image>,
}

/// Length of an object in the index text.
fn object_len() -> usize {
    bo_model::index::OBJECT.len_utf8()
}

/// Where offset `at` is after the ranges of `edits` (start, old length, new length; ascending)
/// were replaced.
fn moved(at: usize, edits: &[(usize, usize, usize)]) -> usize {
    let mut shift = 0_isize;
    for &(start, old, new) in edits {
        if start + old <= at {
            shift += new as isize - old as isize;
        } else if start < at {
            return start.saturating_add_signed(shift);
        }
    }
    at.saturating_add_signed(shift)
}

fn moved_selection(sel: Selection, para: usize, edits: &[(usize, usize, usize)]) -> Selection {
    let m = |p: Pos| {
        if p.para == para {
            Pos::new(para, moved(p.offset, edits))
        } else {
            p
        }
    };
    Selection {
        anchor: m(sel.anchor),
        focus: m(sel.focus),
    }
}

impl Session {
    /// Put `img` at the start of body paragraph `para`, adding the media `part` (one undo
    /// step). The selection stays on the same text.
    pub fn insert_drawing(
        &mut self,
        para: usize,
        img: Image,
        part: Option<(String, Arc<Vec<u8>>)>,
    ) -> Result<()> {
        self.edit(|tx, sel| {
            if let Some((name, bytes)) = part {
                tx.push(Op::Media {
                    name,
                    old: None,
                    new: Some(bytes),
                })?;
            }
            let (path, p, mut atoms) = tx.atoms(para)?;
            // A run of its own: outside the control, link or hidden text the paragraph starts with.
            atoms.insert(0, (RunProps::default(), RunContent::Image(Box::new(img))));
            tx.replace_para(&path, para::with_atoms(&p, atoms))?;
            Ok(moved_selection(sel, para, &[(0, 0, object_len())]))
        })?;
        Ok(())
    }

    /// Replace or take out drawing objects, adding the media `parts` (one undo step). The
    /// selection stays on the same text. Returns how many objects were found.
    pub fn change_drawings(
        &mut self,
        changes: Vec<DrawingChange>,
        parts: Vec<(String, Arc<Vec<u8>>)>,
    ) -> Result<usize> {
        let mut found = 0;
        self.edit(|tx, sel| {
            let mut sel = sel;
            for (name, bytes) in parts {
                tx.push(Op::Media {
                    name,
                    old: None,
                    new: Some(bytes),
                })?;
            }
            let mut by_para: std::collections::BTreeMap<
                usize,
                std::collections::BTreeMap<usize, Vec<Image>>,
            > = std::collections::BTreeMap::new();
            for c in changes {
                by_para.entry(c.at.0).or_default().insert(c.at.1, c.to);
            }
            for (id, mut at) in by_para {
                let (path, p, atoms) = tx.atoms(id)?;
                let mut out: Vec<Atom> = Vec::with_capacity(atoms.len());
                let mut edits = Vec::new();
                let mut off = 0;
                for (props, item) in atoms {
                    let l = para::atom_len(&item);
                    match at.remove(&off) {
                        Some(new) if matches!(item, RunContent::Image(_)) => {
                            found += 1;
                            edits.push((off, l, new.len() * object_len()));
                            let props = RunProps {
                                ins: None,
                                del: None,
                                ..props
                            };
                            out.extend(
                                new.into_iter()
                                    .map(|i| (props.clone(), RunContent::Image(Box::new(i)))),
                            );
                        }
                        _ => out.push((props, item)),
                    }
                    off += l;
                }
                if !edits.is_empty() {
                    tx.replace_para(&path, para::with_atoms(&p, out))?;
                    sel = moved_selection(sel, id, &edits);
                }
            }
            Ok(sel)
        })?;
        Ok(found)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use bo_model::{Anchor, Block, Document, Emu, ParaProps, Paragraph, Run, Section};

    fn image(name: &str) -> Image {
        Image {
            media: name.into(),
            width: Emu(127_000),
            height: Emu(127_000),
            anchor: Some(Anchor::default()),
            crop: None,
            rotation: 0,
            description: String::new(),
            shape: None,
            format: None,
            ole: None,
            label: None,
            src: None,
        }
    }

    fn session(text: &str) -> Session {
        Session::new(Document {
            sections: vec![Section::new(vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run::text(text, RunProps::default())],
            ))])],
            ..Document::default()
        })
    }

    #[test]
    fn the_selection_stays_on_its_text() {
        let mut s = session("Hello");
        s.set_track_changes(true);
        s.set_selection(Selection {
            anchor: Pos::new(0, 1),
            focus: Pos::new(0, 3),
        });
        let part = |n: &str| Some((n.to_owned(), Arc::new(vec![1])));
        s.insert_drawing(0, image("/word/ink/ink1.xml"), part("/word/ink/ink1.xml"))
            .unwrap();
        s.insert_drawing(0, image("/word/ink/ink2.xml"), part("/word/ink/ink2.xml"))
            .unwrap();
        let l = object_len();
        assert_eq!(s.selection().ordered().0.offset, 1 + 2 * l);
        assert_eq!(s.selection().ordered().1.offset, 3 + 2 * l);
        // Not a tracked change.
        let p = bo_model::index::para_by_id(s.doc(), 0).unwrap();
        assert!(p.runs.iter().all(|r| r.props.ins.is_none()));
        // One object goes, the other becomes two: the text stays selected.
        let n = s
            .change_drawings(
                vec![
                    DrawingChange {
                        at: (0, 0),
                        to: vec![],
                    },
                    DrawingChange {
                        at: (0, l),
                        to: vec![image("a"), image("b")],
                    },
                    DrawingChange {
                        at: (0, 2 * l + 1),
                        to: vec![],
                    },
                ],
                vec![],
            )
            .unwrap();
        assert_eq!(n, 2, "text is not an object");
        assert_eq!(s.drawing(0, 0).unwrap().media, "a");
        assert_eq!(s.drawing(0, l).unwrap().media, "b");
        assert_eq!(s.selection().ordered().0.offset, 1 + 2 * l);
        assert!(s.undo());
        assert_eq!(s.drawing(0, 0).unwrap().media, "/word/ink/ink2.xml");
        assert!(s.undo() && s.undo());
        assert!(s.drawing(0, 0).is_none());
        assert_eq!(s.selection().ordered().0.offset, 1);
    }
}
