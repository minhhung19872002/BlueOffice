//! The tags of a page as an outline a person can correct (ISO 32000-1 §14.7, §14.8): read from
//! the file's structure tree or proposed from the layout ([`crate::autotag20`]), changed in
//! memory, and written back as one undo step. Nothing here says that a file conforms to
//! anything: the outline is what its user approved.
use crate::annot::text_obj;
use crate::layout20::Rules;
use crate::marks20::{NewRun, Owner, Piece};
use crate::tags18::TagNode;
use crate::{resolve, PdfDocument};
use lopdf::{Dictionary, Object, ObjectId};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Grouping elements that are not listed when they only hold others (§14.8.4.2 Table 333).
const GROUPS: [&str; 9] = [
    "Document",
    "DocumentFragment",
    "Part",
    "Art",
    "Sect",
    "Div",
    "NonStruct",
    "Aside",
    "Private",
];

/// Types a block of the page can be given.
pub const BLOCK_TAGS: [&str; 16] = [
    "P",
    "H1",
    "H2",
    "H3",
    "H4",
    "H5",
    "H6",
    "L",
    "Figure",
    "Formula",
    "Caption",
    "BlockQuote",
    "Note",
    "Reference",
    "Form",
    "Artifact",
];

/// A piece of page content: a drawing operator, or part of a text run.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Part {
    pub obj: usize,
    pub cut: usize,
    pub tail: bool,
    pub bbox: [f32; 4],
    pub text: String,
    /// The identifier it is marked with in the file.
    pub mcid: Option<i64>,
}

/// One element of a page's outline.
#[derive(Debug, Clone, PartialEq)]
pub struct TagItem {
    /// Structure type; `Artifact` for page decoration.
    pub kind: String,
    /// Level in the outline (0: a block of the page).
    pub depth: usize,
    /// Its own text on this page.
    pub text: String,
    /// Box in page points, with what is below it.
    pub bbox: [f32; 4],
    /// Recognised with confidence (always for tags the file has).
    pub sure: bool,
    /// Alternate description.
    pub alt: Option<String>,
    pub(crate) parts: Vec<Part>,
    /// Columns and rows a cell spans.
    pub(crate) span: (usize, usize),
    /// Annotation it stands for (a form field).
    pub(crate) annot: Option<ObjectId>,
    /// Element of the file's structure (index in reading order).
    pub(crate) node: Option<usize>,
    /// Structure element a block of depth 0 is below (`None`: the document).
    pub(crate) home: Option<usize>,
}

impl TagItem {
    pub(crate) fn new(kind: &str, depth: usize, parts: Vec<Part>, sure: bool) -> Self {
        let mut t = Self {
            kind: kind.to_owned(),
            depth,
            text: String::new(),
            bbox: [0.0; 4],
            sure,
            alt: None,
            parts,
            span: (1, 1),
            annot: None,
            node: None,
            home: None,
        };
        t.refresh();
        t
    }

    /// Text and box from its parts.
    fn refresh(&mut self) {
        self.text = joined(&self.parts);
        if let Some(b) = around(self.parts.iter().map(|p| p.bbox)) {
            self.bbox = b;
        }
    }
}

/// Text of parts, a space where a line or a word ends.
fn joined(parts: &[Part]) -> String {
    let mut out = String::new();
    let mut last: Option<[f32; 4]> = None;
    for p in parts {
        let em = (p.bbox[3] - p.bbox[1]).max(1.0);
        let apart = last.is_some_and(|l| {
            p.bbox[0] - l[2] > 0.15 * em || p.bbox[0] < l[0] || p.bbox[1] > l[3] - 0.3 * em
        });
        if apart && !out.ends_with(' ') && !p.text.starts_with(' ') {
            out.push(' ');
        }
        out.push_str(&p.text);
        last = Some(p.bbox);
    }
    out.trim().to_owned()
}

/// Union of boxes.
pub(crate) fn around(boxes: impl Iterator<Item = [f32; 4]>) -> Option<[f32; 4]> {
    boxes.reduce(|a, b| {
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]
    })
}

pub(crate) fn holds(r: [f32; 4], b: [f32; 4]) -> bool {
    let c = (f32::midpoint(b[0], b[2]), f32::midpoint(b[1], b[3]));
    r[0] <= c.0 && c.0 <= r[2] && r[1] <= c.1 && c.1 <= r[3]
}

/// The outline of one page.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PageTags {
    /// Page index.
    pub page: usize,
    /// Elements in reading order, each followed by those below it.
    pub items: Vec<TagItem>,
    /// Content nobody owns yet (or page decoration of a tagged file).
    pub(crate) loose: Vec<Part>,
    /// Ruling lines, for tables made from an area.
    pub(crate) rules: Rules,
    /// Elements of the file listed when the outline was read.
    pub(crate) nodes: BTreeSet<usize>,
    /// Box of the page.
    pub(crate) size: (f32, f32),
}

impl PageTags {
    /// One past the last element below `i`.
    #[must_use]
    pub fn end_of(&self, i: usize) -> usize {
        let depth = self.items.get(i).map_or(0, |t| t.depth);
        let below = self.items.iter().skip(i + 1);
        i + 1 + below.take_while(|t| t.depth > depth).count()
    }

    fn parent(&self, i: usize) -> Option<usize> {
        let depth = self.items.get(i)?.depth;
        self.items[..i].iter().rposition(|t| t.depth < depth)
    }

    fn block(&self, mut i: usize) -> usize {
        while let Some(p) = self.parent(i) {
            i = p;
        }
        i
    }

    /// Types element `i` can be given where it stands (§14.8.4.3).
    #[must_use]
    pub fn choices(&self, i: usize) -> Vec<String> {
        let Some(t) = self.items.get(i) else {
            return Vec::new();
        };
        let list: &[&str] = match (self.parent(i).map(|p| self.items[p].kind.as_str()), t) {
            (_, t) if t.annot.is_some() => &["Form", "Artifact"],
            (Some("TR"), _) => &["TH", "TD"],
            (Some("LI"), _) => &["Lbl", "LBody"],
            (Some("L"), _) => &["LI", "Caption"],
            (Some("Table"), t) if t.kind == "Caption" => &["Caption"],
            (Some("Table" | "THead" | "TBody" | "TFoot"), t) if t.kind == "TR" => &["TR"],
            _ => &BLOCK_TAGS,
        };
        let mut out: Vec<String> = list.iter().map(|s| (*s).to_owned()).collect();
        if !out.contains(&t.kind) {
            out.insert(0, t.kind.clone());
        }
        out
    }

