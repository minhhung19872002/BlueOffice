//! Document editing for BlueEditor: page organisation (insert, delete, reorder, rotate,
//! extract, merge, split), undo / redo of every edit and the full rewrite save (ISO 32000-1,
//! §7.5 file structure, §7.7.3 page tree, §7.6 encryption).
//!
//! Edits work on the in-memory object graph. Every change goes through [`PdfDocument::touch`],
//! which remembers the object's previous value in the open undo step, so undo restores objects
//! exactly. The page tree is rewritten flat (one `/Pages` node) with each page's inherited
//! attributes copied onto it (§7.7.3.4), which keeps every later reorder a simple list edit.
use crate::source::{Bytes, Parts};
use crate::store::Document;
use crate::{resolve, PdfDocument};
use lopdf::{Dictionary, Object, ObjectId, Stream};
use std::collections::{HashMap, HashSet};

/// How [`PdfDocument::save_full`] writes the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveOptions {
    /// Flate-compress streams that have no filter (§7.4.4).
    pub compress: bool,
    /// Pack objects into object streams with a cross-reference stream (§7.5.7, §7.5.8).
    pub object_streams: bool,
    /// Drop objects nothing refers to (deleted pages, replaced content).
    pub prune: bool,
}

impl Default for SaveOptions {
    fn default() -> Self {
        Self {
            compress: true,
            object_streams: false,
            prune: true,
        }
    }
}

/// What a protected document allows without the permissions password (ISO 32000-1
/// §7.6.3.2, Table 22).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct Permissions {
    /// Print (bit 3) in high quality (bit 12).
    pub print: bool,
    /// Change the document (bit 4).
    pub modify: bool,
    /// Copy text and graphics (bit 5).
    pub copy: bool,
    /// Add comments and fill fields (bits 6, 9).
    pub annotate: bool,
    /// Insert, delete and rotate pages (bit 11).
    pub assemble: bool,
}

impl Default for Permissions {
    fn default() -> Self {
        Self {
            print: true,
            modify: true,
            copy: true,
            annotate: true,
            assemble: true,
        }
    }
}

impl Permissions {
    pub(crate) fn flags(self) -> lopdf::Permissions {
        use lopdf::Permissions as P;
        let mut p = P::COPYABLE_FOR_ACCESSIBILITY;
        if self.print {
            p |= P::PRINTABLE | P::PRINTABLE_IN_HIGH_QUALITY;
        }
        if self.modify {
            p |= P::MODIFIABLE;
        }
        if self.copy {
            p |= P::COPYABLE;
        }
        if self.annotate {
            p |= P::ANNOTABLE | P::FILLABLE;
        }
        if self.assemble {
            p |= P::ASSEMBLABLE;
        }
        p
    }
}

/// One undoable edit: previous values of the objects it changed (`None`: it created them).
#[derive(Default, Clone)]
pub(crate) struct Step {
    before: Vec<(ObjectId, Option<Object>)>,
    seen: HashSet<ObjectId>,
    /// Page tree order changed (pages info must be rescanned).
    structural: bool,
    /// It takes something out that a page showed (`traces37`).
    shown: bool,
    /// Pages, page contents and forms it takes something out of (`spare38`).
    cut: HashSet<ObjectId>,
    /// It takes something out for good ([`PdfDocument::for_good`]).
    for_good: bool,
    label: String,
    /// The file identifier before the step (null: none), when it changed.
    id: Option<Object>,
}

/// Undo state of a document.
#[derive(Default)]
pub(crate) struct EditState {
    undo: Vec<Step>,
    redo: Vec<Step>,
    open: Option<Step>,
    /// Page tree edits since the last save: the next save rewrites the file.
    pub structural: bool,
    /// The document is an earlier state of its file ([`PdfDocument::recovered`]).
    pub recovered: bool,
    /// Edits since the last save.
    pub edits: u32,
    /// Edits before the last save.
    pub counted: u32,
    /// Steps so far that took something out for good.
    purges: u32,
    /// Content streams made by editing a page (one per page, already wrapped in `q … Q`).
    pub own_streams: HashSet<ObjectId>,
    /// Character encoders of fonts by font object (`None`: text cannot be encoded).
    pub encoders: HashMap<ObjectId, Option<Encoder>>,
    /// Page objects are listed with those of hidden layers and those that cannot be shown.
    pub every_object: bool,
    /// An undo group is open ([`PdfDocument::begin_group`]).
    pub group: bool,
    /// Embedded fallback fonts (serif?) by font object.
    pub embedded: HashMap<usize, ObjectId>,
    /// Pages deleted since opening: a saved file does not carry them.
    pub gone: HashSet<ObjectId>,
    /// Comments, fields and layers taken out since opening (`traces37`).
    pub gone_parts: HashSet<ObjectId>,
    /// Something of the file was taken out or replaced since the last save.
    pub lost: bool,
    /// Something a page showed was taken out by an edit that is not listed for Undo any more.
    pub seen: bool,
    /// Objects made since the last save.
    pub fresh: HashSet<ObjectId>,
    /// Objects the file does not have since it was written anew: nothing referred to them.
    pub absent: HashSet<ObjectId>,
    /// What edits cut (`Step::cut`) that are not listed for Undo any more.
    pub cut: HashSet<ObjectId>,
    /// What changed since a window asked which pages it has to draw again (`redraw37`).
    pub moved: redraw37::Moved,
    /// Whether a signature locks the document (`seal32`; `None`: not looked at yet).
    seal: Option<bool>,
    /// An edit of a locked document was taken back.
    refused: bool,
    /// The `/P` permissions while the permissions password is not given (`rights35`).
    pub held: Option<i32>,
}

