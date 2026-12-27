//! What a page operation does to the rest of the document: form fields, structure tags,
//! page labels, article threads and the opening view of pages that go, come or are copied.
//!
//! - A page that goes takes its widgets out of the form (ISO 32000-2 §12.7.3), its content out
//!   of the structure tree and the parent tree (§14.7.2, §14.7.5.4), its beads out of the
//!   article threads (§12.4.3) and its place out of the page label ranges (§12.4.2). Links,
//!   bookmarks and named destinations to it stay, but the saved file no longer holds the page
//!   behind them: the reference becomes null (§7.3.10).
//! - A copied page gets its own fields under free names and its own tags; replies and pop-ups
//!   of copied comments stay tied to the copies.
//!
//! Changes are collected in a [`Patch`] over the document, so one undo step can take them all.
use crate::store::Document;
use crate::PdfDocument;
use lopdf::{Dictionary, Object, ObjectId};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Deepest nesting of tags and fields followed.
const DEPTH: u32 = 128;

/// Changed and new objects over a document that is only read.
pub(crate) struct Patch<'a> {
    doc: &'a Document,
    new: BTreeMap<ObjectId, Object>,
    next: u32,
}

/// The items of an array, or the one object.
fn items(o: Option<&Object>) -> Vec<Object> {
    match o {
        None | Some(Object::Null) => Vec::new(),
        Some(Object::Array(a)) => a.clone(),
        Some(o) => vec![o.clone()],
    }
}

fn reference(d: &Dictionary, key: &[u8]) -> Option<ObjectId> {
    d.get(key).ok().and_then(|o| o.as_reference().ok())
}

fn is_name(d: &Dictionary, key: &[u8], name: &[u8]) -> bool {
    d.get(key)
        .and_then(Object::as_name)
        .is_ok_and(|n| n == name)
}

impl<'a> Patch<'a> {
    pub(crate) fn new(doc: &'a Document) -> Self {
        Self {
            doc,
            new: BTreeMap::new(),
            next: doc.max_id + 1,
        }
    }

    /// The changed objects and the highest object number used.
    pub(crate) fn finish(self) -> BTreeMap<ObjectId, Object> {
        self.new
    }

    fn obj(&self, id: ObjectId) -> Option<&Object> {
        self.new.get(&id).or_else(|| self.doc.objects.get(&id))
    }

    pub(crate) fn dict(&self, id: ObjectId) -> Option<&Dictionary> {
        self.obj(id).and_then(|o| o.as_dict().ok())
    }

    fn resolve<'b>(&'b self, mut o: &'b Object) -> &'b Object {
        for _ in 0..16 {
            match o {
                Object::Reference(r) => match self.obj(*r) {
                    Some(n) => o = n,
                    None => return &Object::Null,
                },
                _ => return o,
            }
        }
        o
    }

    fn entry(&self, d: &Dictionary, key: &[u8]) -> Option<Object> {
        d.get(key).ok().map(|o| self.resolve(o).clone())
    }

    /// What a structure item holds (§14.7.2 `/K`): an array, or one item by itself, which stays
    /// a reference when it is one.
    fn kids(&self, d: &Dictionary) -> Vec<Object> {
        match d.get(b"K") {
            Ok(o) => match self.resolve(o) {
                Object::Array(a) => a.clone(),
                Object::Null => Vec::new(),
                _ => vec![o.clone()],
            },
            Err(_) => Vec::new(),
        }
    }

    /// Replace `id` when it really changes.
    fn put(&mut self, id: ObjectId, o: Object) {
        if self.obj(id) != Some(&o) {
            self.new.insert(id, o);
        }
    }

    fn id(&mut self) -> ObjectId {
        self.next += 1;
        (self.next - 1, 0)
    }

    fn add(&mut self, o: Object) -> ObjectId {
        let id = self.id();
        self.new.insert(id, o);
        id
    }

    fn root(&self) -> Option<ObjectId> {
        self.doc
            .trailer
            .get(b"Root")
            .and_then(Object::as_reference)
            .ok()
    }

    /// Write `value` where entry `key` of dictionary `owner` keeps its value: in the object it
    /// refers to, or in the dictionary itself.
    fn set_in(&mut self, owner: ObjectId, key: &[u8], value: Object) {
        let Some(mut d) = self.dict(owner).cloned() else {
            return;
        };
        if let Some(r) = reference(&d, key) {
            self.put(r, value);
        } else {
            d.set(key.to_vec(), value);
            self.put(owner, Object::Dictionary(d));
        }
    }

    fn drop_key(&mut self, owner: ObjectId, key: &[u8]) {
        if let Some(mut d) = self.dict(owner).cloned() {
            d.remove(key);
            self.put(owner, Object::Dictionary(d));
        }
    }

