//! Links of the document to its own pages (ISO 32000-1 §12.5.6.5 link annotations, §12.3.2
//! destinations, §12.6.4.2 go-to actions), for the Cross References panel.
use crate::{
    annot_rect, device_rect, link_target, page_matrix, resolve, LinkTarget, PdfDocument,
    RenderOptions, TextLayer,
};
use lopdf::{Dictionary, Object};

/// Pages whose links are named by the text under them; reading a page's text takes a moment.
const NAMED_PAGES: usize = 60;

/// One reference.
#[derive(Debug, Clone, PartialEq)]
pub struct CrossRef {
    /// Page the link is on and its box there (page points from the top left).
    pub page: usize,
    /// See `page`.
    pub rect: [f32; 4],
    /// Page it leads to; `None`: the place does not exist in the document.
    pub target: Option<usize>,
    /// Text under the link (empty when there is none, or it was not read).
    pub text: String,
}

/// Whether link `d` means a place in this document, found or not.
fn internal(doc: &crate::store::Document, d: &Dictionary) -> bool {
    d.has(b"Dest")
        || d.get(b"A")
            .ok()
            .and_then(|a| resolve(doc, a).as_dict().ok())
            .and_then(|a| a.get(b"S").and_then(Object::as_name).ok())
            == Some(b"GoTo")
}

impl PdfDocument {
    /// The links to pages of this document in page order, at most `limit`, and how many there
    /// are in all.
    pub fn cross_refs(&mut self, limit: usize) -> (Vec<CrossRef>, usize) {
        let mut out: Vec<CrossRef> = Vec::new();
        let mut total = 0;
        for (page, info) in self.pages.iter().enumerate() {
            let Some(annots) = self
                .doc
                .get_dictionary(info.id)
                .ok()
                .and_then(|d| resolve(&self.doc, d.get(b"Annots").ok()?).as_array().ok())
            else {
                continue;
            };
            let base = page_matrix(info.crop, info.rotate);
            for a in annots {
                let Ok(d) = resolve(&self.doc, a).as_dict() else {
                    continue;
                };
                let link = matches!(d.get(b"Subtype").and_then(Object::as_name), Ok(b"Link"));
                if !link || !internal(&self.doc, d) {
                    continue;
                }
                let Some(rect) = annot_rect(&self.doc, d) else {
                    continue;
                };
                total += 1;
                if out.len() < limit {
                    out.push(CrossRef {
                        page,
                        rect: device_rect(base, rect),
                        target: match link_target(&self.doc, d, &self.pages) {
                            Some(LinkTarget::Page { index, .. }) => Some(index),
                            _ => None,
                        },
                        text: String::new(),
                    });
                }
            }
        }
        self.name_refs(&mut out);
        (out, total)
    }

    fn name_refs(&mut self, refs: &mut [CrossRef]) {
        let mut read = 0;
        for on_page in refs.chunk_by_mut(|a, b| a.page == b.page) {
            read += 1;
            if read > NAMED_PAGES {
                return;
            }
            let Ok(p) = self.render(on_page[0].page, RenderOptions::default()) else {
                continue;
            };
            for r in on_page {
                let inside: Vec<_> = p
                    .chars
                    .iter()
                    .filter(|c| {
                        let (x, y) = (
                            f32::midpoint(c.rect[0], c.rect[2]),
                            f32::midpoint(c.rect[1], c.rect[3]),
                        );
                        x >= r.rect[0] && x <= r.rect[2] && y >= r.rect[1] && y <= r.rect[3]
                    })
                    .cloned()
                    .collect();
                let text = TextLayer::new(inside).text();
                let words: Vec<&str> = text.split_whitespace().collect();
                r.text = words.join(" ").chars().take(120).collect();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::standard_fonts;
    use crate::tests::build_pdf;

    #[test]
    fn links_inside_the_document_are_listed_with_their_text() {
        let text = "BT /F1 12 Tf 20 150 Td (See chapter two) Tj ET";
        let content = format!("<< /Length {} >>\nstream\n{text}\nendstream", text.len());
        let link = |y: u32, to: &str| {
            format!(
                "<< /Type /Annot /Subtype /Link /Rect [18 {y} 120 {}] {to} >>",
                y + 16
            )
        };
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R /Dests << /here [4 0 R /Fit] >> >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 5 0 R \
             /Annots [7 0 R 8 0 R 9 0 R 10 0 R] /Resources << /Font << /F1 6 0 R >> >> >>"
                .to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>".to_owned(),
            content,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
            link(146, "/Dest /here"),
            link(100, "/A << /S /URI /URI (https://example.com/) >>"),
            link(80, "/A << /S /GoTo /D [3 0 R /XYZ 0 100 0] >>"),
            link(60, "/Dest /gone"),
        ];
        let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
        let mut d = PdfDocument::open(build_pdf(&refs), standard_fonts()).expect("opens");
        let (list, total) = d.cross_refs(10);
        assert_eq!(total, 3);
        let short: Vec<_> = list.iter().map(|r| (r.target, r.text.as_str())).collect();
        assert_eq!(
            short,
            [(Some(1), "See chapter two"), (Some(0), ""), (None, "")]
        );
        assert_eq!(list[0].rect, [18.0, 38.0, 120.0, 54.0]);
        assert_eq!(d.cross_refs(1).0.len(), 1);
    }
}