#[path = "redraw37.rs"]
mod redraw37;
#[path = "rights35.rs"]
mod rights35;
#[path = "seal32.rs"]
mod seal32;
#[path = "spare38.rs"]
mod spare38;
#[path = "traces37.rs"]
mod traces37;
pub use rights35::Rights;

impl EditState {
    /// A document just opened; `structural`: its next save rewrites the file.
    pub(crate) fn whole_file(structural: bool) -> Self {
        Self {
            structural,
            ..Self::default()
        }
    }
}

const UNDO_LIMIT: usize = 100;

/// Codes of each character in one font.
pub(crate) type Encoder = std::rc::Rc<HashMap<char, Vec<u8>>>;

/// Inheritable page attributes (§7.7.3.4, Table 31).
const INHERITED: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

/// Raw value (maybe a reference) of an inheritable attribute of a page or its ancestors.
pub(crate) fn inherited_raw(doc: &Document, page: ObjectId, key: &[u8]) -> Option<Object> {
    let mut d = doc.get_dictionary(page).ok()?;
    for _ in 0..32 {
        if let Ok(v) = d.get(key) {
            return Some(v.clone());
        }
        d = resolve(doc, d.get(b"Parent").ok()?).as_dict().ok()?;
    }
    None
}

/// Map every object id of `doc` to `start..` (but the ids in `fixed` to the ones given there)
/// and rewrite references (trailer included).
fn renumber(
    doc: &mut Document,
    start: u32,
    fixed: &HashMap<ObjectId, ObjectId>,
) -> HashMap<ObjectId, ObjectId> {
    let ids: Vec<ObjectId> = doc.objects.keys().copied().collect();
    let map: HashMap<ObjectId, ObjectId> = ids
        .iter()
        .enumerate()
        .map(|(k, id)| {
            let new = fixed.get(id).copied().unwrap_or((start + k as u32, 0));
            (*id, new)
        })
        .collect();
    fn fix(o: &mut Object, map: &HashMap<ObjectId, ObjectId>) {
        match o {
            Object::Reference(r) => {
                // A reference to a missing object becomes null (§7.3.10).
                *o = map.get(r).map_or(Object::Null, |n| Object::Reference(*n));
            }
            Object::Array(a) => a.iter_mut().for_each(|v| fix(v, map)),
            Object::Dictionary(d) => d.iter_mut().for_each(|(_, v)| fix(v, map)),
            Object::Stream(s) => s.dict.iter_mut().for_each(|(_, v)| fix(v, map)),
            _ => {}
        }
    }
    let old = std::mem::take(&mut doc.objects);
    for (id, mut o) in old {
        fix(&mut o, &map);
        doc.objects.insert(map[&id], o);
    }
    let mut t = std::mem::take(&mut doc.trailer);
    t.iter_mut().for_each(|(_, v)| fix(v, &map));
    doc.trailer = t;
    doc.max_id = start + ids.len() as u32;
    map
}

/// Copy the inherited attributes onto each page so it can move under another parent.
fn materialize(doc: &mut Document, pages: &[ObjectId]) {
    for &id in pages {
        let values: Vec<(&[u8], Object)> = INHERITED
            .iter()
            .filter_map(|k| inherited_raw(doc, id, k).map(|v| (*k, v)))
            .collect();
        if let Ok(d) = doc.get_dictionary_mut(id) {
            for (k, v) in values {
                if !d.has(k) {
                    d.set(k.to_vec(), v);
                }
            }
        }
    }
}

fn flate(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
}

/// Streams that may be (re)compressed: no filter yet, not metadata (kept readable, §14.3.2).
fn compressible(s: &Stream) -> bool {
    s.dict.get(b"Filter").is_err()
        && s.dict.get(b"Type").and_then(Object::as_name).ok() != Some(b"Metadata")
        && s.content.len() > 64
}

impl PdfDocument {
    // ---- Undo ----------------------------------------------------------------------------

    /// Start an undo step named `label` (nested calls join the open step).
    pub(crate) fn begin(&mut self, label: &str) {
        self.note_seal();
        if self.edit.open.is_none() {
            self.edit.open = Some(Step {
                label: label.to_owned(),
                ..Step::default()
            });
        }
    }

    /// The open step takes something out for good: the next save writes the file anew (an
    /// appended update keeps what was there), and then the step cannot be undone any more.
    pub(crate) fn for_good(&mut self) {
        if let Some(step) = self.edit.open.as_mut() {
            step.structural = true;
            step.for_good = true;
            self.edit.purges += 1;
        }
    }

    /// Take the newest step back without a trace.
    pub(crate) fn drop_last_step(&mut self) {
        if self.undo() {
            self.edit.redo.pop();
        }
    }

    /// Remember `id`'s current value in the open step before it changes.
    pub(crate) fn touch(&mut self, id: ObjectId) {
        // A picture being decoded ahead may be the one that changes.
        self.images.pending.clear();
        if let Some(step) = self.edit.open.as_mut() {
            // Only the first change in a step clones the old value (typing touches the page
            // stream on every key).
            if step.seen.insert(id) {
                let prev = self.doc.objects.get(&id).cloned();
                step.before.push((id, prev));
            }
        }
        if !self.changed.contains(&id) {
            self.changed.push(id);
        }
    }

    /// Add a new object inside the open step.
    pub(crate) fn add(&mut self, o: Object) -> ObjectId {
        let id = self.doc.add_object(o);
        if let Some(step) = self.edit.open.as_mut() {
            step.seen.insert(id);
            step.before.push((id, None));
        }
        self.changed.push(id);
        id
    }