    fn annots(&self, page: ObjectId) -> Vec<ObjectId> {
        self.dict(page)
            .and_then(|d| self.entry(d, b"Annots"))
            .map(|a| {
                items(Some(&a))
                    .iter()
                    .filter_map(|o| o.as_reference().ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    // ---- Pages that go ---------------------------------------------------------------------

    /// Take what belongs to the pages `gone` out of the form, the tags, the threads and the
    /// opening view.
    pub(crate) fn forget(&mut self, gone: &HashSet<ObjectId>) {
        self.forget_fields(gone);
        self.forget_tags(gone);
        self.forget_beads(gone);
        let Some(root) = self.root() else { return };
        // /OpenAction: a destination, or an action holding one (§7.7.2 Table 29).
        let first = self
            .dict(root)
            .and_then(|c| self.entry(c, b"OpenAction"))
            .and_then(|o| match o {
                Object::Dictionary(a) => self.entry(&a, b"D"),
                o => Some(o),
            })
            .and_then(|o| items(Some(&o)).first().cloned())
            .and_then(|o| o.as_reference().ok());
        if first.is_some_and(|p| gone.contains(&p)) {
            self.drop_key(root, b"OpenAction");
        }
    }

    fn forget_fields(&mut self, gone: &HashSet<ObjectId>) {
        let widgets: HashSet<ObjectId> = gone
            .iter()
            .flat_map(|p| self.annots(*p))
            .filter(|a| {
                self.dict(*a)
                    .is_some_and(|d| is_name(d, b"Subtype", b"Widget"))
            })
            .collect();
        let Some(root) = self.root().filter(|_| !widgets.is_empty()) else {
            return;
        };
        let Some(Object::Dictionary(mut form)) =
            self.dict(root).and_then(|c| self.entry(c, b"AcroForm"))
        else {
            return;
        };
        let (mut lost, mut seen) = (HashSet::new(), HashSet::new());
        for key in [&b"Fields"[..], b"CO"] {
            let Some(Object::Array(list)) = self.entry(&form, key) else {
                continue;
            };
            let kept: Vec<Object> = list
                .iter()
                .filter(|o| match o.as_reference() {
                    // The calculation order (§12.7.3 /CO) names fields the first pass dropped.
                    Ok(id) if key == b"CO" => !lost.contains(&id),
                    Ok(id) => self.keep_field(id, &widgets, &mut lost, &mut seen, 0),
                    Err(_) => true,
                })
                .cloned()
                .collect();
            if kept.len() != list.len() {
                if let Some(r) = reference(&form, key) {
                    self.put(r, Object::Array(kept));
                } else {
                    form.set(key.to_vec(), kept);
                }
            }
        }
        self.set_in(root, b"AcroForm", Object::Dictionary(form));
    }

    /// Whether field `id` still has a widget (or never had one); drops the others inside it.
    fn keep_field(
        &mut self,
        id: ObjectId,
        widgets: &HashSet<ObjectId>,
        lost: &mut HashSet<ObjectId>,
        seen: &mut HashSet<ObjectId>,
        depth: u32,
    ) -> bool {
        // Looked at before: damaged forms list a field again, even inside itself.
        if !seen.insert(id) {
            return !lost.contains(&id);
        }
        let Some(mut d) = self.dict(id).cloned() else {
            return true;
        };
        let kids = items(self.entry(&d, b"Kids").as_ref());
        if kids.is_empty() || depth > DEPTH {
            if widgets.contains(&id) {
                lost.insert(id);
                return false;
            }
            return true;
        }
        let kept: Vec<Object> = kids
            .iter()
            .filter(|k| {
                k.as_reference()
                    .map_or(true, |k| self.keep_field(k, widgets, lost, seen, depth + 1))
            })
            .cloned()
            .collect();
        if kept.is_empty() {
            lost.insert(id);
            return false;
        }
        if kept.len() != kids.len() {
            d.set("Kids", kept);
            self.put(id, Object::Dictionary(d));
        }
        true
    }

    fn forget_tags(&mut self, gone: &HashSet<ObjectId>) {
        let Some(root) = self.root() else { return };
        let Some(tree) = self
            .dict(root)
            .and_then(|c| reference(c, b"StructTreeRoot"))
        else {
            return;
        };
        let Some(d) = self.dict(tree).cloned() else {
            return;
        };
        let kids = self.kids(&d);
        let mut seen = HashSet::new();
        let kept: Vec<Object> = kids
            .iter()
            .filter_map(|k| self.keep_tag(k, None, gone, &mut seen, 0))
            .collect();
        if kept != kids {
            let mut d = d.clone();
            d.set("K", kept);
            self.put(tree, Object::Dictionary(d));
        }
        // Entries of the parent tree of the pages and of the annotations on them.
        let mut keys = HashSet::new();
        for p in gone {
            if let Some(d) = self.dict(*p) {
                keys.extend(d.get(b"StructParents").and_then(Object::as_i64).ok());
            }
            for a in self.annots(*p) {
                if let Some(d) = self.dict(a) {
                    keys.extend(d.get(b"StructParent").and_then(Object::as_i64).ok());
                }
            }
        }
        if let Some(nums) = d.get(b"ParentTree").ok().cloned() {
            if !keys.is_empty() {
                let left = self
                    .keep_numbers(&nums, &keys, &mut HashSet::new(), 0)
                    .map_or_else(|| Object::Dictionary(empty_numbers()), |n| n.0);
                if !matches!(left, Object::Reference(_)) {
                    self.set_in(tree, b"ParentTree", left);
                }
            }
        }
    }

    /// The structure item `o` without content on the pages `gone`; `None` when nothing is left.
    fn keep_tag(
        &mut self,
        o: &Object,
        page: Option<ObjectId>,
        gone: &HashSet<ObjectId>,
        seen: &mut HashSet<ObjectId>,
        depth: u32,
    ) -> Option<Object> {
        let lost = |p: Option<ObjectId>| p.is_some_and(|p| gone.contains(&p));
        if depth > DEPTH {
            return Some(o.clone());
        }
        if let Object::Reference(r) = o {
            if !seen.insert(*r) {
                return Some(o.clone());
            }
        }
        match self.resolve(o).clone() {
            Object::Integer(_) => (!lost(page)).then(|| o.clone()),
            Object::Dictionary(mut d) => {
                let own = reference(&d, b"Pg");
                let page = own.or(page);
                if is_name(&d, b"Type", b"MCR") || is_name(&d, b"Type", b"OBJR") {
                    return (!lost(page)).then(|| o.clone());
                }
                let kids = self.kids(&d);
                let kept: Vec<Object> = kids
                    .iter()
                    .filter_map(|k| self.keep_tag(k, page, gone, seen, depth + 1))
                    .collect();
                if kept.is_empty() && (!kids.is_empty() || lost(own)) {
                    return None;
                }
                if kept == kids && !lost(own) {
                    return Some(o.clone());
                }
                if lost(own) {
                    d.remove(b"Pg");
                }
                d.set("K", kept);
                let d = Object::Dictionary(d);
                if let Object::Reference(r) = o {
                    self.put(*r, d);
                    Some(o.clone())
                } else {
                    Some(d)
                }
            }
            _ => Some(o.clone()),
        }
    }

    /// A number tree node (§7.9.7) without `keys`, and its limits; `None` when it is empty.
    fn keep_numbers(
        &mut self,
        o: &Object,
        keys: &HashSet<i64>,
        seen: &mut HashSet<ObjectId>,
        depth: u32,
    ) -> Option<(Object, i64, i64)> {
        let Object::Dictionary(mut d) = self.resolve(o).clone() else {
            return None;
        };
        // A node belongs in one place of the tree.
        if o.as_reference().is_ok_and(|r| !seen.insert(r)) || depth > DEPTH {
            return None;
        }
        let (mut lo, mut hi) = (i64::MAX, i64::MIN);
        if let Some(Object::Array(nums)) = self.entry(&d, b"Nums") {
            let mut kept = Vec::with_capacity(nums.len());
            for pair in nums.chunks_exact(2) {
                let k = self.resolve(&pair[0]).as_i64().unwrap_or(0);
                if !keys.contains(&k) {
                    lo = lo.min(k);
                    hi = hi.max(k);
                    kept.extend_from_slice(pair);
                }
            }
            if kept.len() != nums.len() {
                d.set("Nums", kept);
            }
        }
        if let Some(Object::Array(kids)) = self.entry(&d, b"Kids") {
            let mut kept = Vec::with_capacity(kids.len());
            for k in &kids {
                if let Some((n, a, b)) = self.keep_numbers(k, keys, seen, depth + 1) {
                    lo = lo.min(a);
                    hi = hi.max(b);
                    kept.push(n);
                }
            }
            if kept != kids {
                d.set("Kids", kept);
            }
        }
        if lo > hi {
            return None;
        }
        if d.has(b"Limits") {
            let now: Vec<Object> = vec![lo.into(), hi.into()];
            if self.entry(&d, b"Limits") != Some(Object::Array(now.clone())) {
                d.set("Limits", now);
            }
        }
        let d = Object::Dictionary(d);
        let out = if let Object::Reference(r) = o {
            self.put(*r, d);
            o.clone()
        } else {
            d
        };
        Some((out, lo, hi))
    }

    fn forget_beads(&mut self, gone: &HashSet<ObjectId>) {
        let Some(root) = self.root() else { return };
        let Some(Object::Array(threads)) = self.dict(root).and_then(|c| self.entry(c, b"Threads"))
        else {
            return;
        };
        let lost: HashSet<ObjectId> = gone
            .iter()
            .filter_map(|p| self.dict(*p))
            .filter_map(|d| self.entry(d, b"B"))
            .flat_map(|b| items(Some(&b)))
            .filter_map(|o| o.as_reference().ok())
            .collect();
        let mut left = Vec::with_capacity(threads.len());
        for t in &threads {
            let first = t
                .as_reference()
                .ok()
                .and_then(|id| self.dict(id))
                .and_then(|d| reference(d, b"F"));
            let (Ok(tid), Some(first)) = (t.as_reference(), first) else {
                left.push(t.clone());
                continue;
            };
            let mut ring = Vec::new();
            let mut seen = HashSet::new();
            let mut at = Some(first);
            while let Some(b) = at.filter(|b| seen.insert(*b)) {
                let Some(d) = self.dict(b) else { break };
                ring.push(b);
                at = reference(d, b"N");
            }
            let kept: Vec<ObjectId> = ring
                .iter()
                .copied()
                .filter(|b| {
                    let page = self.dict(*b).and_then(|d| reference(d, b"P"));
                    !lost.contains(b) && !page.is_some_and(|p| gone.contains(&p))
                })
                .collect();
            if kept.is_empty() {
                continue;
            }
            left.push(t.clone());
            if kept.len() == ring.len() {
                continue;
            }
            let n = kept.len();
            for (k, b) in kept.iter().enumerate() {
                if let Some(mut d) = self.dict(*b).cloned() {
                    d.set("N", Object::Reference(kept[(k + 1) % n]));
                    d.set("V", Object::Reference(kept[(k + n - 1) % n]));
                    if k == 0 {
                        d.set("T", Object::Reference(tid));
                    }
                    self.put(*b, Object::Dictionary(d));
                }
            }
            if let Some(mut d) = self.dict(tid).cloned() {
                d.set("F", Object::Reference(kept[0]));
                self.put(tid, Object::Dictionary(d));
            }
        }
        if left.is_empty() {
            self.drop_key(root, b"Threads");
        } else if left != threads {
            self.set_in(root, b"Threads", Object::Array(left));
        }
    }

    // ---- Page labels -----------------------------------------------------------------------

    /// Move the page label ranges (§12.4.2) for pages taken out at `gone` and then `count`
    /// pages put in at `at`. The rest of a range that loses pages keeps its first number, as
    /// in the reference editor; pages put in join the range before them.
    pub(crate) fn shift_labels(&mut self, gone: &[usize], at: usize, count: usize, left: usize) {
        let Some(root) = self.root() else { return };
        let Some(tree) = self
            .dict(root)
            .and_then(|c| c.get(b"PageLabels").ok())
            .cloned()
        else {
            return;
        };
        let mut pairs = Vec::new();
        self.number_pairs(&tree, &mut pairs, &mut HashSet::new(), 0);
        pairs.sort_by_key(|p| p.0);
        let before = |s: usize| gone.iter().filter(|g| **g < s).count();
        let mut out: Vec<(usize, Object)> = Vec::new();
        for (k, v) in pairs {
            let start = usize::try_from(k).unwrap_or(0);
            let start = start - before(start);
            // Every page of the range before this one is gone: this one takes its place.
            if out.last().is_some_and(|l| l.0 == start) {
                out.pop();
            }
            out.push((start, v));
        }
        out.retain(|(s, _)| *s < left || *s == 0);
        for (s, _) in &mut out {
            if *s > 0 && *s >= at {
                *s += count;
            }
        }
        let nums: Vec<Object> = out
            .into_iter()
            .flat_map(|(s, v)| [Object::Integer(s as i64), v])
            .collect();
        let mut d = Dictionary::new();
        d.set("Nums", nums);
        self.set_in(root, b"PageLabels", Object::Dictionary(d));
    }

    /// Key and value pairs of a number tree, in tree order.
    fn number_pairs(
        &self,
        o: &Object,
        out: &mut Vec<(i64, Object)>,
        seen: &mut HashSet<ObjectId>,
        depth: u32,
    ) {
        let Ok(d) = self.resolve(o).as_dict() else {
            return;
        };
        if o.as_reference().is_ok_and(|r| !seen.insert(r)) || depth > DEPTH {
            return;
        }
        if let Some(Object::Array(nums)) = self.entry(d, b"Nums") {
            for pair in nums.chunks_exact(2) {
                if let Ok(k) = self.resolve(&pair[0]).as_i64() {
                    out.push((k, pair[1].clone()));
                }
            }
        }
        if let Some(Object::Array(kids)) = self.entry(d, b"Kids") {
            for k in &kids {
                self.number_pairs(k, out, seen, depth + 1);
            }
        }
    }

    // ---- Copied pages ----------------------------------------------------------------------

    /// Give page `new`, a copy of `src`, its own annotations, fields and tags. `order` is the
    /// page list with the copy in its place.
    pub(crate) fn copy_page(&mut self, src: ObjectId, new: ObjectId, order: &[ObjectId]) {
        let old = self.annots(src);
        let map: HashMap<ObjectId, ObjectId> = old.iter().map(|a| (*a, self.id())).collect();
        let mut widgets = Vec::new();
        for a in &old {
            let Some(mut d) = self.dict(*a).cloned() else {
                continue;
            };
            d.set("P", Object::Reference(new));
            d.remove(b"StructParent");
            let widget = is_name(&d, b"Subtype", b"Widget");
            let popup = is_name(&d, b"Subtype", b"Popup");
            // Replies, pop-ups and their parents point at the copies.
            for key in [&b"Popup"[..], b"IRT", b"Parent"] {
                if key == b"Parent" && !popup {
                    continue;
                }
                match reference(&d, key).map(|r| map.get(&r)) {
                    Some(Some(n)) => d.set(key.to_vec(), Object::Reference(*n)),
                    Some(None) => {
                        d.remove(key);
                    }
                    None => {}
                }
            }
            if let Some(ap) = self.entry(&d, b"AP") {
                let ap = self.copy_looks(&ap, 0);
                d.set("AP", ap);
            }
            if widget {
                widgets.push(*a);
            }
            self.new.insert(map[a], Object::Dictionary(d));
        }
        self.copy_fields(&widgets, &map);
        let Some(mut page) = self.dict(new).cloned() else {
            return;
        };
        let list: Vec<Object> = old
            .iter()
            .map(|a| map[a])
            .filter(|a| self.new.contains_key(a))
            .map(Object::Reference)
            .collect();
        page.remove(b"Annots");
        // Beads belong to the article, not to its page's copy.
        page.remove(b"B");
        page.remove(b"StructParents");
        if !list.is_empty() {
            page.set("Annots", list);
        }
        self.put(new, Object::Dictionary(page));
        self.copy_tags(src, new, &map, order);
    }

    /// Appearance streams (§12.5.5) copied, so that a copy is redrawn on its own.
    fn copy_looks(&mut self, o: &Object, depth: u32) -> Object {
        match self.resolve(o).clone() {
            Object::Dictionary(d) if depth < 3 => {
                let mut out = Dictionary::new();
                for (k, v) in &d {
                    let v = self.copy_looks(v, depth + 1);
                    out.set(k.clone(), v);
                }
                Object::Dictionary(out)
            }
            Object::Stream(s) => Object::Reference(self.add(Object::Stream(s))),
            _ => o.clone(),
        }
    }

    fn form(&self) -> Option<Dictionary> {
        match self
            .dict(self.root()?)
            .and_then(|c| self.entry(c, b"AcroForm"))
        {
            Some(Object::Dictionary(d)) => Some(d),
            _ => None,
        }
    }

    /// An inherited entry of a field (§12.7.4.1).
    fn field_entry(&self, id: ObjectId, key: &[u8]) -> Option<Object> {
        let mut d = self.dict(id)?;
        for _ in 0..DEPTH {
            if let Some(v) = self.entry(d, key) {
                return Some(v);
            }
            d = self.dict(reference(d, b"Parent")?)?;
        }
        None
    }

    fn partial_name(&self, o: &Object) -> Option<Vec<u8>> {
        let d = self.resolve(o).as_dict().ok()?;
        match self.entry(d, b"T")? {
            Object::String(s, _) => Some(crate::text_string(&s).into_bytes()),
            _ => None,
        }
    }

    /// `name`, or `name_2`, `name_3`… when a field beside it has it already.
    fn free_name(&self, name: &str, beside: &[Object]) -> String {
        let taken: HashSet<Vec<u8>> = beside.iter().filter_map(|o| self.partial_name(o)).collect();
        if !taken.contains(name.as_bytes()) {
            return name.to_owned();
        }
        let stem = name
            .rsplit_once('_')
            .filter(|(s, n)| {
                !s.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
            })
            .map_or(name, |p| p.0);
        let mut k = 2_usize;
        loop {
            let n = format!("{stem}_{k}");
            if !taken.contains(n.as_bytes()) {
                return n;
            }
            k += 1;
        }
    }

    /// New fields for the copied `widgets`: one for each field that has widgets on the page,
    /// under a free name beside the original, with its value.
    fn copy_fields(&mut self, widgets: &[ObjectId], map: &HashMap<ObjectId, ObjectId>) {
        let Some(mut form) = self.form().filter(|_| !widgets.is_empty()) else {
            return;
        };
        let mut fields = items(self.entry(&form, b"Fields").as_ref());
        let mut order = items(self.entry(&form, b"CO").as_ref());
        let co = order.len();
        // Field → its widgets on this page, in page order.
        let mut groups: Vec<(ObjectId, Vec<ObjectId>)> = Vec::new();
        for w in widgets {
            let Some(d) = self.dict(*w) else { continue };
            let named = self.entry(d, b"T").is_some_and(|t| t != Object::Null);
            let field = match reference(d, b"Parent") {
                Some(p) if !named => p,
                _ => *w,
            };
            match groups.iter_mut().find(|g| g.0 == field) {
                Some(g) => g.1.push(*w),
                None => groups.push((field, vec![*w])),
            }
        }
        for (field, list) in groups {
            let merged = list == [field];
            let new = if merged { map[&field] } else { self.id() };
            let Some(mut d) = self.dict(if merged { new } else { field }).cloned() else {
                continue;
            };
            let parent = reference(&d, b"Parent");
            let mut beside = match parent.and_then(|p| self.dict(p)) {
                Some(p) => items(self.entry(p, b"Kids").as_ref()),
                None => fields.clone(),
            };
            if !beside.iter().any(|o| o.as_reference().ok() == Some(field)) {
                // Not in the form: the copy is a picture of a field, as the original.
                continue;
            }
            if let Some(Object::String(s, _)) = self.entry(&d, b"T") {
                let name = self.free_name(&crate::text_string(&s), &beside);
                d.set("T", crate::annot::text_obj(&name));
            }
            // A copy is not signed (§12.7.5.5).
            let signature =
                matches!(self.field_entry(field, b"FT"), Some(Object::Name(n)) if n == b"Sig");
            if signature {
                d.remove(b"V");
                d.remove(b"AP");
            }
            if !merged {
                d.set(
                    "Kids",
                    list.iter()
                        .map(|w| Object::Reference(map[w]))
                        .collect::<Vec<_>>(),
                );
                for w in &list {
                    if let Some(mut wd) = self.dict(map[w]).cloned() {
                        wd.set("Parent", Object::Reference(new));
                        if signature {
                            wd.remove(b"AP");
                        }
                        self.new.insert(map[w], Object::Dictionary(wd));
                    }
                }
            }
            self.new.insert(new, Object::Dictionary(d));
            if order.iter().any(|o| o.as_reference().ok() == Some(field)) {
                order.push(Object::Reference(new));
            }
            beside.push(Object::Reference(new));
            match parent {
                Some(p) => self.set_in(p, b"Kids", Object::Array(beside)),
                None => fields = beside,
            }
        }
        for (key, list, changed) in [
            (&b"Fields"[..], &fields, true),
            (b"CO", &order, order.len() != co),
        ] {
            if !changed {
                continue;
            }
            match reference(&form, key) {
                Some(r) => self.put(r, Object::Array(list.clone())),
                None => form.set(key.to_vec(), list.clone()),
            }
        }
        if let Some(root) = self.root() {
            self.set_in(root, b"AcroForm", Object::Dictionary(form));
        }
    }

    /// The next free key of the parent tree.
    fn next_key(&self, tree: &Dictionary) -> i64 {
        let mut pairs = Vec::new();
        if let Ok(t) = tree.get(b"ParentTree") {
            self.number_pairs(t, &mut pairs, &mut HashSet::new(), 0);
        }
        let said = tree
            .get(b"ParentTreeNextKey")
            .and_then(Object::as_i64)
            .unwrap_or(0);
        pairs.iter().map(|p| p.0 + 1).max().unwrap_or(0).max(said)
    }

    /// Add `pairs` (keys above every key in use) to the parent tree of `tree`.
    fn add_numbers(&mut self, tree: ObjectId, pairs: &[(i64, Object)]) {
        let (Some((lo, _)), Some((hi, _))) = (pairs.first(), pairs.last()) else {
            return;
        };
        let (lo, hi) = (*lo, *hi);
        let flat: Vec<Object> = pairs
            .iter()
            .flat_map(|(k, v)| [Object::Integer(*k), v.clone()])
            .collect();
        let Some(d) = self.dict(tree).cloned() else {
            return;
        };
        let mut node = match self.entry(&d, b"ParentTree") {
            Some(Object::Dictionary(n)) => n,
            _ => empty_numbers(),
        };
        if let Some(Object::Array(mut kids)) = self.entry(&node, b"Kids") {
            let mut leaf = Dictionary::new();
            leaf.set("Limits", vec![Object::Integer(lo), Object::Integer(hi)]);
            leaf.set("Nums", flat);
            let leaf = self.add(Object::Dictionary(leaf));
            kids.push(Object::Reference(leaf));
            node.set("Kids", kids);
        } else {
            let mut nums = items(self.entry(&node, b"Nums").as_ref());
            nums.extend(flat);
            node.set("Nums", nums);
        }
        self.set_in(tree, b"ParentTree", Object::Dictionary(node));
        if let Some(mut d) = self.dict(tree).cloned() {
            d.set("ParentTreeNextKey", hi + 1);
            self.put(tree, Object::Dictionary(d));
        }
    }

    /// Page of the first content of a structure item.
    fn tag_page(
        &self,
        o: &Object,
        page: Option<ObjectId>,
        seen: &mut HashSet<ObjectId>,
        depth: u32,
    ) -> Option<ObjectId> {
        if o.as_reference().is_ok_and(|r| !seen.insert(r)) {
            return None;
        }
        match self.resolve(o) {
            Object::Integer(_) => page,
            Object::Dictionary(d) if depth < DEPTH => {
                let page = reference(d, b"Pg").or(page);
                if is_name(d, b"Type", b"MCR") || is_name(d, b"Type", b"OBJR") {
                    return page;
                }
                self.kids(d)
                    .iter()
                    .find_map(|k| self.tag_page(k, page, seen, depth + 1))
            }
            _ => None,
        }
    }

    /// Put the tags `add` (children of the root, or of its one Document) in the structure tree
    /// `tree`, before the first tag of a page that follows page index `at` of `order`.
    fn place_tags(&mut self, tree: ObjectId, add: &[Object], order: &[ObjectId], at: usize) {
        let Some(d) = self.dict(tree) else { return };
        let kids = self.kids(d);
        // One Document element holds everything (ISO 14289-2 wants exactly one).
        let whole = |s: &Self, list: &[Object]| -> Option<ObjectId> {
            let [Object::Reference(r)] = list else {
                return None;
            };
            s.dict(*r)
                .filter(|d| is_name(d, b"S", b"Document"))
                .map(|_| *r)
        };
        let (owner, mut kids, add) = match (whole(self, &kids), whole(self, add)) {
            (Some(doc), _) if self.dict(doc).is_some_and(|d| self.kids(d).is_empty()) => {
                (doc, Vec::new(), self.in_document(add, 0))
            }
            (Some(doc), Some(other)) => {
                let list = |s: &Self, id| s.dict(id).map(|d| s.kids(d)).unwrap_or_default();
                let (own, more) = (list(self, doc), list(self, other));
                if more.iter().any(|k| matches!(k, Object::Integer(_))) {
                    // Content right inside the Document element needs its page.
                    (tree, kids, add.to_vec())
                } else {
                    self.new.remove(&other);
                    (doc, own, more)
                }
            }
            _ => (tree, kids, add.to_vec()),
        };
        for t in &add {
            if let Object::Reference(r) = t {
                if let Some(mut d) = self.dict(*r).cloned() {
                    d.set("P", Object::Reference(owner));
                    self.put(*r, Object::Dictionary(d));
                }
            }
        }
        let later: HashSet<ObjectId> = order.iter().skip(at).copied().collect();
        let place = kids
            .iter()
            .position(|k| {
                self.tag_page(k, None, &mut HashSet::new(), 0)
                    .is_some_and(|p| later.contains(&p))
            })
            .unwrap_or(kids.len());
        kids.splice(place..place, add);
        if let Some(mut d) = self.dict(owner).cloned() {
            d.set("K", kids);
            self.put(owner, Object::Dictionary(d));
        }
    }

    fn copy_tags(
        &mut self,
        src: ObjectId,
        new: ObjectId,
        annots: &HashMap<ObjectId, ObjectId>,
        order: &[ObjectId],
    ) {
        let Some(tree) = self
            .root()
            .and_then(|r| self.dict(r))
            .and_then(|c| reference(c, b"StructTreeRoot"))
        else {
            return;
        };
        let Some(d) = self.dict(tree).cloned() else {
            return;
        };
        let kids = self.kids(&d);
        let mut made = HashMap::new();
        let mut copy = TagCopy {
            src,
            new,
            annots,
            made: &mut made,
            seen: HashSet::new(),
        };
        let copies: Vec<Object> = kids
            .iter()
            .filter_map(|k| self.copy_tag(k, None, tree, &mut copy, 0))
            .collect();
        if copies.is_empty() {
            return;
        }
        let mut pairs = Vec::new();
        if let Ok(t) = d.get(b"ParentTree") {
            self.number_pairs(t, &mut pairs, &mut HashSet::new(), 0);
        }
        let find = |k: Option<i64>| {
            let k = k?;
            pairs.iter().find(|p| p.0 == k).map(|p| p.1.clone())
        };
        let mut next = self.next_key(&d);
        let mut add = Vec::new();
        let key = |s: &Self, id: ObjectId, k: &[u8]| {
            s.dict(id)
                .and_then(|d| d.get(k).and_then(Object::as_i64).ok())
        };
        // The page: an array of the elements of its marked content (§14.7.5.4).
        if let Some(Object::Array(list)) =
            find(key(self, src, b"StructParents")).map(|o| self.resolve(&o).clone())
        {
            let list: Vec<Object> = list
                .iter()
                .map(|o| {
                    o.as_reference()
                        .ok()
                        .and_then(|r| made.get(&r))
                        .map_or(Object::Null, |n| Object::Reference(*n))
                })
                .collect();
            let list = self.add(Object::Array(list));
            add.push((next, Object::Reference(list)));
            if let Some(mut p) = self.dict(new).cloned() {
                p.set("StructParents", next);
                self.put(new, Object::Dictionary(p));
            }
            next += 1;
        }
        let mut pairs_of: Vec<(ObjectId, ObjectId)> =
            annots.iter().map(|(a, b)| (*a, *b)).collect();
        pairs_of.sort_unstable();
        for (old, copy) in pairs_of {
            let element = find(key(self, old, b"StructParent"))
                .and_then(|o| o.as_reference().ok())
                .and_then(|r| made.get(&r).copied());
            if let (Some(e), Some(mut a)) = (element, self.dict(copy).cloned()) {
                a.set("StructParent", next);
                self.put(copy, Object::Dictionary(a));
                add.push((next, Object::Reference(e)));
                next += 1;
            }
        }
        self.add_numbers(tree, &add);
        let at = order.iter().position(|p| *p == new).unwrap_or(order.len());
        self.place_tags(tree, &copies, order, at + 1);
    }

    /// A copy of structure item `o` with only what is on the page copied.
    fn copy_tag(
        &mut self,
        o: &Object,
        page: Option<ObjectId>,
        parent: ObjectId,
        c: &mut TagCopy<'_>,
        depth: u32,
    ) -> Option<Object> {
        if o.as_reference().is_ok_and(|r| !c.seen.insert(r)) || depth > DEPTH {
            return None;
        }
        match self.resolve(o).clone() {
            Object::Integer(k) => (page == Some(c.src)).then_some(Object::Integer(k)),
            Object::Dictionary(mut d) => {
                let own = reference(&d, b"Pg");
                let page = own.or(page);
                if is_name(&d, b"Type", b"MCR") {
                    // Content inside a form XObject stays with the original's tag.
                    if page != Some(c.src) || d.has(b"Stm") {
                        return None;
                    }
                    d.set("Pg", Object::Reference(c.new));
                    return Some(Object::Dictionary(d));
                }
                if is_name(&d, b"Type", b"OBJR") {
                    let n = *c.annots.get(&reference(&d, b"Obj")?)?;
                    d.set("Obj", Object::Reference(n));
                    d.set("Pg", Object::Reference(c.new));
                    return Some(Object::Dictionary(d));
                }
                let id = self.id();
                let kids = self.kids(&d);
                let copies: Vec<Object> = kids
                    .iter()
                    .filter_map(|k| self.copy_tag(k, page, id, c, depth + 1))
                    .collect();
                if copies.is_empty() {
                    return None;
                }
                d.set("K", copies);
                d.set("P", Object::Reference(parent));
                // Element identifiers are unique (§14.7.2 /ID).
                d.remove(b"ID");
                match own {
                    Some(p) if p == c.src => d.set("Pg", Object::Reference(c.new)),
                    Some(_) => {
                        d.remove(b"Pg");
                    }
                    None => {}
                }
                self.new.insert(id, Object::Dictionary(d));
                if let Object::Reference(r) = o {
                    c.made.insert(*r, id);
                }
                Some(Object::Reference(id))
            }
            _ => None,
        }
    }

    // ---- Pages of another file -------------------------------------------------------------

    /// Take in what pages of another file brought with them (`c`, see [`carrier`]).
    pub(crate) fn merge(&mut self, c: &Dictionary, order: &[ObjectId], at: usize) {
        self.merge_form(c);
        let tree = self
            .root()
            .and_then(|r| self.dict(r))
            .and_then(|d| reference(d, b"StructTreeRoot"));
        if let Some(tree) = tree.or_else(|| self.tree_for(c)) {
            self.merge_tags(c, tree, order, at);
        }
        self.merge_names(c);
    }

    fn merge_form(&mut self, c: &Dictionary) {
        let (Some(root), Some(Object::Dictionary(other))) =
            (self.root(), self.entry(c, b"AcroForm"))
        else {
            return;
        };
        let new = items(self.entry(&other, b"Fields").as_ref());
        if new.is_empty() {
            return;
        }
        let Some(mut form) = self.form() else {
            if let Some(mut d) = self.dict(root).cloned() {
                d.set("AcroForm", Object::Dictionary(other));
                self.put(root, Object::Dictionary(d));
            }
            return;
        };
        let mut fields = items(self.entry(&form, b"Fields").as_ref());
        let da = self.entry(&other, b"DA");
        let own_da = self.entry(&form, b"DA");
        for f in &new {
            if let Object::Reference(r) = f {
                if let Some(mut d) = self.dict(*r).cloned() {
                    if let Some(Object::String(s, _)) = self.entry(&d, b"T") {
                        let old = crate::text_string(&s);
                        let name = self.free_name(&old, &fields);
                        if name != old {
                            d.set("T", crate::annot::text_obj(&name));
                        }
                    }
                    // The form's default appearance was the field's (§12.7.4.3).
                    if let Some(da) = da.clone().filter(|_| !d.has(b"DA") && da != own_da) {
                        d.set("DA", da);
                    }
                    self.put(*r, Object::Dictionary(d));
                }
            }
            fields.push(f.clone());
        }
        match reference(&form, b"Fields") {
            Some(r) => self.put(r, Object::Array(fields)),
            None => form.set("Fields", fields),
        }
        let co = items(self.entry(&other, b"CO").as_ref());
        if !co.is_empty() {
            let mut own = items(self.entry(&form, b"CO").as_ref());
            own.extend(co);
            form.set("CO", own);
        }
        if self.entry(&other, b"NeedAppearances") == Some(Object::Boolean(true)) {
            form.set("NeedAppearances", true);
        }
        // Default resources the new fields use (§12.7.3 /DR).
        if let Some(Object::Dictionary(more)) = self.entry(&other, b"DR") {
            let mut own = match self.entry(&form, b"DR") {
                Some(Object::Dictionary(d)) => d,
                _ => Dictionary::new(),
            };
            for (k, v) in &more {
                let v = self.resolve(v).clone();
                match (self.entry(&own, k), v) {
                    (Some(Object::Dictionary(mut a)), Object::Dictionary(b)) => {
                        for (n, x) in &b {
                            if !a.has(n) {
                                a.set(n.clone(), x.clone());
                            }
                        }
                        own.set(k.clone(), a);
                    }
                    (None, v) => own.set(k.clone(), v),
                    _ => {}
                }
            }
            form.set("DR", own);
        }
        self.set_in(root, b"AcroForm", Object::Dictionary(form));
    }

    fn merge_tags(&mut self, c: &Dictionary, tree: ObjectId, order: &[ObjectId], at: usize) {
        let Some(Object::Dictionary(other)) = self.entry(c, b"StructTreeRoot") else {
            return;
        };
        let new = self.kids(&other);
        let mut pairs = Vec::new();
        if let Ok(t) = other.get(b"ParentTree") {
            self.number_pairs(t, &mut pairs, &mut HashSet::new(), 0);
        }
        pairs.sort_by_key(|p| p.0);
        self.add_numbers(tree, &pairs);
        for key in [&b"RoleMap"[..], b"ClassMap"] {
            let (Some(Object::Dictionary(more)), Some(d)) =
                (self.entry(&other, key), self.dict(tree).cloned())
            else {
                continue;
            };
            let mut own = match self.entry(&d, key) {
                Some(Object::Dictionary(d)) => d,
                _ => Dictionary::new(),
            };
            for (k, v) in &more {
                if !own.has(k) {
                    own.set(k.clone(), v.clone());
                }
            }
            self.set_in(tree, key, Object::Dictionary(own));
        }
        self.place_tags(tree, &new, order, at);
    }

    /// Named destinations of the pages that came in (§12.3.2.4), already under free names.
    fn merge_names(&mut self, c: &Dictionary) {
        let Some(root) = self.root() else { return };
        let new = items(self.entry(c, b"Dests").as_ref());
        if new.is_empty() {
            return;
        }
        let Some(cat) = self.dict(root).cloned() else {
            return;
        };
        let mut names = match self.entry(&cat, b"Names") {
            Some(Object::Dictionary(d)) => d,
            _ => Dictionary::new(),
        };
        let mut pairs = Vec::new();
        if let Ok(t) = names.get(b"Dests") {
            self.name_pairs(t, &mut pairs, &mut HashSet::new(), 0);
        }
        for pair in new.chunks_exact(2) {
            if let Object::String(k, _) = &pair[0] {
                pairs.push((k.clone(), pair[1].clone()));
            }
        }
        pairs.sort_by(|a, b| a.0.cmp(&b.0));
        let flat: Vec<Object> = pairs
            .into_iter()
            .flat_map(|(k, v)| [Object::String(k, lopdf::StringFormat::Literal), v])
            .collect();
        let mut tree = Dictionary::new();
        tree.set("Names", flat);
        names.set("Dests", tree);
        self.set_in(root, b"Names", Object::Dictionary(names));
    }

    /// Key and value pairs of a name tree (§7.9.6), keys as written.
    fn name_pairs(
        &self,
        o: &Object,
        out: &mut Vec<(Vec<u8>, Object)>,
        seen: &mut HashSet<ObjectId>,
        depth: u32,
    ) {
        let Ok(d) = self.resolve(o).as_dict() else {
            return;
        };
        if o.as_reference().is_ok_and(|r| !seen.insert(r)) || depth > DEPTH {
            return;
        }
        if let Some(Object::Array(list)) = self.entry(d, b"Names") {
            for pair in list.chunks_exact(2) {
                if let Object::String(k, _) = self.resolve(&pair[0]) {
                    out.push((k.clone(), pair[1].clone()));
                }
            }
        }
        if let Some(Object::Array(kids)) = self.entry(d, b"Kids") {
            for k in &kids {
                self.name_pairs(k, out, seen, depth + 1);
            }
        }
    }

    /// Every named destination: the name tree and the older `/Dests` dictionary.
    pub(crate) fn named(&self) -> Vec<(Vec<u8>, Object)> {
        let mut out = Vec::new();
        let Some(cat) = self.root().and_then(|r| self.dict(r)) else {
            return out;
        };
        if let Some(Object::Dictionary(names)) = self.entry(cat, b"Names") {
            if let Ok(t) = names.get(b"Dests") {
                self.name_pairs(t, &mut out, &mut HashSet::new(), 0);
            }
        }
        if let Some(Object::Dictionary(old)) = self.entry(cat, b"Dests") {
            out.extend(old.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
        out
    }
}

/// What [`Patch::copy_tag`] copies.
struct TagCopy<'m> {
    src: ObjectId,
    new: ObjectId,
    annots: &'m HashMap<ObjectId, ObjectId>,
    made: &'m mut HashMap<ObjectId, ObjectId>,
    seen: HashSet<ObjectId>,
}

fn empty_numbers() -> Dictionary {
    let mut d = Dictionary::new();
    d.set("Nums", Vec::<Object>::new());
    d
}

/// Get `other` ready for its pages `chosen` to be put into `own`: everything of the other pages
/// is taken out, names already used in `own` are changed (also in the links that use them),
/// parent tree keys move past the ones in use. The result holds what [`Patch::merge`] takes in;
/// it is one of `other`'s objects, so renumbering reaches it. A `whole` file brings its
/// bookmarks and attached files.
pub(crate) fn carrier(
    other: &mut Document,
    chosen: &[ObjectId],
    own: &Document,
    whole: bool,
) -> ObjectId {
    let keep: HashSet<ObjectId> = chosen.iter().copied().collect();
    let gone: HashSet<ObjectId> = other
        .get_pages()
        .into_values()
        .filter(|p| !keep.contains(p))
        .collect();
    let mut patch = Patch::new(other);
    if !gone.is_empty() {
        patch.forget(&gone);
    }
    let mut c = Dictionary::new();
    if let Some(cat) = patch.root().and_then(|r| patch.dict(r)).cloned() {
        for key in [&b"AcroForm"[..], b"StructTreeRoot"] {
            if let Some(Object::Dictionary(mut d)) = patch.entry(&cat, key) {
                d.remove(b"XFA");
                c.set(key.to_vec(), Object::Dictionary(d));
            }
        }
    }
    // Named destinations on the chosen pages.
    let mine = Patch::new(own);
    let mut taken: HashSet<Vec<u8>> = mine.named().into_iter().map(|p| p.0).collect();
    let mut renamed: HashMap<Vec<u8>, Vec<u8>> = HashMap::new();
    let mut dests = Vec::new();
    for (name, v) in patch.named() {
        let v = patch.resolve(&v).clone();
        let array = match &v {
            Object::Dictionary(d) => patch.entry(d, b"D"),
            v => Some(v.clone()),
        };
        let on = items(array.as_ref())
            .first()
            .and_then(|o| o.as_reference().ok())
            .is_some_and(|p| keep.contains(&p));
        let mut free = name.clone();
        let mut k = 2;
        while taken.contains(&free) {
            free.clone_from(&name);
            free.extend(format!("_{k}").bytes());
            k += 1;
        }
        taken.insert(free.clone());
        if !on {
            // Its page stays behind; the link must not open a page of `own` instead.
            renamed.insert(name, free);
            continue;
        }
        dests.push(Object::String(free.clone(), lopdf::StringFormat::Literal));
        dests.push(v);
        renamed.insert(name, free);
    }
    c.set("Dests", dests);
    // Links by name: strings, under the new names.
    let new_name = |o: Object| match o {
        Object::String(n, _) | Object::Name(n) => renamed
            .get(&n)
            .map(|f| Object::String(f.clone(), lopdf::StringFormat::Literal)),
        _ => None,
    };
    for a in chosen
        .iter()
        .flat_map(|p| patch.annots(*p))
        .collect::<Vec<_>>()
    {
        let Some(mut d) = patch.dict(a).cloned() else {
            continue;
        };
        if let Some(n) = patch.entry(&d, b"Dest").and_then(new_name) {
            d.set("Dest", n);
            patch.put(a, Object::Dictionary(d));
        } else if let Some(Object::Dictionary(mut act)) = patch.entry(&d, b"A") {
            if is_name(&act, b"S", b"GoTo") {
                if let Some(n) = patch.entry(&act, b"D").and_then(new_name) {
                    act.set("D", n);
                    d.set("A", act);
                    patch.put(a, Object::Dictionary(d));
                }
            }
        }
    }
    if whole {
        patch.carry_file(&mut c, &new_name);
    }
    // Parent tree keys above the ones in use.
    let base = mine
        .root()
        .and_then(|r| mine.dict(r))
        .and_then(|c| reference(c, b"StructTreeRoot"))
        .and_then(|t| mine.dict(t))
        .map_or_else(|| mine.stray_key(), |t| mine.next_key(t));
    let id = patch.add(Object::Dictionary(c));
    let changed = patch.finish();
    apply(other, changed);
    for p in &gone {
        // References to these pages become null when the rest is numbered again.
        other.objects.remove(p);
    }
    if base > 0 {
        shift_keys(other, id, base);
    }
    id
}

/// Write the changes of a patch into a document that has no undo.
pub(crate) fn apply(doc: &mut Document, changed: BTreeMap<ObjectId, Object>) {
    for (id, o) in changed {
        doc.max_id = doc.max_id.max(id.0);
        doc.objects.insert(id, o);
    }
}

/// Move every `/StructParent(s)` key and the parent tree of `carrier` up by `base`.
fn shift_keys(doc: &mut Document, carrier: ObjectId, base: i64) {
    for o in doc.objects.values_mut() {
        let d = match o {
            Object::Dictionary(d) => d,
            Object::Stream(s) => &mut s.dict,
            _ => continue,
        };
        for key in [&b"StructParents"[..], b"StructParent"] {
            if let Ok(k) = d.get(key).and_then(Object::as_i64) {
                d.set(key.to_vec(), k + base);
            }
        }
    }
    let patch = Patch::new(doc);
    let Some(tree) = patch
        .dict(carrier)
        .and_then(|c| patch.entry(c, b"StructTreeRoot"))
    else {
        return;
    };
    let Object::Dictionary(mut tree) = tree else {
        return;
    };
    let mut pairs = Vec::new();
    if let Ok(t) = tree.get(b"ParentTree") {
        patch.number_pairs(t, &mut pairs, &mut HashSet::new(), 0);
    }
    let mut n = Dictionary::new();
    n.set(
        "Nums",
        pairs
            .into_iter()
            .flat_map(|(k, v)| [Object::Integer(k + base), v])
            .collect::<Vec<_>>(),
    );
    tree.set("ParentTree", n);
    if let Ok(c) = doc.get_dictionary_mut(carrier) {
        c.set("StructTreeRoot", tree);
    }
}

/// Remove the pages `gone` and every reference to them (§7.3.10: a reference to an object that
/// is not there is null), so that a saved file does not carry pages nobody can see.
pub(crate) fn drop_pages(doc: &mut Document, gone: &HashSet<ObjectId>) {
    fn fix(o: &mut Object, gone: &HashSet<ObjectId>) {
        match o {
            Object::Reference(r) if gone.contains(r) => *o = Object::Null,
            Object::Array(a) => a.iter_mut().for_each(|v| fix(v, gone)),
            Object::Dictionary(d) => d.iter_mut().for_each(|(_, v)| fix(v, gone)),
            Object::Stream(s) => s.dict.iter_mut().for_each(|(_, v)| fix(v, gone)),
            _ => {}
        }
    }
    if gone.is_empty() {
        return;
    }
    for p in gone {
        doc.objects.remove(p);
    }
    for o in doc.objects.values_mut() {
        fix(o, gone);
    }
}

impl PdfDocument {
    /// Take the changes `make` collects into the open undo step.
    pub(crate) fn patch(&mut self, make: impl FnOnce(&mut Patch<'_>)) {
        let changed = {
            let mut p = Patch::new(&self.doc);
            make(&mut p);
            p.finish()
        };
        for (id, o) in changed {
            self.touch(id);
            self.doc.max_id = self.doc.max_id.max(id.0);
            self.doc.objects.insert(id, o);
        }
    }

    /// Take the pages with these ids out of the form, tags, threads and opening view.
    pub(crate) fn forget_pages(&mut self, gone: &HashSet<ObjectId>) {
        self.patch(|p| p.forget(gone));
    }

    /// The document as it is saved: without the pages, comments, fields and layers that were
    /// deleted.
    pub(crate) fn clean_doc(&self) -> Document {
        let mut doc = self.doc.clone();
        let here: HashSet<ObjectId> = self.pages.iter().map(|p| p.id).collect();
        let mut gone: HashSet<ObjectId> = self.edit.gone.difference(&here).copied().collect();
        gone.extend(self.gone_parts());
        drop_pages(&mut doc, &gone);
        doc
    }
}

#[path = "insertfile28.rs"]
mod insertfile28;
#[path = "portfolio28.rs"]
mod portfolio28;
#[path = "portfolio29.rs"]
pub(crate) mod portfolio29;

#[cfg(test)]
#[path = "pagerefs27_tests.rs"]
mod tests;
