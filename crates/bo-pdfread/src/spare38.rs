//! Round 38: pictures, forms and patterns an edit took off a page. The page's resources (ISO
//! 32000-1 §7.8.3) still name them, so they would stay in the file for everybody to read: a
//! save leaves them out. The open document keeps them, for Undo.
use crate::store::Document;
use crate::PdfDocument;
use lopdf::{Dictionary, Object, ObjectId};
use std::collections::HashSet;

/// Take the entries out of `o` that refer to one of `gone`.
fn forget(o: &mut Object, gone: &HashSet<ObjectId>) {
    let d: &mut Dictionary = match o {
        Object::Array(a) => {
            for o in a {
                forget(o, gone);
            }
            return;
        }
        Object::Dictionary(d) => d,
        Object::Stream(s) => &mut s.dict,
        _ => return,
    };
    let of = |o: &Object| o.as_reference().is_ok_and(|id| gone.contains(&id));
    let names: Vec<Vec<u8>> = d
        .iter()
        .filter(|(_, v)| of(v))
        .map(|(k, _)| k.clone())
        .collect();
    for k in names {
        d.remove(&k);
    }
    for (_, v) in d.iter_mut() {
        forget(v, gone);
    }
}

impl PdfDocument {
    /// What pages can draw but nothing does since it was taken off them.
    pub(super) fn spare(&self) -> HashSet<ObjectId> {
        let e = &self.edit;
        let drawn_kind = |id: &ObjectId| {
            matches!(self.doc.objects.get(id), Some(Object::Stream(s))
                if s.dict.has(b"Subtype") || s.dict.has(b"PatternType"))
        };
        // Edits taken back do not count: the page is as it was then.
        let cut: HashSet<ObjectId> = e
            .undo
            .iter()
            .flat_map(|s| &s.cut)
            .chain(&e.cut)
            .copied()
            .collect();
        if cut.is_empty() && !e.fresh.iter().any(drawn_kind) {
            return HashSet::new();
        }
        let mut out = HashSet::new();
        for (i, p) in self.pages.iter().enumerate() {
            let mut all = HashSet::new();
            self.listed(i, &mut all);
            if all.is_empty() {
                continue;
            }
            let mut content = Vec::new();
            let page = self.doc.get_dictionary(p.id);
            if let Ok(c) = page.and_then(|d| d.get(b"Contents")) {
                super::traces37::refs(c, &mut content);
            }
            let changed = cut.contains(&p.id)
                || content.iter().any(|id| cut.contains(id))
                || all.iter().any(|id| cut.contains(id));
            if changed {
                out.extend(all);
            } else {
                out.extend(all.into_iter().filter(|id| e.fresh.contains(id)));
            }
        }
        self.undrawn(out)
    }

    /// Whether the file has something of [`Self::spare`], or lacks what is drawn again.
    pub(super) fn spare_changed(&self) -> bool {
        let spare = self.spare();
        if spare.iter().any(|id| !self.edit.absent.contains(id)) {
            return true;
        }
        if self.edit.absent.is_empty() {
            return false;
        }
        let mut all = HashSet::new();
        for i in 0..self.pages.len() {
            self.listed(i, &mut all);
        }
        let mut missing = all.intersection(&self.edit.absent);
        missing.any(|id| !spare.contains(id))
    }

    /// `d`, a copy to write, without what is spare.
    pub(super) fn drop_spare(&self, d: &mut Document) {
        let gone = self.spare();
        if gone.is_empty() {
            return;
        }
        for id in &gone {
            d.objects.remove(id);
        }
        for o in d.objects.values_mut() {
            forget(o, &gone);
        }
    }
}