    /// Close the open step; it becomes the newest undo entry.
    pub(crate) fn commit(&mut self) {
        if self.edit.group {
            return;
        }
        let Some(mut step) = self.edit.open.take() else {
            return;
        };
        if step.before.is_empty() && step.id.is_none() {
            return;
        }
        if self.edit.seal == Some(true) || !self.allows(&step) {
            self.refuse(step);
            return;
        }
        step.cut = self.note_lost(&step);
        step.shown = !step.cut.is_empty();
        self.edit.moved.note(&step);
        if step.structural {
            self.edit.structural = true;
            self.refresh_pages();
        }
        self.edit.edits += 1;
        self.edit.redo.clear();
        self.edit.undo.push(step);
        if self.edit.undo.len() > UNDO_LIMIT {
            let old = self.edit.undo.remove(0);
            self.edit.seen |= old.shown;
            self.edit.cut.extend(old.cut);
        }
    }

    /// Join the newest `n` undo steps into one (an action made of several edits).
    pub fn merge_last_steps(&mut self, n: usize) {
        if n < 2 || self.edit.undo.len() < n {
            return;
        }
        let tail = self.edit.undo.split_off(self.edit.undo.len() - n);
        let mut it = tail.into_iter();
        let Some(mut first) = it.next() else { return };
        for s in it {
            for (id, prev) in s.before {
                if first.seen.insert(id) {
                    first.before.push((id, prev));
                }
            }
            first.structural |= s.structural;
            first.for_good |= s.for_good;
            first.shown |= s.shown;
            first.cut.extend(s.cut);
            first.id = first.id.take().or(s.id);
        }
        self.edit.undo.push(first);
    }

    /// Whether an edit can be undone.
    pub fn can_undo(&self) -> bool {
        !self.edit.undo.is_empty()
    }

    /// Whether an undone edit can be redone.
    pub fn can_redo(&self) -> bool {
        !self.edit.redo.is_empty()
    }

    /// Objects the newest edit changed; `None` when it changed the page tree.
    pub(crate) fn last_step31(&self) -> Option<Vec<ObjectId>> {
        let s = self.edit.undo.last().filter(|s| !s.structural)?;
        Some(s.before.iter().map(|b| b.0).collect())
    }

    /// Name of the edit [`PdfDocument::undo`] would revert.
    pub fn undo_label(&self) -> Option<&str> {
        self.edit.undo.last().map(|s| s.label.as_str())
    }

    fn swap_step(&mut self, step: Step) -> Step {
        let mut inverse = Step {
            label: step.label.clone(),
            structural: step.structural,
            for_good: step.for_good,
            shown: step.shown,
            cut: step.cut.clone(),
            ..Step::default()
        };
        for (id, value) in step.before.into_iter().rev() {
            let now = match value {
                Some(v) => self.doc.objects.insert(id, v),
                None => self.doc.objects.remove(&id),
            };
            inverse.seen.insert(id);
            inverse.before.push((id, now));
            if !self.changed.contains(&id) {
                self.changed.push(id);
            }
        }
        inverse.before.reverse();
        if let Some(old) = step.id {
            inverse.id = Some(self.swap_file_id(old));
        }
        self.note_lost(&inverse);
        self.edit.moved.note(&inverse);
        // What the step refers to may not be in the file any more.
        if inverse.structural || !self.edit.absent.is_empty() {
            self.edit.structural = true;
        }
        self.refresh_pages();
        // Cached fonts and images may belong to objects that changed.
        self.font_cache = crate::font::FontCache::default();
        self.images = crate::interp::ImageCache::default();
        self.edit.encoders.clear();
        inverse
    }

    /// Put `id` (null: none) in the place of the file identifier; what was there.
    fn swap_file_id(&mut self, id: Object) -> Object {
        let old = self.doc.trailer.remove(b"ID");
        if id != Object::Null {
            self.doc.trailer.set("ID", id);
        }
        old.unwrap_or(Object::Null)
    }

    /// Give the file an identifier (§14.4) inside the open step.
    pub(crate) fn set_file_id(&mut self) {
        let id = Object::String(
            new_file_id(self.doc.objects.len()),
            lopdf::StringFormat::Hexadecimal,
        );
        let old = self.swap_file_id(Object::Array(vec![id.clone(), id]));
        if let Some(step) = self.edit.open.as_mut() {
            step.id.get_or_insert(old);
        }
    }

    /// Revert the newest edit; false when there is none.
    pub fn undo(&mut self) -> bool {
        if self.edit.group {
            self.end_group();
        }
        let Some(step) = self.edit.undo.pop() else {
            return false;
        };
        let inv = self.swap_step(step);
        self.edit.redo.push(inv);
        self.edit.edits += 1;
        true
    }

    /// Apply the newest undone edit again; false when there is none.
    pub fn redo(&mut self) -> bool {
        let Some(step) = self.edit.redo.pop() else {
            return false;
        };
        let inv = self.swap_step(step);
        self.edit.undo.push(inv);
        self.edit.edits += 1;
        true
    }

    /// Re-read page sizes, rotations and labels after the page tree changed.
    pub(crate) fn refresh_pages(&mut self) {
        let (pages, labelled) = crate::scan_pages(&self.doc);
        self.pages = pages;
        self.labelled = labelled;
    }

    // ---- Page tree -----------------------------------------------------------------------

    fn root_pages(&self) -> Result<ObjectId, String> {
        self.doc
            .catalog()
            .map_err(|e| e.to_string())?
            .get(b"Pages")
            .and_then(Object::as_reference)
            .map_err(|_| "the catalog has no page tree".to_owned())
    }

