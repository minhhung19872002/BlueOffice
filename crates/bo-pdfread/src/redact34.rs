//! Redaction: what lies under the marked areas leaves the document for good (round 34). Beside
//! the drawing operators the same words can stand in the alternative texts of marked content and
//! structure elements (ISO 32000-2 §14.9), in form fields, comments and links, in the document
//! properties, page-piece data and thumbnails, in layers that are off, and in what earlier
//! versions of the file held: the next save writes the file anew, and what was undone after it
//! does not come back. What cannot be taken out without asking is reported.
use super::obj_bytes;
use super::{Recorded, TextState};
use crate::interp::{apply, mul, M};
use crate::lexer::Lexer;
use crate::store::Document;
use crate::{filters, inherited, page_content, page_matrix, resolve, text_string, PdfDocument};
use crate::{ObjectKind, PageObject};
use lopdf::{Dictionary, Object, ObjectId};
use std::collections::{BTreeSet, HashSet};

/// A place outside the pages that still holds words that were redacted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Leftover {
    /// Titles of bookmarks.
    Bookmarks,
    /// Values, names or tips of form fields.
    Fields,
    /// Comments and links elsewhere.
    Comments,
    /// The document has attached files; what is in them is not looked at.
    Attachments,
    /// Scripts, names, labels and the like.
    Other,
}

/// What [`PdfDocument::redact`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Redacted {
    /// Page objects, comments and fields changed or removed.
    pub changed: usize,
    /// Entries of the document properties held redacted words and were removed.
    pub properties: bool,
    /// Places that still hold them.
    pub left: Vec<Leftover>,
    /// Pages whose text still says them (from 0).
    pub pages: Vec<usize>,
}

/// Texts told instead of what is shown.
const TOLD: [&[u8]; 3] = [b"ActualText", b"Alt", b"E"];

/// The words under the areas, one run for each area.
#[derive(Default)]
struct Words(Vec<Vec<Word>>);

struct Word {
    text: String,
    capital: bool,
}

fn tokens(s: &str) -> Vec<Word> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| Word {
            text: w.to_lowercase(),
            capital: w.starts_with(char::is_uppercase),
        })
        .collect()
}

impl Word {
    fn len(&self) -> usize {
        self.text.chars().count()
    }

    /// A number, or a name.
    fn telling(&self) -> bool {
        self.text.chars().filter(char::is_ascii_digit).count() >= 3
            || self.capital && self.len() >= 4
    }
}

impl Words {
    fn add(&mut self, text: &str) {
        let run = tokens(text);
        if !run.is_empty() {
            self.0.push(run);
        }
    }

    /// Whether `text` repeats what was redacted: all of it when it is one word, a number or a
    /// name of it, or two words that follow each other.
    fn in_text(&self, text: &str) -> bool {
        self.in_text_but(text, &HashSet::new())
    }

    /// [`Words::in_text`]; a word of `common` alone is not a name.
    fn in_text_but(&self, text: &str, common: &HashSet<String>) -> bool {
        let have = tokens(text);
        let telling = |w: &Word| w.telling() && !common.contains(&w.text);
        self.0.iter().any(|run| {
            if let [w] = run.as_slice() {
                // Scripts written without spaces.
                let dense = w.text.chars().any(|c| c >= '\u{2E80}');
                return w.len() >= 2
                    && have
                        .iter()
                        .any(|h| h.text == w.text || dense && h.text.contains(&w.text));
            }
            run.iter()
                .any(|w| telling(w) && have.iter().any(|h| h.text == w.text))
                || run.windows(2).any(|p| {
                    let says = p.iter().any(|w| w.len() >= 4) || p.iter().all(|w| w.capital);
                    says && have
                        .windows(2)
                        .any(|h| h[0].text == p[0].text && h[1].text == p[1].text)
                })
        })
    }
}

fn touches(b: [f32; 4], r: [f32; 4]) -> bool {
    b[0] < r[2] && b[2] > r[0] && b[1] < r[3] && b[3] > r[1]
}

/// The characters of `objs` under `area`, with spaces where they are apart.
fn words_under(objs: &[PageObject], area: [f32; 4]) -> String {
    let mut out = String::new();
    let mut last: Option<[f32; 4]> = None;
    for o in objs.iter().filter(|o| touches(o.whole, area)) {
        if o.text.chars().count() != o.char_boxes.len() {
            out.push(' ');
            out.push_str(&o.text);
            out.push(' ');
            last = None;
            continue;
        }
        for (c, b) in o.text.chars().zip(&o.char_boxes) {
            if !touches(*b, area) {
                last = None;
                out.push(' ');
                continue;
            }
            if last.is_some_and(|l| {
                let high = (l[3] - l[1]).max(1.0);
                (b[0] - l[2]).abs() > high * 0.2 || (b[1] - l[1]).abs() > high * 0.5
            }) {
                out.push(' ');
            }
            out.push(c);
            last = Some(*b);
        }
    }
    out
}

