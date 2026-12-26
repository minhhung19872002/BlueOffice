//! The structure tree of a tagged PDF (ISO 32000-1 §14.7, §14.8) for BlueEditor's Accessibility
//! tab: its elements in logical order with their role-mapped types, alternate text and the
//! marked content they own, and changes to the alternate text (§14.9.3 `/Alt`).
use crate::annot::text_obj;
use crate::{resolve, text_string, PdfDocument, RenderOptions};
use lopdf::{Dictionary, Object, ObjectId};
use std::collections::{HashMap, HashSet};

/// Most elements read from one tree, and its deepest level.
const LIMIT: usize = 50_000;
const DEEPEST: usize = 128;

/// A run of a page's characters inside one marked-content sequence with an `/MCID`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TagSpan {
    /// First character of the page.
    pub start: usize,
    /// One past the last.
    pub end: usize,
    /// The marked-content identifier.
    pub mcid: i64,
}

/// One structure element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagNode {
    /// Its object, when it has one of its own.
    pub(crate) id: Option<ObjectId>,
    /// Standard structure type after the role map (`P`, `H1`, `Figure`, …).
    pub kind: String,
    /// Depth in the tree (0: children of the root).
    pub depth: usize,
    /// Index of its parent in the list.
    pub parent: Option<usize>,
    /// Alternate description (`/Alt`).
    pub alt: Option<String>,
    /// Marked content it owns directly: page and identifier.
    pub content: Vec<(usize, i64)>,
    /// It also owns an object (`/OBJR`: a link, field or picture).
    pub object: bool,
    /// Annotations among those objects.
    pub(crate) annots: Vec<ObjectId>,
}

struct Walk<'a> {
    pdf: &'a PdfDocument,
    roles: HashMap<Vec<u8>, Vec<u8>>,
    pages: HashMap<ObjectId, usize>,
    seen: HashSet<ObjectId>,
    out: Vec<TagNode>,
}