    /// Make `order` the page list: one `/Pages` node whose kids are the pages.
    pub(crate) fn set_page_order(&mut self, order: &[ObjectId]) -> Result<(), String> {
        let root = self.root_pages()?;
        for &id in order {
            self.touch(id);
        }
        materialize(&mut self.doc, order);
        for &id in order {
            if let Ok(d) = self.doc.get_dictionary_mut(id) {
                d.set("Parent", Object::Reference(root));
            }
        }
        self.touch(root);
        let d = self
            .doc
            .get_dictionary_mut(root)
            .map_err(|e| e.to_string())?;
        d.set(
            "Kids",
            order
                .iter()
                .map(|&id| Object::Reference(id))
                .collect::<Vec<_>>(),
        );
        d.set("Count", order.len() as i64);
        d.remove(b"Parent");
        if let Some(step) = self.edit.open.as_mut() {
            step.structural = true;
        }
        Ok(())
    }

    pub(crate) fn page_ids(&self) -> Vec<ObjectId> {
        self.pages.iter().map(|p| p.id).collect()
    }

    /// Rotate pages by `quarter_turns` × 90° clockwise (`/Rotate`, §7.7.3.3).
    pub fn rotate_pages(&mut self, pages: &[usize], quarter_turns: i32) -> Result<(), String> {
        let ids: Vec<(ObjectId, u16)> = pages
            .iter()
            .filter_map(|&i| self.pages.get(i).map(|p| (p.id, p.rotate)))
            .collect();
        if ids.is_empty() {
            return Err("no pages".into());
        }
        self.begin("rotate");
        // A page's own /Rotate wins over an inherited one, so the page tree stays as it is.
        for (id, rot) in &ids {
            self.touch(*id);
            let r = (i32::from(*rot) + quarter_turns * 90).rem_euclid(360);
            if let Ok(d) = self.doc.get_dictionary_mut(*id) {
                d.set("Rotate", i64::from(r));
            }
        }
        self.commit();
        // Only these pages have another shape (unless the edit was refused).
        let turned: HashSet<ObjectId> = ids.into_iter().map(|p| p.0).collect();
        for p in self.pages.iter_mut().filter(|p| turned.contains(&p.id)) {
            let own = self.doc.get_dictionary(p.id).ok();
            let Some(r) = own.and_then(|d| d.get(b"Rotate").ok()?.as_i64().ok()) else {
                continue;
            };
            let r = (r.rem_euclid(360) / 90 * 90) as u16;
            if (r + p.rotate) % 180 == 90 {
                std::mem::swap(&mut p.width, &mut p.height);
            }
            p.rotate = r;
        }
        Ok(())
    }

    /// Delete pages (at least one page stays).
    pub fn delete_pages(&mut self, pages: &[usize]) -> Result<(), String> {
        let drop: HashSet<usize> = pages.iter().copied().collect();
        let order: Vec<ObjectId> = self
            .pages
            .iter()
            .enumerate()
            .filter(|(i, _)| !drop.contains(i))
            .map(|(_, p)| p.id)
            .collect();
        if order.is_empty() {
            return Err("a document keeps at least one page".into());
        }
        if order.len() == self.pages.len() {
            return Ok(());
        }
        let gone: HashSet<ObjectId> = drop
            .iter()
            .filter_map(|&i| self.pages.get(i).map(|p| p.id))
            .collect();
        let places: Vec<usize> = drop.into_iter().filter(|i| *i < self.pages.len()).collect();
        self.begin("delete");
        self.set_page_order(&order)?;
        self.forget_pages(&gone);
        self.patch(|p| p.shift_labels(&places, 0, 0, order.len()));
        self.edit.gone.extend(gone);
        self.commit();
        Ok(())
    }

    /// Reverse the order of `pages` among themselves (all pages when `pages` is empty).
    pub fn reverse_pages(&mut self, pages: &[usize]) -> Result<(), String> {
        let n = self.pages.len();
        let mut sel: Vec<usize> = if pages.is_empty() {
            (0..n).collect()
        } else {
            pages.iter().copied().filter(|&i| i < n).collect()
        };
        sel.sort_unstable();
        sel.dedup();
        if sel.len() < 2 {
            return Ok(());
        }
        let mut order = self.page_ids();
        let ids: Vec<ObjectId> = sel.iter().map(|&i| order[i]).collect();
        for (k, &i) in sel.iter().enumerate() {
            order[i] = ids[ids.len() - 1 - k];
        }
        self.begin("reverse");
        self.set_page_order(&order)?;
        self.commit();
        Ok(())
    }

    /// Protect the document with passwords (standard security handler, AES-128, §7.6.3.2):
    /// `user` opens it (empty: anyone opens it), `owner` changes the permissions. An empty
    /// `owner` removes the protection. Written by the next save, which rewrites the file.
    pub fn set_password(&mut self, user: &str, owner: &str) -> Result<(), String> {
        self.set_protection(user, owner, Permissions::default(), true)
    }

    /// Protect the document: `user` opens it, `owner` changes the permissions, `allow` is what
    /// it allows without the owner password; AES-256 (security handler revision 6, ISO
    /// 32000-2 §7.6.4.4) or AES-128 (revision 4). An empty `owner` removes the protection.
    pub fn set_protection(
        &mut self,
        user: &str,
        owner: &str,
        allow: Permissions,
        aes256: bool,
    ) -> Result<(), String> {
        let cipher = if aes256 {
            Cipher::Aes256
        } else {
            Cipher::Aes128
        };
        self.set_protection_with(user, owner, allow, cipher, true)
    }