/// Marked-content sequences and points of a page's content.
struct Mark {
    /// Bytes of the operator with its operands.
    op: (usize, usize),
    /// Bytes from the operator to its `EMC`.
    all: (usize, usize),
    tag: Object,
    prop: Option<Object>,
}

fn marks(content: &[u8]) -> Vec<Mark> {
    let mut out: Vec<Mark> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut lx = Lexer::new(content);
    while let Some(op) = lx.next() {
        let span = lx.span();
        match op.name.as_slice() {
            b"BDC" | b"BMC" | b"DP" => {
                if op.name != b"DP" {
                    open.push(out.len());
                }
                let mut args = op.args.into_iter();
                out.push(Mark {
                    op: span,
                    all: if op.name == b"DP" {
                        span
                    } else {
                        (span.0, content.len())
                    },
                    tag: args.next().unwrap_or(Object::Null),
                    prop: args.next(),
                });
            }
            b"EMC" => {
                if let Some(k) = open.pop() {
                    out[k].all.1 = span.1;
                }
            }
            _ => {}
        }
    }
    out
}

/// Take the alternative texts out of `d` and of the elements written inside it.
fn silence(d: &mut Dictionary) {
    for k in TOLD {
        d.remove(k);
    }
    let kids = match d.get_mut(b"K") {
        Ok(Object::Array(a)) => a.as_mut_slice(),
        Ok(o) => std::slice::from_mut(o),
        Err(_) => return,
    };
    for k in kids {
        if let Object::Dictionary(d) = k {
            silence(d);
        }
    }
}

/// Which objects the pages, comments and fields draw.
struct Drawn<'a> {
    doc: &'a Document,
    ids: HashSet<ObjectId>,
}

/// Keys that lead away from what an object draws.
const AWAY: [&[u8]; 9] = [
    b"P",
    b"Parent",
    b"Popup",
    b"IRT",
    b"Dest",
    b"A",
    b"AA",
    b"PieceInfo",
    b"StructParent",
];

impl<'a> Drawn<'a> {
    fn sub(&self, res: Option<&'a Dictionary>, kind: &[u8], name: &[u8]) -> Option<&'a Object> {
        resolve(self.doc, res?.get(kind).ok()?)
            .as_dict()
            .ok()?
            .get(name)
            .ok()
    }

    fn content(&mut self, bytes: &[u8], res: Option<&'a Dictionary>, depth: usize) {
        if depth > 12 {
            return;
        }
        for op in Lexer::new(bytes) {
            let kind: &[u8] = match op.name.as_slice() {
                b"Do" => b"XObject",
                b"gs" => b"ExtGState",
                b"sh" => b"Shading",
                b"scn" | b"SCN" => b"Pattern",
                b"Tf" => b"Font",
                _ => continue,
            };
            let named = op.args.iter().rev().find_map(|a| a.as_name().ok());
            if let Some(o) = named.and_then(|n| self.sub(res, kind, n)) {
                self.follow(o, res, depth + 1);
            }
        }
    }

    /// `o` is drawn: with all it is made of.
    fn follow(&mut self, o: &'a Object, res: Option<&'a Dictionary>, depth: usize) {
        if depth > 40 {
            return;
        }
        let known = o.as_reference().is_ok_and(|id| !self.ids.insert(id));
        let o = resolve(self.doc, o);
        if let Object::Stream(s) = o {
            let form = s.dict.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Form")
                || s.dict.get(b"PatternType").and_then(Object::as_i64).ok() == Some(1);
            if form {
                let own = s.dict.get(b"Resources").ok();
                let own = own.and_then(|r| resolve(self.doc, r).as_dict().ok());
                // One without resources takes them from what draws it, each time.
                if known && own.is_some() {
                    return;
                }
                if let Ok(bytes) = filters::stream_bytes(self.doc, s) {
                    self.content(&bytes, own.or(res), depth + 1);
                }
                return;
            }
        }
        if known {
            return;
        }
        // Glyphs of a Type 3 font without resources draw with those of the page (§9.6.5).
        if let Object::Dictionary(d) = o {
            let glyphs = d.get(b"CharProcs").ok().filter(|_| !d.has(b"Resources"));
            let glyphs = glyphs.and_then(|g| resolve(self.doc, g).as_dict().ok());
            for (_, g) in glyphs.into_iter().flatten() {
                if let Object::Stream(s) = resolve(self.doc, g) {
                    if let Ok(bytes) = filters::stream_bytes(self.doc, s) {
                        self.content(&bytes, res, depth + 1);
                    }
                }
            }
        }
        let of_dict = |d: &'a Dictionary| d.iter().filter(|(k, _)| !AWAY.contains(&k.as_slice()));
        match o {
            Object::Array(a) => a.iter().for_each(|o| self.follow(o, res, depth + 1)),
            Object::Dictionary(d) => of_dict(d).for_each(|(_, o)| self.follow(o, res, depth + 1)),
            Object::Stream(s) => {
                of_dict(&s.dict).for_each(|(_, o)| self.follow(o, res, depth + 1));
            }
            _ => {}
        }
    }
}

impl PdfDocument {
    /// Redact the areas `marks` (page index, box in page points) for good, as one undo step:
    /// characters whose boxes touch an area leave their runs (the others keep their places);
    /// pictures, shapes, forms, comments, links and form fields touching one are removed; the
    /// areas are painted black. Nothing is changed when it fails.
    pub fn redact(&mut self, marks: &[(usize, [f32; 4])]) -> Result<Redacted, String> {
        if marks.is_empty() {
            return Ok(Redacted::default());
        }
        let nested = self.edit.group;
        let before = self.edit_count();
        if !nested {
            self.begin_group("redact");
        }
        self.for_good();
        let r = self.redact_marks(marks);
        if !nested {
            self.end_group();
            if r.is_err() && self.edit_count() != before {
                self.drop_last_step();
            }
        }
        if self.sealed() {
            return Err("the document is locked by a signature".into());
        }
        r
    }

