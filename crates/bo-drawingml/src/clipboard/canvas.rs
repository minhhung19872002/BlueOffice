//! The drawing of such a package: shapes, text boxes, pictures, connectors, groups, tables, charts
//! and diagrams side by side (ECMA-376 Part 1, §20.3.2.1 lockedCanvas, §A.4.1 `CT_GvmlGroupShape`).

use super::{
    clipboard_theme, dom, dom_find, each_element, ext, kind_of, refs_known, relative, web_address,
    BTreeMap, BTreeSet, File, Kind, Object, Package, Relationship, Source, TargetMode, XmlElement,
    XmlNode, DRAWING, LIMITS, MAX_BYTES, MAX_FRAMES, NS_A, NS_CANVAS, NS_CHART, NS_CT, NS_DIAGRAM,
    NS_R, PICTURES, REL_DIAGRAM_DRAWING, THEME,
};
use bo_opc::resolve_target;

/// Most shapes of a drawing, those in groups with them.
const MAX_SHAPES: usize = 5_000;
/// Deepest group in a group.
const MAX_GROUPS: usize = 32;
const TABLE: &str = "http://schemas.openxmlformats.org/drawingml/2006/table";

/// Shapes as they are on the clipboard, with all they use.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Canvas {
    /// The shapes, bottom first (`a:sp`, `a:pic`, `a:cxnSp`, `a:grpSp`, `a:graphicFrame`).
    pub items: Vec<XmlElement>,
    /// The box around them in EMU: left, top, width, height.
    pub bounds: [i64; 4],
    /// Pictures and the parts of charts and diagrams, by name.
    pub files: BTreeMap<String, File>,
    /// What the shapes name; the targets are absolute part names.
    pub rels: Vec<Relationship>,
    /// The theme of the place they were copied from (a `clipboardTheme` part), when read.
    pub theme: Option<Vec<u8>>,
    /// Shapes that were left out because something of them is missing or not known.
    pub left_out: usize,
    /// The names pictures got.
    pictures: BTreeMap<String, String>,
    count: usize,
}

fn child<'e>(el: &'e XmlElement, local: &str) -> Option<&'e XmlElement> {
    el.elements().find(|c| c.local() == local)
}

impl Canvas {
    /// The id of a relationship to `target`.
    fn rel(&mut self, rel_type: &str, target: &str, mode: TargetMode) -> String {
        let same =
            |r: &&Relationship| r.rel_type == rel_type && r.target == target && r.mode == mode;
        if let Some(r) = self.rels.iter().find(same) {
            return r.id.clone();
        }
        let id = format!("rId{}", self.rels.len() + 1);
        self.rels.push(Relationship {
            id: id.clone(),
            rel_type: rel_type.to_owned(),
            target: target.to_owned(),
            mode,
        });
        id
    }

    /// A free part name like `old`.
    fn free(&self, old: &str, taken: &BTreeMap<String, String>) -> String {
        let (stem, e) = old.rsplit_once('.').unwrap_or((old, "bin"));
        let stem = stem.trim_end_matches(|c: char| c.is_ascii_digit());
        let mut n = 1;
        loop {
            let name = format!("{stem}{n}.{e}");
            if !self.files.contains_key(&name) && !taken.values().any(|t| *t == name) {
                return name;
            }
            n += 1;
        }
    }

    /// The id of the picture `data` of kind `e` (the end of its file name); `old` is the name of
    /// its part, empty for one that has none.
    pub fn picture(&mut self, old: &str, e: &str, data: Vec<u8>) -> Option<String> {
        let content_type = PICTURES.iter().find(|p| p.0 == e)?.1;
        let known = self.pictures.get(old).filter(|_| !old.is_empty()).cloned();
        let name = known.unwrap_or_else(|| {
            let name = self.free(&format!("/clipboard/media/image1.{e}"), &BTreeMap::new());
            let file = File {
                data,
                content_type: content_type.into(),
                rels: Vec::new(),
            };
            self.files.insert(name.clone(), file);
            self.pictures.insert(old.to_owned(), name.clone());
            name
        });
        Some(self.rel(&format!("{NS_R}/image"), &name, TargetMode::Internal))
    }

