//! [`Presentation`] → `.pptx` (ECMA-376 Part 1, §13.3 / §19).
//!
//! Modelled parts are regenerated from the model (opaque XML re-inserted at its
//! recorded position); relationships of those parts are kept, with the
//! structural ones (layout, master, theme, notes) re-targeted. Every other part
//! is copied byte-for-byte.

use crate::pml::{write_clr_map_ovr, write_csld, write_node};
use crate::read::{LAYOUT, MASTER, NOTES, PRES, SLD, TX_STYLES};
use crate::{rel_is, Result, REL_NS};
use bo_drawingml::dom::{self, El, Kids};
use bo_drawingml::text::write_list_style;
use bo_drawingml::theme::write_theme;
use bo_model::slide::{Attrs, Extra, Presentation, Rel, ShapeNode, SlideSize, XmlElement, XmlNode};
use bo_opc::{ContentTypes, Package, Relationship, TargetMode};
use std::collections::HashSet;

pub(crate) const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
pub(crate) const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub(crate) const NS_P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const CT_PML: &str = "application/vnd.openxmlformats-officedocument.presentationml.";

/// Relative reference from part `from` to part `to` (both absolute).
pub(crate) fn relative(from: &str, to: &str) -> String {
    let from_dir: Vec<&str> = from
        .trim_start_matches('/')
        .split('/')
        .collect::<Vec<_>>()
        .split_last()
        .map(|(_, d)| d.to_vec())
        .unwrap_or_default();
    let to_parts: Vec<&str> = to.trim_start_matches('/').split('/').collect();
    let common = from_dir
        .iter()
        .zip(&to_parts)
        .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
        .count();
    let mut out: Vec<&str> = vec![".."; from_dir.len() - common];
    out.extend_from_slice(&to_parts[common..]);
    out.join("/")
}

fn root_attrs(attrs: &Attrs) -> Attrs {
    if attrs.is_empty() {
        vec![
            ("xmlns:a".into(), NS_A.into()),
            ("xmlns:r".into(), NS_R.into()),
            ("xmlns:p".into(), NS_P.into()),
        ]
    } else {
        attrs.clone()
    }
}

/// Namespaces an application declares on the root of a part and uses in shapes far below
/// ([MS-ODRAWXML], [MS-PPTX], ECMA-376 Part 1, §22.1 and Part 3).
const PREFIXES: &[(&str, &str)] = &[
    (
        "a14",
        "http://schemas.microsoft.com/office/drawing/2010/main",
    ),
    (
        "a16",
        "http://schemas.microsoft.com/office/drawing/2014/main",
    ),
    (
        "c",
        "http://schemas.openxmlformats.org/drawingml/2006/chart",
    ),
    (
        "dgm",
        "http://schemas.openxmlformats.org/drawingml/2006/diagram",
    ),
    (
        "m",
        "http://schemas.openxmlformats.org/officeDocument/2006/math",
    ),
    (
        "mc",
        "http://schemas.openxmlformats.org/markup-compatibility/2006",
    ),
    (
        "p14",
        "http://schemas.microsoft.com/office/powerpoint/2010/main",
    ),
    (
        "p15",
        "http://schemas.microsoft.com/office/powerpoint/2012/main",
    ),
    ("v", "urn:schemas-microsoft-com:vml"),
    ("o", "urn:schemas-microsoft-com:office:office"),
];

