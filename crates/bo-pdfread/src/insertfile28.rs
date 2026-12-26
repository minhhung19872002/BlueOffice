//! A whole file put into a document (round 28): its bookmarks come under one bookmark with the
//! file's name, at the end of the document's own (as the reference editor does it; pages picked
//! out of a file bring none), its attached files come too, and its tags also into a document
//! that has none.
use super::{is_name, items, reference, Patch, DEPTH};
use crate::PdfDocument;
use lopdf::{Dictionary, Object, ObjectId, StringFormat};
use std::collections::HashSet;

impl PdfDocument {
    /// Insert every page of the file `name` at index `at`, with its bookmarks and attached
    /// files; see [`PdfDocument::insert_pdf`] for the rest.
    pub fn insert_file(&mut self, at: usize, bytes: &[u8], name: &str) -> Result<usize, String> {
        self.insert_with(at, bytes, None, &[], Some(name))
    }
}

impl Patch<'_> {
    /// Put the bookmarks (§12.3.3) and attached files (§7.11.4) of the whole file in the
    /// carrier `c`. `rename` gives a named destination its new name.
    pub(super) fn carry_file(
        &mut self,
        c: &mut Dictionary,
        rename: &dyn Fn(Object) -> Option<Object>,
    ) {
        let Some(cat) = self.root().and_then(|r| self.dict(r)).cloned() else {
            return;
        };
        if let Some(Object::Dictionary(names)) = self.entry(&cat, b"Names") {
            let mut pairs = Vec::new();
            if let Ok(t) = names.get(b"EmbeddedFiles") {
                self.name_pairs(t, &mut pairs, &mut std::collections::HashSet::new(), 0);
            }
            let flat = pairs
                .into_iter()
                .flat_map(|(k, v)| [Object::String(k, StringFormat::Literal), v]);
            c.set("Files", flat.collect::<Vec<_>>());
        }
        let Some(top) = reference(&cat, b"Outlines") else {
            return;
        };
        let mut seen = HashSet::new();
        let mut todo: Vec<ObjectId> = self
            .dict(top)
            .and_then(|d| reference(d, b"First"))
            .into_iter()
            .collect();
        while let Some(id) = todo.pop() {
            let Some(mut d) = self.dict(id).cloned().filter(|_| seen.insert(id)) else {
                continue;
            };
            todo.extend(reference(&d, b"First"));
            todo.extend(reference(&d, b"Next"));
            if let Some(n) = self.entry(&d, b"Dest").and_then(rename) {
                d.set("Dest", n);
            } else if let Some(Object::Dictionary(mut a)) = self.entry(&d, b"A") {
                let to = self.entry(&a, b"D").filter(|_| is_name(&a, b"S", b"GoTo"));
                let Some(n) = to.and_then(rename) else {
                    continue;
                };
                a.set("D", n);
                d.set("A", a);
            }
            self.put(id, Object::Dictionary(d));
        }
        if !seen.is_empty() {
            c.set("Outlines", Object::Reference(top));
        }
    }

    /// Hang the carried bookmarks under one named `title`, after the document's own.
    pub(crate) fn merge_outline(&mut self, c: &Dictionary, title: &str) {
        let (Some(root), Some(id)) = (self.root(), reference(c, b"Outlines")) else {
            return;
        };
        let Some(mut item) = self.dict(id).cloned() else {
            return;
        };
        let own = self.dict(root).and_then(|d| reference(d, b"Outlines"));
        let top = own.filter(|t| self.dict(*t).is_some()).unwrap_or_else(|| {
            let mut d = Dictionary::new();
            d.set("Type", "Outlines");
            self.add(Object::Dictionary(d))
        });
        if own != Some(top) {
            if let Some(mut d) = self.dict(root).cloned() {
                d.set("Outlines", Object::Reference(top));
                self.put(root, Object::Dictionary(d));
            }
        }
        let Some(mut list) = self.dict(top).cloned() else {
            return;
        };
        // The file's own top becomes the bookmark: its first level already names it as parent.
        item.remove(b"Type");
        item.set("Title", crate::annot::text_obj(title));
        item.set("Parent", Object::Reference(top));
        let shown = item.get(b"Count").and_then(Object::as_i64);
        let shown = shown.unwrap_or(0).abs().max(1);
        item.set("Count", shown);
        let last = reference(&list, b"Last").filter(|l| self.dict(*l).is_some());
        if let Some(last) = last {
            item.set("Prev", Object::Reference(last));
            if let Some(mut d) = self.dict(last).cloned() {
                d.set("Next", Object::Reference(id));
                self.put(last, Object::Dictionary(d));
            }
        } else {
            list.set("First", Object::Reference(id));
        }
        list.set("Last", Object::Reference(id));
        let count = list.get(b"Count").and_then(Object::as_i64).unwrap_or(0);
        list.set("Count", count.max(0) + shown + 1);
        self.put(id, Object::Dictionary(item));
        self.put(top, Object::Dictionary(list));
    }

    /// Attached files of the other file, under free keys.
    pub(crate) fn merge_files(&mut self, c: &Dictionary) {
        let new = items(self.entry(c, b"Files").as_ref());
        let Some(cat) = self.root().and_then(|r| self.dict(r)).cloned() else {
            return;
        };
        if new.is_empty() {
            return;
        }
        let mut names = match self.entry(&cat, b"Names") {
            Some(Object::Dictionary(d)) => d,
            _ => Dictionary::new(),
        };
        let mut pairs = Vec::new();
        if let Ok(t) = names.get(b"EmbeddedFiles") {
            self.name_pairs(t, &mut pairs, &mut std::collections::HashSet::new(), 0);
        }
        for pair in new.chunks_exact(2) {
            let Object::String(k, _) = &pair[0] else {
                continue;
            };
            let mut free = k.clone();
            let mut n = 2;
            while pairs.iter().any(|p| p.0 == free) {
                free.clone_from(k);
                free.extend(format!("_{n}").bytes());
                n += 1;
            }
            pairs.push((free, pair[1].clone()));
        }
        pairs.sort_by(|a, b| a.0.cmp(&b.0));
        let flat = pairs
            .into_iter()
            .flat_map(|(k, v)| [Object::String(k, StringFormat::Literal), v]);
        let mut tree = Dictionary::new();
        tree.set("Names", flat.collect::<Vec<_>>());
        names.set("EmbeddedFiles", tree);
        if let Some(root) = self.root() {
            self.set_in(root, b"Names", Object::Dictionary(names));
        }
    }

    /// A structure tree for the tags of `c` in a document without one: one Document element,
    /// as the reference writes it. The document is not marked as tagged (§14.7.1 /MarkInfo),
    /// for its own pages still have no tags.
    pub(super) fn tree_for(&mut self, c: &Dictionary) -> Option<ObjectId> {
        let root = self.root()?;
        let Some(Object::Dictionary(other)) = self.entry(c, b"StructTreeRoot") else {
            return None;
        };
        if self.kids(&other).is_empty() {
            return None;
        }
        let mut d = Dictionary::new();
        d.set("Type", "StructTreeRoot");
        let tree = self.add(Object::Dictionary(d));
        let mut whole = Dictionary::new();
        whole.set("Type", "StructElem");
        whole.set("S", "Document");
        whole.set("P", Object::Reference(tree));
        whole.set("K", Vec::<Object>::new());
        let whole = self.add(Object::Dictionary(whole));
        let mut d = self.dict(tree)?.clone();
        d.set("K", vec![Object::Reference(whole)]);
        self.put(tree, Object::Dictionary(d));
        let mut cat = self.dict(root)?.clone();
        cat.set("StructTreeRoot", Object::Reference(tree));
        self.put(root, Object::Dictionary(cat));
        Some(tree)
    }

    /// First parent tree key that no page of a document without a structure tree names.
    pub(super) fn stray_key(&self) -> i64 {
        let pages = self.doc.get_pages();
        let keys = pages.values().filter_map(|p| {
            let d = self.dict(*p)?;
            d.get(b"StructParents").and_then(Object::as_i64).ok()
        });
        keys.max().map_or(0, |k| k.max(-1) + 1)
    }

    /// The elements `add` that are to go in the Document element of the tree: what a Document
    /// element of theirs holds, or they themselves.
    pub(super) fn in_document(&self, add: &[Object], depth: u32) -> Vec<Object> {
        let mut out = Vec::new();
        for o in add {
            let d = o.as_reference().ok().and_then(|r| self.dict(r));
            match d.filter(|d| is_name(d, b"S", b"Document") && depth < DEPTH) {
                Some(d) if !self.kids(d).iter().any(|k| matches!(k, Object::Integer(_))) => {
                    out.extend(self.in_document(&self.kids(d), depth + 1));
                }
                _ => out.push(o.clone()),
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "insertfile28_tests.rs"]
mod tests;
