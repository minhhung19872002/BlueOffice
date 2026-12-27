//! Writing the document outline in place (ISO 32000-2 §12.3.3).
//!
//! An entry read by [`PdfDocument::outline`] knows the object it comes from. Writing the list
//! back changes that object only where the entry changed: its title, its place (`/Parent`,
//! `/Prev`, `/Next`, `/First`, `/Last`, `/Count` with its sign), its colour `/C`, its style
//! `/F` and, when it was given another target, its `/Dest` or `/A`. Everything else — actions
//! of other kinds, destinations given by name, `/SE`, unknown entries — stays as it was.
use crate::annot::text_obj;
use crate::field_props::{action_dict, action_of, FieldActionKind};
use crate::places39::Places;
use crate::store::Document;
use crate::{
    action_target, dest_target, resolve, text_string, LinkTarget, OutlineItem, PdfDocument,
};
use lopdf::{Dictionary, Object, ObjectId};
use std::collections::HashSet;

/// Style bits of an entry (§12.3.3 Table 152 `/F`).
const ITALIC: i64 = 1;
const BOLD: i64 = 2;

impl PartialEq for OutlineItem {
    /// The same entry, whatever object holds it.
    fn eq(&self, o: &Self) -> bool {
        self.title == o.title
            && self.target == o.target
            && self.open == o.open
            && self.color == o.color
            && self.bold == o.bold
            && self.italic == o.italic
            && self.children == o.children
    }
}

impl OutlineItem {
    /// The entry for another document: it no longer names objects of the one it was read from.
    #[must_use]
    pub fn detached(mut self) -> Self {
        self.id = None;
        self.children = self.children.into_iter().map(Self::detached).collect();
        self
    }
}

/// An outline entry without its children.
pub(crate) fn entry<'a>(
    doc: &'a Document,
    id: Option<ObjectId>,
    d: &'a Dictionary,
    to: &Places<'a>,
) -> OutlineItem {
    let title = d
        .get(b"Title")
        .ok()
        .and_then(|o| resolve(doc, o).as_str().ok())
        .map(text_string)
        .unwrap_or_default();
    let target = d
        .get(b"Dest")
        .ok()
        .and_then(|o| dest_target(doc, o, to, 0))
        .or_else(|| {
            let a = resolve(doc, d.get(b"A").ok()?).as_dict().ok()?;
            action_target(doc, a, to)
        });
    let int = |k: &[u8]| {
        d.get(k)
            .ok()
            .and_then(|o| resolve(doc, o).as_i64().ok())
            .unwrap_or(0)
    };
    let flags = int(b"F");
    let color = d
        .get(b"C")
        .ok()
        .and_then(|o| resolve(doc, o).as_array().ok())
        .and_then(|a| {
            let v: Vec<f32> = a
                .iter()
                .filter_map(|o| resolve(doc, o).as_float().ok())
                .map(|v| v.clamp(0.0, 1.0))
                .collect();
            <[f32; 3]>::try_from(v.as_slice()).ok()
        });
    OutlineItem {
        title: title.replace(['\r', '\n'], " "),
        target,
        open: int(b"Count") > 0,
        color,
        bold: flags & BOLD != 0,
        italic: flags & ITALIC != 0,
        id,
        children: Vec::new(),
    }
}

impl PdfDocument {
    /// Write `items` as the document outline (one undo step; empty removes it). Entries that
    /// were read from this document keep their objects.
    pub fn set_outline(&mut self, items: &[OutlineItem]) -> Result<(), String> {
        let root = self.root_id()?;
        self.begin("bookmarks");
        let r = self.write_outline(root, items);
        self.commit();
        r
    }

    fn write_outline(&mut self, root: ObjectId, items: &[OutlineItem]) -> Result<(), String> {
        let old = self
            .doc
            .get_dictionary(root)
            .ok()
            .and_then(|c| c.get(b"Outlines").ok())
            .cloned();
        if items.is_empty() {
            if old.is_some() {
                self.touch(root);
                if let Ok(c) = self.doc.get_dictionary_mut(root) {
                    c.remove(b"Outlines");
                }
            }
            return Ok(());
        }
        let was = old
            .as_ref()
            .and_then(|o| resolve(&self.doc, o).as_dict().ok())
            .cloned();
        let top = match (&old, &was) {
            (Some(Object::Reference(r)), Some(_)) => *r,
            _ => self.add(Object::Dictionary(was.clone().unwrap_or_default())),
        };
        let mut used = HashSet::new();
        let (first, last, count) = self.write_items(items, top, &mut used)?;
        let mut d = was.unwrap_or_default();
        if !d.has(b"Type") {
            d.set("Type", Object::Name(b"Outlines".to_vec()));
        }
        d.set("First", Object::Reference(first));
        d.set("Last", Object::Reference(last));
        d.set("Count", count);
        self.put_dict(top, d);
        if old != Some(Object::Reference(top)) {
            self.touch(root);
            self.doc
                .get_dictionary_mut(root)
                .map_err(|e| e.to_string())?
                .set("Outlines", Object::Reference(top));
        }
        Ok(())
    }

    /// Replace a dictionary when it really changes.
    fn put_dict(&mut self, id: ObjectId, d: Dictionary) {
        if self.doc.get_dictionary(id).is_ok_and(|o| *o == d) {
            return;
        }
        self.touch(id);
        self.doc.objects.insert(id, Object::Dictionary(d));
    }