/// A shape pasted from another slide may use a prefix that only the root of its old slide
/// declared: it is declared on this root too, or the part could not be read.
pub(crate) fn declare_prefixes(root: &mut XmlElement, roots: &[&Attrs]) {
    fn visit<'a>(el: &'a XmlElement, scope: &mut Vec<&'a str>, out: &mut Vec<&'a str>) {
        let depth = scope.len();
        scope.extend(el.attrs.iter().filter_map(|a| a.0.strip_prefix("xmlns:")));
        let names = std::iter::once(&el.name).chain(el.attrs.iter().map(|a| &a.0));
        let required = (el.attrs.iter())
            .filter(|a| a.0 == "Requires")
            .flat_map(|a| a.1.split_whitespace());
        for p in (names.filter_map(|n| Some(n.split_once(':')?.0))).chain(required) {
            if !matches!(p, "xmlns" | "xml") && !scope.contains(&p) && !out.contains(&p) {
                out.push(p);
            }
        }
        for c in &el.children {
            if let XmlNode::Element(e) = c {
                visit(e, scope, out);
            }
        }
        scope.truncate(depth);
    }
    let mut missing = Vec::new();
    visit(root, &mut Vec::new(), &mut missing);
    let new: Attrs = missing
        .into_iter()
        .filter_map(|p| {
            let key = format!("xmlns:{p}");
            let known = PREFIXES.iter().find(|x| x.0 == p).map(|x| x.1.to_owned());
            let ns = known.or_else(|| {
                let mut declared = roots.iter().flat_map(|r| r.iter());
                declared.find(|a| a.0 == key).map(|a| a.1.clone())
            })?;
            Some((key, ns))
        })
        .collect();
    root.attrs.extend(new);
}

/// §21.1.2.3.5 hlinkClick: a link to a custom show (§19.2.1.5) that was deleted, or stayed in the
/// deck the shape was copied from, does nothing any more; with it the presentation is refused.
fn retire_show_links(el: &mut XmlElement, shows: &HashSet<&str>) {
    for (k, v) in &mut el.attrs {
        let id = (v.strip_prefix("ppaction://customshow?id="))
            .filter(|_| k == "action")
            .map(|rest| rest.split('&').next().unwrap_or(rest));
        if id.is_some_and(|id| !shows.contains(id)) {
            *v = "ppaction://noaction".into();
        }
    }
    for c in &mut el.children {
        if let XmlNode::Element(e) = c {
            retire_show_links(e, shows);
        }
    }
}

/// Allocates unique part names and relationship ids.
struct Names {
    used: HashSet<String>,
}

impl Names {
    fn claim(&mut self, current: &str, pattern: &str) -> String {
        if !current.is_empty() && self.used.insert(current.to_ascii_lowercase()) {
            return current.to_owned();
        }
        for n in 1.. {
            let name = pattern.replace('#', &n.to_string());
            if self.used.insert(name.to_ascii_lowercase()) {
                return name;
            }
        }
        unreachable!("unbounded counter")
    }
}

fn next_rel_id(rels: &[Rel], used: &HashSet<String>) -> String {
    for n in 1.. {
        let id = format!("rId{n}");
        if !used.contains(&id) && rels.iter().all(|r| r.id != id) {
            return id;
        }
    }
    unreachable!("unbounded counter")
}

/// Point the (first) relationship of type `kind` at `target`; create it if missing.
fn set_rel(rels: &mut Vec<Rel>, kind: &str, target: String) -> String {
    if let Some(r) = rels.iter_mut().find(|r| rel_is(&r.rel_type, kind)) {
        r.target = target;
        r.external = false;
        return r.id.clone();
    }
    let id = next_rel_id(rels, &HashSet::new());
    rels.push(Rel {
        id: id.clone(),
        rel_type: format!("{REL_NS}{kind}"),
        target,
        external: false,
    });
    id
}

