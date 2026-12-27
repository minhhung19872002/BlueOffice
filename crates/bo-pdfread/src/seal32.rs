//! Documents locked by a signature (round 32): a signature may say that nothing changes after it
//! — the signed field's lock with `/P 1` (ISO 32000-2 §12.7.5.5 Table 236, "Lock Document After
//! Signing") or a certification with DocMDP `/P 1` (ISO 32000-1 §12.8.2.2). An edit of such a
//! document is taken back as soon as it is made, whatever asked for it.
use super::Step;
use crate::{resolve, PdfDocument};
use lopdf::{Dictionary, Object};
use std::collections::HashSet;

impl PdfDocument {
    /// Whether a signature of the document allows no change at all.
    #[must_use]
    pub fn sealed(&self) -> bool {
        self.edit.seal.unwrap_or_else(|| self.find_seal())
    }

    /// An edit was taken back since the last call because the document is locked.
    pub fn take_refused(&mut self) -> bool {
        std::mem::take(&mut self.edit.refused)
    }

    /// Before the first edit: the signatures as they are in the file.
    pub(super) fn note_seal(&mut self) {
        if self.edit.seal.is_none() {
            self.edit.seal = Some(self.find_seal());
        }
    }

    /// Take `step` back.
    pub(super) fn refuse(&mut self, step: Step) {
        let structural = self.edit.structural;
        self.swap_step(step);
        self.edit.structural = structural;
        // A locked document has no changes of its own.
        if self.edit.edits == 0 {
            self.changed.clear();
        }
        self.edit.refused = true;
    }

    fn find_seal(&self) -> bool {
        let d = &self.doc;
        let Some(form) = d
            .catalog()
            .ok()
            .and_then(|c| resolve(d, c.get(b"AcroForm").ok()?).as_dict().ok())
        else {
            return false;
        };
        let mut open: Vec<&Object> = match form.get(b"Fields").map(|f| resolve(d, f)) {
            Ok(Object::Array(a)) => a.iter().collect(),
            _ => return false,
        };
        // Each field once: a damaged tree can list itself, or one node many times.
        let mut seen = HashSet::new();
        while let Some(o) = open.pop() {
            if o.as_reference().is_ok_and(|id| !seen.insert(id)) {
                continue;
            }
            let Ok(field) = resolve(d, o).as_dict() else {
                continue;
            };
            let value = field.get(b"V").map(|v| resolve(d, v));
            if let Ok(Object::Dictionary(v)) = value {
                let lock = field.get(b"Lock").map(|l| resolve(d, l));
                let locked = matches!(lock, Ok(Object::Dictionary(l))
                    if l.get(b"P").ok().and_then(|o| resolve(d, o).as_i64().ok()) == Some(1));
                if locked || self.seals(v) {
                    return true;
                }
            }
            if let Ok(Object::Array(kids)) = field.get(b"Kids").map(|k| resolve(d, k)) {
                open.extend(kids);
            }
        }
        false
    }

    /// Whether signature dictionary `v` has a transform that allows nothing.
    fn seals(&self, v: &Dictionary) -> bool {
        let d = &self.doc;
        let Ok(Object::Array(refs)) = v.get(b"Reference").map(|r| resolve(d, r)) else {
            return false;
        };
        refs.iter().any(|r| {
            let Ok(r) = resolve(d, r).as_dict() else {
                return false;
            };
            let name = |x: &Dictionary, k: &[u8]| {
                x.get(k)
                    .ok()
                    .and_then(|o| resolve(d, o).as_name().ok().map(<[u8]>::to_vec))
            };
            let Ok(Object::Dictionary(p)) = r.get(b"TransformParams").map(|p| resolve(d, p)) else {
                return false;
            };
            let none = p.get(b"P").ok().and_then(|o| resolve(d, o).as_i64().ok()) == Some(1);
            none && name(r, b"TransformMethod").as_deref() == Some(b"DocMDP")
        })
    }
}
