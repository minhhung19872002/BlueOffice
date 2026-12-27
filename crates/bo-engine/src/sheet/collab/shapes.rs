//! Shapes and pictures of a shared workbook, one entry each (docs/collab-coverage.md).
//!
//! `sh:<sheet>` carries every shape of a sheet with its pictures, last writer wins: two people
//! drawing at once lose one of the shapes. Builds that know this module share each shape
//! under `so:<sheet>:<epoch>:<key>` instead ([`ShapeEntry`]: the object without picture bytes,
//! its anchor by row/column ids; `null` = deleted), the pictures once in `blobs`.
//!
//! Older builds only know `sh:`, so the room has a mode, `soe` = [`Epoch`]:
//! * **open** — everybody merges: `so:` of the epoch is the truth, the shapes in `sh:` a copy
//!   (marked with the epoch, `SheetEntry::m`) that one client brings up to date when the room
//!   is quiet;
//! * **closed** — an older build takes part: `sh:` is the truth as before. `so:` entries are then
//!   notes of the changes made by newer builds, which one client carries into `sh:`.
//!
//! One client (the lowest id, chosen by the host from the presence) changes the mode, in a
//! transaction that is not undoable ([`SheetEngine::collab_sync`]). It deletes the entries it has
//! seen; one written meanwhile, or by someone who was offline, survives the deletion as a
//! concurrent change of the map and is carried over: added shapes stay, deleted ones go.

use super::{keys_with, put, Axis, SheetCollab, SheetEngine, SheetEntry};
use crate::collab::{Blob, CollabChange};
use crate::sheet::cell_media_cmd::MAX_IMAGE_BYTES;
use crate::{EngineError, Result};
use bo_model::sheet::{CellRef, DrawingKind, SheetShapeGroup, Workbook, Worksheet};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The mode of the room.
const EPOCH: &str = "soe";
/// Prefix of the pictures of shapes in `blobs`. Older builds take an unknown name for a part of
/// the file; what starts with `cellimg:` they keep aside.
const BLOB: &str = "cellimg:so-";
/// A deleted shape.
const GONE: &str = "null";
/// Longest entry taken from others (bytes); the text and geometry of one object.
const MAX_ENTRY: usize = MAX_IMAGE_BYTES;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Epoch {
    pub n: u32,
    pub open: bool,
}

/// One shape as it is shared.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ShapeEntry {
    /// The object; its anchor cells and picture bytes are in the other fields.
    g: SheetShapeGroup,
    /// Row and column id of the top-left anchor cell (§20.5.2.15 from).
    a: [String; 2],
    /// The bottom-right one (§20.5.2.32 to).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    t: Option<[String; 2]>,
    /// Pictures: part name, name in `blobs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    im: Vec<(String, String)>,
}

/// Shapes of one sheet by key, as they are shared.
pub(super) type Entries = BTreeMap<String, String>;

/// What a replica remembers about the shapes besides the shared maps.
#[derive(Debug, Default)]
pub(super) struct ShapeState {
    /// The host takes part in the mode ([`SheetEngine::collab_sync`]).
    merges: bool,
    /// The shapes in the last `sh:<sheet>` of a newer build this replica held: what an older
    /// build changed is the difference to it.
    base: BTreeMap<String, Entries>,
    /// Shapes of an older build's `sh:<sheet>` that came in while the room was open.
    foreign: BTreeMap<String, Vec<SheetShapeGroup>>,
    /// How many `sh:` entries of older builds have come in.
    pub foreign_seen: u32,
    /// Sheets whose `sh:` is a copy of another epoch.
    stale: BTreeSet<String>,
    /// Notes kept until the room is quiet: an older build may not have seen the shape yet.
    keep: BTreeSet<String>,
    /// Sheets where the older build has shown that it knows the shapes of `keep`: what it leaves
    /// out from then on it has deleted.
    aware: BTreeSet<String>,
    /// Shapes (sheet, key) whose note in `keep` its author has taken back by undo.
    undone: BTreeSet<(String, String)>,
}