    /// [`PdfDocument::redact`] on one page; how many objects were changed.
    pub fn apply_redactions(&mut self, index: usize, rects: &[[f32; 4]]) -> Result<usize, String> {
        let marks: Vec<_> = rects.iter().map(|r| (index, *r)).collect();
        self.redact(&marks).map(|r| r.changed)
    }

    fn redact_marks(&mut self, marks: &[(usize, [f32; 4])]) -> Result<Redacted, String> {
        let mut words = Words::default();
        let mut out = Redacted::default();
        let pages: BTreeSet<usize> = marks.iter().map(|m| m.0).collect();
        let mut loose = HashSet::new();
        for p in pages {
            let areas: Vec<[f32; 4]> = marks.iter().filter(|m| m.0 == p).map(|m| m.1).collect();
            out.changed += self.redact_page(p, &areas, &mut words, &mut loose)?;
        }
        self.empty_undrawn(loose);
        out.properties = self.redact_properties(&words)?;
        out.left = self.leftovers(&words);
        out.pages = self.pages_saying(&words);
        Ok(out)
    }

    fn redact_page(
        &mut self,
        index: usize,
        areas: &[[f32; 4]],
        words: &mut Words,
        loose: &mut HashSet<ObjectId>,
    ) -> Result<usize, String> {
        let hits = |b: [f32; 4]| areas.iter().any(|r| touches(b, *r));
        let (_, inv_base) = self.bases(index)?;
        let (sid, content) = self.page_stream(index)?;
        let objs = self.objects_all(index)?;
        for a in areas {
            words.add(&words_under(&objs, *a));
        }
        let mut edits = Vec::new();
        let mut spans = Vec::new();
        // What a clip or a layer hides is still in the file.
        for o in objs.iter().filter(|o| hits(o.whole)) {
            let rec = &o.rec;
            let with = match &rec.text {
                Some(ts) => self
                    .redacted_run(index, rec, ts, &hits)
                    .unwrap_or_else(|| super::deleted_run(rec).into_bytes()),
                None => Vec::new(),
            };
            spans.push(rec.span);
            edits.push((rec.span, with));
        }
        let mut changed = edits.len();
        let ids = self.silence_marks(index, &content, &spans, words, &mut edits);
        // All that could be drawn here and is not any more leaves the file.
        self.listed(index, loose);
        self.write_page(sid, content, edits, &black(areas, inv_base));
        let gone = self.redact_annots(index, &hits, words)?;
        changed += gone.len();
        self.silence_elements(index, &ids, &gone, words);
        let pid = self.pages.get(index).ok_or("no such page")?.id;
        self.touch(pid);
        if let Ok(d) = self.doc.get_dictionary_mut(pid) {
            for k in [&b"Thumb"[..], b"PieceInfo", b"LastModified", b"Metadata"] {
                d.remove(k);
            }
        }
        Ok(changed)
    }