    /// The object entry `it` is written to: its own, a copy when that one is taken (a copied
    /// bookmark), a new one for a new bookmark.
    fn outline_object(&mut self, it: &OutlineItem, used: &mut HashSet<ObjectId>) -> ObjectId {
        let own = it.id.filter(|id| {
            self.doc
                .get_dictionary(*id)
                .is_ok_and(|d| d.has(b"Title") && d.has(b"Parent"))
        });
        match own {
            Some(id) if used.insert(id) => id,
            Some(id) => {
                let mut d = self.doc.get_dictionary(id).cloned().unwrap_or_default();
                for k in [&b"First"[..], b"Last", b"Count"] {
                    d.remove(k);
                }
                self.add(Object::Dictionary(d))
            }
            None => self.add(Object::Dictionary(Dictionary::new())),
        }
    }

    /// Write `items` as children of `parent`; returns first, last and the visible count.
    fn write_items(
        &mut self,
        items: &[OutlineItem],
        parent: ObjectId,
        used: &mut HashSet<ObjectId>,
    ) -> Result<(ObjectId, ObjectId, i64), String> {
        let ids: Vec<ObjectId> = items
            .iter()
            .map(|it| self.outline_object(it, used))
            .collect();
        let mut visible = 0_i64;
        for (k, it) in items.iter().enumerate() {
            let mut d = self
                .doc
                .get_dictionary(ids[k])
                .map_err(|e| e.to_string())?
                .clone();
            let was = entry(&self.doc, None, &d, &Places::new(&self.pages));
            if was.title != it.title || !d.has(b"Title") {
                d.set("Title", text_obj(&it.title));
            }
            d.set("Parent", Object::Reference(parent));
            for (key, other) in [
                (&b"Prev"[..], k.checked_sub(1).and_then(|k| ids.get(k))),
                (b"Next", ids.get(k + 1)),
            ] {
                match other {
                    Some(n) => d.set(key.to_vec(), Object::Reference(*n)),
                    None => {
                        d.remove(key);
                    }
                }
            }
            if was.target != it.target {
                d.remove(b"Dest");
                d.remove(b"A");
                match &it.target {
                    Some(LinkTarget::Page { index, .. }) if *index >= self.pages.len() => {}
                    Some(t) => self.set_target(&mut d, t)?,
                    None => {}
                }
            }
            if was.color != it.color {
                match it.color {
                    Some(c) => d.set("C", crate::annot::nums(&c)),
                    None => {
                        d.remove(b"C");
                    }
                }
            }
            if (was.bold, was.italic) != (it.bold, it.italic) {
                let other = d.get(b"F").and_then(Object::as_i64).unwrap_or(0) & !(BOLD | ITALIC);
                let bold = if it.bold { BOLD } else { 0 };
                let italic = if it.italic { ITALIC } else { 0 };
                d.set("F", other | bold | italic);
            }
            visible += 1;
            if it.children.is_empty() {
                if d.has(b"First") || d.has(b"Last") {
                    d.remove(b"First");
                    d.remove(b"Last");
                    d.remove(b"Count");
                }
            } else {
                let (f, l, n) = self.write_items(&it.children, ids[k], used)?;
                d.set("First", Object::Reference(f));
                d.set("Last", Object::Reference(l));
                // Positive: open, its visible descendants; negative: closed.
                d.set("Count", if it.open { n } else { -n });
                if it.open {
                    visible += n;
                }
            }
            self.put_dict(ids[k], d);
        }
        let (Some(first), Some(last)) = (ids.first(), ids.last()) else {
            return Err("no bookmarks".into());
        };
        Ok((*first, *last, visible))
    }

    /// What bookmark `id` does when it is clicked, as an action (a destination is Go to a page
    /// view); `None` without one or with an action of a kind the dialogs do not know.
    #[must_use]
    pub fn outline_action(&self, id: ObjectId) -> Option<FieldActionKind> {
        let d = self.doc.get_dictionary(id).ok()?;
        if let Some(LinkTarget::Page { index, .. }) =
            entry(&self.doc, None, d, &Places::new(&self.pages)).target
        {
            return Some(FieldActionKind::GoTo(index));
        }
        let a = resolve(&self.doc, d.get(b"A").ok()?).as_dict().ok()?;
        action_of(&self.doc, a, &self.page_ids())
    }

    /// Give bookmark `id` another action (`None`: nothing happens); one undo step. Actions
    /// chained after the first one (`/Next`, §12.6.2) stay.
    pub fn set_outline_action(
        &mut self,
        id: ObjectId,
        action: Option<&FieldActionKind>,
    ) -> Result<(), String> {
        let mut d = self
            .doc
            .get_dictionary(id)
            .map_err(|e| e.to_string())?
            .clone();
        let next = d
            .get(b"A")
            .ok()
            .and_then(|a| resolve(&self.doc, a).as_dict().ok())
            .and_then(|a| a.get(b"Next").ok())
            .cloned();
        d.remove(b"Dest");
        d.remove(b"A");
        if let Some(k) = action {
            let mut a = action_dict(k, &self.page_ids());
            if let Some(n) = next {
                a.set("Next", n);
            }
            d.set("A", a);
        }
        self.begin("bookmarks");
        self.put_dict(id, d);
        self.commit();
        Ok(())
    }
}

#[cfg(test)]
#[path = "outline27_tests.rs"]
mod tests;
