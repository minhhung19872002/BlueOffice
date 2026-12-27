//! Round 37: what an edit takes out does not stay in the file. An incremental update (ISO
//! 32000-1 §7.5.6) keeps every earlier state readable, so once something was removed or replaced
//! the next save writes the file anew, without what nothing refers to. Only where a signature
//! holds for the bytes as they are is the file still appended to
//! ([`PdfDocument::keeps_deleted`]).
use super::Step;
use crate::store::Document;
use crate::{resolve, PdfDocument};
use lopdf::{Dictionary, Object, ObjectId};
use std::collections::HashSet;

/// Nesting followed in an object.
const DEPTH: usize = 64;

/// Whether losing `o` loses anything somebody could read: not sizes, places and flags, nor an
/// object that was never in the file.
fn tells(o: &Object, fresh: &HashSet<ObjectId>) -> bool {
    match o {
        Object::Null | Object::Boolean(_) | Object::Integer(_) | Object::Real(_) => false,
        Object::Reference(r) => !fresh.contains(r),
        _ => true,
    }
}

fn dict_loses(was: &Dictionary, now: &Dictionary, fresh: &HashSet<ObjectId>, deep: usize) -> bool {
    was.iter().any(|(k, v)| {
        // When it was changed last.
        !matches!(k.as_slice(), b"M" | b"ModDate")
            && match now.get(k) {
                Ok(n) => loses(v, n, fresh, deep),
                Err(_) => tells(v, fresh),
            }
    })
}

/// Whether something in `was` is not in `now`; what was only added does not count.
fn loses(was: &Object, now: &Object, fresh: &HashSet<ObjectId>, deep: usize) -> bool {
    if deep == 0 {
        return was != now;
    }
    match (was, now) {
        (Object::Dictionary(a), Object::Dictionary(b)) => dict_loses(a, b, fresh, deep - 1),
        (Object::Stream(a), Object::Stream(b)) => {
            a.content != b.content || dict_loses(&a.dict, &b.dict, fresh, deep - 1)
        }
        (Object::Array(a), Object::Array(b)) => {
            let mut rest = b.iter();
            a.iter()
                .any(|x| tells(x, fresh) && !rest.any(|y| !loses(x, y, fresh, deep - 1)))
        }
        _ => tells(was, fresh) && was != now,
    }
}

/// The same for what is seen on a page: its content, its comments and fields.
fn shown_loses(was: &Object, now: &Object, fresh: &HashSet<ObjectId>) -> bool {
    match (was, now) {
        (Object::Dictionary(a), Object::Dictionary(b)) if a.has_type(b"Page") => {
            [b"Contents".as_slice(), b"Annots"].iter().any(|k| {
                let entry = |d: &Dictionary| d.get(k).cloned().unwrap_or(Object::Null);
                loses(&entry(a), &entry(b), fresh, DEPTH)
            })
        }
        (Object::Dictionary(a), _) => a.has(b"Rect") && loses(was, now, fresh, DEPTH),
        (Object::Stream(a), _) => !a.dict.has_type(b"Metadata") && loses(was, now, fresh, DEPTH),
        // A list of comments or of contents.
        (Object::Array(_), _) => loses(was, now, fresh, DEPTH),
        _ => false,
    }
}

/// Every object `o` refers to.
pub(super) fn refs(o: &Object, out: &mut Vec<ObjectId>) {
    match o {
        Object::Reference(r) => out.push(*r),
        Object::Array(a) => a.iter().for_each(|v| refs(v, out)),
        Object::Dictionary(d) => d.iter().for_each(|(_, v)| refs(v, out)),
        Object::Stream(s) => s.dict.iter().for_each(|(_, v)| refs(v, out)),
        _ => {}
    }
}

impl PdfDocument {
    /// Look at what a finished step took out of the file; whether a page showed it.
    pub(super) fn note_lost(&mut self, step: &Step) -> bool {
        let mut shown = false;
        let e = &mut self.edit;
        e.fresh
            .extend(step.before.iter().filter(|b| b.1.is_none()).map(|b| b.0));
        for (id, was) in &step.before {
            let Some(was) = was.as_ref().filter(|_| !e.fresh.contains(id)) else {
                continue;
            };
            let now = self.doc.objects.get(id).unwrap_or(&Object::Null);
            if !e.lost {
                e.lost = loses(was, now, &e.fresh, DEPTH);
            }
            if shown_loses(was, now, &e.fresh) {
                shown = true;
                e.cut.insert(*id);
            }
        }
        shown
    }

    /// Whether the next save writes the file anew because something was taken out of it.
    pub(crate) fn leaves_out(&self) -> bool {
        !self.edit.structural
            && self.fault().is_none()
            && !self.signed_fields()
            && (self.edit.lost || self.spare_changed())
    }

    /// Something was taken out, but the next save has to append to the signed file: what was
    /// deleted or replaced can still be found in its earlier part.
    #[must_use]
    pub fn keeps_deleted(&self) -> bool {
        self.edit.lost && !self.edit.structural && self.signed_fields()
    }

    /// The objects to append: the changed ones, and those they need that the last whole save
    /// left out because nothing referred to them then.
    pub(crate) fn to_append(&self) -> Vec<ObjectId> {
        let mut out = self.changed.clone();
        if self.edit.absent.is_empty() {
            return out;
        }
        let spare = self.spare();
        let mut have: HashSet<ObjectId> = out.iter().copied().collect();
        let mut at = 0;
        while let Some(id) = out.get(at).copied() {
            at += 1;
            let mut to = Vec::new();
            if let Some(o) = self.doc.objects.get(&id) {
                refs(o, &mut to);
            }
            to.retain(|r| self.edit.absent.contains(r) && !spare.contains(r) && have.insert(*r));
            out.extend(to);
        }
        out
    }