    /// The parts of `object` in this drawing, and the `a:graphicData` that shows it.
    pub fn object(&mut self, object: &Object) -> Option<XmlElement> {
        let mut names: BTreeMap<String, String> = BTreeMap::new();
        for old in object.files.keys() {
            let new = self.free(old, &names);
            names.insert(old.clone(), new);
        }
        let parts: Vec<String> = (object.parts.iter())
            .map(|p| names.get(p).cloned())
            .collect::<Option<_>>()?;
        let mut files: Vec<(String, File)> = Vec::new();
        for (old, f) in &object.files {
            let mut f = f.clone();
            for r in f.rels.iter_mut().filter(|r| r.mode == TargetMode::Internal) {
                r.target = names.get(&r.target)?.clone();
            }
            files.push((names.get(old)?.clone(), f));
        }
        let (uri, inner) = match object.kind {
            Kind::Chart => {
                let kind = format!("{NS_R}/chart");
                let id = self.rel(&kind, parts.first()?, TargetMode::Internal);
                let c = dom::El::new("c:chart")
                    .a("xmlns:c", NS_CHART)
                    .a("xmlns:r", NS_R)
                    .a("r:id", id)
                    .done();
                (NS_CHART, c)
            }
            Kind::Diagram => {
                let mut el = dom::El::new("dgm:relIds")
                    .a("xmlns:dgm", NS_DIAGRAM)
                    .a("xmlns:r", NS_R);
                let kinds = [
                    ("r:dm", "diagramData"),
                    ("r:lo", "diagramLayout"),
                    ("r:qs", "diagramQuickStyle"),
                    ("r:cs", "diagramColors"),
                ];
                if parts.len() < kinds.len() {
                    return None;
                }
                for ((attr, kind), part) in kinds.iter().zip(&parts) {
                    let kind = format!("{NS_R}/{kind}");
                    el = el.a(attr, self.rel(&kind, part, TargetMode::Internal));
                }
                if let Some(drawing) = parts.get(4) {
                    let id = self.rel(REL_DIAGRAM_DRAWING, drawing, TargetMode::Internal);
                    let data = &mut files.iter_mut().find(|f| f.0 == parts[0])?.1;
                    let mut root = dom::parse(&data.data, "data").ok()?;
                    each_element(&mut root, &mut |e| {
                        if e.local() == "dataModelExt" {
                            for (_, v) in e.attrs.iter_mut().filter(|(k, _)| k == "relId") {
                                v.clone_from(&id);
                            }
                        }
                    });
                    data.data = dom::to_part_xml(&root);
                }
                (NS_DIAGRAM, el.done())
            }
        };
        self.files.extend(files);
        Some(
            dom::El::new("a:graphicData")
                .a("uri", uri)
                .child(inner)
                .done(),
        )
    }

    /// Add the shape `el`, whose relationships are those of part `owner` in `from`. `out`: it
    /// leaves this app. `false` when something of it is missing or cannot be on a clipboard; it is
    /// left out then.
    pub fn add(&mut self, el: XmlElement, owner: &str, from: &Source<'_>, out: bool) -> bool {
        let rels = (from.rels)(owner);
        let mut el = el;
        let before = self.clone_marks();
        if self.shape(&mut el, (owner, &rels), from, out, 0).is_some() {
            self.items.push(el);
            true
        } else {
            self.restore(before);
            self.left_out += 1;
            false
        }
    }

    fn clone_marks(&self) -> (BTreeSet<String>, usize) {
        (self.files.keys().cloned().collect(), self.rels.len())
    }

    /// Forget the parts of a shape that is left out.
    fn restore(&mut self, (files, rels): (BTreeSet<String>, usize)) {
        self.files.retain(|n, _| files.contains(n));
        self.pictures.retain(|_, n| files.contains(n));
        self.rels.truncate(rels);
    }