fn image_hash(data: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    data.hash(&mut h);
    h.finish()
}

fn blob_key(data: &[u8]) -> String {
    format!("{BLOB}{:x}-{:016x}", data.len(), image_hash(data))
}

/// `so:<sheet>:<epoch>:<key>` in its parts.
fn split_key(k: &str) -> Option<(u32, &str)> {
    let mut it = k.splitn(4, ':').skip(2);
    Some((it.next()?.parse().ok()?, it.next()?))
}

fn entry_key(sk: &str, n: u32, key: &str) -> String {
    format!("so:{sk}:{n}:{key}")
}

impl Axis {
    /// Position of an id; of a deleted one, where the next live one is.
    fn near(&self, id: &str) -> u32 {
        if let Some(p) = self.pos_of(id) {
            return p;
        }
        let Some(key) = self.key(id) else { return 0 };
        let added = self
            .sorted
            .iter()
            .take_while(|(k, x)| crate::collab::order::cmp((*k, x), (key, id)).is_lt())
            .count() as u64;
        let base = match super::base_index(id) {
            Some(b) => self.live_base_in(0, u64::from(b)),
            None => self.live_base_in(0, Self::base_le(key)),
        };
        u32::try_from(base + added).unwrap_or(u32::MAX)
    }
}

impl SheetCollab {
    pub(super) fn epoch(&self) -> Epoch {
        self.meta
            .get(EPOCH)
            .and_then(|j| serde_json::from_str(j).ok())
            .unwrap_or_default()
    }

    /// `g` as it is shared; with `out` its new pictures are published.
    fn entry(
        &mut self,
        g: &SheetShapeGroup,
        (ra, ca): (&Axis, &Axis),
        out: Option<&mut CollabChange>,
    ) -> Option<String> {
        let ids = |c: CellRef| [ra.id_at(c.row), ca.id_at(c.col)];
        let im = (g.images.iter())
            .map(|(name, data)| (name.clone(), blob_key(data)))
            .collect::<Vec<_>>();
        if let Some(out) = out {
            for ((name, data), (_, blob)) in g.images.iter().zip(&im) {
                if self.images.contains_key(blob) {
                    continue;
                }
                self.images.insert(blob.clone(), data.clone());
                let ext = name.rsplit_once('.').map_or("png", |(_, e)| e);
                let ct = format!("image/{ext}");
                out.blobs
                    .insert(blob.clone(), Some(Blob::encode(Some(&ct), data)));
            }
        }
        let bare = SheetShapeGroup {
            z: g.z,
            from: CellRef::new(0, 0),
            to: g.to.map(|_| CellRef::new(0, 0)),
            from_off: g.from_off,
            to_off: g.to_off,
            ext: g.ext,
            placement: g.placement,
            hidden: g.hidden,
            key: g.key.clone(),
            grp_sp: g.grp_sp.clone(),
            images: Vec::new(),
            in_file: g.in_file,
            shape_id: g.shape_id,
        };
        serde_json::to_string(&ShapeEntry {
            g: bare,
            a: ids(g.from),
            t: g.to.map(ids),
            im,
        })
        .ok()
    }

    fn entries(&mut self, list: &[SheetShapeGroup], at: (&Axis, &Axis)) -> Entries {
        list.iter()
            .filter_map(|g| Some((g.key.clone(), self.entry(g, at, None)?)))
            .collect()
    }

