//! A search index kept in the document (File › Index › Manage Embedded Index): the words of
//! every page, so a search reads only the pages that can have them. It is private data of the
//! catalog's page-piece dictionary (ISO 32000-2 §14.5): other readers leave it alone. A page
//! changed since then no longer has the mark stored for it and is read as without an index.
use crate::store::Document;
use crate::{resolve, PdfDocument};
use lopdf::{Dictionary, Object, ObjectId, Stream};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::Write as _;

const KEY: &[u8] = b"BlueSearchIndex";
const HEAD: &str = "BLUEINDEX 1";
/// Depth objects are followed to from a page for its mark.
const DEPTH: u32 = 8;

/// The words of each page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmbeddedIndex {
    /// Mark of each page when it was read ([`PdfDocument::page_mark`]).
    marks: Vec<u64>,
    /// Lower-case words and the pages they stand on, in order.
    words: BTreeMap<String, Vec<u32>>,
}

/// Whether a document has an index of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexState {
    /// None.
    Missing,
    /// It has one of its pages as they are.
    Valid,
    /// Pages changed since it was made.
    Outdated,
}

impl EmbeddedIndex {
    fn to_text(&self) -> String {
        let mut s = format!("{HEAD}\n");
        for m in &self.marks {
            let _ = write!(s, "{m:x} ");
        }
        for (w, pages) in &self.words {
            let _ = write!(s, "\n{w}");
            // Distances to the page before keep the numbers short.
            let mut last = 0;
            for p in pages {
                let _ = write!(s, " {}", p - last);
                last = *p;
            }
        }
        s
    }

    fn from_text(s: &str) -> Option<Self> {
        let mut lines = s.split('\n');
        if lines.next()? != HEAD {
            return None;
        }
        let marks: Vec<u64> = lines
            .next()?
            .split_whitespace()
            .map(|m| u64::from_str_radix(m, 16).ok())
            .collect::<Option<_>>()?;
        let n = u32::try_from(marks.len()).ok()?;
        let mut words = BTreeMap::new();
        for l in lines {
            let mut parts = l.split(' ');
            let word = parts.next()?;
            let mut at = 0u32;
            let mut pages = Vec::new();
            for d in parts {
                at = at.checked_add(d.parse().ok()?).filter(|p| *p < n)?;
                pages.push(at);
            }
            words.insert(word.to_owned(), pages);
        }
        Some(Self { marks, words })
    }

    /// The mark page `i` had, when it was read.
    #[must_use]
    pub fn mark(&self, i: usize) -> Option<u64> {
        self.marks.get(i).copied()
    }

    /// For each page, whether it can have `query`: every part of it stands in a word there.
    #[must_use]
    pub fn pages_with(&self, query: &str) -> Vec<bool> {
        let mut all = vec![true; self.marks.len()];
        for part in words(crate::text::typed(query).chars()) {
            let mut here = vec![false; all.len()];
            for (_, pages) in self.words.iter().filter(|(w, _)| w.contains(&part)) {
                for p in pages {
                    if let Some(h) = here.get_mut(*p as usize) {
                        *h = true;
                    }
                }
            }
            for (a, h) in all.iter_mut().zip(here) {
                *a &= h;
            }
        }
        all
    }
}

/// The words between white space, in the lower case a search compares.
pub(crate) fn words(text: impl Iterator<Item = char>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut word = String::new();
    for c in text.chain([' ']) {
        if c.is_whitespace() {
            if !word.is_empty() {
                out.insert(std::mem::take(&mut word));
            }
        } else {
            word.push(c.to_lowercase().next().unwrap_or(c));
        }
    }
    out
}

/// FNV-1a: only changes are looked for, nothing is protected by it.
struct Mark(u64);