/// Structural relationship placement that keeps the original relationship
/// order: a relationship of type `kind` with id `want` is re-targeted in
/// place; otherwise a new one is appended. Returns the id used.
fn place_rel(
    rels: &mut Vec<Rel>,
    placed: &mut HashSet<String>,
    want: &str,
    kind: &str,
    target: String,
) -> String {
    if !want.is_empty() && !placed.contains(want) {
        if let Some(r) = rels
            .iter_mut()
            .find(|r| r.id == want && rel_is(&r.rel_type, kind))
        {
            r.target = target;
            r.external = false;
            placed.insert(want.to_owned());
            return want.to_owned();
        }
    }
    let id = if !want.is_empty() && !placed.contains(want) && rels.iter().all(|r| r.id != want) {
        want.to_owned()
    } else {
        next_rel_id(rels, placed)
    };
    placed.insert(id.clone());
    rels.push(Rel {
        id: id.clone(),
        rel_type: format!("{REL_NS}{kind}"),
        target,
        external: false,
    });
    id
}

/// Drop relationships of the given kinds that were not placed.
fn drop_unplaced(rels: &mut Vec<Rel>, placed: &HashSet<String>, kinds: &[&str]) {
    rels.retain(|r| placed.contains(&r.id) || !kinds.iter().any(|k| rel_is(&r.rel_type, k)));
}

fn put(pkg: &mut Package, name: &str, root: &bo_model::slide::XmlElement, rels: &[Rel]) {
    pkg.put_part(name, dom::to_part_xml(root));
    let r: Vec<Relationship> = rels
        .iter()
        .map(|r| Relationship {
            id: r.id.clone(),
            rel_type: r.rel_type.clone(),
            target: r.target.clone(),
            mode: if r.external {
                TargetMode::External
            } else {
                TargetMode::Internal
            },
        })
        .collect();
    if !r.is_empty() {
        pkg.set_relationships(name, &r);
    }
}

fn size_el(name: &str, s: &SlideSize) -> bo_model::slide::XmlElement {
    El::new(name)
        .a("cx", s.cx)
        .a("cy", s.cy)
        .opt("type", s.kind.as_ref())
        .done()
}

/// Fingerprint of what the preview of a deck shows: the first slide with what is behind it.
pub(crate) fn first_slide(pres: &Presentation, pkg: &Package) -> u64 {
    let Some(s) = pres.slides.first() else {
        return 0;
    };
    let layout = pres.layouts.get(s.layout);
    let master = layout.and_then(|l| pres.masters.get(l.master));
    let mut all = vec![dom::to_part_xml(&write_csld(&s.data))];
    all.extend(layout.map(|l| dom::to_part_xml(&write_csld(&l.data))));
    all.extend(master.map(|m| dom::to_part_xml(&write_csld(&m.data))));
    // Pictures, charts and diagrams of the slide.
    for r in s.info.rels.iter().filter(|r| !r.external) {
        let name = bo_opc::resolve_target(&s.info.part_name, &r.target);
        let kept = pres.part_data(&name).map(<[u8]>::to_vec);
        all.extend(kept.or_else(|| {
            let modelled = ["slideLayout", "notesSlide", "slide"];
            let shown = !modelled.iter().any(|k| rel_is(&r.rel_type, k));
            Some(pkg.part(&name).filter(|_| shown)?.data.clone())
        }));
    }
    bo_model::fingerprint(&all)
}

/// Fingerprint of the slides and their titles.
pub(crate) fn titles(pres: &Presentation) -> u64 {
    fn text(el: &XmlElement, out: &mut String) {
        if el.local() == "t" {
            out.push_str(&el.text());
        }
        el.elements().for_each(|c| text(c, out));
    }
    let title = |n: &ShapeNode| match n {
        ShapeNode::Shape(s) => (s.nv.placeholder.as_ref())
            .is_some_and(|p| matches!(p.kind.as_deref(), Some("title" | "ctrTitle"))),
        _ => false,
    };
    let mut out = String::new();
    for s in &pres.slides {
        for n in s.data.shapes.iter().filter(|n| title(n)) {
            text(&write_node(n), &mut out);
        }
        out.push_str(&format!("\n{}\n", s.slide_id));
    }
    bo_model::fingerprint(&out)
}