    fn shape(
        &mut self,
        el: &mut XmlElement,
        owner: (&str, &[Relationship]),
        from: &Source<'_>,
        out: bool,
        depth: usize,
    ) -> Option<()> {
        self.count += 1;
        if self.count > MAX_SHAPES || depth > MAX_GROUPS {
            return None;
        }
        match el.name.as_str() {
            "a:sp" | "a:pic" | "a:cxnSp" => self.names(el, owner, from, out),
            "a:grpSp" => {
                let mut kept = Vec::new();
                let mut shapes = 0;
                for c in std::mem::take(&mut el.children) {
                    let XmlNode::Element(mut e) = c else { continue };
                    if matches!(e.name.as_str(), "a:nvGrpSpPr" | "a:grpSpPr" | "a:extLst") {
                        self.names(&mut e, owner, from, out)?;
                    } else {
                        let before = self.clone_marks();
                        if self.shape(&mut e, owner, from, out, depth + 1).is_none() {
                            // What leaves goes whole: as a picture when this cannot be.
                            if out {
                                return None;
                            }
                            self.restore(before);
                            self.left_out += 1;
                            continue;
                        }
                        shapes += 1;
                    }
                    kept.push(XmlNode::Element(e));
                }
                el.children = kept;
                (shapes > 0).then_some(())
            }
            "a:graphicFrame" => {
                let data = child(child(el, "graphic")?, "graphicData")?;
                if data.attr("uri") == Some(TABLE) {
                    return self.names(el, owner, from, out);
                }
                let part = |id: &str| {
                    let r = owner.1.iter().find(|r| r.id == id)?;
                    (r.mode == TargetMode::Internal).then(|| resolve_target(owner.0, &r.target))
                };
                let object = object_of(data, &part, from, out)?;
                let data = self.object(&object)?;
                for c in &mut el.children {
                    match c {
                        XmlNode::Element(g) if g.local() == "graphic" => {
                            g.children = vec![XmlNode::Element(data.clone())];
                        }
                        XmlNode::Element(e) => self.names(e, owner, from, out)?,
                        XmlNode::Text(_) => {}
                    }
                }
                Some(())
            }
            _ => None,
        }
    }

    /// Give what `el` names its place in this drawing.
    fn names(
        &mut self,
        el: &mut XmlElement,
        owner: (&str, &[Relationship]),
        from: &Source<'_>,
        out: bool,
    ) -> Option<()> {
        // §21.1.2.3.5 hlinkClick: only an address on the web goes along, never a program, a
        // file or a sound.
        let click = |e: &XmlElement| {
            let r = owner
                .1
                .iter()
                .find(|r| Some(r.id.as_str()) == e.attr("r:id"))?;
            (r.mode == TargetMode::External
                && kind_of(&r.rel_type) == "hyperlink"
                && web_address(&r.target))
            .then(|| r.target.clone())
        };
        let mut children = std::mem::take(&mut el.children);
        children.retain_mut(|c| {
            let XmlNode::Element(e) = c else { return true };
            if matches!(e.local(), "hlinkClick" | "hlinkHover" | "hlinkMouseOver") {
                let Some(target) = click(e) else { return false };
                let id = self.rel(&format!("{NS_R}/hyperlink"), &target, TargetMode::External);
                e.children.clear();
                e.attrs.retain(|(k, _)| k == "tooltip" || k == "xmlns:r");
                e.attrs.push(("r:id".into(), id));
                return true;
            }
            // Another form of the picture (vector, or before its effects): the plain one stays.
            let extra = e.local() == "ext" && {
                let mut named = false;
                dom_find_refs(e, &mut |id| {
                    named |= !self.can_picture(id, owner, from);
                });
                named
            };
            !extra
        });
        el.children = children;
        if el.attrs.iter().any(|a| a.1 == NS_R && a.0 != "xmlns:r") {
            return None;
        }
        if !matches!(el.local(), "hlinkClick" | "hlinkHover" | "hlinkMouseOver") {
            let has = el.attr("r:embed").is_some_and(|v| !v.is_empty());
            if has {
                // §20.1.8.13 blip: the file it was taken from is not named.
                el.attrs.retain(|(k, _)| k != "r:link");
            }
            for (k, v) in el
                .attrs
                .iter_mut()
                .filter(|(k, v)| k.starts_with("r:") && !v.is_empty())
            {
                if k != "r:embed" {
                    return None;
                }
                let r = owner.1.iter().find(|r| r.id == *v)?;
                if r.mode != TargetMode::Internal {
                    return None;
                }
                let old = resolve_target(owner.0, &r.target);
                let data = (from.bytes)(&old)?;
                *v = self.picture(&old, &ext(&old), data)?;
            }
        }
        for c in &mut el.children {
            if let XmlNode::Element(e) = c {
                self.names(e, owner, from, out)?;
            }
        }
        Some(())
    }