    fn parts_below(&self, i: usize) -> Vec<Part> {
        let r = i..self.end_of(i);
        self.items[r].iter().flat_map(|t| t.parts.clone()).collect()
    }

    /// Give element `i` the type `kind`. A table or list turned into something else becomes
    /// one block per cell or item (one for the whole as a figure or artifact).
    pub fn set_kind(&mut self, i: usize, kind: &str) {
        let Some(t) = self.items.get(i).cloned() else {
            return;
        };
        if t.kind == kind || !self.choices(i).iter().any(|k| k == kind) {
            return;
        }
        let end = self.end_of(i);
        let make = |parts: Vec<Part>| {
            let mut n = TagItem::new(kind, t.depth, parts, true);
            n.home = t.home;
            n
        };
        if kind == "Artifact" || (matches!(t.kind.as_str(), "Table" | "L") && kind == "Figure") {
            let mut n = make(self.parts_below(i));
            n.annot = t.annot;
            if n.parts.is_empty() {
                n.bbox = t.bbox;
            }
            self.items.splice(i..end, [n]);
        } else if kind == "L" {
            let parts = self.parts_below(i);
            let mut new = Vec::new();
            // An item right after a list joins it.
            let joins = self.items[..i]
                .iter()
                .rposition(|p| p.depth <= t.depth)
                .is_some_and(|p| self.items[p].depth == t.depth && self.items[p].kind == "L");
            if !joins {
                new.push(TagItem::new("L", t.depth, Vec::new(), true));
            }
            new.push(TagItem::new("LI", t.depth + 1, Vec::new(), true));
            for (k, list) in crate::autotag20::label_of(parts) {
                new.push(TagItem::new(k, t.depth + 2, list, true));
            }
            for n in &mut new {
                n.home = t.home;
            }
            self.items.splice(i..end, new);
        } else if matches!(t.kind.as_str(), "Table" | "L") {
            let unit = if t.kind == "Table" {
                &["TH", "TD", "Caption"][..]
            } else {
                &["LI", "Caption"][..]
            };
            let mut new = Vec::new();
            let mut k = i + 1;
            while k < end {
                if unit.contains(&self.items[k].kind.as_str()) {
                    let parts = self.parts_below(k);
                    if !parts.is_empty() {
                        new.push(make(parts));
                    }
                    k = self.end_of(k);
                } else {
                    k += 1;
                }
            }
            self.items.splice(i..end, new);
        } else {
            self.items[i].kind = kind.to_owned();
            self.items[i].sure = true;
        }
        self.boxes();
    }

    /// Exchange element `i` with its neighbour of the same level before (`up`) or after it;
    /// returns its new index.
    pub fn move_item(&mut self, i: usize, up: bool) -> Option<usize> {
        let depth = self.items.get(i)?.depth;
        let end = self.end_of(i);
        let (a, b, c) = if up {
            let p = self.items[..i].iter().rposition(|t| t.depth <= depth)?;
            (self.items[p].depth == depth).then_some((p, i, end))?
        } else {
            (self.items.get(end)?.depth == depth).then(|| (i, end, self.end_of(end)))?
        };
        // A block that goes past one of another section lives there from now on.
        let (from, to) = if up { (i, a) } else { (i, b) };
        self.items[from].home = self.items[to].home;
        self.items[a..c].rotate_left(b - a);
        Some(if up { a } else { a + (c - b) })
    }

    /// The element that stands for element `node` of the file's structure.
    #[must_use]
    pub fn item_of(&self, node: usize) -> Option<usize> {
        self.items.iter().position(|t| t.node == Some(node))
    }

    /// Set the alternate description of element `i` (empty: none).
    pub fn set_alt(&mut self, i: usize, alt: &str) {
        if let Some(t) = self.items.get_mut(i) {
            t.alt = (!alt.trim().is_empty()).then(|| alt.trim().to_owned());
        }
    }

    /// Elements with content whose centre is inside `r`.
    #[must_use]
    pub fn inside(&self, r: [f32; 4]) -> Vec<usize> {
        (0..self.items.len())
            .filter(|i| self.items[*i].parts.iter().any(|p| holds(r, p.bbox)))
            .collect()
    }

    /// Make the content inside `r` (page points) one element of type `kind`; `Table` reads its
    /// cells from the lines or the alignment. Returns its index, or `None` when there is
    /// nothing inside or no table can be read.
    pub fn take_area(&mut self, r: [f32; 4], kind: &str) -> Option<usize> {
        match kind {
            "Cell" => return self.take_cell(r),
            "FigureCaption" => return self.take_captioned(r),
            _ => {}
        }
        let inside = |p: &Part| holds(r, p.bbox);
        let first = self.items.iter().position(|t| t.parts.iter().any(inside));
        let picked: Vec<Part> = self
            .items
            .iter()
            .flat_map(|t| &t.parts)
            .chain(&self.loose)
            .filter(|p| inside(p))
            .cloned()
            .collect();
        if picked.is_empty() {
            return None;
        }
        let mut new = match kind {
            "Table" => crate::autotag20::table_of(&picked, &self.rules)?,
            "L" => crate::autotag20::list_of(picked),
            k => vec![TagItem::new(k, 0, picked, true)],
        };
        // Where it goes: before the block its content began, after one it only takes the rest of.
        let (mut at, home) = if let Some(i) = first {
            let b = self.block(i);
            let starts = i == b || self.items[b..i].iter().all(|t| t.parts.is_empty());
            let whole = self.items[i].parts.first().is_some_and(inside);
            let at = if starts && whole { b } else { self.end_of(b) };
            (at, self.items[b].home)
        } else {
            let next = (0..self.items.len()).find(|i| {
                let t = &self.items[*i];
                t.depth == 0 && t.bbox[1] >= r[1] && t.bbox[0] < r[2] && t.bbox[2] > r[0]
            });
            let at = next.unwrap_or(self.items.len());
            let near = self.items.get(at).or(self.items.last());
            (at, near.and_then(|t| t.home))
        };
        for t in &mut new {
            t.home = home;
        }
        let n = new.len();
        self.items.splice(at..at, new);
        for (i, t) in self.items.iter_mut().enumerate() {
            if !(at..at + n).contains(&i) {
                let before = t.parts.len();
                t.parts.retain(|p| !inside(p));
                if t.parts.len() != before {
                    t.refresh();
                }
            }
        }
        self.loose.retain(|p| !inside(p));
        // Elements the area emptied go, and what only held them.
        let mut i = self.items.len();
        while i > 0 {
            i -= 1;
            let t = &self.items[i];
            let empty = t.parts.is_empty() && t.annot.is_none() && self.end_of(i) == i + 1;
            let cell = matches!(t.kind.as_str(), "TD" | "TH");
            if empty && !cell && !(at..at + n).contains(&i) {
                self.items.remove(i);
                if i < at {
                    at -= 1;
                }
            }
        }
        self.boxes();
        Some(at)
    }

