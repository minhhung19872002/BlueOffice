//! Round 37: which pages look the same after an edit, so that a window with many thumbnails
//! draws only the others again.
use super::Step;
use crate::{resolve, PdfDocument};
use lopdf::{Dictionary, Object, ObjectId};
use std::collections::{HashMap, HashSet};

/// Objects changed since the last look, with the state before where it decides something.
#[derive(Default)]
pub(crate) struct Moved {
    ids: HashSet<ObjectId>,
    before: HashMap<ObjectId, Dictionary>,
}

impl Moved {
    pub(super) fn note(&mut self, step: &Step) {
        for (id, was) in &step.before {
            if !self.ids.insert(*id) {
                continue;
            }
            // Pages, the catalog and the form: what of them changed is looked at.
            if let Some(Object::Dictionary(d)) = was {
                let page = d.has_type(b"Page") || d.has_type(b"Catalog");
                if page || d.has(b"Fields") {
                    self.before.insert(*id, d.clone());
                }
            }
        }
    }
}

/// Whether `a` and `b` say the same but for the entries `but`.
fn same(a: &Dictionary, b: &Dictionary, but: &[&[u8]]) -> bool {
    let within = |a: &Dictionary, b: &Dictionary| {
        a.iter()
            .all(|(k, v)| but.contains(&k.as_slice()) || b.get(k).is_ok_and(|w| w == v))
    };
    within(a, b) && within(b, a)
}

/// Entries of a page that do not show, or that [`crate::PageInfo`] has.
const PAGE: [&[u8]; 9] = [
    b"Parent",
    b"MediaBox",
    b"CropBox",
    b"Rotate",
    b"StructParents",
    b"PieceInfo",
    b"LastModified",
    b"Tabs",
    b"Thumb",
];
/// Entries of the catalog that do not show on a page.
const CATALOG: [&[u8]; 13] = [
    b"Pages",
    b"Outlines",
    b"Names",
    b"Dests",
    b"PageLabels",
    b"Metadata",
    b"StructTreeRoot",
    b"MarkInfo",
    b"ViewerPreferences",
    b"OpenAction",
    b"PageMode",
    b"PageLayout",
    b"Lang",
];
/// The same of the form.
const FORM: [&[u8]; 3] = [b"Fields", b"CO", b"SigFlags"];
/// Objects of one page looked at; one with more is drawn again.
const MOST: usize = 20_000;

impl PdfDocument {
    /// Of `pages`, whose places and sizes are the same as when this was last asked, those that
    /// look the same too. None when nothing is known of a change.
    pub fn same_pages(&mut self, pages: &[usize]) -> HashSet<usize> {
        let moved = std::mem::take(&mut self.edit.moved);
        if moved.ids.is_empty() || !self.same_frame(&moved) {
            return HashSet::new();
        }
        (pages.iter().copied())
            .filter(|i| self.same_page(*i, &moved))
            .collect()
    }

    /// Whether something changed since [`Self::same_pages`] was last asked.
    pub fn change_waits(&self) -> bool {
        !self.edit.moved.ids.is_empty()
    }

    /// Nothing changed that all pages depend on.
    fn same_frame(&self, moved: &Moved) -> bool {
        moved.before.iter().all(|(id, was)| {
            let but: &[&[u8]] = if was.has_type(b"Catalog") {
                &CATALOG
            } else if was.has(b"Fields") {
                &FORM
            } else {
                return true;
            };
            let now = self.doc.get_dictionary(*id);
            now.is_ok_and(|now| same(was, now, but))
        })
    }

    fn same_page(&self, index: usize, moved: &Moved) -> bool {
        let Some(page) = self.pages.get(index) else {
            return false;
        };
        let Ok(now) = self.doc.get_dictionary(page.id) else {
            return false;
        };
        if moved.ids.contains(&page.id) {
            let Some(was) = moved.before.get(&page.id) else {
                return false;
            };
            // Resources of the page tree written into the page are the same ones.
            let own = was.has(b"Resources") || !now.has(b"Resources");
            let mut but = PAGE.to_vec();
            if !own {
                but.push(b"Resources");
            }
            if !same(was, now, &but) {
                return false;
            }
        }
        let mut open: Vec<&Object> = Vec::new();
        open.extend(
            [b"Contents".as_slice(), b"Annots", b"Group"]
                .iter()
                .filter_map(|k| now.get(k).ok()),
        );
        open.extend(now.get(b"Resources").ok());
        if !now.has(b"Resources") {
            open.extend(crate::inherited(&self.doc, now, b"Resources"));
        }
        let mut seen: HashSet<ObjectId> = HashSet::new();
        while let Some(o) = open.pop() {
            match o {
                Object::Reference(r) => {
                    if !seen.insert(*r) {
                        continue;
                    }
                    let to = resolve(&self.doc, o);
                    let page = to.as_dict().is_ok_and(|d| d.has_type(b"Page"));
                    if page {
                        continue;
                    }
                    if moved.ids.contains(r) || seen.len() > MOST {
                        return false;
                    }
                    open.push(to);
                }
                Object::Array(a) => open.extend(a),
                Object::Dictionary(d) => open.extend(d.iter().filter(shows).map(|e| e.1)),
                Object::Stream(s) => open.extend(s.dict.iter().filter(shows).map(|e| e.1)),
                _ => {}
            }
        }
        true
    }
}

/// Whether an entry of what a page is made of can show on it: not where a link leads to.
fn shows(e: &(&Vec<u8>, &Object)) -> bool {
    !matches!(
        e.0.as_slice(),
        b"P" | b"Dest" | b"A" | b"AA" | b"StructParent" | b"StructParents" | b"IRT" | b"Popup"
    )
}

#[cfg(test)]
mod tests {
    use crate::tests::build_pdf;
    use crate::{standard_fonts, PdfDocument};
    use std::collections::HashSet;

    /// Three pages; two share a form with a font, the resources are the page tree's.
    fn three() -> PdfDocument {
        let page = |c: u32| format!("<< /Type /Page /Parent 2 0 R /Contents {c} 0 R >>");
        let stream = |s: &str| format!("<< /Length {} >>\nstream\n{s}\nendstream", s.len());
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 /MediaBox [0 0 300 200] \
             /Resources << /Font << /F1 9 0 R >> >> >>"
                .to_owned(),
            page(6),
            page(7),
            page(8),
            stream("BT /F1 12 Tf 20 100 Td (one) Tj ET"),
            stream("BT /F1 12 Tf 20 100 Td (two) Tj ET"),
            stream("BT /F1 12 Tf 20 100 Td (three) Tj ET"),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        ];
        let refs: Vec<&str> = objs.iter().map(String::as_str).collect();
        PdfDocument::open(build_pdf(&refs), standard_fonts()).expect("opens")
    }

    #[test]
    fn only_pages_an_edit_touches_change() {
        let mut d = three();
        let all = [0, 1, 2];
        // Nothing known: every page.
        assert_eq!(d.same_pages(&all), HashSet::new());
        // The turned page is told by its size; the others are the same.
        d.rotate_pages(&[1], 1).expect("turns");
        assert_eq!(d.same_pages(&[0, 2]), HashSet::from([0, 2]));
        d.delete_objects(2, &[0]).expect("deletes");
        assert_eq!(d.same_pages(&all), HashSet::from([0, 1]));
        assert!(d.undo());
        assert_eq!(d.same_pages(&all), HashSet::from([0, 1]));
        d.set_info("Title", "New").expect("title");
        assert_eq!(d.same_pages(&all), HashSet::from(all));
        assert_eq!(d.same_pages(&all), HashSet::new());
    }
}