    /// [`PdfDocument::set_protection`] with the cipher chosen and, for the AES ciphers,
    /// whether the metadata stream is encrypted too (`/EncryptMetadata`, ISO 32000-1 Table
    /// 20); RC4 128-bit is security handler revision 3 (§7.6.3.2), metadata always encrypted.
    pub fn set_protection_with(
        &mut self,
        user: &str,
        owner: &str,
        allow: Permissions,
        cipher: Cipher,
        encrypt_metadata: bool,
    ) -> Result<(), String> {
        let aes256 = cipher == Cipher::Aes256;
        use lopdf::encryption::crypt_filters::{Aes128CryptFilter, Aes256CryptFilter, CryptFilter};
        use lopdf::{EncryptionState, EncryptionVersion};
        if let Ok(e) = self
            .doc
            .trailer
            .get(b"Encrypt")
            .and_then(Object::as_reference)
        {
            self.doc.objects.remove(&e);
        }
        self.doc.trailer.remove(b"Encrypt");
        self.doc.encryption_state = None;
        // Whoever sets the protection holds its password.
        self.edit.held = None;
        if !owner.is_empty() {
            if !self.doc.trailer.has(b"ID") {
                let id = Object::String(
                    new_file_id(self.doc.objects.len()),
                    lopdf::StringFormat::Hexadecimal,
                );
                self.doc.trailer.set("ID", vec![id.clone(), id]);
            }
            let mut filters: std::collections::BTreeMap<Vec<u8>, std::sync::Arc<dyn CryptFilter>> =
                std::collections::BTreeMap::new();
            let state = if cipher == Cipher::Rc4 {
                EncryptionState::try_from(EncryptionVersion::V2 {
                    document: &self.doc,
                    owner_password: owner,
                    user_password: user,
                    key_length: 128,
                    permissions: allow.flags(),
                })
            } else if aes256 {
                filters.insert(b"StdCF".to_vec(), std::sync::Arc::new(Aes256CryptFilter));
                let key = file_key()?;
                EncryptionState::try_from(EncryptionVersion::V5 {
                    encrypt_metadata,
                    crypt_filters: filters,
                    file_encryption_key: &key,
                    stream_filter: b"StdCF".to_vec(),
                    string_filter: b"StdCF".to_vec(),
                    owner_password: owner,
                    user_password: user,
                    permissions: allow.flags(),
                })
            } else {
                filters.insert(b"StdCF".to_vec(), std::sync::Arc::new(Aes128CryptFilter));
                EncryptionState::try_from(EncryptionVersion::V4 {
                    document: &self.doc,
                    encrypt_metadata,
                    crypt_filters: filters,
                    stream_filter: b"StdCF".to_vec(),
                    string_filter: b"StdCF".to_vec(),
                    owner_password: owner,
                    user_password: user,
                    permissions: allow.flags(),
                })
            }
            .map_err(|e| e.to_string())?;
            self.doc.encryption_state = Some(state);
        }
        self.edit.structural = true;
        self.edit.edits += 1;
        Ok(())
    }

    /// Move `pages` (in their current order) so they start at index `to` of the pages that
    /// remain (`to` counts positions before the move: dropping before page `k` passes `k`).
    pub fn move_pages(&mut self, pages: &[usize], to: usize) -> Result<(), String> {
        let set: HashSet<usize> = pages.iter().copied().collect();
        let ids = self.page_ids();
        let moving: Vec<ObjectId> = (0..ids.len())
            .filter(|i| set.contains(i))
            .map(|i| ids[i])
            .collect();
        if moving.is_empty() {
            return Ok(());
        }
        let before = (0..to.min(ids.len())).filter(|i| !set.contains(i)).count();
        let mut rest: Vec<ObjectId> = (0..ids.len())
            .filter(|i| !set.contains(i))
            .map(|i| ids[i])
            .collect();
        let tail = rest.split_off(before);
        rest.extend(moving);
        rest.extend(tail);
        if rest == ids {
            return Ok(());
        }
        self.begin("move");
        self.set_page_order(&rest)?;
        self.commit();
        Ok(())
    }

    /// Insert an empty page of `width` × `height` points at index `at`.
    pub fn insert_blank_page(&mut self, at: usize, width: f32, height: f32) -> Result<(), String> {
        let root = self.root_pages()?;
        self.begin("insert");
        let content = self.add(Object::Stream(Stream::new(Dictionary::new(), Vec::new())));
        let mut page = Dictionary::new();
        page.set("Type", Object::Name(b"Page".to_vec()));
        page.set("Parent", Object::Reference(root));
        page.set(
            "MediaBox",
            vec![
                0.into(),
                0.into(),
                Object::Real(width.clamp(3.0, 14_400.0)),
                Object::Real(height.clamp(3.0, 14_400.0)),
            ],
        );
        page.set("Resources", Dictionary::new());
        page.set("Contents", Object::Reference(content));
        let id = self.add(Object::Dictionary(page));
        let mut order = self.page_ids();
        let at = at.min(order.len());
        let left = order.len();
        order.insert(at, id);
        self.set_page_order(&order)?;
        self.patch(|p| p.shift_labels(&[], at, 1, left));
        self.commit();
        Ok(())
    }

    /// Insert pages of another PDF (all, or the indices in `pick`) at index `at`; returns how
    /// many pages were inserted. Its objects are copied in with new numbers; form fields, tags
    /// and named destinations of the pages come with them, under free
    /// names.
    pub fn insert_pdf(
        &mut self,
        at: usize,
        bytes: &[u8],
        pick: Option<&[usize]>,
    ) -> Result<usize, String> {
        self.insert_over(at, bytes, pick, &[])
    }