    /// The shape of an entry on this replica's rows and columns.
    fn shape(&self, json: &str, (ra, ca): (&Axis, &Axis)) -> Option<SheetShapeGroup> {
        if json.len() > MAX_ENTRY {
            return None;
        }
        let e: ShapeEntry = serde_json::from_str(json).ok()?;
        let cell = |id: &[String; 2]| CellRef::new(ra.near(&id[0]), ca.near(&id[1]));
        let images = (e.im.into_iter())
            .filter_map(|(name, blob)| {
                let data = self.images.get(&blob)?;
                (data.len() <= MAX_IMAGE_BYTES).then(|| (name, data.clone()))
            })
            .collect();
        Some(SheetShapeGroup {
            from: cell(&e.a),
            to: e.t.as_ref().map(cell),
            images,
            ..e.g
        })
    }

    /// The shared shapes of sheet `sk` in an open room: those of the epoch, changed by what an
    /// older epoch still says (written by someone who had not seen the new one).
    fn shared_entries(&self, sk: &str) -> Entries {
        let now = self.epoch().n;
        let mut out = Entries::new();
        for (n, key, v) in self.notes(sk) {
            if n > now {
                continue;
            }
            if v == GONE {
                out.remove(&key);
            } else {
                out.insert(key, v);
            }
        }
        out
    }

    /// The entries of `sk`: of the current epoch, then the older ones, oldest first.
    fn notes(&self, sk: &str) -> Vec<(u32, String, String)> {
        let now = self.epoch().n;
        let mut v: Vec<(u32, String, String)> = keys_with(&self.meta, &format!("so:{sk}:"))
            .into_iter()
            .filter_map(|k| {
                let (n, key) = split_key(&k)?;
                Some((n, key.to_owned(), self.meta.get(&k)?.clone()))
            })
            .collect();
        v.sort_by_key(|(n, _, _)| (*n != now, *n));
        v
    }

    /// `entries` as shapes: in the order of `there` (selections go by place), new ones after it;
    /// of shapes with the same place in the draw order the lower key is behind on every replica.
    fn placed(
        &self,
        entries: &Entries,
        there: &[SheetShapeGroup],
        at: (&Axis, &Axis),
    ) -> Vec<SheetShapeGroup> {
        let mut out: Vec<SheetShapeGroup> = there
            .iter()
            .filter_map(|g| self.shape(entries.get(&g.key)?, at))
            .collect();
        let have: BTreeSet<&str> = there.iter().map(|g| g.key.as_str()).collect();
        let new = entries.iter().filter(|(k, _)| !have.contains(k.as_str()));
        out.extend(new.filter_map(|(_, j)| self.shape(j, at)));
        let mut by_z: BTreeMap<Option<i64>, Vec<usize>> = BTreeMap::new();
        for (i, g) in out.iter().enumerate() {
            by_z.entry(g.z).or_default().push(i);
        }
        for slots in by_z.into_values().filter(|s| s.len() > 1) {
            let mut same: Vec<SheetShapeGroup> = slots.iter().map(|&i| out[i].clone()).collect();
            same.sort_by(|a, b| a.key.cmp(&b.key));
            for (i, g) in slots.into_iter().zip(same) {
                out[i] = g;
            }
        }
        out
    }

    /// Shares the shapes of a sheet that differ from the last look (`seen`).
    pub(super) fn share_shapes(
        &mut self,
        sk: &str,
        ws: &Worksheet,
        seen: &mut super::Seen,
        out: &mut CollabChange,
    ) {
        let now = self.epoch();
        if seen.shapes.as_ref() == Some(&ws.shape_groups) {
            return;
        }
        let (ra, ca) = (self.axis(sk, true), self.axis(sk, false));
        if now.open || self.shapes.merges {
            let mut left = std::mem::take(&mut seen.entries);
            for g in &ws.shape_groups {
                let was = left.remove(&g.key);
                let Some(j) = self.entry(g, (&ra, &ca), None) else {
                    continue;
                };
                if was.as_ref() != Some(&j) {
                    // Once more, with its pictures.
                    let _ = self.entry(g, (&ra, &ca), Some(out));
                    self.note(sk, now.n, &g.key, &j, out);
                }
                seen.entries.insert(g.key.clone(), j);
            }
            for key in left.keys() {
                self.note(sk, now.n, key, GONE, out);
            }
        } else {
            seen.entries = self.entries(&ws.shape_groups, (&ra, &ca));
        }
        seen.shapes = Some(ws.shape_groups.clone());
    }