impl Mark {
    fn eat(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn object(&mut self, doc: &Document, o: &Object, seen: &mut HashSet<ObjectId>, depth: u32) {
        if depth == 0 {
            return;
        }
        match o {
            Object::Reference(id) => {
                if seen.insert(*id) {
                    if let Ok(o) = doc.get_object(*id) {
                        self.object(doc, o, seen, depth - 1);
                    }
                }
            }
            Object::Array(v) => {
                for o in v {
                    self.object(doc, o, seen, depth - 1);
                }
                self.eat(b"]");
            }
            Object::Dictionary(d) => self.dictionary(doc, d, seen, depth),
            Object::Stream(s) => {
                self.dictionary(doc, &s.dict, seen, depth);
                // Pictures and font programs have no text of their own.
                let picture = s.dict.get(b"Subtype").and_then(Object::as_name).ok();
                if picture == Some(b"Image") {
                    self.eat(&doc.data_len(s).to_le_bytes());
                } else if let Ok(b) = crate::filters::stream_bytes(doc, s) {
                    self.eat(&b);
                } else if let Ok(b) = doc.data(s) {
                    self.eat(&b);
                }
            }
            Object::Name(b) | Object::String(b, _) => {
                self.eat(b);
                self.eat(b"/");
            }
            Object::Integer(i) => self.eat(&i.to_le_bytes()),
            Object::Real(r) => self.eat(&r.to_bits().to_le_bytes()),
            Object::Boolean(b) => self.eat(&[u8::from(*b)]),
            Object::Null => self.eat(b"0"),
        }
    }

    fn dictionary(
        &mut self,
        doc: &Document,
        d: &Dictionary,
        seen: &mut HashSet<ObjectId>,
        depth: u32,
    ) {
        if d.get(b"Type").and_then(Object::as_name).ok() == Some(b"Font") {
            // Fonts are shared by the pages and do not change with their text.
            if let Ok(Object::Name(n)) = d.get(b"BaseFont") {
                self.eat(n);
            }
            return;
        }
        for (k, v) in d {
            // What leads to other pages or says nothing about the text; the length and the
            // filter of a stream change when the file is written again.
            let other: &[&[u8]] = &[
                b"Filter",
                b"DecodeParms",
                b"Parent",
                b"P",
                b"Popup",
                b"Dest",
                b"A",
                b"AA",
                b"B",
                b"Thumb",
                b"Length",
                b"StructParents",
                b"StructParent",
                b"PieceInfo",
                b"FontDescriptor",
                b"IRT",
                b"M",
            ];
            if other.contains(&k.as_slice()) {
                continue;
            }
            self.eat(k);
            self.object(doc, v, seen, depth - 1);
        }
    }
}

impl PdfDocument {
    /// A number that changes with what page `i` shows (text, form fields, comments).
    #[must_use]
    pub fn page_mark(&self, i: usize) -> u64 {
        let mut m = Mark(0xcbf2_9ce4_8422_2325);
        if let Some(p) = self.pages.get(i) {
            let mut seen = HashSet::from([p.id]);
            if let Ok(d) = self.doc.get_dictionary(p.id) {
                m.dictionary(&self.doc, d, &mut seen, DEPTH);
            }
        }
        m.0
    }

    fn index_stream30(&self) -> Option<&Stream> {
        let root = self.doc.get_dictionary(self.root_id().ok()?).ok()?;
        let at = |d: &'_ Dictionary, k: &[u8]| d.get(k).ok().map(|o| resolve(&self.doc, o).clone());
        let info = at(root, b"PieceInfo")?;
        let own = at(info.as_dict().ok()?, KEY)?;
        let id = own.as_dict().ok()?.get(b"Private").ok()?.as_reference();
        self.doc.get_object(id.ok()?).ok()?.as_stream().ok()
    }

    /// The document's own search index, when it has one of BlueEditor's.
    #[must_use]
    pub fn embedded_index(&self) -> Option<EmbeddedIndex> {
        let s = self.index_stream30()?;
        let bytes = crate::filters::stream_bytes(&self.doc, s).ok()?;
        EmbeddedIndex::from_text(std::str::from_utf8(&bytes).ok()?)
    }

    /// Whether there is an index, and whether it still fits the pages.
    #[must_use]
    pub fn index_state(&self) -> IndexState {
        match self.embedded_index() {
            None => IndexState::Missing,
            Some(x)
                if x.marks.len() == self.pages.len()
                    && (0..self.pages.len()).all(|i| x.mark(i) == Some(self.page_mark(i))) =>
            {
                IndexState::Valid
            }
            Some(_) => IndexState::Outdated,
        }
    }

    /// Keep the mark and the words of each page ([`Self::page_mark`], `TextLayer::words`) in
    /// the document. One undo step.
    pub fn embed_index(&mut self, pages: &[(u64, BTreeSet<String>)]) -> Result<(), String> {
        if pages.len() != self.pages.len() {
            return Err("the pages changed while they were read".into());
        }
        let mut x = EmbeddedIndex {
            marks: pages.iter().map(|p| p.0).collect(),
            words: BTreeMap::new(),
        };
        for (i, (_, p)) in (0u32..).zip(pages) {
            for w in p {
                x.words.entry(w.clone()).or_default().push(i);
            }
        }
        let root = self.root_id()?;
        let data = miniz_oxide::deflate::compress_to_vec_zlib(x.to_text().as_bytes(), 6);
        let mut d = Dictionary::new();
        d.set("Filter", Object::Name(b"FlateDecode".to_vec()));
        self.begin("search index");
        self.drop_index30(root);
        let id = self.add(Object::Stream(Stream::new(d, data)));
        let mut own = Dictionary::new();
        // §14.5 Table 351: when the data was changed, and the data.
        own.set(
            "LastModified",
            crate::annot::text_obj(&crate::annot::pdf_date()),
        );
        own.set("Private", Object::Reference(id));
        self.pieces30(root, |p| p.set(KEY.to_vec(), Object::Dictionary(own)));
        self.commit();
        Ok(())
    }