    fn can_picture(&self, id: &str, owner: (&str, &[Relationship]), from: &Source<'_>) -> bool {
        let Some(r) = owner.1.iter().find(|r| r.id == id) else {
            return false;
        };
        let old = resolve_target(owner.0, &r.target);
        r.mode == TargetMode::Internal
            && PICTURES.iter().any(|p| p.0 == ext(&old))
            && (self.pictures.contains_key(&old) || (from.bytes)(&old).is_some())
    }

    /// The package. `theme` is the theme part of the document the shapes are in, `colors` its
    /// colour map (§20.1.6.8 clrMap: attribute and value), empty for the usual one.
    pub fn package(&self, theme: Option<&[u8]>, colors: &[(String, String)]) -> Option<Vec<u8>> {
        if self.items.is_empty() {
            return None;
        }
        let mut files = self.files.clone();
        let mut rels = self.rels.clone();
        if let Some(data) = theme.and_then(|t| clipboard_theme(t, colors)) {
            rels.push(Relationship {
                id: format!("rId{}", rels.len() + 1),
                rel_type: format!("{NS_R}/theme"),
                target: THEME.to_owned(),
                mode: TargetMode::Internal,
            });
            let content_type = "application/vnd.openxmlformats-officedocument.theme+xml".into();
            files.insert(
                THEME.into(),
                File {
                    data,
                    content_type,
                    rels: Vec::new(),
                },
            );
        }
        files.insert(
            DRAWING.into(),
            File {
                data: self.drawing(),
                content_type: "application/vnd.openxmlformats-officedocument.drawing+xml".into(),
                rels,
            },
        );
        let mut pkg = Package::new();
        // The defaults office programs write, then a type for each part.
        let types = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"{NS_CT}\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/></Types>"
        );
        pkg.put_part(bo_opc::CONTENT_TYPES, types.into_bytes());
        pkg.set_relationships(
            "/",
            &[Relationship {
                id: "rId1".into(),
                rel_type: format!("{NS_R}/drawing"),
                target: DRAWING.trim_start_matches('/').into(),
                mode: TargetMode::Internal,
            }],
        );
        for (name, f) in files {
            pkg.add_part(&name, &f.content_type, f.data).ok()?;
            if !f.rels.is_empty() {
                let rels: Vec<Relationship> = (f.rels.into_iter())
                    .map(|mut r| {
                        if r.mode == TargetMode::Internal {
                            r.target = relative(&name, &r.target);
                        }
                        r
                    })
                    .collect();
                pkg.set_relationships(&name, &rels);
            }
        }
        pkg.write().ok().filter(|b| b.len() <= MAX_BYTES)
    }

    fn drawing(&self) -> Vec<u8> {
        let el = dom::El::new;
        let [x, y, w, h] = self.bounds;
        let off = |n: &str, x: i64, y: i64| el(n).a("x", x).a("y", y).done();
        let size = |n: &str| el(n).a("cx", w.max(1)).a("cy", h.max(1)).done();
        let group = el("a:grpSpPr").child(
            el("a:xfrm")
                .child(off("a:off", 0, 0))
                .child(size("a:ext"))
                .child(off("a:chOff", x, y))
                .child(size("a:chExt"))
                .done(),
        );
        let mut canvas = el("lc:lockedCanvas")
            .a("xmlns:lc", NS_CANVAS)
            .child(
                el("a:nvGrpSpPr")
                    .child(el("a:cNvPr").a("id", 0).a("name", "").done())
                    .child(el("a:cNvGrpSpPr").done())
                    .done(),
            )
            .child(group.done());
        for i in &self.items {
            canvas = canvas.child(i.clone());
        }
        let root = el("a:graphic").a("xmlns:a", NS_A).a("xmlns:r", NS_R).child(
            el("a:graphicData")
                .a("uri", NS_CANVAS)
                .child(canvas.done())
                .done(),
        );
        dom::to_part_xml(&root.done())
    }
}