    /// Writes one entry; what older epochs say about the shape is settled by it.
    fn note(&mut self, sk: &str, n: u32, key: &str, json: &str, out: &mut CollabChange) {
        for (m, k, _) in self.notes(sk) {
            if m != n && k == key {
                put(&mut self.meta, out, entry_key(sk, m, key), None);
            }
        }
        put(
            &mut self.meta,
            out,
            entry_key(sk, n, key),
            Some(json.to_owned()),
        );
    }

    /// A replica wrote `sh:<sk>` of a newer build: the copy older builds go by.
    pub(super) fn copied(&mut self, sk: &str, list: &[SheetShapeGroup]) {
        let (ra, ca) = (self.axis(sk, true), self.axis(sk, false));
        let e = self.entries(list, (&ra, &ca));
        self.shapes.base.insert(sk.to_owned(), e);
    }

    /// The copies as they are in the room.
    pub(super) fn copies(&self) -> BTreeMap<String, Entries> {
        self.shapes.base.clone()
    }

    pub(super) fn set_copies(&mut self, base: BTreeMap<String, Entries>) {
        self.shapes.base = base;
    }

    /// `sh:` entries that came in, by who wrote them.
    pub(super) fn copies_came(&mut self, change: &CollabChange, joining: bool) {
        let Epoch { n, open } = self.epoch();
        for (k, v) in &change.meta {
            // The client that keeps the notes removes them itself and does not hear of it here.
            if v.is_none() && self.shapes.keep.remove(k) {
                let sk = k.split(':').nth(1).unwrap_or_default();
                if let Some((_, key)) = split_key(k) {
                    self.shapes.undone.insert((sk.to_owned(), key.to_owned()));
                }
            }
            let (Some(sk), Some(j)) = (k.strip_prefix("sh:"), v) else {
                continue;
            };
            let Ok(e) = serde_json::from_str::<SheetEntry>(j) else {
                continue;
            };
            if e.m.is_some() {
                self.shapes.foreign.remove(sk);
                if e.m == Some(n) {
                    self.shapes.stale.remove(sk);
                } else {
                    self.shapes.stale.insert(sk.to_owned());
                }
                self.copied(sk, &e.w.shape_groups);
                continue;
            }
            // The seeder of a room that never had a mode writes no mark either.
            if !joining || open {
                self.shapes.foreign_seen += 1;
            }
            if open {
                self.shapes.foreign.insert(sk.to_owned(), e.w.shape_groups);
            } else if e.w.shape_groups.iter().any(|g| self.keeps(sk, &g.key)) {
                self.shapes.aware.insert(sk.to_owned());
            }
        }
        if !open {
            self.shapes.foreign.clear();
        }
    }

    /// Whether the note on shape `key` of sheet `sk` is kept for an older build.
    fn keeps(&self, sk: &str, key: &str) -> bool {
        let start = format!("so:{sk}:");
        (self.shapes.keep.iter())
            .any(|k| k.starts_with(&start) && split_key(k).is_some_and(|(_, x)| x == key))
    }

    /// The shapes a sheet shows after remote changes.
    pub(super) fn show_shapes(&mut self, sk: &str, ws: &mut Worksheet) {
        if !self.epoch().open {
            return;
        }
        let (ra, ca) = (self.axis(sk, true), self.axis(sk, false));
        let e = self.shared_entries(sk);
        ws.shape_groups = self.placed(&e, &ws.shape_groups, (&ra, &ca));
    }

