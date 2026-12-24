//! Article threads (ISO 32000-1 §12.4.3): the parts ("beads") of a text that runs over
//! columns and pages, in reading order.
use crate::{device_rect, page_matrix, rect_of, resolve, text_string, PdfDocument};
use lopdf::{Dictionary, Object, ObjectId};
use std::collections::HashSet;

/// One article: its title and where its parts stand (page index, box in page points).
#[derive(Debug, Clone, PartialEq)]
pub struct Article {
    /// `/I /Title`; empty when the file gives none.
    pub title: String,
    /// The parts in reading order.
    pub beads: Vec<(usize, [f32; 4])>,
}

/// More parts than this in one file are not listed.
const MAX_BEADS: usize = 10_000;

impl PdfDocument {
    /// The articles of the document (catalog `/Threads`).
    pub fn articles(&self) -> Vec<Article> {
        let doc = &self.doc;
        let get = |d: &Dictionary, k: &[u8]| -> Option<Object> {
            d.get(k).ok().map(|o| resolve(doc, o).clone())
        };
        let Some(Object::Array(threads)) = doc.catalog().ok().and_then(|c| get(c, b"Threads"))
        else {
            return Vec::new();
        };
        let mut left = MAX_BEADS;
        let mut out = Vec::new();
        for t in threads.iter().take(MAX_BEADS) {
            let Ok(thread) = resolve(doc, t).as_dict() else {
                continue;
            };
            let title = match get(thread, b"I") {
                Some(Object::Dictionary(info)) => match get(&info, b"Title") {
                    Some(Object::String(s, _)) => text_string(&s),
                    _ => String::new(),
                },
                _ => String::new(),
            };
            // `/F` is the first bead; `/N` leads to the next and from the last to the first.
            let mut next: Option<ObjectId> =
                thread.get(b"F").ok().and_then(|o| o.as_reference().ok());
            let mut seen = HashSet::new();
            let mut beads = Vec::new();
            while let Some(id) = next {
                if left == 0 || !seen.insert(id) {
                    break;
                }
                left -= 1;
                let Ok(b) = doc.get_dictionary(id) else {
                    break;
                };
                next = b.get(b"N").ok().and_then(|o| o.as_reference().ok());
                let page = b
                    .get(b"P")
                    .ok()
                    .and_then(|o| o.as_reference().ok())
                    .and_then(|p| Self::page_index(&self.pages, p));
                let rect = rect_of(doc, b.get(b"R").ok());
                if let (Some(page), Some(r)) = (page, rect) {
                    let info = &self.pages[page];
                    beads.push((page, device_rect(page_matrix(info.crop, info.rotate), r)));
                }
            }
            if !beads.is_empty() {
                out.push(Article { title, beads });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use crate::PdfDocument;
    use lopdf::{dictionary, Document, Object};

    #[test]
    fn beads_in_order_and_a_broken_chain_ends() {
        let mut d = Document::with_version("1.7");
        let pages = d.new_object_id();
        let page = |d: &mut Document| {
            d.add_object(dictionary! {
                "Type" => "Page", "Parent" => pages,
                "MediaBox" => vec![0.into(), 0.into(), 600.into(), 800.into()],
            })
        };
        let (p1, p2) = (page(&mut d), page(&mut d));
        d.objects.insert(
            pages,
            dictionary! { "Type" => "Pages", "Kids" => vec![p1.into(), p2.into()], "Count" => 2 }
                .into(),
        );
        let (a, b, t) = (d.new_object_id(), d.new_object_id(), d.new_object_id());
        let bead = |next, page, top: i64| {
            Object::from(dictionary! {
                "T" => t, "N" => next, "P" => page,
                "R" => vec![50.into(), (top - 100).into(), 250.into(), top.into()],
            })
        };
        d.objects.insert(a, bead(b, p1, 700));
        d.objects.insert(b, bead(a, p2, 780));
        d.objects.insert(
            t,
            dictionary! {
                "F" => a, "I" => dictionary! { "Title" => Object::string_literal("Hills") },
            }
            .into(),
        );
        let lost = d.add_object(dictionary! { "F" => Object::Reference((9_999, 0)) });
        let cat = d.add_object(dictionary! {
            "Type" => "Catalog", "Pages" => pages, "Threads" => vec![t.into(), lost.into()],
        });
        d.trailer.set("Root", cat);
        let mut out = Vec::new();
        d.save_to(&mut out).expect("save");
        let doc = PdfDocument::open(out, crate::standard_fonts()).expect("open");
        let list = doc.articles();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "Hills");
        assert_eq!(
            list[0].beads,
            vec![
                (0, [50.0, 100.0, 250.0, 200.0]),
                (1, [50.0, 20.0, 250.0, 120.0])
            ]
        );
    }
}
