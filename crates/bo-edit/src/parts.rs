//! Parts of the drawings in copied content (ECMA-376 Part 2, §9 parts and relationships):
//! pictures, embedded objects, ink, shape groups, charts with their workbook, style and colours,
//! and the five parts of a diagram.
//!
//! [`Mover`] gives the drawings of some blocks part names of their own and collects the parts
//! under these names. A copy uses it to pack the parts of the document into the clipboard, a
//! paste to bring them into the document pasted into. A part belongs to one chart or diagram
//! only (Part 1, §14.2.1, §14.2.4), so these are copied each time; equal pictures are shared.

use crate::blocks::for_each_paragraph_mut;
use bo_drawingml::dom;
use bo_model::chart_part::{self, WORKBOOK_REL_ID};
use bo_model::diagram::{self, DiagramPart};
use bo_model::slide::XmlElement;
use bo_model::{Block, Document, Image, RunContent, SourcePackage};
use bo_opc::{rels_part_name, resolve_target, Limits, Package, Relationship, TargetMode};
use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) type Bytes = Arc<Vec<u8>>;

/// Deepest chain of parts using parts (a chart, its drawing, a picture on it).
const MAX_DEPTH: usize = 4;
/// Most parts a paste brings.
const MAX_PARTS: usize = 20_000;
/// Pictures a document may hold.
const PICTURES: [&str; 14] = [
    "png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "emf", "wmf", "svg", "webp", "wdp", "jxr",
    "hdp",
];

/// Keep the images `f` returns `true` for, in tables and text boxes too.
pub(crate) fn retain_images(blocks: &mut [Block], f: &mut dyn FnMut(&mut Image) -> bool) {
    for_each_paragraph_mut(blocks, &mut |p| {
        let mut gone = false;
        for r in &mut p.runs {
            r.content.retain_mut(|c| {
                let RunContent::Image(img) = c else {
                    return true;
                };
                let keep = f(img);
                gone |= !keep;
                keep
            });
        }
        if gone {
            p.runs.retain(|r| !r.content.is_empty());
        }
    });
}

/// Extension of a part name in lower case.
fn ext(name: &str) -> String {
    name.rsplit('/')
        .next()
        .and_then(|f| f.rsplit_once('.'))
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Last segment of a relationship type.
fn kind(rel_type: &str) -> &str {
    rel_type.rsplit('/').next().unwrap_or(rel_type)
}

/// Relative target of part `to` from part `from` (Part 2, §9.3.4.4).
fn relative(from: &str, to: &str) -> String {
    let from: Vec<&str> = from.trim_start_matches('/').split('/').collect();
    let dir = from.split_last().map_or(&[][..], |(_, d)| d);
    let target: Vec<&str> = to.trim_start_matches('/').split('/').collect();
    let common = (dir.iter().zip(&target))
        .take_while(|(a, b)| a == b)
        .count();
    let mut out: Vec<&str> = vec![".."; dir.len() - common];
    out.extend(&target[common..]);
    out.join("/")
}

/// Every relationship an XML part names (`r:id`, `r:embed`, …) is one of `rels`.
fn refs_known(el: &XmlElement, rels: &[Relationship]) -> bool {
    el.attrs
        .iter()
        .filter(|(k, v)| k.starts_with("r:") && !v.is_empty())
        .all(|(_, v)| rels.iter().any(|r| r.id == *v))
        && el.elements().all(|c| refs_known(c, rels))
}

/// Swap two relationship ids in the text of a part.
fn swap_ids(xml: &[u8], a: &str, b: &str) -> Vec<u8> {
    let (a, b) = (format!("=\"{a}\""), format!("=\"{b}\""));
    let text = String::from_utf8_lossy(xml);
    let parts: Vec<String> = text.split(&a).map(|s| s.replace(&b, &a)).collect();
    parts.join(&b).into_bytes()
}

/// The parts of a document: its media, and what only its file holds.
pub(crate) struct Source<'a> {
    doc: &'a Document,
    file: Option<&'a SourcePackage>,
    pkg: OnceCell<Option<Package>>,
}