    /// The table cells with content inside `r` become one cell with all they hold, over their
    /// columns and rows (§14.8.5.7).
    fn take_cell(&mut self, r: [f32; 4]) -> Option<usize> {
        let mut cells: Vec<usize> = Vec::new();
        for i in 0..self.items.len() {
            if !self.items[i].parts.iter().any(|p| holds(r, p.bbox)) {
                continue;
            }
            let mut k = i;
            while !matches!(self.items[k].kind.as_str(), "TD" | "TH") {
                k = self.parent(k)?;
            }
            if !cells.contains(&k) {
                cells.push(k);
            }
        }
        let at = *cells.first()?;
        if cells.iter().any(|c| self.block(*c) != self.block(at)) {
            return None;
        }
        if cells.len() == 1 {
            return Some(at);
        }
        // Columns by row; the widest row counts.
        let mut rows: Vec<(Option<usize>, usize)> = Vec::new();
        for c in &cells {
            let (row, n) = (self.parent(*c), self.items[*c].span.0);
            match rows.iter_mut().find(|x| x.0 == row) {
                Some(x) => x.1 += n,
                None => rows.push((row, n)),
            }
        }
        let parts = cells.iter().flat_map(|c| self.parts_below(*c)).collect();
        let old = &self.items[at];
        let mut new = TagItem::new(&old.kind, old.depth, parts, true);
        new.span = (rows.iter().map(|x| x.1).max().unwrap_or(1), rows.len());
        for c in cells.iter().rev() {
            let end = self.end_of(*c);
            self.items.drain(*c..end);
        }
        self.items.insert(at, new);
        self.boxes();
        Some(at)
    }

    /// A figure made of the pictures and drawings inside `r`, with the text inside as its
    /// caption (§14.8.4.3.4 lets a caption stand in what it describes).
    fn take_captioned(&mut self, r: [f32; 4]) -> Option<usize> {
        let at = self.take_area(r, "Figure")?;
        let (text, drawn): (Vec<Part>, Vec<Part>) = std::mem::take(&mut self.items[at].parts)
            .into_iter()
            .partition(|p| !p.text.trim().is_empty());
        if drawn.is_empty() {
            // Text only: all of it is the figure.
            self.items[at].parts = text;
            return Some(at);
        }
        self.items[at].parts = drawn;
        self.items[at].text.clear();
        if !text.is_empty() {
            let mut c = TagItem::new("Caption", self.items[at].depth + 1, text, true);
            c.home = self.items[at].home;
            self.items.insert(at + 1, c);
        }
        self.boxes();
        Some(at)
    }

    /// Read the blocks inside `areas` in the order of the areas: they change places among
    /// themselves, everything else stays. Returns how many moved.
    pub fn order_areas(&mut self, areas: &[[f32; 4]]) -> usize {
        let mut groups: Vec<(Option<usize>, Vec<TagItem>)> = Vec::new();
        let mut i = 0;
        while i < self.items.len() {
            let end = self.end_of(i);
            let b = self.items[i].bbox;
            let area = areas.iter().position(|a| holds(*a, b));
            groups.push((area, self.items[i..end].to_vec()));
            i = end;
        }
        let slots: Vec<usize> = (0..groups.len())
            .filter(|k| groups[*k].0.is_some())
            .collect();
        let mut sorted = slots.clone();
        sorted.sort_by_key(|k| groups[*k].0);
        let moved = slots.iter().zip(&sorted).filter(|(a, b)| a != b).count();
        let homes: Vec<Option<usize>> = slots.iter().map(|k| groups[*k].1[0].home).collect();
        let mut taken: Vec<Vec<TagItem>> = sorted.iter().map(|k| groups[*k].1.clone()).collect();
        for ((slot, g), home) in slots.iter().zip(&mut taken).zip(homes) {
            g[0].home = home;
            groups[*slot].1 = std::mem::take(g);
        }
        self.items = groups.into_iter().flat_map(|g| g.1).collect();
        moved
    }

    /// Boxes of elements that hold others.
    pub(crate) fn boxes(&mut self) {
        for i in (0..self.items.len()).rev() {
            let own = self.items[i].parts.iter().map(|p| p.bbox);
            let end = self.end_of(i);
            let below = self.items[i + 1..end]
                .iter()
                .filter(|t| t.bbox != [0.0; 4])
                .map(|t| t.bbox);
            if let Some(b) = around(own.chain(below)) {
                self.items[i].bbox = b;
            }
        }
    }

    /// How many blocks have each type, in the order of their first one.
    #[must_use]
    pub fn count(pages: &[Self]) -> Vec<(String, usize)> {
        let mut out: Vec<(String, usize)> = Vec::new();
        for t in pages.iter().flat_map(|p| &p.items) {
            match out.iter_mut().find(|x| x.0 == t.kind) {
                Some(x) => x.1 += 1,
                None => out.push((t.kind.clone(), 1)),
            }
        }
        out
    }
}

/// A `/K` value as a list (§14.7.2 Table 323).
fn kids(doc: &crate::store::Document, d: &Dictionary) -> Vec<Object> {
    match d.get(b"K") {
        Ok(k) => match resolve(doc, k) {
            Object::Array(a) => a.clone(),
            Object::Null => Vec::new(),
            _ => vec![k.clone()],
        },
        Err(_) => Vec::new(),
    }
}