    /// [`PdfDocument::insert_pdf`] in the place of the pages `over`: the first pages that come
    /// in take their object numbers, so links, bookmarks and destinations to a replaced page
    /// open the page that replaces it; pages of `over` without a successor go.
    pub(crate) fn insert_over(
        &mut self,
        at: usize,
        bytes: &[u8],
        pick: Option<&[usize]>,
        over: &[usize],
    ) -> Result<usize, String> {
        self.insert_with(at, bytes, pick, over, None)
    }

    /// [`PdfDocument::insert_over`]; `whole` is the name of a file that comes in with its
    /// bookmarks and attached files.
    pub(crate) fn insert_with(
        &mut self,
        at: usize,
        bytes: &[u8],
        pick: Option<&[usize]>,
        over: &[usize],
        whole: Option<&str>,
    ) -> Result<usize, String> {
        let mut other = crate::whole_document(bytes)?;
        if other.is_encrypted() && other.encryption_state.is_none() {
            return Err("the document is protected by a password".into());
        }
        let encrypt = other
            .trailer
            .get(b"Encrypt")
            .and_then(Object::as_reference)
            .ok();
        if let Some(e) = encrypt {
            other.objects.remove(&e);
            other.trailer.remove(b"Encrypt");
        }
        let all: Vec<ObjectId> = other.get_pages().into_values().collect();
        let chosen: Vec<ObjectId> = match pick {
            Some(p) => p.iter().filter_map(|&i| all.get(i).copied()).collect(),
            None => all,
        };
        if chosen.is_empty() {
            return Err("no pages to insert".into());
        }
        materialize(&mut other, &chosen);
        let carrier = crate::pagerefs27::carrier(&mut other, &chosen, &self.doc, whole.is_some());
        // Object streams and cross-reference streams of the source are not copied.
        other.objects.retain(|_, o| {
            !matches!(
                o.type_name(),
                Ok(b"ObjStm" | b"XRef" | b"Catalog" | b"Pages")
            )
        });
        let over_ids: Vec<ObjectId> = over
            .iter()
            .filter_map(|&i| self.pages.get(i).map(|p| p.id))
            .collect();
        let fixed: HashMap<ObjectId, ObjectId> = chosen
            .iter()
            .copied()
            .zip(over_ids.iter().copied())
            .collect();
        let map = renumber(&mut other, self.doc.max_id + 1, &fixed);
        let carried = map
            .get(&carrier)
            .and_then(|id| other.objects.remove(id))
            .and_then(|o| o.as_dict().ok().cloned())
            .unwrap_or_default();
        let new_pages: Vec<ObjectId> = chosen
            .iter()
            .filter_map(|id| map.get(id))
            .copied()
            .collect();
        self.begin(if over.is_empty() { "insert" } else { "replace" });
        let gone: HashSet<ObjectId> = over_ids.iter().copied().collect();
        if !gone.is_empty() {
            self.forget_pages(&gone);
        }
        for (id, o) in std::mem::take(&mut other.objects) {
            self.touch(id);
            self.doc.objects.insert(id, o);
        }
        self.doc.max_id = self.doc.max_id.max(other.max_id);
        // Annotations of copied pages point at their page (`/P`); the parent is set below.
        let own = self.page_ids();
        let at = at.min(own.len());
        let mut order: Vec<ObjectId> = Vec::with_capacity(own.len() + new_pages.len());
        order.extend(own[..at].iter().filter(|p| !gone.contains(p)));
        let place = order.len();
        order.extend(&new_pages);
        order.extend(own[at..].iter().filter(|p| !gone.contains(p)));
        self.set_page_order(&order)?;
        // Replaced pages keep their labels; only the difference moves the ranges.
        let same = over.len().min(new_pages.len());
        let (last, extra) = (place + same, new_pages.len() - same);
        let left = own.len() - (over.len() - same);
        self.patch(|p| {
            p.shift_labels(&over[same..], last, extra, left);
            p.merge(&carried, &order, place + new_pages.len());
            if let Some(name) = whole {
                p.merge_outline(&carried, name);
                p.merge_files(&carried);
            }
        });
        self.edit
            .gone
            .extend(gone.into_iter().filter(|p| !new_pages.contains(p)));
        self.commit();
        Ok(new_pages.len())
    }

    /// Append every page of another PDF (merge).
    pub fn append_pdf(&mut self, bytes: &[u8]) -> Result<usize, String> {
        let n = self.pages.len();
        self.insert_pdf(n, bytes, None)
    }

    /// A new PDF with only `pages` (in that order), written with `opts`.
    pub fn extract_pages(&self, pages: &[usize], opts: SaveOptions) -> Result<Vec<u8>, String> {
        let ids: Vec<ObjectId> = pages
            .iter()
            .filter_map(|&i| self.pages.get(i).map(|p| p.id))
            .collect();
        if ids.is_empty() {
            return Err("no pages".into());
        }
        let mut doc = self.doc.clone();
        let root = self.root_pages()?;
        materialize(&mut doc, &ids);
        for &id in &ids {
            if let Ok(d) = doc.get_dictionary_mut(id) {
                d.set("Parent", Object::Reference(root));
            }
        }
        let d = doc.get_dictionary_mut(root).map_err(|e| e.to_string())?;
        d.set(
            "Kids",
            ids.iter()
                .map(|&id| Object::Reference(id))
                .collect::<Vec<_>>(),
        );
        d.set("Count", ids.len() as i64);
        // Outline entries, page labels and attached files belong to the full document.
        if let Ok(c) = doc.catalog_mut() {
            c.remove(b"Outlines");
            c.remove(b"PageLabels");
        }
        let names = doc
            .catalog()
            .ok()
            .and_then(|c| c.get(b"Names").ok())
            .and_then(|o| o.as_reference().ok());
        let names = match names {
            Some(r) => doc.get_dictionary_mut(r).ok(),
            None => doc
                .catalog_mut()
                .ok()
                .and_then(|c| c.get_mut(b"Names").ok())
                .and_then(|n| n.as_dict_mut().ok()),
        };
        if let Some(n) = names {
            n.remove(b"EmbeddedFiles");
        }
        // Nothing of the other pages stays: fields, tags, or the pages themselves behind links.
        let keep: HashSet<ObjectId> = ids.iter().copied().collect();
        let gone: HashSet<ObjectId> = self
            .pages
            .iter()
            .map(|p| p.id)
            .chain(self.edit.gone.iter().copied())
            .filter(|p| !keep.contains(p))
            .collect();
        let changed = {
            let mut p = crate::pagerefs27::Patch::new(&doc);
            p.forget(&gone);
            p.finish()
        };
        crate::pagerefs27::apply(&mut doc, changed);
        crate::pagerefs27::drop_pages(&mut doc, &gone);
        write_document(doc, opts, true)?.0.into_vec()
    }