    /// Comments, fields and layers taken out since opening that are not back.
    pub(crate) fn gone_parts(&self) -> HashSet<ObjectId> {
        let mut gone = self.edit.gone_parts.clone();
        if gone.is_empty() {
            return gone;
        }
        let doc = &self.doc;
        for p in &self.pages {
            let list = doc.get_dictionary(p.id).and_then(|d| d.get(b"Annots"));
            if let Ok(Object::Array(a)) = list.map(|o| resolve(doc, o)) {
                for r in a.iter().filter_map(|o| o.as_reference().ok()) {
                    gone.remove(&r);
                }
            }
        }
        for g in self.layer_groups() {
            gone.remove(&g);
        }
        for f in self.field_list().iter() {
            gone.remove(&f.field);
            gone.remove(&f.widget);
        }
        gone
    }

    /// Whether pictures of the pages in the file show what was taken out.
    pub(super) fn old_thumbs(&self) -> bool {
        self.edit.seen || self.edit.undo.iter().any(|s| s.shown)
    }

    /// After a save such pictures do not come back, by a later save or by Undo.
    pub(super) fn forget_thumbs(&mut self) {
        if !self.old_thumbs() {
            return;
        }
        for p in &self.pages {
            if let Ok(d) = self.doc.get_dictionary_mut(p.id) {
                d.remove(b"Thumb");
            }
        }
        let e = &mut self.edit;
        for s in e.undo.iter_mut().chain(&mut e.redo) {
            s.shown = false;
            for (_, was) in &mut s.before {
                if let Some(Object::Dictionary(d)) = was {
                    d.remove(b"Thumb");
                }
            }
        }
        e.seen = false;
    }

    /// Pictures of the pages kept in the file (§12.3.4) show them as they were.
    pub(crate) fn drop_thumbs(&self, doc: &mut Document) {
        for p in &self.pages {
            if let Ok(d) = doc.get_dictionary_mut(p.id) {
                d.remove(b"Thumb");
            }
        }
    }

    /// The metadata stream says what the information dictionary says (§14.3.2): entry `key` is
    /// `value` there too, when it is there.
    pub(crate) fn info_in_xmp(&mut self, key: &str, value: &str) {
        let Some(old) = self.xmp18() else { return };
        let Some(id) =
            (self.doc.catalog().ok()).and_then(|c| c.get(b"Metadata").ok()?.as_reference().ok())
        else {
            return;
        };
        let v = value.trim();
        let v = v.replace('&', "&amp;").replace('<', "&lt;");
        let v = v.replace('>', "&gt;").replace('"', "&quot;");
        let list =
            |kind: &str, lang: &str| format!("<rdf:{kind}><rdf:li{lang}>{v}</rdf:li></rdf:{kind}>");
        let lang = " xml:lang=\"x-default\"";
        let own = format!("pdfx:{key}");
        let tags = match key {
            "Title" => vec![("dc:title", list("Alt", lang))],
            "Author" => vec![("dc:creator", list("Seq", ""))],
            "Subject" => vec![("dc:description", list("Alt", lang))],
            "Keywords" => vec![("pdf:Keywords", v.clone()), ("dc:subject", list("Bag", ""))],
            "Creator" => vec![("xmp:CreatorTool", v.clone())],
            "Producer" => vec![("pdf:Producer", v.clone())],
            _ => vec![(own.as_str(), v.clone())],
        };
        let mut new = old.clone();
        for (tag, inner) in tags {
            new = with_property(&new, tag, &inner, &v);
        }
        if new != old {
            self.touch(id);
            self.set_stream_raw(id, new.into_bytes());
        }
    }
}

/// `x` with property `tag`, where it is an element or an attribute, set to `inner` or `plain`;
/// taken out when `plain` is empty.
fn with_property(x: &str, tag: &str, inner: &str, plain: &str) -> String {
    let mut out = String::with_capacity(x.len());
    let mut rest = x;
    while let Some(at) = rest.find(tag) {
        let (before, from) = rest.split_at(at);
        let after = &from[tag.len()..];
        let next = after.chars().next().unwrap_or(' ');
        if before.ends_with('<') && (next == '>' || next == '/' || next.is_whitespace()) {
            let close = format!("</{tag}>");
            let head = after.find('>').map_or(after.len(), |i| i + 1);
            let end = if after[..head].ends_with("/>") {
                head
            } else {
                after.find(&close).map_or(head, |i| i + close.len())
            };
            out.push_str(&before[..before.len() - 1]);
            if !plain.is_empty() {
                out.push_str(&format!("<{tag}>{inner}{close}"));
            }
            rest = &after[end..];
        } else if before.ends_with(char::is_whitespace) && after.trim_start().starts_with('=') {
            let v = after.trim_start()[1..].trim_start();
            let quote = v.chars().next().filter(|c| matches!(c, '"' | '\''));
            let end = quote.and_then(|q| v[1..].find(q)).map_or(0, |i| i + 2);
            out.push_str(before);
            if !plain.is_empty() {
                out.push_str(&format!("{tag}=\"{plain}\""));
            }
            rest = &v[end..];
        } else {
            out.push_str(before);
            out.push_str(tag);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
#[path = "traces37_tests.rs"]
mod tests;