impl<'a> Source<'a> {
    pub(crate) fn new(doc: &'a Document, file: Option<&'a SourcePackage>) -> Self {
        Source {
            doc,
            file,
            pkg: OnceCell::new(),
        }
    }

    pub(crate) fn pkg(&self) -> Option<&Package> {
        self.pkg
            .get_or_init(|| Package::read(&self.file?.bytes, &Limits::default()).ok())
            .as_ref()
    }

    pub(crate) fn bytes(&self, name: &str) -> Option<Bytes> {
        match self.doc.media.get(name) {
            Some(b) => Some(b.clone()),
            None => Some(Arc::new(self.pkg()?.part(name)?.data.clone())),
        }
    }

    /// The theme part (Part 1, §14.2.7): the one made here, else that of the file.
    pub(crate) fn theme(&self) -> Option<Vec<u8>> {
        if let Some(x) = &self.doc.design.theme_xml {
            return Some(x.as_bytes().to_vec());
        }
        let main = &self.file?.main_part;
        let rels = self.pkg()?.relationships(main).ok()?;
        let r = rels.iter().find(|r| kind(&r.rel_type) == "theme")?;
        let name = resolve_target(main, &r.target);
        Some(self.pkg()?.part(&name)?.data.clone())
    }

    /// The relationships of part `name`.
    pub(crate) fn rels(&self, name: &str) -> Vec<Relationship> {
        let rels = rels_part_name(name);
        if let Some(b) = self.doc.media.get(&rels) {
            return bo_opc::parse_relationships(b, &rels).unwrap_or_default();
        }
        let book = chart_part::workbook_of(name);
        if chart_part::is_chart_name(name) && self.doc.media.contains_key(&book) {
            return vec![Relationship {
                id: WORKBOOK_REL_ID.into(),
                rel_type: bo_model::ole::REL_PACKAGE.into(),
                target: book,
                mode: TargetMode::Internal,
            }];
        }
        // Those of the file belong to the part as it is there.
        let Some(pkg) = self.pkg() else {
            return Vec::new();
        };
        let same = (pkg.part(name))
            .is_some_and(|p| self.doc.media.get(name).is_none_or(|b| **b == p.data));
        if same {
            pkg.relationships(name).unwrap_or_default()
        } else {
            Vec::new()
        }
    }

    /// The five parts of diagram `img` in the order of [`DiagramPart::ALL`]; without a drawing
    /// part (the media of `img` is the data model then) the last name is empty.
    pub(crate) fn diagram(&self, img: &Image) -> Option<[String; 5]> {
        let mut own = DiagramPart::ALL.map(|k| diagram::sibling(&img.media, k).unwrap_or_default());
        let Some(src) = &img.src else {
            if own[0] == img.media && !self.doc.media.contains_key(&own[4]) {
                own[4].clear();
                let all = own[..4].iter().all(|n| self.doc.media.contains_key(n));
                return all.then_some(own);
            }
            return (own.iter().all(|n| self.doc.media.contains_key(n))).then_some(own);
        };
        // §21.4.2.6 relIds: relationships of the part the frame is in, the main text or a story.
        let at = src.xml.find(":relIds")?;
        let tag = &src.xml[at..at + src.xml[at..].find('>')?];
        let id = |name: &str| {
            let key = format!(":{name}=\"");
            let s = tag.find(&key)? + key.len();
            Some(&tag[s..s + tag[s..].find('"')?])
        };
        let ids = [id("dm")?, id("lo")?, id("qs")?, id("cs")?];
        let pkg = self.pkg()?;
        let owners = pkg.parts().iter().map(|p| p.name.as_str()).filter(|n| {
            n.ends_with(".xml") && n.rsplit_once('/').is_some_and(|(_, f)| !f.starts_with('_'))
        });
        let main = self.file.map(|f| f.main_part.as_str());
        for owner in main.into_iter().chain(owners) {
            let Ok(rels) = pkg.relationships(owner) else {
                continue;
            };
            let part = |id: &str| {
                let r = rels.iter().find(|r| r.id == id)?;
                Some(resolve_target(owner, &r.target))
            };
            let drawing = img.media.clone();
            let data = part(ids[0]);
            // The drawing part is a relationship of the same part ([MS-ODRAWXML] 2.6.1).
            let here = rels
                .iter()
                .any(|r| resolve_target(owner, &r.target) == drawing);
            if let (true, Some(dm), Some(lo), Some(qs), Some(cs)) =
                (here, data, part(ids[1]), part(ids[2]), part(ids[3]))
            {
                if [&dm, &lo, &qs, &cs].iter().all(|n| pkg.part(n).is_some()) {
                    let drawing = if dm == drawing {
                        String::new()
                    } else {
                        drawing
                    };
                    return Some([dm, lo, qs, cs, drawing]);
                }
            }
        }
        None
    }
}