/// The parent tree (§14.7.4.4) as a map, whatever its nesting.
fn number_tree(
    doc: &crate::store::Document,
    o: &Object,
    depth: usize,
    out: &mut BTreeMap<i64, Object>,
) {
    let Ok(d) = resolve(doc, o).as_dict() else {
        return;
    };
    if let Some(a) = d
        .get(b"Nums")
        .ok()
        .and_then(|o| resolve(doc, o).as_array().ok())
    {
        for p in a.chunks_exact(2) {
            if let Ok(n) = resolve(doc, &p[0]).as_i64() {
                out.insert(n, p[1].clone());
            }
        }
    }
    if let Some(a) = d
        .get(b"Kids")
        .ok()
        .and_then(|o| resolve(doc, o).as_array().ok())
    {
        if depth < 32 {
            for k in a {
                number_tree(doc, k, depth + 1, out);
            }
        }
    }
}

/// What is known of the structure tree while it is changed.
struct Tree {
    root: ObjectId,
    /// Element new blocks go below.
    document: ObjectId,
    /// Objects of the file's elements by their index in reading order.
    ids: Vec<Option<ObjectId>>,
    nodes: Vec<TagNode>,
    numbers: BTreeMap<i64, Object>,
    next: i64,
    fresh: bool,
}

/// Slots of `old` that `mine` accepts filled with `new` in order; what is left over follows
/// the last slot (or everything).
fn fill(old: Vec<Object>, mut new: Vec<Object>, mine: impl Fn(&Object) -> bool) -> Vec<Object> {
    let slots = old.iter().filter(|o| mine(o)).count();
    let mut out = Vec::new();
    new.reverse();
    let mut seen = 0;
    for o in old {
        if mine(&o) {
            seen += 1;
            out.extend(new.pop());
            if seen == slots {
                out.extend(std::iter::from_fn(|| new.pop()));
            }
        } else {
            out.push(o);
        }
    }
    out.extend(std::iter::from_fn(|| new.pop()));
    out
}

impl PdfDocument {
    /// The outline of page `page` as the file's structure has it; `None` without tags.
    ///
    /// # Errors
    /// When the page cannot be read.
    pub fn page_tags(&mut self, page: usize) -> Result<Option<PageTags>, String> {
        let nodes = self.structure();
        if nodes.is_empty() {
            return Ok(None);
        }
        let content = self.virtual_content(page)?;
        let drawn = self.objects_drawn(page, Some(&content), false)?;
        let marks = self.marks20(page, &content);
        let annots = self.annot_refs20(page);
        let mut parts: HashMap<i64, Vec<Part>> = HashMap::new();
        let mut loose = Vec::new();
        for (i, (o, _)) in drawn.iter().enumerate() {
            let mcid = marks.around(o.rec.span).and_then(|k| marks.list[k].mcid);
            let part = Part {
                obj: i,
                cut: 0,
                tail: false,
                bbox: o.bbox,
                text: o.text.clone(),
                mcid,
            };
            match mcid {
                Some(m) => parts.entry(m).or_default().push(part),
                None => loose.push(part),
            }
        }
        // Elements with something on the page, and what holds them.
        let mut on: HashSet<usize> = HashSet::new();
        for (i, n) in nodes.iter().enumerate() {
            let here = n
                .content
                .iter()
                .any(|c| c.0 == page && parts.contains_key(&c.1))
                || n.annots.iter().any(|a| annots.iter().any(|x| x.0 == *a));
            if here {
                let mut up = Some(i);
                while let Some(k) = up.filter(|k| on.insert(*k)) {
                    up = nodes[k].parent;
                }
            }
        }
        let mut items: Vec<TagItem> = Vec::new();
        // Depth of a listed element; none for the groups above the blocks.
        let mut depths: HashMap<usize, usize> = HashMap::new();
        for (i, n) in nodes.iter().enumerate().filter(|(i, _)| on.contains(i)) {
            let above = n.parent.and_then(|p| depths.get(&p).copied());
            if above.is_none() && GROUPS.contains(&n.kind.as_str()) && n.content.is_empty() {
                continue;
            }
            let depth = above.map_or(0, |d| d + 1);
            depths.insert(i, depth);
            let own = n
                .content
                .iter()
                .filter(|c| c.0 == page)
                .filter_map(|c| parts.remove(&c.1))
                .flatten()
                .collect();
            let mut t = TagItem::new(&n.kind, depth, own, true);
            t.alt.clone_from(&n.alt);
            t.node = Some(i);
            t.home = n.parent;
            if matches!(t.kind.as_str(), "TD" | "TH") {
                t.span = n.id.map_or((1, 1), |id| spans(&self.doc, id));
            }
            if let Some(a) = annots.iter().find(|a| n.annots.contains(&a.0)) {
                if t.parts.is_empty() {
                    t.bbox = a.2;
                }
            }
            items.push(t);
        }
        // Identifiers no element owns.
        loose.extend(parts.into_values().flatten());
        loose.sort_by_key(|p| p.obj);
        let info = &self.pages[page];
        let mut out = PageTags {
            page,
            items,
            loose,
            rules: Rules::of(drawn.iter().map(|d| (&d.0, d.1.as_slice()))),
            nodes: BTreeSet::new(),
            size: (info.width, info.height),
        };
        out.nodes = out.items.iter().filter_map(|t| t.node).collect();
        out.boxes();
        Ok(Some(out))
    }

    /// Boxes of the elements of page `page` in the order of the tags: what Read Aloud follows.
    /// Empty without tags.
    pub fn tag_boxes(&mut self, page: usize) -> Vec<[f32; 4]> {
        let Ok(Some(tags)) = self.page_tags(page) else {
            return Vec::new();
        };
        let own = |t: &TagItem| around(t.parts.iter().map(|p| p.bbox));
        tags.items
            .iter()
            .filter(|t| t.kind != "Artifact")
            .filter_map(own)
            .map(|b| [b[0] - 1.0, b[1] - 1.0, b[2] + 1.0, b[3] + 1.0])
            .collect()
    }

    /// Write proposed or corrected outlines. `whole`: they are all the tags the document will
    /// have (what it had is dropped, unlisted content becomes page decoration); otherwise the
    /// pages given are changed and the rest of the structure stays. One undo step.
    ///
    /// # Errors
    /// When a page cannot be read; nothing is changed then.
    pub fn apply_page_tags(&mut self, pages: &[PageTags], whole: bool) -> Result<(), String> {
        self.begin(if whole { "autotag" } else { "reading order" });
        let r = self.apply_inner20(pages, whole);
        let own = !self.edit.group;
        self.commit();
        if r.is_err() && own {
            self.undo();
        }
        r
    }

