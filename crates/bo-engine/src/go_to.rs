//! Where Go To can move that the outline, the notes and the drawings do not tell: lines, tables,
//! fields and equations of the main text.

use crate::edit::EditResult;
use crate::{nav, EngineError, Result};
use bo_edit::Pos;
use bo_model::index::{body_paragraphs, is_math_xml, para_at, para_index};
use bo_model::RunContent;
use serde::Deserialize;

/// What `goToPlaces` lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum PlaceKind {
    /// Starts of the lines as laid out.
    Line,
    /// First paragraphs of the tables, nested ones included.
    Table,
    /// Fields.
    Field,
    /// Equations (§22.1.2.77 oMath).
    Equation,
}

impl crate::Engine {
    /// The places of `kind` in document order.
    pub(crate) fn go_to_places(&self, kind: PlaceKind) -> Result<Vec<Pos>> {
        let doc = self.session.as_ref().ok_or(EngineError::NoDocument)?.doc();
        let mut out: Vec<Pos> = Vec::new();
        match kind {
            PlaceKind::Line => {
                let Some(layout) = self.layout() else {
                    return Ok(out);
                };
                let mut last = None;
                for (page, l) in nav::body_lines(layout) {
                    let Some(para) = nav::body_id(l) else {
                        continue;
                    };
                    // Text beside a floating object is one line in several pieces.
                    let row = (page, para, l.baseline.to_bits());
                    if last.replace(row) != Some(row) {
                        out.push(Pos::new(para, l.start as usize));
                    }
                }
            }
            PlaceKind::Table => {
                // A table begins where a paragraph is the first of a table no earlier one was in.
                // The path of a paragraph in a cell: …, table, row, cell, block.
                let mut seen = std::collections::HashSet::new();
                for (id, path) in body_paragraphs(doc).iter().enumerate() {
                    let mut depth = path.len();
                    while depth > 2 {
                        depth -= 3;
                        if seen.insert(path[..depth].to_vec()) {
                            out.push(Pos::new(id, 0));
                        }
                    }
                }
                out.dedup();
            }
            PlaceKind::Field | PlaceKind::Equation => {
                for (id, path) in body_paragraphs(doc).iter().enumerate() {
                    let Some(p) = para_at(doc, path) else {
                        continue;
                    };
                    for s in para_index(p).1 {
                        let hit = match &p.runs[s.run].content[s.item] {
                            RunContent::Field { .. } => kind == PlaceKind::Field,
                            RunContent::Markup(r) => {
                                kind == PlaceKind::Equation && is_math_xml(&r.xml)
                            }
                            _ => false,
                        };
                        if hit {
                            out.push(Pos::new(id, s.start));
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    /// Answer of `{"cmd":"goToPlaces","kind":…}`.
    pub(crate) fn go_to_places_result(&mut self, kind: PlaceKind) -> Result<EditResult> {
        let places = self.go_to_places(kind)?;
        let mut r = self.query_result()?;
        r.places = Some(places);
        Ok(r)
    }
}