    /// Alternative texts of the marked content around `spans`, or repeating the words, are
    /// removed. Returns the numbers (`/MCID`) of what is around the spans.
    fn silence_marks(
        &mut self,
        index: usize,
        content: &[u8],
        spans: &[(usize, usize)],
        words: &Words,
        edits: &mut Vec<((usize, usize), Vec<u8>)>,
    ) -> HashSet<i64> {
        let mut ids = HashSet::new();
        for m in marks(content) {
            let around = spans.iter().any(|s| s.0 < m.all.1 && s.1 > m.all.0);
            let named = m.prop.as_ref().and_then(|p| p.as_name().ok());
            let props = match (&m.prop, named) {
                (Some(Object::Dictionary(d)), _) => Some(d.clone()),
                (_, Some(n)) => self.property(index, n),
                _ => None,
            };
            let Some(mut d) = props else { continue };
            if around {
                if let Ok(n) = d.get(b"MCID").and_then(Object::as_i64) {
                    ids.insert(n);
                }
            }
            let says = |k: &[u8]| {
                let s = d.get(k).ok().map(|o| resolve(&self.doc, o));
                s.and_then(|o| o.as_str().ok())
                    .map(|s| words.in_text(&text_string(s)))
            };
            let told: Vec<bool> = TOLD.into_iter().filter_map(says).collect();
            if told.is_empty() || !(around || told.contains(&true)) {
                continue;
            }
            if let Some(n) = named {
                self.silence_property(index, n);
            } else if spans.iter().all(|s| m.op.1 <= s.0 || m.op.0 >= s.1) {
                silence(&mut d);
                let mut op = obj_bytes(&m.tag);
                op.push(b' ');
                op.extend(obj_bytes(&Object::Dictionary(d)));
                op.extend_from_slice(if m.op == m.all { b" DP" } else { b" BDC" });
                edits.push((m.op, op));
            }
        }
        ids
    }

    /// The property list `name` of page `index`.
    fn property(&self, index: usize, name: &[u8]) -> Option<Dictionary> {
        let page = self.doc.get_dictionary(self.pages.get(index)?.id).ok()?;
        let res = inherited(&self.doc, page, b"Resources")?.as_dict().ok()?;
        let all = resolve(&self.doc, res.get(b"Properties").ok()?);
        let one = resolve(&self.doc, all.as_dict().ok()?.get(name).ok()?);
        one.as_dict().ok().cloned()
    }

    /// Take the alternative texts out of property list `name` of page `index`, where it stands.
    fn silence_property(&mut self, index: usize, name: &[u8]) -> Option<()> {
        // The page or the parent that has the resources.
        let mut at = self.pages.get(index)?.id;
        for _ in 0..64 {
            let d = self.doc.get_dictionary(at).ok()?;
            if d.has(b"Resources") {
                break;
            }
            at = d.get(b"Parent").ok()?.as_reference().ok()?;
        }
        let mut path: Vec<&[u8]> = vec![b"Resources", b"Properties", name];
        // Down to the last indirect object on the way, then inside it.
        let mut from = 0;
        let mut cur = self.doc.get_dictionary(at).ok()?;
        for (k, key) in path.iter().enumerate() {
            let o = cur.get(key).ok()?;
            if let Ok(id) = o.as_reference() {
                at = id;
                from = k + 1;
            }
            cur = resolve(&self.doc, o).as_dict().ok()?;
        }
        path.drain(..from);
        self.touch(at);
        let mut d = self.doc.get_dictionary_mut(at).ok()?;
        for key in path {
            d = d.get_mut(key).ok()?.as_dict_mut().ok()?;
        }
        silence(d);
        Some(())
    }

    /// Pictures, forms and patterns page `index` can draw.
    pub(crate) fn listed(&self, index: usize, out: &mut HashSet<ObjectId>) {
        let doc = &self.doc;
        let page = self.pages.get(index).map(|p| p.id);
        let page = page.and_then(|id| doc.get_dictionary(id).ok());
        let res = page.and_then(|p| inherited(doc, p, b"Resources")?.as_dict().ok());
        let mut open: Vec<&Dictionary> = res.into_iter().collect();
        while let Some(res) = open.pop() {
            for k in [&b"XObject"[..], b"Pattern"] {
                let kind = res.get(k).ok().map(|o| resolve(doc, o));
                let Some(kind) = kind.and_then(|o| o.as_dict().ok()) else {
                    continue;
                };
                for (_, o) in kind {
                    let (Ok(id), Object::Stream(s)) = (o.as_reference(), resolve(doc, o)) else {
                        continue;
                    };
                    if out.insert(id) {
                        let own = s.dict.get(b"Resources").ok().map(|r| resolve(doc, r));
                        open.extend(own.and_then(|r| r.as_dict().ok()));
                    }
                }
            }
        }
    }