    fn apply_inner20(&mut self, pages: &[PageTags], whole: bool) -> Result<(), String> {
        let mut tree = if whole {
            self.new_tree20()
        } else {
            self.old_tree20()?
        };
        for p in pages {
            self.apply_page20(p, &mut tree)?;
        }
        let nums: Vec<Object> = tree
            .numbers
            .iter()
            .flat_map(|(k, v)| [Object::Integer(*k), v.clone()])
            .collect();
        let mut d = Dictionary::new();
        d.set("Nums", Object::Array(nums));
        let id = self.add(Object::Dictionary(d));
        self.touch(tree.root);
        if let Ok(r) = self.doc.get_dictionary_mut(tree.root) {
            r.set("ParentTree", Object::Reference(id));
            r.set("ParentTreeNextKey", Object::Integer(tree.next));
        }
        Ok(())
    }

    fn new_tree20(&mut self) -> Tree {
        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"StructTreeRoot".to_vec()));
        let root = self.add(Object::Dictionary(d));
        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"StructElem".to_vec()));
        d.set("S", Object::Name(b"Document".to_vec()));
        d.set("P", Object::Reference(root));
        let document = self.add(Object::Dictionary(d));
        if let Ok(r) = self.doc.get_dictionary_mut(root) {
            r.set("K", Object::Array(vec![Object::Reference(document)]));
        }
        if let Ok(cat) = self
            .doc
            .trailer_ref()
            .get(b"Root")
            .and_then(Object::as_reference)
        {
            let mut info = self
                .doc
                .get_dictionary(cat)
                .ok()
                .and_then(|c| resolve(&self.doc, c.get(b"MarkInfo").ok()?).as_dict().ok())
                .cloned()
                .unwrap_or_default();
            info.set("Marked", Object::Boolean(true));
            self.touch(cat);
            if let Ok(c) = self.doc.get_dictionary_mut(cat) {
                c.set("StructTreeRoot", Object::Reference(root));
                c.set("MarkInfo", Object::Dictionary(info));
            }
        }
        Tree {
            root,
            document,
            ids: Vec::new(),
            nodes: Vec::new(),
            numbers: BTreeMap::new(),
            next: 0,
            fresh: true,
        }
    }

    /// The file's tree with every element as an object of its own.
    fn old_tree20(&mut self) -> Result<Tree, String> {
        let cat = self.doc.catalog().map_err(|e| e.to_string())?;
        let root = cat
            .get(b"StructTreeRoot")
            .and_then(Object::as_reference)
            .map_err(|_| "the structure tree has no object of its own")?;
        let mut stack = vec![root];
        let mut seen = HashSet::new();
        while let Some(id) = stack.pop().filter(|_| seen.len() < 100_000) {
            if !seen.insert(id) {
                continue;
            }
            let Ok(d) = self.doc.get_dictionary(id) else {
                continue;
            };
            let mut list = kids(&self.doc, d);
            let mut changed = false;
            for k in &mut list {
                let element = |d: &Dictionary| d.has(b"S");
                if let Object::Dictionary(e) = k {
                    if element(e) {
                        let mut e = e.clone();
                        e.set("P", Object::Reference(id));
                        let n = self.add(Object::Dictionary(e));
                        *k = Object::Reference(n);
                        changed = true;
                    }
                }
                if let Object::Reference(r) = k {
                    if self.doc.get_dictionary(*r).is_ok_and(element) {
                        stack.push(*r);
                    }
                }
            }
            if changed {
                self.set_kids20(id, list);
            }
        }
        let nodes = self.structure();
        let ids: Vec<Option<ObjectId>> = nodes.iter().map(|n| n.id).collect();
        let d = self.doc.get_dictionary(root).map_err(|e| e.to_string())?;
        let mut numbers = BTreeMap::new();
        if let Ok(p) = d.get(b"ParentTree") {
            number_tree(&self.doc, p, 0, &mut numbers);
        }
        let next = d
            .get(b"ParentTreeNextKey")
            .and_then(Object::as_i64)
            .unwrap_or(0);
        let next = next.max(numbers.keys().next_back().map_or(0, |k| k + 1));
        let top = nodes.iter().zip(&ids).find(|(n, _)| n.depth == 0);
        let document = top
            .filter(|(n, _)| GROUPS.contains(&n.kind.as_str()))
            .and_then(|(_, id)| *id)
            .unwrap_or(root);
        Ok(Tree {
            root,
            document,
            ids,
            nodes,
            numbers,
            next,
            fresh: false,
        })
    }

    fn set_kids20(&mut self, id: ObjectId, list: Vec<Object>) {
        self.touch(id);
        if let Ok(d) = self.doc.get_dictionary_mut(id) {
            if list.is_empty() {
                d.remove(b"K");
            } else {
                d.set("K", Object::Array(list));
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn apply_page20(&mut self, p: &PageTags, tree: &mut Tree) -> Result<(), String> {
        let page_id = self.pages.get(p.page).ok_or("no such page")?.id;
        let n = p.items.len();
        // Links of a new tree: the pieces under them move into a Link element.
        let mut links: Vec<(ObjectId, [f32; 4], usize)> = Vec::new();
        if tree.fresh {
            for (id, kind, r) in self.annot_refs20(p.page) {
                if kind == "Link" {
                    // The element with the most text under the link: a link on a list item
                    // may reach over the bullet too.
                    let under = |i: usize| {
                        let t = &p.items[i];
                        let held = t.parts.iter().filter(|x| holds(r, x.bbox));
                        held.map(|x| x.text.len() + 1).sum::<usize>()
                    };
                    let owner = (0..n)
                        .filter(|i| p.items[*i].kind != "Artifact" && under(*i) > 0)
                        .max_by_key(|i| (under(*i), std::cmp::Reverse(*i)));
                    links.push((id, r, owner.unwrap_or(usize::MAX)));
                }
            }
        }
        if tree.fresh {
            // Comments of the old structure belong to nothing now.
            for (id, ..) in self.annot_refs20(p.page) {
                if self
                    .doc
                    .get_dictionary(id)
                    .is_ok_and(|d| d.has(b"StructParent"))
                {
                    self.touch(id);
                    if let Ok(d) = self.doc.get_dictionary_mut(id) {
                        d.remove(b"StructParent");
                    }
                }
            }
        }
        // Every piece with its owner.
        let mut pieces: Vec<Piece> = Vec::new();
        let mut place: Vec<(usize, usize)> = Vec::new();
        for (i, t) in p.items.iter().enumerate() {
            let own: HashSet<i64> = t
                .node
                .and_then(|k| tree.nodes.get(k))
                .map(|k| {
                    k.content
                        .iter()
                        .filter(|c| c.0 == p.page)
                        .map(|c| c.1)
                        .collect()
                })
                .unwrap_or_default();
            for (j, x) in t.parts.iter().enumerate() {
                let link = links.iter().position(|l| l.2 == i && holds(l.1, x.bbox));
                pieces.push(Piece {
                    obj: x.obj,
                    cut: x.cut,
                    tail: x.tail,
                    owner: match (t.kind.as_str(), link) {
                        ("Artifact", _) => Owner::Artifact,
                        (_, Some(l)) => Owner::Item(n + l),
                        _ => Owner::Item(i),
                    },
                    kept: !tree.fresh && x.mcid.is_some_and(|m| own.contains(&m)),
                });
                place.push((i, j));
            }
        }
        for x in &p.loose {
            pieces.push(Piece {
                obj: x.obj,
                cut: 0,
                tail: false,
                owner: if tree.fresh {
                    Owner::Artifact
                } else {
                    Owner::Nobody
                },
                kept: !tree.fresh,
            });
            place.push((usize::MAX, 0));
        }
        let mut names: Vec<String> = p.items.iter().map(|t| t.kind.clone()).collect();
        names.extend(links.iter().map(|_| "Link".to_owned()));
        let used = tree
            .nodes
            .iter()
            .flat_map(|k| &k.content)
            .filter(|c| c.0 == p.page)
            .map(|c| c.1 + 1);
        let content = self.virtual_content(p.page)?;
        let marked = self.marks20(p.page, &content);
        let used = used.chain(marked.list.iter().filter_map(|m| m.mcid).map(|m| m + 1));
        let first = if tree.fresh {
            0
        } else {
            used.max().unwrap_or(0)
        };
        let runs = self.remark20(p.page, &pieces, &names, first)?;
        let content = self.virtual_content(p.page)?;
        let left: HashSet<i64> = self
            .marks20(p.page, &content)
            .list
            .iter()
            .filter_map(|m| m.mcid)
            .collect();

        // Element objects.
        let mut ids: Vec<Option<ObjectId>> = Vec::with_capacity(n);
        for (i, t) in p.items.iter().enumerate() {
            if t.kind == "Artifact" {
                ids.push(None);
                continue;
            }
            let had = t.node.and_then(|k| tree.ids.get(k).copied().flatten());
            let id = if let Some(id) = had {
                let was = &tree.nodes[t.node.unwrap_or(0)];
                if was.kind != t.kind || was.alt != t.alt {
                    self.touch(id);
                    if let Ok(d) = self.doc.get_dictionary_mut(id) {
                        if was.kind != t.kind {
                            d.set("S", Object::Name(t.kind.clone().into_bytes()));
                        }
                        match &t.alt {
                            Some(a) => d.set("Alt", text_obj(a)),
                            None => {
                                d.remove(b"Alt");
                            }
                        }
                    }
                }
                id
            } else {
                let mut d = Dictionary::new();
                d.set("Type", Object::Name(b"StructElem".to_vec()));
                d.set("S", Object::Name(t.kind.clone().into_bytes()));
                d.set("Pg", Object::Reference(page_id));
                if let Some(a) = &t.alt {
                    d.set("Alt", text_obj(a));
                }
                if let Some(a) = cell_attributes(t, p, i) {
                    d.set("A", Object::Dictionary(a));
                }
                self.add(Object::Dictionary(d))
            };
            ids.push(Some(id));
        }
        let mut link_ids = Vec::new();
        for (annot, ..) in &links {
            let mut d = Dictionary::new();
            d.set("Type", Object::Name(b"StructElem".to_vec()));
            d.set("S", Object::Name(b"Link".to_vec()));
            d.set("Pg", Object::Reference(page_id));
            let id = self.add(Object::Dictionary(d));
            self.own_annot20(*annot, id, tree);
            link_ids.push(id);
        }

        // Children: content in reading order, then the elements below.
        let children = |i: usize| -> Vec<Object> {
            let depth = p.items[i].depth + 1;
            (i + 1..p.end_of(i))
                .filter(|k| p.items[*k].depth == depth)
                .filter_map(|k| ids[k].map(Object::Reference))
                .collect()
        };
        let mcr = |m: i64, fresh: bool| {
            if fresh {
                return Object::Integer(m);
            }
            let mut d = Dictionary::new();
            d.set("Type", Object::Name(b"MCR".to_vec()));
            d.set("Pg", Object::Reference(page_id));
            d.set("MCID", Object::Integer(m));
            Object::Dictionary(d)
        };
        let rank = |r: &NewRun| r.pieces.iter().map(|k| place[*k].1).min().unwrap_or(0);
        let objr = |annot: ObjectId| {
            let mut d = Dictionary::new();
            d.set("Type", Object::Name(b"OBJR".to_vec()));
            d.set("Obj", Object::Reference(annot));
            d.set("Pg", Object::Reference(page_id));
            Object::Dictionary(d)
        };
        for (l, (annot, ..)) in links.iter().enumerate() {
            let mut mine: Vec<&NewRun> = runs
                .iter()
                .filter(|r| r.owner == Owner::Item(n + l))
                .collect();
            mine.sort_by_key(|r| rank(r));
            let mut list: Vec<Object> = mine.iter().map(|r| Object::Integer(r.mcid)).collect();
            list.push(objr(*annot));
            self.set_kids20(link_ids[l], list);
        }
        let mut parents: Vec<(ObjectId, ObjectId)> = Vec::new();
        for (i, t) in p.items.iter().enumerate() {
            let Some(id) = ids[i] else { continue };
            let below = children(i);
            for b in &below {
                if let Object::Reference(b) = b {
                    parents.push((*b, id));
                }
            }
            let mut mine: Vec<(usize, Object, Option<i64>)> = runs
                .iter()
                .filter(|r| r.owner == Owner::Item(i))
                .map(|r| (rank(r), mcr(r.mcid, t.node.is_none()), r.was))
                .collect();
            for (l, link) in links.iter().enumerate().filter(|(_, l)| l.2 == i) {
                let at = t.parts.iter().position(|x| holds(link.1, x.bbox));
                mine.push((at.unwrap_or(0), Object::Reference(link_ids[l]), None));
                parents.push((link_ids[l], id));
            }
            mine.sort_by_key(|m| m.0);
            let Some(node) = t.node else {
                let mut list: Vec<Object> = mine.into_iter().map(|m| m.1).collect();
                if let Some(a) = t.annot {
                    list.push(objr(a));
                    self.own_annot20(a, id, tree);
                }
                list.extend(below);
                self.set_kids20(id, list);
                continue;
            };
            // An element of the file: its sequences are replaced where they stand.
            let Ok(d) = self.doc.get_dictionary(id) else {
                continue;
            };
            let old = kids(&self.doc, d);
            let whose = d.get(b"Pg").and_then(Object::as_reference).ok();
            let id_of = |o: &Object| self.mcid_on20(o, whose, page_id);
            let stays: HashSet<i64> = t.parts.iter().filter_map(|x| x.mcid).collect();
            let gone: HashSet<i64> = runs.iter().filter_map(|r| r.was).collect();
            let known: HashSet<i64> = tree.nodes[node]
                .content
                .iter()
                .filter(|c| c.0 == p.page)
                .map(|c| c.1)
                .collect();
            let mut list = Vec::new();
            let mut last = None;
            for o in &old {
                match id_of(o) {
                    Some(m) if known.contains(&m) => {
                        if gone.contains(&m) {
                            let new = mine.iter().filter(|x| x.2 == Some(m));
                            list.extend(new.map(|x| x.1.clone()));
                        } else if stays.contains(&m) || !had_parts(p, m) {
                            list.push(o.clone());
                        }
                        last = Some(list.len());
                    }
                    _ => list.push(o.clone()),
                }
            }
            let extra: Vec<Object> = mine
                .iter()
                .filter(|x| x.2.is_none())
                .map(|x| x.1.clone())
                .collect();
            let at = last.unwrap_or(0).min(list.len());
            list.splice(at..at, extra);
            let mine_too = listed20(p, tree);
            let list = fill(list, below, |o| {
                o.as_reference().is_ok_and(|r| mine_too.contains(&r))
            });
            if list != old {
                self.set_kids20(id, list);
            }
        }

        // Blocks of depth 0 below their homes; elements that lost everything go.
        let mut homes: Vec<(ObjectId, Vec<Object>)> = Vec::new();
        let home_id = |h: Option<usize>| {
            h.and_then(|k| tree.ids.get(k).copied().flatten())
                .unwrap_or(tree.document)
        };
        for k in &p.nodes {
            let h = tree.nodes[*k].parent;
            if h.is_none_or(|h| !p.nodes.contains(&h)) {
                let id = h.map_or(tree.root, |_| home_id(h));
                if !homes.iter().any(|x| x.0 == id) {
                    homes.push((id, Vec::new()));
                }
            }
        }
        for (i, t) in p.items.iter().enumerate().filter(|(_, t)| t.depth == 0) {
            let Some(id) = ids[i] else { continue };
            // A file's top element has no home: it is a child of the root.
            let home = match (t.home, t.node) {
                (None, Some(_)) => tree.root,
                (h, _) => home_id(h),
            };
            if !homes.iter().any(|x| x.0 == home) {
                homes.push((home, Vec::new()));
            }
            if let Some(x) = homes.iter_mut().find(|x| x.0 == home) {
                x.1.push(Object::Reference(id));
            }
            parents.push((id, home));
        }
        for (l, _) in links.iter().enumerate().filter(|(_, l)| l.2 == usize::MAX) {
            let home = tree.document;
            if !homes.iter().any(|x| x.0 == home) {
                homes.push((home, Vec::new()));
            }
            if let Some(x) = homes.iter_mut().find(|x| x.0 == home) {
                x.1.push(Object::Reference(link_ids[l]));
            }
            parents.push((link_ids[l], home));
        }
        let mine = listed20(p, tree);
        // Elements that go on elsewhere lose their part of this page.
        let present: HashSet<usize> = p.items.iter().filter_map(|t| t.node).collect();
        for k in p.nodes.iter().filter(|k| !present.contains(k)) {
            let Some(id) = tree.ids[*k].filter(|id| !mine.contains(id)) else {
                continue;
            };
            let Ok(d) = self.doc.get_dictionary(id) else {
                continue;
            };
            let old = kids(&self.doc, d);
            let pg = d.get(b"Pg").and_then(Object::as_reference).ok();
            let stays = |o: &Object| {
                let m = self.mcid_on20(o, pg, page_id);
                m.is_none_or(|m| !had_parts(p, m))
            };
            let new: Vec<Object> = old.iter().filter(|o| stays(o)).cloned().collect();
            if new != old {
                self.set_kids20(id, new);
            }
        }
        for (home, list) in homes {
            let Ok(d) = self.doc.get_dictionary(home) else {
                continue;
            };
            let old = kids(&self.doc, d);
            let new = fill(old.clone(), list, |o| {
                o.as_reference().is_ok_and(|r| mine.contains(&r))
            });
            if new != old {
                self.set_kids20(home, new);
            }
        }
        for (child, parent) in parents {
            let same = self
                .doc
                .get_dictionary(child)
                .is_ok_and(|d| d.get(b"P").and_then(Object::as_reference).ok() == Some(parent));
            if !same {
                self.touch(child);
                if let Ok(d) = self.doc.get_dictionary_mut(child) {
                    d.set("P", Object::Reference(parent));
                }
            }
        }

        // Parent tree entry of the page (§14.7.4.4).
        let page = self
            .doc
            .get_dictionary(page_id)
            .map_err(|e| e.to_string())?;
        let key = page.get(b"StructParents").and_then(Object::as_i64).ok();
        let key = key.filter(|_| !tree.fresh).unwrap_or_else(|| {
            tree.next += 1;
            tree.next - 1
        });
        let mut list: Vec<Object> = tree
            .numbers
            .get(&key)
            .and_then(|o| resolve(&self.doc, o).as_array().ok())
            .cloned()
            .unwrap_or_default();
        for (m, o) in (0_i64..).zip(&mut list) {
            if !left.contains(&m) && had_parts(p, m) {
                *o = Object::Null;
            }
        }
        for r in &runs {
            let owner = match r.owner {
                Owner::Item(k) if k >= n => link_ids.get(k - n).copied(),
                Owner::Item(k) => ids[k],
                _ => None,
            };
            let (Some(id), Ok(m)) = (owner, usize::try_from(r.mcid)) else {
                continue;
            };
            if list.len() <= m {
                list.resize(m + 1, Object::Null);
            }
            list[m] = Object::Reference(id);
        }
        tree.numbers.insert(key, Object::Array(list));
        self.touch(page_id);
        if let Ok(d) = self.doc.get_dictionary_mut(page_id) {
            d.set("StructParents", Object::Integer(key));
            if tree.fresh {
                // Tab order follows the structure (§12.5.1 Table 30).
                d.set("Tabs", Object::Name(b"S".to_vec()));
            }
        }
        Ok(())
    }

    /// The identifier a child of an element stands for when it is on page `page`.
    fn mcid_on20(&self, o: &Object, pg: Option<ObjectId>, page: ObjectId) -> Option<i64> {
        match resolve(&self.doc, o) {
            Object::Integer(m) => (pg.is_none_or(|p| p == page)).then_some(*m),
            Object::Dictionary(d) if !d.has(b"Stm") => {
                let own = d.get(b"Pg").and_then(Object::as_reference).ok().or(pg);
                let m = d.get(b"MCID").and_then(Object::as_i64).ok()?;
                own.is_none_or(|p| p == page).then_some(m)
            }
            _ => None,
        }
    }

    /// Element `id` stands for annotation `annot` (§14.7.4.4: `/StructParent`).
    fn own_annot20(&mut self, annot: ObjectId, id: ObjectId, tree: &mut Tree) {
        let key = tree.next;
        tree.next += 1;
        tree.numbers.insert(key, Object::Reference(id));
        self.touch(annot);
        if let Ok(d) = self.doc.get_dictionary_mut(annot) {
            d.set("StructParent", Object::Integer(key));
        }
    }

    /// Remove the tags of page `page`: its elements go unless they continue on other pages,
    /// its content is marked by nobody. One undo step.
    ///
    /// # Errors
    /// When the page cannot be read or has no tags.
    pub fn clear_page_tags(&mut self, page: usize) -> Result<(), String> {
        let mut p = self.page_tags(page)?.ok_or("the document has no tags")?;
        // Fields and links keep their elements, as blocks: only what is drawn is cleared.
        let nodes = self.structure();
        let mut kept = Vec::new();
        for (i, t) in p.items.iter().enumerate() {
            if t.node.is_some_and(|k| !nodes[k].annots.is_empty()) {
                let mut t = TagItem {
                    home: p.items[p.block(i)].home,
                    ..t.clone()
                };
                t.depth = 0;
                t.parts.clear();
                kept.push(t);
            }
        }
        let parts: Vec<Part> = p.items.iter().flat_map(|t| t.parts.clone()).collect();
        p.items = kept;
        p.loose.extend(parts);
        self.begin("clear page structure");
        let r = self.clear_inner20(&p);
        self.commit();
        r
    }

    fn clear_inner20(&mut self, p: &PageTags) -> Result<(), String> {
        let (sid, content) = self.page_stream(p.page)?;
        let marks = self.marks20(p.page, &content);
        let mut out = content.clone();
        let mut cuts: Vec<(usize, usize)> = marks
            .list
            .iter()
            .filter(|m| m.mcid.is_some())
            .flat_map(|m| [m.open, m.close])
            .collect();
        cuts.sort_unstable_by_key(|c| std::cmp::Reverse(c.0));
        for (a, b) in cuts {
            out.splice(a..b, *b" ");
        }
        self.set_stream(sid, out);
        self.apply_inner20(std::slice::from_ref(p), false)
    }
}

/// Objects of the elements that were listed for the page and that may be replaced: those
/// with content on other pages stay where they are when they lose their part of this one.
fn listed20(p: &PageTags, tree: &Tree) -> HashSet<ObjectId> {
    let present: HashSet<usize> = p.items.iter().filter_map(|t| t.node).collect();
    p.nodes
        .iter()
        .filter(|k| {
            present.contains(k) || {
                let depth = tree.nodes[**k].depth;
                let below = tree.nodes[**k + 1..].iter().take_while(|n| n.depth > depth);
                !std::iter::once(&tree.nodes[**k])
                    .chain(below)
                    .any(|n| n.content.iter().any(|c| c.0 != p.page))
            }
        })
        .filter_map(|k| tree.ids.get(*k).copied().flatten())
        .collect()
}

/// Whether identifier `m` had visible content when the outline was read.
fn had_parts(p: &PageTags, m: i64) -> bool {
    let all = p.items.iter().flat_map(|t| &t.parts).chain(&p.loose);
    all.into_iter().any(|x| x.mcid == Some(m))
}

/// Columns and rows the cell `id` spans (§14.8.5.7).
fn spans(doc: &crate::store::Document, id: ObjectId) -> (usize, usize) {
    let a = doc.get_dictionary(id).ok().and_then(|d| d.get(b"A").ok());
    let list = match a.map(|a| resolve(doc, a)) {
        Some(Object::Array(l)) => l.iter().map(|o| resolve(doc, o)).collect(),
        Some(o) => vec![o],
        None => Vec::new(),
    };
    let find = |key: &[u8]| {
        let n = list.iter().find_map(|o| o.as_dict().ok()?.get(key).ok());
        let n = n.and_then(|o| resolve(doc, o).as_i64().ok());
        n.and_then(|n| usize::try_from(n).ok())
            .map_or(1, |n| n.clamp(1, 1000))
    };
    (find(b"ColSpan"), find(b"RowSpan"))
}

/// Table attributes of a new cell (§14.8.5.7): spans, and the scope of a header cell.
fn cell_attributes(t: &TagItem, p: &PageTags, i: usize) -> Option<Dictionary> {
    let head = t.kind == "TH";
    if !(head || t.kind == "TD" && t.span != (1, 1)) {
        return None;
    }
    let mut a = Dictionary::new();
    a.set("O", Object::Name(b"Table".to_vec()));
    #[allow(clippy::cast_possible_wrap)]
    if t.span.0 > 1 {
        a.set("ColSpan", Object::Integer(t.span.0 as i64));
    }
    #[allow(clippy::cast_possible_wrap)]
    if t.span.1 > 1 {
        a.set("RowSpan", Object::Integer(t.span.1 as i64));
    }
    if head {
        // The first cell of a row that also has data heads its row.
        let row = p.parent(i);
        let data = row.is_some_and(|r| p.items[r..p.end_of(r)].iter().any(|c| c.kind == "TD"));
        let scope: &[u8] = if data { b"Row" } else { b"Column" };
        a.set("Scope", Object::Name(scope.to_vec()));
    }
    Some(a)
}