    /// Split into files of `every` pages each.
    pub fn split(&self, every: usize, opts: SaveOptions) -> Result<Vec<Vec<u8>>, String> {
        let every = every.max(1);
        let n = self.pages.len();
        (0..n)
            .step_by(every)
            .map(|s| {
                let pages: Vec<usize> = (s..(s + every).min(n)).collect();
                self.extract_pages(&pages, opts)
            })
            .collect()
    }

    /// Page tree edits since the last save (the next [`PdfDocument::save`] rewrites the file).
    pub fn has_structural_edits(&self) -> bool {
        self.edit.structural
    }

    /// Edits since opening, undo and redo included; saving does not start it again, so what is
    /// kept for a count stays true to the document.
    pub fn edit_count(&self) -> u32 {
        self.edit.counted + self.edit.edits
    }

    /// How often something was taken out for good (redacted, hidden data removed): a copy made
    /// before the last time still has it.
    pub fn purge_count(&self) -> u32 {
        self.edit.purges
    }

    /// Whether the file was encrypted (it is written back with the same security handler).
    pub fn is_encrypted(&self) -> bool {
        self.doc.is_encrypted()
    }

    /// How to write this document so that it stays about as small as it was: with object streams
    /// (§7.5.7) when its file has them. A tagged form of 140 KB would grow to 460 KB without.
    #[must_use]
    pub fn file_style(&self) -> SaveOptions {
        let kind = self.doc.trailer.get(b"Type").and_then(Object::as_name);
        SaveOptions {
            object_streams: kind.is_ok_and(|t| t == b"XRef"),
            ..SaveOptions::default()
        }
    }

    /// The whole document rewritten: no earlier revisions, unused objects dropped, streams
    /// compressed, encrypted again with the original security handler when it was encrypted.
    /// Afterwards the returned bytes are the document's original.
    pub fn save_full(&mut self, opts: SaveOptions) -> Result<Vec<u8>, String> {
        self.save_full_parts(opts)?.into_vec()
    }

    /// [`PdfDocument::save_full`] without reading what is copied from a large file.
    pub fn save_full_parts(&mut self, opts: SaveOptions) -> Result<Parts, String> {
        let (out, encrypt, kept) = write_document(self.sound_doc()?, opts, true)?;
        if !self.sound(&out) {
            return Err(UNSOUND.into());
        }
        // Later incremental saves name the encryption dictionary the file now has.
        if let Some((id, dict)) = encrypt {
            if let Ok(old) = self
                .doc
                .trailer
                .get(b"Encrypt")
                .and_then(Object::as_reference)
            {
                self.doc.objects.remove(&old);
            }
            self.doc.objects.insert(id, dict);
            self.doc.trailer.set("Encrypt", Object::Reference(id));
            self.doc.max_id = self.doc.max_id.max(id.0);
        }
        let bytes = Bytes::from_parts(out.clone());
        if opts.object_streams {
            // The object streams took numbers of their own: an object added later with one of
            // them would stand in its place, and everything in the stream would be gone.
            let top = crate::write::highest(&bytes)?;
            self.doc.max_id = self.doc.max_id.max(top);
        }
        self.saved(bytes);
        let left = self.doc.objects.keys().filter(|id| !kept.contains(id));
        self.edit.absent = left.copied().collect();
        Ok(out)
    }

    /// The bytes [`PdfDocument::save_full`] would write, for a copy: the document stays as it is.
    pub fn snapshot_full(&self, opts: SaveOptions) -> Result<Vec<u8>, String> {
        self.snapshot_full_parts(opts)?.into_vec()
    }

    /// [`Self::snapshot_full`] in parts.
    pub fn snapshot_full_parts(&self, opts: SaveOptions) -> Result<Parts, String> {
        Ok(write_document(self.sound_doc()?, opts, true)?.0)
    }

    /// The document to write, when all of its file could be read: what is missing would be
    /// missing from the new file too.
    pub(crate) fn sound_doc(&self) -> Result<Document, String> {
        let mut d = self.clean_doc();
        if self.old_thumbs() {
            self.drop_thumbs(&mut d);
        }
        self.drop_spare(&mut d);
        self.fault().map_or(Ok(d), |e| Err(e.to_owned()))
    }

    /// Compress changed streams written without a filter (typed text, embedded faces)
    /// before an incremental save.
    pub(crate) fn compress_changed(&mut self) {
        for id in self.changed.clone() {
            if let Some(Object::Stream(s)) = self.doc.objects.get_mut(&id) {
                if compressible(s) {
                    let z = flate(&s.content);
                    if z.len() + 19 < s.content.len() {
                        s.dict.set("Filter", Object::Name(b"FlateDecode".to_vec()));
                        s.dict.remove(b"DecodeParms");
                        s.set_content(z);
                    }
                }
            }
        }
    }