    /// Empty those of `ids` that nothing draws: a resource dictionary shared with other pages
    /// may still name them.
    pub(crate) fn empty_undrawn(&mut self, ids: HashSet<ObjectId>) {
        for id in self.undrawn(ids) {
            self.empty(id);
        }
    }

    /// Those of `ids` that nothing draws.
    pub(crate) fn undrawn(&self, mut ids: HashSet<ObjectId>) -> HashSet<ObjectId> {
        if ids.is_empty() {
            return ids;
        }
        let doc = &self.doc;
        let mut drawn = Drawn {
            doc,
            ids: HashSet::new(),
        };
        for (i, p) in self.pages.iter().enumerate() {
            let Ok(page) = doc.get_dictionary(p.id) else {
                continue;
            };
            // Only pages that can draw one of them are read.
            let mut can = HashSet::new();
            self.listed(i, &mut can);
            if !can.is_disjoint(&ids) {
                let res = inherited(doc, page, b"Resources").and_then(|r| r.as_dict().ok());
                drawn.content(&page_content(doc, page), res, 0);
            }
            if let Ok(a) = page.get(b"Annots") {
                drawn.follow(a, None, 0);
            }
        }
        if let Ok(c) = doc.catalog() {
            for k in [&b"Names"[..], b"AcroForm"] {
                if let Ok(o) = c.get(k) {
                    drawn.follow(o, None, 0);
                }
            }
        }
        ids.retain(|id| !drawn.ids.contains(id));
        ids
    }

    /// Nothing is left of object `id`, whoever refers to it.
    fn empty(&mut self, id: ObjectId) {
        self.touch(id);
        self.doc.objects.insert(id, Object::Null);
    }

    /// Comments, links and fields of page `index` over the areas, with the answers to them.
    fn redact_annots(
        &mut self,
        index: usize,
        hits: &dyn Fn([f32; 4]) -> bool,
        words: &mut Words,
    ) -> Result<HashSet<ObjectId>, String> {
        let info = self.pages.get(index).ok_or("no such page")?.clone();
        let base = page_matrix(info.crop, info.rotate);
        let doc = &self.doc;
        let page = doc.get_dictionary(info.id).map_err(|e| e.to_string())?;
        let all: Vec<Object> = page
            .get(b"Annots")
            .ok()
            .and_then(|a| resolve(doc, a).as_array().ok())
            .cloned()
            .unwrap_or_default();
        let mut gone: HashSet<ObjectId> = HashSet::new();
        let mut kept = all.clone();
        loop {
            let n = kept.len();
            kept.retain(|o| {
                let Ok(d) = resolve(doc, o).as_dict() else {
                    return true;
                };
                let over =
                    crate::annot_rect(doc, d).is_some_and(|r| hits(crate::device_rect(base, r)));
                // Answers and note windows of one that goes.
                let of = [&b"IRT"[..], b"Parent"].into_iter().any(|k| {
                    let to = d.get(k).and_then(Object::as_reference);
                    to.is_ok_and(|id| gone.contains(&id))
                });
                if !(over || of) {
                    return true;
                }
                if let Ok(id) = o.as_reference() {
                    gone.insert(id);
                }
                false
            });
            if kept.len() == n {
                break;
            }
        }
        if kept.len() == all.len() {
            return Ok(gone);
        }
        let fields: Vec<_> = self
            .form_fields()
            .into_iter()
            .filter(|f| gone.contains(&f.widget))
            .collect();
        if !fields.is_empty() {
            for f in &fields {
                use crate::FieldKind::{Button, CheckBox, Radio};
                if !matches!(f.kind, CheckBox | Radio | Button) {
                    words.add(&f.value);
                }
            }
            self.delete_fields(&fields)?;
            let stay: HashSet<ObjectId> = self.form_fields().iter().map(|f| f.field).collect();
            for f in &fields {
                if !stay.contains(&f.field) {
                    self.empty(f.field);
                }
            }
            // The other form of the same data.
            self.drop_xfa();
        }
        self.touch(info.id);
        if let Ok(d) = self.doc.get_dictionary_mut(info.id) {
            d.set("Annots", kept);
        }
        for id in &gone {
            self.empty(*id);
        }
        Ok(gone)
    }