/// Moves the drawings of blocks onto parts of their own.
pub(crate) struct Mover<'a> {
    /// Where the parts are read.
    pub bytes: &'a dyn Fn(&str) -> Option<Bytes>,
    /// Relationships of a part read there.
    pub rels: &'a dyn Fn(&str) -> Vec<Relationship>,
    /// The parts of a diagram read there.
    pub diagram: &'a dyn Fn(&Image) -> Option<[String; 5]>,
    /// The name is in use where the parts go.
    pub taken: &'a dyn Fn(&str) -> bool,
    /// An equal picture is there already: its name.
    pub same: &'a dyn Fn(&Bytes, &str) -> Option<String>,
    /// First number of new names.
    pub start: usize,
    /// Refuse parts that are not well formed or point to parts that are not there.
    pub strict: bool,
    /// The parts by their new names.
    pub out: BTreeMap<String, Bytes>,
    /// Files several drawings may share: old → new name.
    pub files: BTreeMap<String, String>,
    /// Where the search for a free number goes on, by the first name tried.
    pub next: BTreeMap<String, usize>,
}

impl Mover<'_> {
    /// First free number for the parts `names` makes.
    fn number(&mut self, names: &dyn Fn(usize) -> Vec<String>) -> usize {
        let key = names(0).concat();
        let mut n = self.next.get(&key).copied().unwrap_or(self.start);
        let used = |x: &String| self.out.contains_key(x) || (self.taken)(x);
        while names(n).iter().any(used) {
            n += 1;
        }
        self.next.insert(key, n);
        n
    }

    fn new_name(&mut self, make: &dyn Fn(usize) -> String) -> String {
        make(self.number(&|n| vec![make(n)]))
    }

    fn file(&mut self, old: &str, make: &dyn Fn(usize) -> String) -> Option<String> {
        if let Some(n) = self.files.get(old) {
            return Some(n.clone());
        }
        let bytes = (self.bytes)(old)?;
        let name = if let Some(n) = (self.same)(&bytes, &ext(old)) {
            n
        } else {
            let n = self.new_name(make);
            self.out.insert(n.clone(), bytes);
            n
        };
        self.files.insert(old.to_owned(), name.clone());
        Some(name)
    }

    fn picture(&mut self, old: &str) -> Option<String> {
        let e = ext(old);
        if self.strict && !PICTURES.contains(&e.as_str()) {
            return None;
        }
        self.file(old, &|n| format!("/word/media/image{n}.{e}"))
    }

    /// The pictures of list levels (§17.9.20 numPicBullet); a level whose picture is not there
    /// shows its text.
    pub fn bullets(&mut self, lists: &mut [bo_model::AbstractNum]) {
        for l in lists.iter_mut().flat_map(|a| &mut a.levels) {
            l.picture = l.picture.take().and_then(|mut p| {
                p.media = self.picture(&p.media)?;
                Some(p)
            });
        }
    }

    fn ink(&mut self, old: &str) -> Option<String> {
        let bytes = (self.bytes)(old)?;
        self.xml(&bytes, old, &[])?;
        let name = self.new_name(&|n| bo_model::ink::ink_name("/word", n));
        self.out.insert(name.clone(), bytes);
        Some(name)
    }

    /// An embedded object (Part 1, §15.2.11 package, §15.2.15 oleObject).
    fn object(&mut self, old: &str) -> Option<String> {
        let e = ext(old);
        if e.is_empty() || e.len() > 5 || !e.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        let bytes = (self.bytes)(old)?;
        let name = self.new_name(&|n| format!("/word/embeddings/object{n}.{e}"));
        self.out.insert(name.clone(), bytes);
        Some(name)
    }

    /// The part is well formed and what it names is among `rels`.
    fn xml(&self, bytes: &[u8], name: &str, rels: &[Relationship]) -> Option<()> {
        let ok = !self.strict || dom::parse(bytes, name).is_ok_and(|d| refs_known(&d, rels));
        ok.then_some(())
    }

    /// Store part `old` under `name` with the parts it uses.
    fn tree(&mut self, old: &str, name: &str, depth: usize) -> Option<()> {
        if self.strict && self.out.len() > MAX_PARTS {
            return None;
        }
        let mut bytes = (self.bytes)(old)?;
        let mut rels = Vec::new();
        let mut book = None;
        for mut r in (self.rels)(old) {
            if r.mode == TargetMode::External {
                rels.push(r);
                continue;
            }
            let child = resolve_target(old, &r.target);
            let new = match kind(&r.rel_type) {
                "image" | "hdphoto" => self.picture(&child),
                "package"
                    if matches!(ext(&child).as_str(), "xlsx" | "xlsm" | "xlsb")
                        && chart_part::is_chart_name(name) =>
                {
                    book = Some(r.id.clone());
                    let n = chart_part::workbook_of(name);
                    (self.bytes)(&child).map(|b| {
                        self.out.insert(n.clone(), b);
                        n
                    })
                }
                "package" | "oleObject" => self.object(&child),
                k if depth < MAX_DEPTH => {
                    let make: &dyn Fn(usize) -> String = match k {
                        "chartStyle" => &|n| format!("/word/charts/style{n}.xml"),
                        "chartColorStyle" => &|n| format!("/word/charts/colors{n}.xml"),
                        "chartUserShapes" => &|n| format!("/word/drawings/drawing{n}.xml"),
                        "themeOverride" => &|n| format!("/word/theme/themeOverride{n}.xml"),
                        _ => continue,
                    };
                    let n = self.new_name(make);
                    self.tree(&child, &n, depth + 1).map(|()| n)
                }
                _ => None,
            };
            if let Some(n) = new {
                r.target = relative(name, &n);
                rels.push(r);
            }
        }
        // The workbook's relationship has the id a chart written here gives it.
        if let Some(id) = book.filter(|id| id != WORKBOOK_REL_ID) {
            for r in &mut rels {
                if r.id == id {
                    r.id = WORKBOOK_REL_ID.into();
                } else if r.id == WORKBOOK_REL_ID {
                    r.id.clone_from(&id);
                }
            }
            bytes = Arc::new(swap_ids(&bytes, &id, WORKBOOK_REL_ID));
        }
        self.xml(&bytes, name, &rels)?;
        self.out.insert(name.to_owned(), bytes);
        if !rels.is_empty() {
            self.out.insert(
                rels_part_name(name),
                Arc::new(bo_opc::relationships_to_xml(&rels).into_bytes()),
            );
        }
        Some(())
    }

    fn chart(&mut self, old: &str) -> Option<String> {
        let ex = chart_part::is_chartex_xml(&(self.bytes)(old)?);
        let n = self.number(&|n| {
            let c = chart_part::chart_name(n, ex);
            let mut names = chart_part::workbook_parts(&c).to_vec();
            names.push(c);
            names
        });
        let name = chart_part::chart_name(n, ex);
        self.tree(old, &name, 0)?;
        Some(name)
    }

    fn diagram(&mut self, img: &Image) -> Option<String> {
        let old = (self.diagram)(img)?;
        let n = self.number(&|n| diagram::part_names("/word/diagrams", n).to_vec());
        let names = diagram::part_names("/word/diagrams", n);
        for (o, n) in old.iter().zip(&names).filter(|(o, _)| !o.is_empty()) {
            self.tree(o, n, 0)?;
        }
        let shown = usize::from(!old[4].is_empty()) * 4;
        Some(names[shown].clone())
    }

    /// A shape group: its tree names the parts of the pictures, charts and ink in it.
    fn group(&mut self, old: &str) -> Option<String> {
        let bytes = (self.bytes)(old)?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let mut out = String::with_capacity(text.len());
        for (i, s) in text.split('"').enumerate() {
            if i > 0 {
                out.push('"');
            }
            if i % 2 == 1 && s.starts_with('/') && !s.contains('<') {
                let new = if chart_part::is_chart_name(s) {
                    self.chart(s)
                } else if bo_model::ink::is_ink_name(s) {
                    self.ink(s)
                } else {
                    self.picture(s)
                };
                match new {
                    Some(n) => out.push_str(&n),
                    None if self.strict => {}
                    None => out.push_str(s),
                }
            } else {
                out.push_str(s);
            }
        }
        if self.strict {
            dom::parse(out.as_bytes(), old).ok()?;
        }
        let name = self.new_name(&|n| diagram::group_name("/word", n));
        self.out.insert(name.clone(), Arc::new(out.into_bytes()));
        Some(name)
    }

    /// Give `img` parts of its own; `false` when a part it cannot do without is not there.
    pub(crate) fn image(&mut self, img: &mut Image) -> bool {
        let mut ok = true;
        if let Some(o) = img.ole.as_deref_mut().filter(|o| !o.package.is_empty()) {
            match self.object(&o.package) {
                Some(n) => o.package = n,
                None => ok = false,
            }
        }
        if let Some(s) = img.shape.as_deref_mut() {
            if let Some(p) = s.art.as_mut().and_then(|a| a.picture.as_mut()) {
                match self.picture(p) {
                    Some(n) => *p = n,
                    None => ok = false,
                }
            }
            if let Some(st) = s.style.as_mut() {
                let old = st.picture.as_ref().map(|p| p.media.clone());
                if let (Some(old), Some(p)) = (old, st.picture.as_mut()) {
                    match self.picture(&old) {
                        Some(n) => p.media = n,
                        None if self.strict => st.picture = None,
                        None => {}
                    }
                }
            }
        }
        if let Some(f) = img.format.as_deref_mut() {
            let strict = self.strict;
            let mut own = |slot: &mut Option<String>| {
                if let Some(old) = slot.as_ref() {
                    match self.picture(old) {
                        Some(n) => *slot = Some(n),
                        None if strict => *slot = None,
                        None => {}
                    }
                }
            };
            own(&mut f.svg);
            if let Some(a) = &mut f.artistic {
                own(&mut a.original);
                own(&mut a.rendered);
            }
            if let Some(r) = &mut f.removal {
                let mut o = Some(std::mem::take(&mut r.original));
                own(&mut o);
                r.original = o.unwrap_or_default();
                if r.original.is_empty() {
                    f.removal = None;
                }
            }
        }
        if img.media.is_empty() {
            return ok;
        }
        let old = img.media.clone();
        let new = if diagram::is_group_name(&old) {
            self.group(&old)
        } else if chart_part::is_chart_name(&old) {
            self.chart(&old)
        } else if bo_model::ink::is_ink_name(&old) {
            self.ink(&old)
        } else if diagram::split_name(&old).is_some() {
            self.diagram(img)
        } else {
            self.picture(&old)
        };
        match new {
            Some(n) => img.media = n,
            None => ok = false,
        }
        ok
    }
}