    pub(crate) fn saved(&mut self, bytes: Bytes) {
        self.bytes = bytes;
        self.signed39.set(None);
        self.changed.clear();
        self.edit.structural = false;
        self.edit.lost = false;
        self.forget_thumbs();
        self.edit.fresh.clear();
        self.edit.counted += std::mem::take(&mut self.edit.edits);
        // What a saved redaction took out cannot come back into the file.
        if let Some(k) = self.edit.undo.iter().rposition(|s| s.for_good) {
            for s in self.edit.undo.drain(..=k) {
                self.edit.cut.extend(s.cut);
            }
        }
    }
}

/// The error for a new file that does not open again: it is not written.
pub(crate) const UNSOUND: &str =
    "the new file could not be opened again, so it was not written; the old file is unchanged";

/// A new file encryption key (ISO 32000-2 §7.6.4.4.7), from the operating system: it must not
/// be guessed from anything the file shows, as [`new_file_id`] can be.
fn file_key() -> Result<[u8; 32], String> {
    let mut key = [0; 32];
    getrandom::fill(&mut key).map_err(|e| format!("no random numbers: {e}"))?;
    Ok(key)
}

/// A new file identifier (§14.4): 16 bytes from the clock and `salt`. Not a secret.
fn new_file_id(salt: usize) -> Vec<u8> {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos())
        ^ ((salt as u128) << 64);
    let mut x = ((seed as u64) ^ ((seed >> 64) as u64)) | 1;
    (0..16)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

/// The written file, the encryption dictionary it got (id and object) when encrypted, and the
/// objects in it.
type Written = (Parts, Option<(ObjectId, Object)>, HashSet<ObjectId>);

/// Write a whole document. `keep_encryption`: encrypt again with the state it was opened with.
pub(crate) fn write_document(
    mut doc: Document,
    opts: SaveOptions,
    keep_encryption: bool,
) -> Result<Written, String> {
    let state = doc.encryption_state.take();
    if doc.is_encrypted() && state.is_none() {
        return Err("the document is protected by a password".into());
    }
    if let Ok(e) = doc.trailer.get(b"Encrypt").and_then(Object::as_reference) {
        doc.objects.remove(&e);
    }
    doc.trailer.remove(b"Encrypt");
    doc.objects.retain(|_, o| {
        !matches!(o.type_name(), Ok(b"ObjStm" | b"XRef"))
            && !(o.as_dict().is_ok_and(|d| d.has(b"Linearized")))
    });
    // A clean trailer: cross-reference stream keys of the original do not apply.
    let mut trailer = Dictionary::new();
    for k in [&b"Root"[..], b"Info", b"ID"] {
        if let Ok(v) = doc.trailer.get(k) {
            trailer.set(k.to_vec(), v.clone());
        }
    }
    if !trailer.has(b"ID") {
        let id = Object::String(
            new_file_id(doc.objects.len()),
            lopdf::StringFormat::Hexadecimal,
        );
        trailer.set("ID", vec![id.clone(), id]);
    }
    doc.trailer = trailer;
    if opts.prune {
        doc.prune_objects();
    }
    if opts.compress {
        for o in doc.objects.values_mut() {
            if let Object::Stream(s) = o {
                if compressible(s) {
                    let z = flate(&s.content);
                    if z.len() + 19 < s.content.len() {
                        s.dict.set("Filter", Object::Name(b"FlateDecode".to_vec()));
                        s.dict.remove(b"DecodeParms");
                        s.set_content(z);
                    }
                }
            }
        }
    }
    doc.max_id = doc.objects.keys().map(|k| k.0).max().unwrap_or(0);
    let encrypt = keep_encryption.then_some(state).flatten();
    let kept = doc.objects.keys().copied().collect();
    let locked = encrypt.is_some() && opts.object_streams;
    if locked || doc.objects.values().any(crate::store::unread_data) {
        let (out, dict) = crate::write::whole(&doc, encrypt.as_ref(), opts.object_streams)?;
        return Ok((out, dict, kept));
    }
    let mut out = Vec::new();
    let mut dict = None;
    if let Some(state) = encrypt {
        crate::pubkey36::encrypt(&mut doc, &state)?;
        dict = doc
            .trailer
            .get(b"Encrypt")
            .and_then(Object::as_reference)
            .ok()
            .and_then(|id| doc.objects.get(&id).map(|o| (id, o.clone())));
        doc.reference_table.cross_reference_type = lopdf::xref::XrefType::CrossReferenceTable;
        doc.save_to(&mut out).map_err(|e| e.to_string())?;
    } else if opts.object_streams {
        let first = doc.max_id + 1;
        doc.save_modern(&mut out).map_err(|e| e.to_string())?;
        out = crate::xreflist31::complete(out, first)?;
    } else {
        doc.reference_table.cross_reference_type = lopdf::xref::XrefType::CrossReferenceTable;
        doc.save_to(&mut out).map_err(|e| e.to_string())?;
    }
    Ok((out.into(), dict, kept))
}

/// Objects in `doc` keyed by id (for tests comparing revisions).
#[cfg(test)]
pub(crate) fn object_map(doc: &PdfDocument) -> std::collections::BTreeMap<ObjectId, Object> {
    doc.doc.objects.clone()
}

/// Cipher of [`PdfDocument::set_protection_with`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cipher {
    /// AES 128-bit (security handler revision 4).
    Aes128,
    /// AES 256-bit (revision 6).
    Aes256,
    /// RC4 128-bit ("ARC-FOUR", revision 3).
    Rc4,
}
