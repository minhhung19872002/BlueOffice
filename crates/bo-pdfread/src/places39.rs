//! Where destinations lead (ISO 32000-1 §12.3.2). A document of hundreds of pages and
//! bookmarks asks for the same two lists again and again — the pages by their object, the
//! named destinations by their name — and the outline is read anew after every edit.
use crate::store::Document;
use crate::{resolve, PageInfo};
use lopdf::{Dictionary, Object, ObjectId};
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

/// The pages, and what was made to find things faster.
pub(crate) struct Places<'a> {
    pub(crate) pages: &'a [PageInfo],
    /// Page index of each page object, when many are asked for.
    index: Option<HashMap<ObjectId, usize>>,
    /// The named destinations, read when the first one is asked for.
    names: OnceCell<HashMap<&'a [u8], &'a Object>>,
}

impl<'a> Places<'a> {
    /// For one or a few destinations.
    pub(crate) fn new(pages: &'a [PageInfo]) -> Self {
        Self {
            pages,
            index: None,
            names: OnceCell::new(),
        }
    }

    /// For a whole outline.
    pub(crate) fn many(pages: &'a [PageInfo]) -> Self {
        let mut index = HashMap::with_capacity(pages.len());
        for (i, p) in pages.iter().enumerate() {
            index.entry(p.id).or_insert(i);
        }
        Self {
            index: Some(index),
            ..Self::new(pages)
        }
    }

    pub(crate) fn index(&self, id: ObjectId) -> Option<usize> {
        match &self.index {
            Some(m) => m.get(&id).copied(),
            None => self.pages.iter().position(|p| p.id == id),
        }
    }

    /// The destination called `name`.
    pub(crate) fn named(&self, doc: &'a Document, name: &[u8]) -> Option<&'a Object> {
        if self.index.is_none() {
            return crate::named_dest(doc, name);
        }
        self.names.get_or_init(|| all(doc)).get(name).copied()
    }
}

fn dict<'a>(doc: &'a Document, d: &'a Dictionary, key: &[u8]) -> Option<&'a Dictionary> {
    resolve(doc, d.get(key).ok()?).as_dict().ok()
}

fn array<'a>(doc: &'a Document, d: &'a Dictionary, key: &[u8]) -> Option<&'a Vec<Object>> {
    resolve(doc, d.get(key).ok()?).as_array().ok()
}

/// Every named destination: the `/Dests` dictionary, then the `/Names /Dests` name tree in its
/// order. The first of a name counts, as for [`crate::named_dest`].
fn all(doc: &Document) -> HashMap<&[u8], &Object> {
    let mut out: HashMap<&[u8], &Object> = HashMap::new();
    let Ok(cat) = doc.catalog() else {
        return out;
    };
    for (k, v) in dict(doc, cat, b"Dests").into_iter().flat_map(|d| d.iter()) {
        out.entry(k.as_slice()).or_insert_with(|| resolve(doc, v));
    }
    let tree = dict(doc, cat, b"Names").and_then(|n| dict(doc, n, b"Dests"));
    let mut seen = HashSet::new();
    let mut stack: Vec<&Dictionary> = tree.into_iter().collect();
    while let Some(node) = stack.pop() {
        for pair in array(doc, node, b"Names").map_or(&[][..], |n| n).chunks(2) {
            if let [k, v] = pair {
                if let Ok(k) = resolve(doc, k).as_str() {
                    out.entry(k).or_insert_with(|| resolve(doc, v));
                }
            }
        }
        for k in array(doc, node, b"Kids").into_iter().flatten().rev() {
            if k.as_reference().is_ok_and(|id| !seen.insert(id)) {
                continue;
            }
            if let Ok(kid) = resolve(doc, k).as_dict() {
                stack.push(kid);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{standard_fonts, LinkTarget, PdfDocument};

    /// Three pages, bookmarks to places by name: in the old dictionary and in a tree.
    fn doc() -> PdfDocument {
        let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] >>";
        let mark = |title: &str, dest: &str, next: &str| {
            format!("<< /Title ({title}) /Parent 6 0 R /Dest {dest} {next} >>")
        };
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R /Outlines 6 0 R /Dests << /old [4 0 R /Fit] >> \
             /Names << /Dests << /Kids [11 0 R 12 0 R] >> >> >>"
                .to_owned(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".into(),
            page.into(),
            page.into(),
            page.into(),
            "<< /Type /Outlines /First 7 0 R /Last 10 0 R /Count 4 >>".into(),
            mark("one", "/old", "/Next 8 0 R"),
            mark("two", "(b)", "/Next 9 0 R"),
            mark("three", "(z)", "/Next 10 0 R"),
            mark("four", "(gone)", ""),
            "<< /Limits [(a) (c)] /Names [(a) [3 0 R /Fit] (b) [5 0 R /XYZ 0 200 0]] >>".into(),
            "<< /Limits [(y) (z)] /Names [(b) [3 0 R /Fit] (z) << /D [3 0 R /Fit] >>] >>".into(),
        ];
        let objs: Vec<&str> = objs.iter().map(String::as_str).collect();
        PdfDocument::open(crate::tests::build_pdf(&objs), standard_fonts()).expect("opens")
    }

    fn led(d: &PdfDocument) -> Vec<Option<usize>> {
        let page = |t: Option<LinkTarget>| match t {
            Some(LinkTarget::Page { index, .. }) => Some(index),
            _ => None,
        };
        d.outline().into_iter().map(|o| page(o.target)).collect()
    }

    #[test]
    fn bookmarks_lead_to_named_places_and_follow_their_pages() {
        let mut d = doc();
        assert_eq!(led(&d), [Some(1), Some(2), Some(0), None]);
        // The same as looked up one by one.
        for name in [&b"old"[..], b"a", b"b", b"z", b"gone"] {
            let many = Places::many(&d.pages);
            assert_eq!(many.named(&d.doc, name), crate::named_dest(&d.doc, name));
        }
        d.move_pages(&[0], 3).expect("moved");
        assert_eq!(led(&d), [Some(0), Some(1), Some(2), None]);
        d.rotate_pages(&[1], 1).expect("turned");
        assert_eq!(led(&d), [Some(0), Some(1), Some(2), None]);
    }
}
