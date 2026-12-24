//! Comments leaving a document in parts (BlueReader round 24, Comment › Export): the selected
//! comments as FDF (ISO 32000-1 §12.7.8) and the text under highlights, page by page.
use crate::annot::{quads, AnnotKind};
use crate::interp::apply;
use crate::{Annot, PdfDocument, TextLayer};

impl PdfDocument {
    /// The areas `a` marks (page points: left, top, right, bottom), one per `/QuadPoints`
    /// quadrilateral (§12.5.6.10); its whole box without any.
    #[must_use]
    pub fn marked_areas(&self, a: &Annot) -> Vec<[f32; 4]> {
        let areas = || -> Option<Vec<[f32; 4]>> {
            let info = self.pages.get(a.page)?;
            let base = crate::page_matrix(info.crop, info.rotate);
            let d = self.doc.get_dictionary(a.id?).ok()?;
            let v: Vec<[f32; 4]> = quads(&self.doc, d)
                .iter()
                .map(|q| {
                    let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                    for p in q.chunks_exact(2) {
                        let (x, y) = apply(base, p[0], p[1]);
                        r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)];
                    }
                    r
                })
                .collect();
            (!v.is_empty()).then_some(v)
        };
        areas().unwrap_or_else(|| vec![a.rect])
    }

    /// The characters of `layer` (the page of `a`) whose middle lies under `a`; a new marked
    /// line starts a new word.
    #[must_use]
    pub fn marked_text(&self, a: &Annot, layer: &TextLayer) -> String {
        let mut out = String::new();
        for r in self.marked_areas(a) {
            let line: String = layer
                .chars()
                .iter()
                .filter(|c| {
                    let (x, y) = (
                        f32::midpoint(c.rect[0], c.rect[2]),
                        f32::midpoint(c.rect[1], c.rect[3]),
                    );
                    x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3]
                })
                .map(|c| c.text.as_str())
                .collect();
            let line = line.trim();
            if !line.is_empty() {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(line);
            }
        }
        out
    }

    /// The document's highlights in page order.
    #[must_use]
    pub fn highlights(&self) -> Vec<Annot> {
        let mut v: Vec<Annot> = self
            .annotations()
            .into_iter()
            .filter(|a| a.kind == AnnotKind::Highlight)
            .collect();
        v.sort_by(|a, b| {
            a.page
                .cmp(&b.page)
                .then(a.rect[1].total_cmp(&b.rect[1]))
                .then(a.rect[0].total_cmp(&b.rect[0]))
        });
        v
    }
}