/// Write a presentation as `.pptx` bytes.
pub fn write_pptx(pres: &Presentation) -> Result<Vec<u8>> {
    // Two frames on one chart or diagram part: the file would be refused.
    let separated = crate::own_parts::separated(pres);
    let pres = separated.as_ref().unwrap_or(pres);
    let mut pkg = Package::new();
    let mut names = Names {
        used: pres
            .parts
            .iter()
            .map(|p| p.name.to_ascii_lowercase())
            .collect(),
    };
    for p in &pres.parts {
        pkg.put_part(&p.name, p.data.clone());
    }
    let mut ct = pkg.content_types().unwrap_or_else(|_| ContentTypes {
        defaults: vec![],
        overrides: vec![],
    });
    for (ext, t) in [
        (
            "rels",
            "application/vnd.openxmlformats-package.relationships+xml",
        ),
        ("xml", "application/xml"),
    ] {
        if !ct.defaults.iter().any(|(e, _)| e.eq_ignore_ascii_case(ext)) {
            ct.defaults.push((ext.into(), t.into()));
        }
    }
    let mut overrides: Vec<(String, String)> = Vec::new();
    // Parts added after reading (e.g. an inserted picture) carry their own
    // content type; declare it when the package does not (or not with that
    // type) yet (ECMA-376 Part 2, §10.1.2.2 Override). Parts read from a file always
    // match the existing declarations, so this changes nothing for them.
    for p in &pres.parts {
        if let Some(t) = &p.content_type {
            if ct.get(&p.name) != Some(t.as_str()) {
                overrides.push((p.name.clone(), t.clone()));
            }
        }
    }

    // Part names.
    let pres_name = names.claim(&pres.info.part_name, "/ppt/presentation.xml");
    // A deck has one notes master (§19.2.1.27 notesMasterIdLst); a notes slide of another one,
    // as two people adding the first notes at once leave it, has the deck refused.
    let notes_master = (pres.info.rels.iter())
        .find(|r| !r.external && rel_is(&r.rel_type, "notesMaster"))
        .map(|r| bo_opc::resolve_target(&pres_name, &r.target))
        .filter(|m| pres.part_data(m).is_some());
    let theme_names: Vec<String> = pres
        .themes
        .iter()
        .map(|t| names.claim(&t.info.part_name, "/ppt/theme/theme#.xml"))
        .collect();
    let master_names: Vec<String> = pres
        .masters
        .iter()
        .map(|m| names.claim(&m.info.part_name, "/ppt/slideMasters/slideMaster#.xml"))
        .collect();
    let layout_names: Vec<String> = pres
        .layouts
        .iter()
        .map(|l| names.claim(&l.info.part_name, "/ppt/slideLayouts/slideLayout#.xml"))
        .collect();
    let slide_names: Vec<String> = pres
        .slides
        .iter()
        .map(|s| names.claim(&s.info.part_name, "/ppt/slides/slide#.xml"))
        .collect();
    let notes_names: Vec<Option<String>> = pres
        .slides
        .iter()
        .map(|s| {
            s.notes
                .as_ref()
                .map(|n| names.claim(&n.info.part_name, "/ppt/notesSlides/notesSlide#.xml"))
        })
        .collect();

    // Package relationships for a presentation built from scratch.
    if pkg.part(&bo_opc::rels_part_name("/")).is_none() {
        pkg.set_relationships(
            "/",
            &[Relationship {
                id: "rId1".into(),
                rel_type: bo_opc::REL_OFFICE_DOCUMENT.into(),
                target: pres_name.trim_start_matches('/').into(),
                mode: TargetMode::Internal,
            }],
        );
    }

    // Themes.
    for (t, name) in pres.themes.iter().zip(&theme_names) {
        pkg.put_part(name, write_theme(t));
        if !t.info.rels.is_empty() {
            put_rels(&mut pkg, name, &t.info.rels);
        }
        overrides.push((
            name.clone(),
            "application/vnd.openxmlformats-officedocument.theme+xml".into(),
        ));
    }

    // §19.2.1.27 sldMasterId / §19.3.1.41 sldLayoutId: ids of masters and layouts
    // share one space (≥ 2 147 483 648, unique in the package); new ones (0) are
    // allocated above every id in use, so imported masters never clash.
    let mut next_global = pres
        .masters
        .iter()
        .flat_map(|m| std::iter::once(m.master_id).chain(m.layouts.iter().map(|l| l.id)))
        .max()
        .unwrap_or(0)
        .max(2_147_483_647)
        .saturating_add(1);
    let mut master_ids: Vec<u32> = Vec::with_capacity(pres.masters.len());
    for m in &pres.masters {
        if m.master_id == 0 {
            master_ids.push(next_global);
            next_global = next_global.saturating_add(1);
        } else {
            master_ids.push(m.master_id);
        }
    }

    let roots: Vec<&Attrs> = (pres.slides.iter().map(|s| &s.info.root_attrs))
        .chain(pres.layouts.iter().map(|l| &l.info.root_attrs))
        .chain(pres.masters.iter().map(|m| &m.info.root_attrs))
        .collect();

    let shows: HashSet<&str> = (pres.extra.iter())
        .filter(|x| x.xml.local() == "custShowLst")
        .flat_map(|x| x.xml.elements())
        .filter_map(|show| show.attr("id"))
        .collect();

    // Masters.
    for (mi, (m, name)) in pres.masters.iter().zip(&master_names).enumerate() {
        let mut rels: Vec<Rel> = m.info.rels.clone();
        if let Some(tn) = theme_names.get(m.theme) {
            set_rel(&mut rels, "theme", relative(name, tn));
        }
        let mut lst = El::new("p:sldLayoutIdLst");
        let mut placed: HashSet<String> = HashSet::new();
        // Layouts owned by this master: the recorded list, plus layouts pointing here.
        let mut layout_refs = m.layouts.clone();
        for (li, l) in pres.layouts.iter().enumerate() {
            if l.master == mi && !layout_refs.iter().any(|r| r.layout == li) {
                layout_refs.push(bo_model::slide::LayoutRef {
                    layout: li,
                    id: 0,
                    rel_id: String::new(),
                });
            }
        }
        for lr in &layout_refs {
            let Some(ln) = layout_names.get(lr.layout) else {
                continue;
            };
            let rid = place_rel(
                &mut rels,
                &mut placed,
                &lr.rel_id,
                "slideLayout",
                relative(name, ln),
            );
            let id = if lr.id == 0 {
                next_global = next_global.saturating_add(1);
                next_global - 1
            } else {
                lr.id
            };
            lst = lst.child(El::new("p:sldLayoutId").a("id", id).a("r:id", rid).done());
        }
        drop_unplaced(&mut rels, &placed, &["slideLayout"]);
        let mut tk = Kids::new(TX_STYLES);
        let ts = &m.text_styles;
        tk.push_opt(
            ts.title
                .as_ref()
                .map(|s| write_list_style(s, "p:titleStyle")),
        );
        tk.push_opt(ts.body.as_ref().map(|s| write_list_style(s, "p:bodyStyle")));
        tk.push_opt(
            ts.other
                .as_ref()
                .map(|s| write_list_style(s, "p:otherStyle")),
        );
        tk.extras(&ts.extra);
        let mut k = Kids::new(MASTER);
        k.push(write_csld(&m.data));
        k.push(El::new("p:clrMap").rest(&m.clr_map).done());
        k.push(lst.done());
        k.push(tk.build(El::new("p:txStyles")));
        k.extras(&m.extra);
        let mut root = k.build(El::new("p:sldMaster").rest(&root_attrs(&m.info.root_attrs)));
        declare_prefixes(&mut root, &roots);
        retire_show_links(&mut root, &shows);
        put(&mut pkg, name, &root, &rels);
        overrides.push((name.clone(), format!("{CT_PML}slideMaster+xml")));
    }

    // Layouts.
    for (l, name) in pres.layouts.iter().zip(&layout_names) {
        let mut rels = l.info.rels.clone();
        if let Some(mn) = master_names.get(l.master) {
            set_rel(&mut rels, "slideMaster", relative(name, mn));
        }
        let mut k = Kids::new(LAYOUT);
        k.push(write_csld(&l.data));
        k.push_opt(l.clr_map_ovr.as_ref().map(write_clr_map_ovr));
        k.extras(&l.extra);
        let mut root = k.build(
            El::new("p:sldLayout")
                .rest(&root_attrs(&l.info.root_attrs))
                .opt("type", l.kind.as_ref())
                .optb("showMasterSp", l.show_master_sp),
        );
        declare_prefixes(&mut root, &roots);
        retire_show_links(&mut root, &shows);
        put(&mut pkg, name, &root, &rels);
        overrides.push((name.clone(), format!("{CT_PML}slideLayout+xml")));
    }

    // Slides and notes.
    for ((s, name), notes_name) in pres.slides.iter().zip(&slide_names).zip(&notes_names) {
        let mut rels = s.info.rels.clone();
        if let Some(ln) = layout_names.get(s.layout) {
            set_rel(&mut rels, "slideLayout", relative(name, ln));
        }
        match (&s.notes, notes_name) {
            (Some(n), Some(nn)) => {
                set_rel(&mut rels, "notesSlide", relative(name, nn));
                let mut nrels = n.info.rels.clone();
                set_rel(&mut nrels, "slide", relative(nn, name));
                if let Some(m) = &notes_master {
                    let same = |r: &Rel| {
                        rel_is(&r.rel_type, "notesMaster")
                            && bo_opc::resolve_target(nn, &r.target).eq_ignore_ascii_case(m)
                    };
                    if !nrels.iter().any(same) {
                        set_rel(&mut nrels, "notesMaster", relative(nn, m));
                    }
                }
                let mut k = Kids::new(NOTES);
                k.push(write_csld(&n.data));
                k.push_opt(n.clr_map_ovr.as_ref().map(write_clr_map_ovr));
                k.extras(&n.extra);
                let root = k.build(El::new("p:notes").rest(&root_attrs(&n.info.root_attrs)));
                put(&mut pkg, nn, &root, &nrels);
                overrides.push((nn.clone(), format!("{CT_PML}notesSlide+xml")));
            }
            _ => rels.retain(|r| !rel_is(&r.rel_type, "notesSlide")),
        }
        let mut k = Kids::new(SLD);
        k.push(write_csld(&s.data));
        k.push_opt(s.clr_map_ovr.as_ref().map(write_clr_map_ovr));
        if let Some(t) = &s.transition {
            k.extras(&[crate::anim::write_transition(t)]);
        }
        if let Some(x) = s.timing.as_ref().and_then(crate::anim::write_timing) {
            k.extras(&[x]);
        }
        k.extras(&s.extra);
        let mut root = k.build(
            El::new("p:sld")
                .rest(&root_attrs(&s.info.root_attrs))
                .optb("show", s.show),
        );
        declare_prefixes(&mut root, &roots);
        retire_show_links(&mut root, &shows);
        put(&mut pkg, name, &root, &rels);
        overrides.push((name.clone(), format!("{CT_PML}slide+xml")));
    }

    // presentation.xml
    let mut rels: Vec<Rel> = pres.info.rels.clone();
    let mut placed: HashSet<String> = HashSet::new();
    let mut claim = |rels: &mut Vec<Rel>, want: &str, kind: &str, target: String| -> String {
        place_rel(rels, &mut placed, want, kind, target)
    };
    let mut mlst = El::new("p:sldMasterIdLst");
    for ((m, mn), &id) in pres.masters.iter().zip(&master_names).zip(&master_ids) {
        let rid = claim(
            &mut rels,
            &m.pres_rel_id,
            "slideMaster",
            relative(&pres_name, mn),
        );
        mlst = mlst.child(El::new("p:sldMasterId").a("id", id).a("r:id", rid).done());
    }
    let mut slst = El::new("p:sldIdLst");
    let mut slide_rids: HashSet<String> = HashSet::new();
    let mut next_slide_id =
        256_u32.max(pres.slides.iter().map(|s| s.slide_id).max().unwrap_or(0) + 1);
    for (s, sn) in pres.slides.iter().zip(&slide_names) {
        let rid = claim(&mut rels, &s.pres_rel_id, "slide", relative(&pres_name, sn));
        slide_rids.insert(rid.clone());
        let id = if s.slide_id == 0 {
            next_slide_id += 1;
            next_slide_id - 1
        } else {
            s.slide_id
        };
        slst = slst.child(El::new("p:sldId").a("id", id).a("r:id", rid).done());
    }
    drop_unplaced(&mut rels, &placed, &["slide", "slideMaster"]);
    let mut k = Kids::new(PRES);
    k.push(mlst.done());
    if !pres.slides.is_empty() {
        k.push(slst.done());
    }
    let mut slide_size = pres.slide_size.clone();
    if slide_size.cx == 0 || slide_size.cy == 0 {
        // §19.2.1.39: default 16:9 (12 192 000 × 6 858 000 EMU) for new decks.
        slide_size = SlideSize {
            cx: 12_192_000,
            cy: 6_858_000,
            kind: None,
        };
    }
    k.push(size_el("p:sldSz", &slide_size));
    let notes_size = if pres.notes_size.cx == 0 {
        SlideSize {
            cx: 6_858_000,
            cy: 9_144_000,
            kind: None,
        }
    } else {
        pres.notes_size.clone()
    };
    k.push(size_el("p:notesSz", &notes_size));
    k.push_opt(
        pres.default_text_style
            .as_deref()
            .map(|s| write_list_style(s, "p:defaultTextStyle")),
    );
    match prune_custom_shows(&pres.extra, &slide_rids) {
        Some(extra) => k.extras(&extra),
        None => k.extras(&pres.extra),
    }
    let root = k.build(El::new("p:presentation").rest(&root_attrs(&pres.info.root_attrs)));
    put(&mut pkg, &pres_name, &root, &rels);
    if ct.get(&pres_name).is_none() {
        overrides.push((pres_name.clone(), format!("{CT_PML}presentation.main+xml")));
    }

    // Content types: keep existing overrides (e.g. macro-enabled main type),
    // add missing ones, drop overrides of parts that no longer exist.
    for (n, t) in overrides {
        if ct.get(&n) != Some(t.as_str()) && !(n == pres_name && ct.get(&n).is_some()) {
            ct.set_override(&n, &t);
        }
    }
    let present: HashSet<String> = pkg
        .parts()
        .iter()
        .map(|p| p.name.to_ascii_lowercase())
        .collect();
    ct.overrides
        .retain(|(n, _)| present.contains(&n.to_ascii_lowercase()));
    pkg.set_content_types(&ct);
    // What was deleted does not go along unseen, nor a picture or list of what was there.
    let was = &pres.as_read;
    if was.preview.is_some_and(|p| p != first_slide(pres, &pkg)) {
        bo_opc::links::drop_preview(&mut pkg)?;
    }
    if was.titles.is_some_and(|t| t != titles(pres)) {
        bo_opc::links::drop_titles(&mut pkg);
    }
    bo_opc::links::drop_unused(was, &mut pkg)?;
    bo_opc::chart_style::complete(&mut pkg)?;
    Ok(pkg.write()?)
}