    /// Take the index out; `false` when there is none.
    pub fn remove_index(&mut self) -> bool {
        let Some(root) = self
            .root_id()
            .ok()
            .filter(|_| self.index_stream30().is_some())
        else {
            return false;
        };
        self.begin("search index");
        self.drop_index30(root);
        self.commit();
        true
    }

    fn drop_index30(&mut self, root: ObjectId) {
        if self.index_stream30().is_some() {
            self.pieces30(root, |p| {
                p.remove(KEY);
            });
        }
    }

    /// Change the catalog's `/PieceInfo` (made when missing, dropped when it ends up empty).
    fn pieces30(&mut self, root: ObjectId, change: impl FnOnce(&mut Dictionary)) {
        let info = self.doc.get_dictionary(root).ok();
        let info = info.and_then(|r| r.get(b"PieceInfo").ok());
        let info = info.and_then(|o| resolve(&self.doc, o).as_dict().ok());
        let mut info = info.cloned().unwrap_or_default();
        change(&mut info);
        self.touch(root);
        if let Ok(r) = self.doc.get_dictionary_mut(root) {
            if info.is_empty() {
                r.remove(b"PieceInfo");
            } else {
                r.set("PieceInfo", Object::Dictionary(info));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NewAnnot, RenderOptions, TextLayer};

    fn three() -> PdfDocument {
        let text = |s: &str| {
            let c = format!("BT /F1 12 Tf 10 50 Td ({s}) Tj ET");
            format!("<< /Length {} >>\nstream\n{c}\nendstream", c.len())
        };
        let page = |c: u8| {
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] /Contents {c} 0 R \
                 /Resources << /Font << /F1 9 0 R >> >> >>"
            )
        };
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".to_owned(),
            page(6),
            page(7),
            page(8),
            text("Alpha beta"),
            text("gamma BETA-max"),
            text("delta"),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        ];
        let objs: Vec<&str> = objs.iter().map(String::as_str).collect();
        PdfDocument::open(crate::tests::build_pdf(&objs), crate::standard_fonts()).expect("opens")
    }

    fn read(d: &mut PdfDocument) -> Vec<(u64, BTreeSet<String>)> {
        (0..d.page_count())
            .map(|i| {
                let p = d.render(i, RenderOptions::default()).expect("page");
                (d.page_mark(i), TextLayer::new(p.chars).words())
            })
            .collect()
    }

    #[test]
    fn an_index_is_embedded_found_again_and_removed() {
        let mut d = three();
        assert_eq!(d.index_state(), IndexState::Missing);
        let words = read(&mut d);
        d.embed_index(&words).expect("embedded");
        assert_eq!(d.index_state(), IndexState::Valid);
        let bytes = d.save().expect("saves");
        let mut d = PdfDocument::open(bytes, crate::standard_fonts()).expect("opens");
        assert_eq!(d.index_state(), IndexState::Valid);
        let x = d.embedded_index().expect("index");
        assert_eq!(x.pages_with("beta"), [true, true, false]);
        assert_eq!(x.pages_with("a BET"), [true, true, false]);
        assert_eq!(x.pages_with("delta"), [false, false, true]);
        assert_eq!(x.pages_with("omega"), [false; 3]);
        // A comment changes the mark of its page only.
        let marks: Vec<u64> = (0..3).map(|i| d.page_mark(i)).collect();
        d.add_annotation(&NewAnnot {
            kind: crate::AnnotKind::Highlight,
            page: 1,
            rects: vec![[72.0, 300.0, 200.0, 312.0]],
            color: [255, 230, 0],
            author: "me".into(),
            contents: "x".into(),
        })
        .expect("highlight");
        assert_eq!(d.index_state(), IndexState::Outdated);
        let now: Vec<bool> = (0..3).map(|i| d.page_mark(i) == marks[i]).collect();
        assert_eq!(now, [true, false, true]);
        assert!(d.remove_index() && !d.remove_index());
        assert_eq!(d.index_state(), IndexState::Missing);
        assert!(d.undo());
        assert_eq!(d.index_state(), IndexState::Outdated);
    }

    #[test]
    fn a_broken_index_is_no_index() {
        for s in [
            "",
            "BLUEINDEX 1",
            "BLUEINDEX 1\n1 2 \nword 5",
            "BLUEINDEX 1\nzz\n",
        ] {
            assert_eq!(EmbeddedIndex::from_text(s), None, "{s:?}");
        }
    }
}