    fn drop_xfa(&mut self) {
        let Ok(root) = self.catalog_root() else {
            return;
        };
        let form = self.doc.get_dictionary(root).ok();
        let form = form.and_then(|c| c.get(b"AcroForm").ok()?.as_reference().ok());
        self.touch(form.unwrap_or(root));
        let d = match form {
            Some(id) => self.doc.get_dictionary_mut(id).ok(),
            None => self
                .doc
                .get_dictionary_mut(root)
                .ok()
                .and_then(|c| c.get_mut(b"AcroForm").ok()?.as_dict_mut().ok()),
        };
        if let Some(d) = d {
            d.remove(b"XFA");
        }
    }

    /// Alternative texts of the structure elements that hold content `ids` of page `index` or
    /// objects `gone`, and of the elements around them (§14.7.2).
    fn silence_elements(
        &mut self,
        index: usize,
        ids: &HashSet<i64>,
        gone: &HashSet<ObjectId>,
        words: &Words,
    ) {
        let Some(page) = self.pages.get(index).map(|p| p.id) else {
            return;
        };
        let doc = &self.doc;
        let root = doc.catalog().ok();
        let Some(root) = root.and_then(|c| c.get(b"StructTreeRoot").ok()) else {
            return;
        };
        // Elements with the one around each, in the order they are found.
        let mut open: Vec<(ObjectId, Option<usize>, Option<ObjectId>)> = Vec::new();
        if let Ok(id) = root.as_reference() {
            open.push((id, None, None));
        } else if let Ok(k) = root.as_dict().and_then(|d| d.get(b"K")) {
            let first = std::slice::from_ref(k);
            let all = resolve(doc, k).as_array().map_or(first, Vec::as_slice);
            let all = all.iter().filter_map(|o| o.as_reference().ok());
            open.extend(all.map(|id| (id, None, None)));
        }
        let mut found: Vec<(ObjectId, Option<usize>, bool)> = Vec::new();
        let mut seen = HashSet::new();
        while let Some((id, up, pg)) = open.pop() {
            if !seen.insert(id) {
                continue;
            }
            let Ok(d) = doc.get_dictionary(id) else {
                continue;
            };
            let me = found.len();
            let mut holds = false;
            // Kids, and those of elements written inside this one.
            let mut kids: Vec<(&Object, Option<ObjectId>)> = Vec::new();
            let page_of = |d: &Dictionary| d.get(b"Pg").and_then(Object::as_reference).ok();
            let own = page_of(d).or(pg);
            if let Ok(k) = d.get(b"K") {
                kids.push((k, own));
            }
            while let Some((k, pg)) = kids.pop() {
                match k {
                    Object::Array(a) => kids.extend(a.iter().map(|k| (k, pg))),
                    Object::Integer(n) => holds |= pg == Some(page) && ids.contains(n),
                    Object::Reference(r) => match doc.get_object(*r) {
                        Ok(Object::Array(a)) => kids.extend(a.iter().map(|k| (k, pg))),
                        Ok(Object::Dictionary(_)) => open.push((*r, Some(me), pg)),
                        _ => {}
                    },
                    Object::Dictionary(k) => {
                        let pg = page_of(k).or(pg);
                        let to = |key: &[u8]| k.get(key).and_then(Object::as_reference).ok();
                        holds |= to(b"Obj").is_some_and(|o| gone.contains(&o));
                        if let Ok(n) = k.get(b"MCID").and_then(Object::as_i64) {
                            // Content of a form of its own counts by its number too.
                            holds |= pg == Some(page) && (to(b"Stm").is_some() || ids.contains(&n));
                        }
                        if let Ok(k) = k.get(b"K") {
                            kids.push((k, pg));
                        }
                    }
                    _ => {}
                }
            }
            // An indirect marked-content or object reference stands for its element.
            holds |= d
                .get(b"MCID")
                .and_then(Object::as_i64)
                .is_ok_and(|n| own == Some(page) && (d.has(b"Stm") || ids.contains(&n)))
                || d.get(b"Obj")
                    .and_then(Object::as_reference)
                    .is_ok_and(|o| gone.contains(&o));
            found.push((id, up, holds));
        }
        let mut quiet = vec![false; found.len()];
        for k in 0..found.len() {
            let mut at = found[k].2.then_some(k);
            while let Some(i) = at.filter(|i| !quiet[*i]) {
                quiet[i] = true;
                at = found[i].1;
            }
        }
        for (k, (id, _, _)) in found.iter().enumerate() {
            let Ok(d) = self.doc.get_dictionary(*id) else {
                continue;
            };
            let says = |key: &[u8]| {
                let s = d.get(key).ok().map(|o| resolve(&self.doc, o));
                s.and_then(|o| o.as_str().ok())
                    .is_some_and(|s| words.in_text(&text_string(s)))
            };
            let title = says(b"T");
            if !(quiet[k] || title || TOLD.into_iter().any(says)) {
                continue;
            }
            self.touch(*id);
            if let Ok(d) = self.doc.get_dictionary_mut(*id) {
                silence(d);
                if title {
                    d.remove(b"T");
                }
            }
        }
    }