/// §19.2.1.7 custShowLst: leave out references (§19.2.1.33 sld r:id) to slides no
/// longer in the deck — an r:id must name a relationship of the part (ECMA-376
/// Part 2, §9.3). `None` when nothing is dropped (the list is written as read).
fn prune_custom_shows(extra: &[Extra], slide_rids: &HashSet<String>) -> Option<Vec<Extra>> {
    let is_rid = |k: &str| k.ends_with(":id") && !k.starts_with("xmlns");
    let dangling = |e: &bo_model::slide::XmlElement| {
        e.local() == "sld"
            && e.attrs
                .iter()
                .any(|(k, v)| is_rid(k) && !slide_rids.contains(v))
    };
    let i = extra.iter().position(|x| x.xml.local() == "custShowLst")?;
    let any = extra[i].xml.elements().any(|show| {
        show.elements()
            .filter(|l| l.local() == "sldLst")
            .any(|l| l.elements().any(dangling))
    });
    if !any {
        return None;
    }
    let mut out = extra.to_vec();
    for show in &mut out[i].xml.children {
        let XmlNode::Element(show) = show else {
            continue;
        };
        for l in &mut show.children {
            let XmlNode::Element(l) = l else { continue };
            if l.local() == "sldLst" {
                l.children
                    .retain(|n| !matches!(n, XmlNode::Element(e) if dangling(e)));
            }
        }
    }
    Some(out)
}