    /// Everything shown counts as shared.
    pub(super) fn shapes_shown(&mut self, sk: &str, ws: &Worksheet) {
        let (ra, ca) = (self.axis(sk, true), self.axis(sk, false));
        let entries = self.entries(&ws.shape_groups, (&ra, &ca));
        let seen = self.seen.entry(sk.to_owned()).or_default();
        seen.entries = entries;
        seen.shapes = Some(ws.shape_groups.clone());
    }

    /// Writes `sh:<sk>` with the shapes of `ws` and the mark of the epoch.
    fn write_copy(&mut self, sk: &str, ws: &Worksheet, out: &mut CollabChange) {
        let k = format!("sh:{sk}");
        let Some(o) = self
            .meta
            .get(&k)
            .and_then(|j| serde_json::from_str::<serde_json::Value>(j).ok())
            .and_then(|v| v.get("o").and_then(serde_json::Value::as_f64))
        else {
            return;
        };
        let j = serde_json::to_string(&SheetEntry {
            o,
            w: super::bare(ws),
            m: Some(self.epoch().n),
        })
        .ok();
        // Not `put`: what this replica holds under the key can be its own view of the sheet.
        if let Some(j) = j {
            self.meta.insert(k.clone(), j.clone());
            out.meta.insert(k, Some(j));
        }
        self.shapes.stale.remove(sk);
        self.copied(sk, &ws.shape_groups);
    }

    fn set_epoch(&mut self, e: Epoch, out: &mut CollabChange) {
        put(
            &mut self.meta,
            out,
            EPOCH.to_owned(),
            serde_json::to_string(&e).ok(),
        );
    }

    /// Shapes of an open room with the changes of an older build that did not know the entries.
    fn with_foreign(&mut self, sk: &str, ours: &Entries, theirs: &Entries) -> Entries {
        let base = self.shapes.base.get(sk).cloned().unwrap_or_default();
        let mut out = Entries::new();
        let keys: BTreeSet<&String> = ours.keys().chain(theirs.keys()).collect();
        for k in keys {
            let (o, t, b) = (ours.get(k), theirs.get(k), base.get(k));
            let v = match (o, t) {
                // Not in theirs: deleted there when it was in the copy they had, unless someone
                // has changed it since.
                (Some(o), None) => (b != Some(o)).then_some(o),
                (None, Some(t)) => (b != Some(t)).then_some(t),
                (Some(o), Some(t)) => Some(if b == Some(t) { o } else { t }),
                (None, None) => None,
            };
            if let Some(v) = v {
                out.insert(k.clone(), v.clone());
            }
        }
        out
    }

    /// An older build is there: `sh:` becomes the truth, complete.
    fn close(&mut self, wb: &mut Workbook, keys: &[String], out: &mut CollabChange) {
        let old = self.epoch();
        self.shapes.keep.clear();
        self.shapes.aware.clear();
        self.shapes.undone.clear();
        self.set_epoch(
            Epoch {
                n: old.n + 1,
                open: false,
            },
            out,
        );
        for (sk, ws) in keys.iter().zip(&mut wb.sheets) {
            let (ra, ca) = (self.axis(sk, true), self.axis(sk, false));
            let mut e = self.entries(&ws.shape_groups, (&ra, &ca));
            let mut theirs = Entries::new();
            if let Some(list) = self.shapes.foreign.remove(sk) {
                // Pictures the older build added are known from now on.
                for g in &list {
                    let _ = self.entry(g, (&ra, &ca), Some(out));
                }
                theirs = self.entries(&list, (&ra, &ca));
                e = self.with_foreign(sk, &e, &theirs);
                ws.shape_groups = self.placed(&e, &ws.shape_groups, (&ra, &ca));
            }
            let base = self.shapes.base.get(sk).cloned().unwrap_or_default();
            for (n, key, v) in self.notes(sk) {
                let k = entry_key(sk, n, &key);
                let unknown = !base.contains_key(&key) && !theirs.contains_key(&key);
                if v != GONE && unknown && e.contains_key(&key) {
                    self.shapes.keep.insert(k);
                } else {
                    put(&mut self.meta, out, k, None);
                }
            }
            self.write_copy(sk, ws, out);
            self.shapes_shown(sk, ws);
        }
        self.shapes.foreign.clear();
    }

