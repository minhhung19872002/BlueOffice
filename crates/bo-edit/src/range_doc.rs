//! The selected part of a document as a document of its own (CORE-PRINT-001, Print
//! Selection): the paragraphs of the range, cut at its ends, inside their tables and
//! sections, without headers and footers. Styles, lists, notes and pictures stay.

use crate::{para, Selection, Session};
use bo_model::{Block, Document, HeaderFooter, Paragraph};

/// Paragraph ids kept, with the byte range of each.
struct Keep {
    /// In document order, each in paragraphs of its own.
    ranges: Vec<Selection>,
    next: usize,
}

impl Keep {
    /// The paragraph, cut to the range; `None` when it is outside.
    fn paragraph(&mut self, p: &Paragraph) -> Option<Paragraph> {
        let id = self.next;
        self.next += 1;
        let r = self
            .ranges
            .iter()
            .find(|r| (r.anchor.para..=r.focus.para).contains(&id))?;
        let (from, to) = (r.anchor, r.focus);
        let atoms = para::flatten(p);
        let len = para::len(&atoms);
        let s = if id == from.para { from.offset } else { 0 };
        let e = if id == to.para { to.offset } else { len };
        // A range that ends before the first character of a paragraph leaves it out.
        if id == to.para && e == 0 && id > from.para {
            return None;
        }
        if s == 0 && e >= len {
            return Some(p.clone());
        }
        let mut q = para::with_atoms(p, para::slice(&atoms, s, e));
        q.src = None;
        Some(q)
    }

    fn blocks(&mut self, blocks: &[Block]) -> Vec<Block> {
        let mut out = Vec::new();
        for b in blocks {
            match b {
                Block::Paragraph(p) => out.extend(self.paragraph(p).map(Block::Paragraph)),
                Block::Table(t) => {
                    let mut t = t.clone();
                    let mut rows = Vec::new();
                    for mut r in std::mem::take(&mut t.rows) {
                        let mut any = false;
                        for c in &mut r.cells {
                            let kept = self.blocks(&c.blocks);
                            any |= !kept.is_empty();
                            // §17.4.66 tc: a cell holds at least one paragraph.
                            c.blocks = if kept.is_empty() {
                                vec![Block::Paragraph(Paragraph::default())]
                            } else {
                                kept
                            };
                        }
                        if any {
                            rows.push(r);
                        }
                    }
                    if !rows.is_empty() {
                        t.rows = rows;
                        out.push(Block::Table(t));
                    }
                }
                Block::Opaque(_) => {}
            }
        }
        out
    }
}

impl Session {
    /// The content of `range` as a document; `None` when nothing is selected.
    pub fn range_document(&self, range: Selection) -> Option<Document> {
        let (a, b) = range.ordered();
        if a == b {
            return None;
        }
        let mut keep = Keep {
            ranges: self.selected_parts(range).ranges,
            next: 0,
        };
        let mut doc = self.doc().clone();
        for s in &mut doc.sections {
            s.blocks = keep.blocks(&s.blocks);
            s.headers = HeaderFooter::default();
            s.footers = HeaderFooter::default();
            s.title_page = false;
        }
        doc.sections.retain(|s| !s.blocks.is_empty());
        (!doc.sections.is_empty()).then_some(doc)
    }
}