fn put_rels(pkg: &mut Package, name: &str, rels: &[Rel]) {
    let r: Vec<Relationship> = rels
        .iter()
        .map(|r| Relationship {
            id: r.id.clone(),
            rel_type: r.rel_type.clone(),
            target: r.target.clone(),
            mode: if r.external {
                TargetMode::External
            } else {
                TargetMode::Internal
            },
        })
        .collect();
    pkg.set_relationships(name, &r);
}

#[cfg(test)]
mod tests {
    use super::{declare_prefixes, relative, retire_show_links};

    #[test]
    fn links_to_shows_that_are_gone_do_nothing() {
        let link = |action: &str| {
            format!(r#"<p:sld><a:hlinkClick r:id="" action="ppaction://{action}"/></p:sld>"#)
        };
        let parse = |x: &str| bo_drawingml::dom::parse(x.as_bytes(), "/t").unwrap();
        for (action, after) in [
            ("customshow?id=0&amp;return=true", "noaction"),
            ("customshow?id=1", "customshow?id=1"),
            (
                "hlinkshowjump?jump=nextslide",
                "hlinkshowjump?jump=nextslide",
            ),
        ] {
            let mut root = parse(&link(action));
            retire_show_links(&mut root, &["1"].into());
            assert_eq!(root, parse(&link(after)));
        }
    }

    #[test]
    fn prefixes_of_pasted_shapes_are_declared() {
        let xml = r#"<p:sld xmlns:p="p"><p:sp x:k="1"><a14:m/></p:sp><q:own xmlns:q="q"><q:in/></q:own></p:sld>"#;
        let mut root = bo_drawingml::dom::parse(xml.as_bytes(), "/t").unwrap();
        let other = vec![("xmlns:x".to_owned(), "urn:x".to_owned())];
        declare_prefixes(&mut root, &[&other]);
        let names: Vec<&str> = root.attrs.iter().map(|a| a.0.as_str()).collect();
        assert_eq!(names, ["xmlns:p", "xmlns:x", "xmlns:a14"]);
    }

    #[test]
    fn relative_paths() {
        assert_eq!(
            relative(
                "/ppt/slides/slide1.xml",
                "/ppt/slideLayouts/slideLayout2.xml"
            ),
            "../slideLayouts/slideLayout2.xml"
        );
        assert_eq!(
            relative("/ppt/presentation.xml", "/ppt/slides/slide1.xml"),
            "slides/slide1.xml"
        );
        assert_eq!(
            relative("/ppt/slides/slide1.xml", "/ppt/slides/slide2.xml"),
            "slide2.xml"
        );
    }
}