    /// Closed: carries the notes of newer builds into `sh:`. True when a sheet changed.
    fn carry(
        &mut self,
        wb: &mut Workbook,
        keys: &[String],
        settled: bool,
        out: &mut CollabChange,
    ) -> bool {
        let mut any = false;
        for (sk, ws) in keys.iter().zip(&mut wb.sheets) {
            let notes = self.notes(sk);
            let undone: Vec<String> = (self.shapes.undone.iter())
                .filter(|(s, _)| s == sk)
                .map(|(_, key)| key.clone())
                .collect();
            self.shapes.undone.retain(|(s, _)| s != sk);
            if notes.is_empty() && undone.is_empty() {
                continue;
            }
            let (ra, ca) = (self.axis(sk, true), self.axis(sk, false));
            let mut e = self.entries(&ws.shape_groups, (&ra, &ca));
            let was = e.clone();
            for key in &undone {
                e.remove(key);
            }
            for (n, key, v) in notes {
                let k = entry_key(sk, n, &key);
                if self.shapes.keep.contains(&k) {
                    // Only against a sheet the older build wrote before it had the shape; its
                    // later changes of the shape hold.
                    let aware = self.shapes.aware.contains(sk);
                    if !aware && !e.contains_key(&key) {
                        e.insert(key, v);
                    }
                    if !aware && !settled {
                        continue;
                    }
                    self.shapes.keep.remove(&k);
                } else if v == GONE {
                    e.remove(&key);
                } else {
                    e.insert(key, v);
                }
                put(&mut self.meta, out, k, None);
            }
            if e != was {
                any = true;
                ws.shape_groups = self.placed(&e, &ws.shape_groups, (&ra, &ca));
                self.write_copy(sk, ws, out);
                self.shapes_shown(sk, ws);
            }
        }
        any
    }

    /// Everybody can merge: the shapes of `sh:` become entries of a new epoch.
    fn open(&mut self, wb: &Workbook, keys: &[String], out: &mut CollabChange) {
        let n = self.epoch().n + 1;
        self.set_epoch(Epoch { n, open: true }, out);
        for (sk, ws) in keys.iter().zip(&wb.sheets) {
            for (m, key, _) in self.notes(sk) {
                put(&mut self.meta, out, entry_key(sk, m, &key), None);
            }
            let (ra, ca) = (self.axis(sk, true), self.axis(sk, false));
            for g in &ws.shape_groups {
                if let Some(j) = self.entry(g, (&ra, &ca), Some(out)) {
                    put(&mut self.meta, out, entry_key(sk, n, &g.key), Some(j));
                }
            }
            self.write_copy(sk, ws, out);
            self.shapes_shown(sk, ws);
        }
    }

    /// Open: entries of older epochs move to this one; when `settled`, `sh:` is made to agree.
    fn tidy(&mut self, wb: &Workbook, keys: &[String], settled: bool, out: &mut CollabChange) {
        let now = self.epoch().n;
        for (sk, ws) in keys.iter().zip(&wb.sheets) {
            for (n, key, v) in self.notes(sk) {
                if n < now {
                    self.note(sk, now, &key, &v, out);
                }
            }
            if !settled {
                continue;
            }
            let (ra, ca) = (self.axis(sk, true), self.axis(sk, false));
            let e = self.entries(&ws.shape_groups, (&ra, &ca));
            let stale = self.shapes.base.get(sk) != Some(&e) || self.shapes.stale.contains(sk);
            if stale {
                self.write_copy(sk, ws, out);
            }
        }
    }