    /// Entries of the document properties and the metadata that repeat the words, and the
    /// private data of applications (a search index of the pages among it). Whether a property
    /// was removed.
    fn redact_properties(&mut self, words: &Words) -> Result<bool, String> {
        let root = self.catalog_root()?;
        let mut found = false;
        let info = self.doc.trailer.get(b"Info").and_then(Object::as_reference);
        if let Ok(id) = info {
            let keys: Vec<Vec<u8>> = self
                .doc
                .get_dictionary(id)
                .map(|d| {
                    let says = |o: &Object| {
                        let o = resolve(&self.doc, o);
                        o.as_str().is_ok_and(|s| words.in_text(&text_string(s)))
                    };
                    d.iter()
                        .filter(|(_, o)| says(o))
                        .map(|(k, _)| k.clone())
                        .collect()
                })
                .unwrap_or_default();
            if !keys.is_empty() {
                found = true;
                self.touch(id);
                if let Ok(d) = self.doc.get_dictionary_mut(id) {
                    for k in keys {
                        d.remove(&k);
                    }
                }
            }
        }
        let meta = self.doc.get_dictionary(root).ok();
        let meta = meta.and_then(|c| c.get(b"Metadata").ok()?.as_reference().ok());
        let says = meta.is_some_and(|id| {
            let Ok(Object::Stream(s)) = self.doc.get_object(id) else {
                return false;
            };
            // One that cannot be read may say anything.
            filters::stream_bytes(&self.doc, s).map_or(true, |b| words.in_text(&plain(&b)))
        });
        self.touch(root);
        if let Ok(c) = self.doc.get_dictionary_mut(root) {
            c.remove(b"PieceInfo");
            if says {
                c.remove(b"Metadata");
            }
        }
        if let Some(id) = meta.filter(|_| says) {
            found = true;
            self.empty(id);
        }
        Ok(found)
    }

    /// Pages whose text, that of hidden layers too, repeats the words outside the areas. A page
    /// that cannot be read may say anything.
    fn pages_saying(&mut self, words: &Words) -> Vec<usize> {
        const ALL: [f32; 4] = [f32::MIN, f32::MIN, f32::MAX, f32::MAX];
        if words.0.is_empty() {
            return Vec::new();
        }
        let texts: Vec<Option<String>> = (0..self.pages.len())
            .map(|p| self.objects_all(p).ok().map(|o| words_under(&o, ALL)))
            .collect();
        // What is written in small letters somewhere is no name; an address is no such place.
        let common: HashSet<String> = texts
            .iter()
            .flatten()
            .flat_map(|t| t.split_whitespace())
            .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
            .filter(|w| !w.is_empty() && w.chars().all(char::is_lowercase))
            .map(str::to_owned)
            .collect();
        let says = |t: &Option<String>| t.as_ref().is_none_or(|t| words.in_text_but(t, &common));
        (0..texts.len()).filter(|&p| says(&texts[p])).collect()
    }

    /// Places outside the pages that repeat the words.
    fn leftovers(&self, words: &Words) -> Vec<Leftover> {
        const SKIP: [&[u8]; 10] = [
            b"Resources",
            b"AP",
            b"StructTreeRoot",
            b"Parent",
            b"P",
            b"Prev",
            b"Pg",
            b"DR",
            b"DA",
            b"Metadata",
        ];
        let doc = &self.doc;
        let mut out = BTreeSet::new();
        let mut seen = HashSet::new();
        let mut open: Vec<(&Object, &[u8], Leftover)> = Vec::new();
        if let Ok(o) = doc.trailer_ref().get(b"Root") {
            open.push((o, b"", Leftover::Other));
        }
        while let Some((o, key, place)) = open.pop() {
            if o.as_reference().is_ok_and(|id| !seen.insert(id)) {
                continue;
            }
            match resolve(doc, o) {
                Object::String(s, _) => {
                    if words.in_text(&text_string(s)) {
                        out.insert(place);
                    }
                }
                Object::Array(a) => open.extend(a.iter().map(|o| (o, key, place))),
                Object::Stream(s) if matches!(key, b"JS" | b"XFA") => {
                    let says =
                        filters::stream_bytes(doc, s).map_or(true, |b| words.in_text(&plain(&b)));
                    if says {
                        out.insert(place);
                    }
                }
                Object::Dictionary(d) => {
                    if d.has(b"EF") {
                        out.insert(Leftover::Attachments);
                    }
                    let widget =
                        d.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Widget");
                    let place = if widget { Leftover::Fields } else { place };
                    for (k, o) in d {
                        let place = match k.as_slice() {
                            b"Outlines" => Leftover::Bookmarks,
                            b"AcroForm" => Leftover::Fields,
                            b"Annots" => Leftover::Comments,
                            _ => place,
                        };
                        if !SKIP.contains(&k.as_slice()) {
                            open.push((o, k, place));
                        }
                    }
                }
                _ => {}
            }
        }
        out.into_iter().collect()
    }