/// Every relationship id `el` and what is in it name.
fn dom_find_refs(el: &XmlElement, f: &mut dyn FnMut(&str)) {
    for (k, v) in &el.attrs {
        if k.starts_with("r:") && !v.is_empty() {
            f(v);
        }
    }
    for c in el.elements() {
        dom_find_refs(c, f);
    }
}

/// The chart or diagram a frame with `data` (§20.1.2.2.17 graphicData) shows; `part` gives the part
/// of a relationship of its owner.
pub(super) fn object_of(
    data: &XmlElement,
    part: &dyn Fn(&str) -> Option<String>,
    from: &Source<'_>,
    out: bool,
) -> Option<Object> {
    let (kind, parts) = match data.attr("uri")? {
        NS_CHART => {
            let c = child(data, "chart")?;
            (Kind::Chart, vec![part(c.attr("r:id")?)?])
        }
        NS_DIAGRAM => {
            let ids = child(data, "relIds")?;
            let mut parts = Vec::new();
            for k in ["r:dm", "r:lo", "r:qs", "r:cs"] {
                parts.push(part(ids.attr(k)?)?);
            }
            let model = dom::parse(&(from.bytes)(&parts[0])?, "data").ok()?;
            let mut id = None;
            dom_find(&model, "dataModelExt", &mut |e| {
                id = e.attr("relId").map(str::to_owned);
            });
            let drawing = id.and_then(|i| part(&i));
            parts.push(
                drawing
                    .filter(|d| (from.bytes)(d).is_some())
                    .unwrap_or_default(),
            );
            (Kind::Diagram, parts)
        }
        _ => return None,
    };
    let names: Vec<&str> = parts.iter().map(String::as_str).collect();
    Object::collect(kind, &names, from, out)
}

/// The shapes of a package from the clipboard; `None` when it is damaged, too large or holds none.
pub fn read_canvas(bytes: &[u8]) -> Option<Canvas> {
    let (pkg, main) = super::open(bytes, &LIMITS)?;
    let root = dom::parse(&pkg.part(&main)?.data, &main).ok()?;
    let mut canvas = None;
    dom_find(&root, "lockedCanvas", &mut |e| {
        canvas.get_or_insert_with(|| e.clone());
    });
    let canvas = canvas?;
    // Names with other prefixes than office programs write would not be understood.
    let mut plain = true;
    check_names(&root, &mut plain);
    if !plain {
        return None;
    }
    let from = Source {
        bytes: &|n| pkg.part(n).map(|p| p.data.clone()),
        rels: &|n| pkg.relationships(n).unwrap_or_default(),
    };
    let mut c = Canvas::default();
    let mut frames = 0;
    for e in canvas.elements() {
        match e.local() {
            "nvGrpSpPr" | "extLst" => {}
            "grpSpPr" => {
                let of = |n: &str, a: &str| {
                    let x = child(child(e, "xfrm")?, n)?;
                    dom::attr_int::<i64>(x, a)
                };
                let at = |n, a| of(n, a).filter(|v| v.abs() <= i64::from(i32::MAX));
                c.bounds = [
                    at("chOff", "x").unwrap_or(0),
                    at("chOff", "y").unwrap_or(0),
                    at("chExt", "cx").unwrap_or(0),
                    at("chExt", "cy").unwrap_or(0),
                ];
            }
            local => {
                frames += usize::from(local == "graphicFrame");
                if frames <= MAX_FRAMES {
                    c.add(e.clone(), &main, &from, false);
                }
            }
        }
    }
    c.theme = (from.rels)(&main)
        .iter()
        .find(|r| kind_of(&r.rel_type) == "theme" && r.mode == TargetMode::Internal)
        .and_then(|r| (from.bytes)(&resolve_target(&main, &r.target)));
    let known: BTreeSet<&str> = c.rels.iter().map(|r| r.id.as_str()).collect();
    let sound = c.items.iter().all(|i| refs_known(i, &known));
    (!c.items.is_empty() && sound).then_some(c)
}

fn check_names(el: &XmlElement, plain: &mut bool) {
    for (k, v) in &el.attrs {
        *plain &= !(k.starts_with("xmlns")
            && ((v == NS_A) != (k == "xmlns:a") || (v == NS_R) != (k == "xmlns:r")));
    }
    for c in el.elements() {
        check_names(c, plain);
    }
}