    /// Names that two people adding a shape at once cannot both take: the keys of new shapes by
    /// client, their picture parts by content; and their place in the draw order.
    pub(super) fn name_new_shapes(&mut self, wb: &mut Workbook) {
        for ws in &mut wb.sheets {
            let sk = self.by_id.get(&ws.sheet_id);
            let known = sk.and_then(|k| self.seen.get(k));
            if known.is_some_and(|s| s.shapes.as_ref() == Some(&ws.shape_groups)) {
                continue;
            }
            let known: BTreeSet<String> = known
                .map(|s| s.entries.keys().cloned().collect())
                .unwrap_or_default();
            for (r, z) in ws.drawings() {
                if r.kind == DrawingKind::ShapeGroup {
                    ws.set_drawing_z(r, z);
                }
            }
            for g in &mut ws.shape_groups {
                if !g.in_file && !known.contains(&g.key) {
                    self.counter += 1;
                    g.key = bo_model::diagram::group_name("/xl", 0).replace(
                        "drawing0",
                        &format!("drawing{}{:06}", self.client, self.counter),
                    );
                }
                if g.in_file {
                    continue;
                }
                for (name, data) in &mut g.images {
                    let ext = name.rsplit_once('.').map_or("png", |(_, e)| e);
                    let hash = image_hash(data);
                    let own = if bo_xlsx::ink::is_ink_name(name) {
                        format!("/xl/ink/ink{hash}.xml")
                    } else {
                        format!("/xl/media/drawing_image{hash}.{ext}")
                    };
                    if *name != own {
                        g.grp_sp = g
                            .grp_sp
                            .replace(&format!("\"{name}\""), &format!("\"{own}\""));
                        *name = own;
                    }
                }
            }
        }
    }
}

impl SheetEngine {
    /// The mode of the shapes in the shared workbook (see the module text). The host calls it,
    /// after sharing its own edits, when the presence or the shared state changed and when the
    /// room has become quiet, and publishes the change without an undo step.
    ///
    /// `old`: someone in the room cannot merge shapes (or has not been gone long enough).
    /// `leader`: this client is the one that changes the mode. `settled`: nothing has changed
    /// for a while and everybody in the room is known.
    ///
    /// Returns the change and whether this workbook's shapes changed too.
    pub fn collab_sync(
        &mut self,
        old: bool,
        leader: bool,
        settled: bool,
    ) -> Result<(CollabChange, bool)> {
        let mut out = CollabChange::default();
        if self.wb.is_none() {
            return Err(EngineError::NoDocument);
        }
        let Some(mut c) = self.collab.take() else {
            return Ok((out, false));
        };
        c.shapes.merges = true;
        if c.joining || !leader {
            self.collab = Some(c);
            return Ok((out, false));
        }
        let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
        let keys = c.sheet_keys(wb, false);
        let mut shown = false;
        if c.epoch().open {
            if old || !c.shapes.foreign.is_empty() {
                shown = !c.shapes.foreign.is_empty();
                c.close(wb, &keys, &mut out);
            } else {
                c.tidy(wb, &keys, settled, &mut out);
            }
        } else {
            shown = c.carry(wb, &keys, settled, &mut out);
            if settled && !old {
                c.open(wb, &keys, &mut out);
            }
        }
        self.collab = Some(c);
        if shown {
            self.geometry.iter_mut().for_each(|g| *g = None);
            self.undo.clear();
            self.redo.clear();
        }
        Ok((out, shown))
    }

    /// [`Self::collab_sync`] as JSON: `change`, `shown`, `foreign` (how many entries of older
    /// builds have come in).
    pub fn collab_sync_json(&mut self, old: bool, leader: bool, settled: bool) -> Result<String> {
        let (change, shown) = self.collab_sync(old, leader, settled)?;
        let foreign = self.collab.as_ref().map_or(0, |c| c.shapes.foreign_seen);
        Ok(serde_json::json!({ "change": change, "shown": shown, "foreign": foreign }).to_string())
    }
}