    /// Page objects of all layers, with what the clip hides and pictures that cannot be shown.
    fn objects_all(&mut self, index: usize) -> Result<Vec<PageObject>, String> {
        let hidden = std::mem::take(&mut self.hidden);
        self.edit.every_object = true;
        let r = self.page_objects(index);
        self.edit.every_object = false;
        self.hidden = hidden;
        r
    }
}

/// Box of an object that drew nothing this program can show, and that another one may show: the
/// unit square of a picture, the frame of a form, the start of a text.
pub(super) fn unseen(doc: &Document, res: Option<&Dictionary>, rec: &Recorded) -> Option<[f32; 4]> {
    let corners = |m: M, b: [f32; 4]| {
        let c = [(0, 1), (2, 1), (0, 3), (2, 3)].map(|(x, y)| apply(m, b[x], b[y]));
        c.into_iter()
            .fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |r, (x, y)| {
                [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)]
            })
    };
    if let Some(ts) = &rec.text {
        return Some(corners(text_place(rec, ts), [0.0, 0.0, 0.01, 1.0]));
    }
    let named = rec.args.first().and_then(|a| a.as_name().ok());
    let form = named.filter(|_| rec.op == b"Do").and_then(|n| {
        let all = resolve(doc, res?.get(b"XObject").ok()?).as_dict().ok()?;
        let s = resolve(doc, all.get(n).ok()?).as_stream().ok()?;
        let numbers = |k: &[u8]| -> Option<Vec<f32>> {
            let a = resolve(doc, s.dict.get(k).ok()?).as_array().ok()?;
            Some(
                a.iter()
                    .filter_map(|o| resolve(doc, o).as_float().ok())
                    .collect(),
            )
        };
        let b = <[f32; 4]>::try_from(numbers(b"BBox")?).ok()?;
        let m = numbers(b"Matrix").and_then(|m| M::try_from(m).ok());
        Some(corners(m.map_or(rec.ctm, |m| mul(m, rec.ctm)), b))
    });
    match rec.kind {
        ObjectKind::Image | ObjectKind::Form => {
            form.or_else(|| Some(corners(rec.ctm, [0.0, 0.0, 1.0, 1.0])))
        }
        _ => None,
    }
}

/// From the text's em square to the page.
fn text_place(rec: &Recorded, ts: &TextState) -> M {
    mul(
        [ts.size, 0.0, 0.0, ts.size, 0.0, ts.rise],
        mul(ts.tm, rec.ctm),
    )
}

/// The areas painted black, in user space.
fn black(areas: &[[f32; 4]], inv_base: M) -> Vec<u8> {
    let num = super::num;
    let mut tail = String::from("\nq 0 g\n");
    for r in areas {
        let (a, b) = (apply(inv_base, r[0], r[1]), apply(inv_base, r[2], r[3]));
        let (x0, y0) = (a.0.min(b.0), a.1.min(b.1));
        let (w, h) = (a.0.max(b.0) - x0, a.1.max(b.1) - y0);
        tail.push_str(&format!(
            "{} {} {} {} re f\n",
            num(x0),
            num(y0),
            num(w),
            num(h)
        ));
    }
    tail.push_str("Q\n");
    tail.into_bytes()
}

/// The text of XML or a script: without the tags.
fn plain(b: &[u8]) -> String {
    let s = match std::str::from_utf8(b) {
        Ok(s) if !b.contains(&0) => s.to_owned(),
        _ => text_string(b),
    };
    let mut out = String::with_capacity(s.len());
    let mut tag = false;
    for c in s.chars() {
        match c {
            '<' => tag = true,
            '>' => {
                tag = false;
                out.push(' ');
            }
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
#[path = "redact34_tests.rs"]
mod tests;
