//! Round 38: comments of a shared review. Each reviewer puts their comments out as an FDF file
//! of their own; the others take in what is new in it, what changed and what went away (a list
//! of names in the file's catalog: the names of comments put out before and gone since).
use super::{text, text_obj, ties_of, Document};
use crate::{resolve, PdfDocument};
use lopdf::{Dictionary, Object, ObjectId};
use std::collections::{HashMap, HashSet};

/// Key of the names of comments that went away.
const GONE: &[u8] = b"BlueRemoved";

/// What came in from a reviewer's file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Received {
    /// New comments.
    pub added: usize,
    /// Comments that were changed since.
    pub changed: usize,
    /// Comments taken back.
    pub removed: usize,
}

/// A reviewer's file: its comments and the names of those taken back.
struct Sheet {
    src: Document,
    list: Vec<Dictionary>,
    gone: Vec<String>,
}

fn sheet(bytes: &[u8]) -> Result<Sheet, String> {
    if !bytes.starts_with(b"%FDF-") {
        return Err("not an FDF file".into());
    }
    let mut b = bytes.to_vec();
    b[1..4].copy_from_slice(b"PDF");
    let src = crate::store::read_any(b)?;
    let root = src
        .trailer
        .get(b"Root")
        .ok()
        .and_then(|o| resolve(&src, o).as_dict().ok())
        .ok_or("FDF without a catalogue")?;
    let array = |d: &Dictionary, k: &[u8]| -> Vec<Object> {
        d.get(k)
            .ok()
            .and_then(|o| resolve(&src, o).as_array().ok())
            .cloned()
            .unwrap_or_default()
    };
    let fdf = root.get(b"FDF").ok().map(|o| resolve(&src, o));
    let list = fdf
        .and_then(|o| o.as_dict().ok())
        .map(|d| array(d, b"Annots"))
        .unwrap_or_default()
        .iter()
        .filter_map(|o| resolve(&src, o).as_dict().ok().cloned())
        .collect();
    let gone = array(root, GONE)
        .iter()
        .filter_map(|o| o.as_str().ok().map(super::text_string))
        .collect();
    Ok(Sheet { src, list, gone })
}

/// The authors of the comments in a reviewer's file, one for each comment.
#[must_use]
pub fn published_by(bytes: &[u8]) -> Vec<String> {
    sheet(bytes).map_or_else(
        |_| Vec::new(),
        |s| s.list.iter().map(|d| text(&s.src, d, b"T")).collect(),
    )
}

impl PdfDocument {
    /// The comments of `author` with what hangs on them, as an FDF file for the other
    /// reviewers, and how many are theirs; `before` is the file they put out last.
    ///
    /// # Errors
    /// The file cannot be written.
    pub fn publish_comments(
        &self,
        author: &str,
        before: Option<&[u8]>,
    ) -> Result<(Vec<u8>, usize), String> {
        let own: Vec<_> = self
            .annotations()
            .into_iter()
            .filter(|a| a.author == author)
            .collect();
        let mut bytes = self.export_fdf_threads("", Some(&own))?;
        let here: HashSet<String> = self.ties31().into_iter().map(|t| t.1.name).collect();
        let mut gone = Vec::new();
        if let Some(old) = before.and_then(|b| sheet(b).ok()) {
            let theirs = |d: &&Dictionary| text(&old.src, d, b"T") == author;
            let names = old.list.iter().filter(theirs);
            gone.extend(names.map(|d| text(&old.src, d, b"NM")));
            gone.extend(old.gone);
            gone.retain(|n| !n.is_empty() && !here.contains(n));
            gone.sort_unstable();
            gone.dedup();
        }
        if !gone.is_empty() {
            bytes[1..4].copy_from_slice(b"PDF");
            let mut out = lopdf::Document::load_mem(&bytes).map_err(|e| e.to_string())?;
            let list: Vec<Object> = gone.iter().map(|n| text_obj(n)).collect();
            out.catalog_mut()
                .map_err(|e| e.to_string())?
                .set(GONE, list);
            bytes.clear();
            out.save_to(&mut bytes).map_err(|e| e.to_string())?;
            bytes[1..4].copy_from_slice(b"FDF");
        }
        Ok((bytes, own.len()))
    }

    /// Take in another reviewer's file as one undo step.
    ///
    /// # Errors
    /// It is not such a file, or a comment cannot be changed.
    pub fn receive_comments(&mut self, bytes: &[u8]) -> Result<Received, String> {
        let sheet = sheet(bytes)?;
        let mut got = Received::default();
        self.as_one_step(|me| me.receive38(bytes, &sheet, &mut got))?;
        Ok(got)
    }

    fn named38(&self) -> HashMap<String, ObjectId> {
        let ties = self.ties31().into_iter();
        ties.filter_map(|(id, t)| Some((t.name, id?))).collect()
    }

    fn receive38(&mut self, bytes: &[u8], from: &Sheet, got: &mut Received) -> Result<(), String> {
        let src = &from.src;
        let here = self.named38();
        for d in &from.list {
            let Some(&id) = here.get(&text(src, d, b"NM")) else {
                continue;
            };
            let Ok(old) = self.doc.get_dictionary(id).cloned() else {
                continue;
            };
            // A comment without a name goes by its object in both copies: named from now on.
            let unnamed = !old.has(b"NM");
            let newer = text(src, d, b"T") == text(&self.doc, &old, b"T")
                && text(src, d, b"M") > text(&self.doc, &old, b"M");
            if !unnamed && !newer {
                continue;
            }
            self.begin("comment");
            self.touch(id);
            let mut new = old.clone();
            if newer {
                let mut map = HashMap::new();
                new = Dictionary::new();
                for (k, v) in d {
                    if !matches!(
                        k.as_slice(),
                        b"Page" | b"P" | b"Popup" | b"IRT" | b"RT" | b"Parent"
                    ) {
                        let v = self.copy_in(src, v, &mut map);
                        new.set(k.clone(), v);
                    }
                }
                for k in [&b"P"[..], b"Popup", b"IRT", b"RT"] {
                    if let Ok(v) = old.get(k) {
                        new.set(k, v.clone());
                    }
                }
                got.changed += 1;
            }
            new.set("NM", text_obj(&text(src, d, b"NM")));
            if let Ok(o) = self.doc.get_object_mut(id) {
                *o = Object::Dictionary(new);
            }
            self.commit();
        }
        // Taken back: with the replies, as when they are deleted here.
        for n in &from.gone {
            let id = here.get(n).copied();
            let a = self
                .annotations()
                .into_iter()
                .find(|a| a.id.is_some() && a.id == id);
            if let Some(a) = a {
                self.delete_comment_thread(&a)?;
                got.removed += 1;
            }
        }
        got.added = self.import_comment_threads(bytes)?;
        // A reply to a comment that is gone does not come back alone.
        let now = self.named38();
        for t in ties_of(bytes) {
            if t.to.is_empty() || now.contains_key(&t.to) || here.contains_key(&t.name) {
                continue;
            }
            let id = now.get(&t.name).copied();
            let a = self
                .annotations()
                .into_iter()
                .find(|a| a.id.is_some() && a.id == id);
            if let Some(a) = a {
                self.delete_annotation(&a)?;
                got.added = got.added.saturating_sub(1);
            }
        }
        Ok(())
    }
}