impl Walk<'_> {
    /// Standard type of `name` through the role map (§14.8.4; loops end after 16 steps).
    fn role(&self, name: &[u8]) -> String {
        let mut n = name;
        for _ in 0..16 {
            match self.roles.get(n) {
                Some(next) if next.as_slice() != n => n = next,
                _ => break,
            }
        }
        String::from_utf8_lossy(n).into_owned()
    }

    fn page_of(&self, d: &Dictionary, inherited: Option<usize>) -> Option<usize> {
        d.get(b"Pg")
            .and_then(Object::as_reference)
            .ok()
            .and_then(|r| self.pages.get(&r).copied())
            .or(inherited)
    }

    /// A child of the element `owner` (§14.7.4.2 Table 323 `/K`).
    fn kid(&mut self, o: &Object, page: Option<usize>, depth: usize, owner: Option<usize>) {
        if self.out.len() >= LIMIT || depth > DEEPEST {
            return;
        }
        let id = o.as_reference().ok();
        let doc = &self.pdf.doc;
        match resolve(doc, o) {
            Object::Integer(n) => {
                if let (Some(k), Some(p)) = (owner, page) {
                    self.out[k].content.push((p, *n));
                }
            }
            Object::Array(a) => {
                // An array that holds itself would never end.
                if id.is_some_and(|i| !self.seen.insert(i)) {
                    return;
                }
                for k in a {
                    self.kid(k, page, depth, owner);
                }
            }
            Object::Dictionary(d) => {
                let page = self.page_of(d, page);
                match d.get(b"Type").and_then(Object::as_name).unwrap_or(b"") {
                    // Content of a form drawn on the page is numbered on its own.
                    b"MCR" if d.has(b"Stm") => {
                        if let Some(k) = owner {
                            self.out[k].object = true;
                        }
                    }
                    b"MCR" => {
                        let mcid = d.get(b"MCID").and_then(Object::as_i64).ok();
                        if let (Some(k), Some(p), Some(n)) = (owner, page, mcid) {
                            self.out[k].content.push((p, n));
                        }
                    }
                    b"OBJR" => {
                        if let Some(k) = owner {
                            self.out[k].object = true;
                            if let Ok(r) = d.get(b"Obj").and_then(Object::as_reference) {
                                self.out[k].annots.push(r);
                            }
                        }
                    }
                    _ => {
                        if id.is_some_and(|i| !self.seen.insert(i)) {
                            return;
                        }
                        let text = |k: &[u8]| match d.get(k).ok().map(|o| resolve(doc, o)) {
                            Some(Object::String(s, _)) => Some(text_string(s)),
                            _ => None,
                        };
                        let kind = d.get(b"S").and_then(Object::as_name).unwrap_or(b"");
                        let node = TagNode {
                            id,
                            kind: self.role(kind),
                            depth,
                            parent: owner,
                            alt: text(b"Alt"),
                            content: Vec::new(),
                            object: false,
                            annots: Vec::new(),
                        };
                        self.out.push(node);
                        let me = self.out.len() - 1;
                        if let Ok(k) = d.get(b"K") {
                            self.kid(k, page, depth + 1, Some(me));
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

impl PdfDocument {
    fn struct_root(&self) -> Option<&Dictionary> {
        let o = self.doc.catalog().ok()?.get(b"StructTreeRoot").ok()?;
        resolve(&self.doc, o).as_dict().ok()
    }

    /// The structure elements in logical (reading) order; empty when the file has no tags.
    #[must_use]
    pub fn structure(&self) -> Vec<TagNode> {
        let Some(root) = self.struct_root() else {
            return Vec::new();
        };
        let roles = root
            .get(b"RoleMap")
            .ok()
            .and_then(|o| resolve(&self.doc, o).as_dict().ok())
            .map(|d| {
                d.iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_name().ok()?.to_vec())))
                    .collect()
            })
            .unwrap_or_default();
        let mut w = Walk {
            pdf: self,
            roles,
            pages: self.pages.iter().zip(0..).map(|(p, i)| (p.id, i)).collect(),
            seen: HashSet::new(),
            out: Vec::new(),
        };
        if let Ok(k) = root.get(b"K") {
            w.kid(k, None, 0, None);
        }
        w.out
    }

    /// The text of marked content on `page` by identifier, and how many of the page's visible
    /// characters belong to no identified sequence.
    ///
    /// # Errors
    /// When the page cannot be read.
    pub fn tagged_text(&mut self, page: usize) -> Result<(HashMap<i64, String>, usize), String> {
        let p = self.render(page, RenderOptions::default())?;
        let mut out: HashMap<i64, String> = HashMap::new();
        let mut owned = vec![false; p.chars.len()];
        for t in &p.tags {
            let end = t.end.min(p.chars.len());
            let text = out.entry(t.mcid).or_default();
            let span = t.start.min(end)..end;
            for c in &p.chars[span.clone()] {
                text.push_str(&c.text);
            }
            owned[span].fill(true);
        }
        let loose = p.chars.iter().zip(&owned);
        let loose = loose.filter(|(c, o)| !**o && !c.text.trim().is_empty());
        Ok((out, loose.count()))
    }

    /// Set the alternate text of elements (empty: take it away); one undo step.
    ///
    /// # Errors
    /// When an element has no object of its own; nothing is changed then.
    pub fn set_alt_texts(&mut self, list: &[(TagNode, String)]) -> Result<(), String> {
        let mut ids = Vec::new();
        for (n, _) in list {
            let id = n.id.ok_or("the tag has no object of its own")?;
            self.doc.get_dictionary(id).map_err(|e| e.to_string())?;
            ids.push(id);
        }
        self.begin("alternate text");
        for (id, (_, alt)) in ids.into_iter().zip(list) {
            self.touch(id);
            if let Ok(d) = self.doc.get_dictionary_mut(id) {
                if alt.trim().is_empty() {
                    d.remove(b"Alt");
                } else {
                    d.set("Alt", text_obj(alt.trim()));
                }
            }
        }
        self.commit();
        Ok(())
    }

    /// Describe figures and turn those of `decorative` into page decoration, which assistive
    /// tools leave out (§14.8.2.2); one undo step.
    ///
    /// # Errors
    /// When an element cannot be changed; nothing is changed then.
    pub fn describe_figures(
        &mut self,
        list: &[(TagNode, String)],
        decorative: &[TagNode],
    ) -> Result<(), String> {
        self.begin_group("alternate text");
        let r = self.set_alt_texts(list).and_then(|()| {
            // Each change gives the elements new places: every figure is looked up again.
            decorative.iter().try_for_each(|n| {
                let nodes = self.structure();
                let missing = "the figure is not on a page";
                let k = nodes.iter().position(|x| x.id.is_some() && x.id == n.id);
                let k = k.ok_or(missing)?;
                let page = tag_page(&nodes, k).ok_or(missing)?;
                let mut p = self.page_tags(page)?.ok_or(missing)?;
                let i = p.item_of(k).ok_or(missing)?;
                p.set_kind(i, "Artifact");
                self.apply_page_tags(&[p], false)
            })
        });
        self.end_group();
        if r.is_err() {
            self.undo();
        }
        r
    }
}

/// First page element `i` or one of its descendants shows something on.
#[must_use]
pub fn tag_page(nodes: &[TagNode], i: usize) -> Option<usize> {
    let depth = nodes.get(i)?.depth;
    let below = nodes[i + 1..].iter().take_while(|n| n.depth > depth);
    std::iter::once(&nodes[i])
        .chain(below)
        .find_map(|n| n.content.first().map(|c| c.0))
}
