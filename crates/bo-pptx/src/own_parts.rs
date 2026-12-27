//! Charts and diagrams of a deck live in parts of their own, which only one graphic frame may
//! use (ECMA-376 Part 1, §14.2.1 Chart Part, §14.2.4 Diagram Data Part): a copied frame needs
//! copies of its parts. A deck where two frames share one is refused as damaged, and an edit of
//! one of them would change the other too.

use crate::{parse_node, write_node};
use bo_model::slide::{Presentation, RawPart, Rel, ShapeNode, XmlElement, XmlNode};
use bo_opc::rels_part_name;
use std::collections::HashSet;

/// Last segment of a relationship type.
fn kind(rel_type: &str) -> &str {
    rel_type.rsplit('/').next().unwrap_or(rel_type)
}

/// The relationship leads to a part that belongs to one chart, diagram or object frame.
#[must_use]
pub fn is_frame_part(rel: &Rel) -> bool {
    !rel.external
        && matches!(
            kind(&rel.rel_type),
            "chart"
                | "chartEx"
                | "diagramData"
                | "diagramLayout"
                | "diagramQuickStyle"
                | "diagramColors"
                | "diagramDrawing"
                // An embedded object (§15.2.11 Embedded Package Part, §15.2.10).
                | "package"
                | "oleObject"
        )
}

/// Visit every attribute of an element tree.
fn walk_attrs(el: &mut XmlElement, f: &mut impl FnMut(&str, &mut String)) {
    for (k, v) in &mut el.attrs {
        f(k, v);
    }
    for c in &mut el.children {
        if let XmlNode::Element(e) = c {
            walk_attrs(e, f);
        }
    }
}

/// Relationship ids a node refers to (`r:embed`, `r:id`, `r:link`, …).
#[must_use]
pub fn rel_ids(n: &ShapeNode) -> Vec<String> {
    let mut el = write_node(n);
    let mut out = Vec::new();
    walk_attrs(&mut el, &mut |k, v| {
        if k.starts_with("r:") && !out.contains(v) {
            out.push(v.clone());
        }
    });
    out
}

/// Rewrite relationship ids of a node (`map`: old → new).
#[must_use]
pub fn remap_rels(n: &ShapeNode, map: &[(String, String)]) -> ShapeNode {
    if map.iter().all(|(a, b)| a == b) {
        return n.clone();
    }
    let mut el = write_node(n);
    walk_attrs(&mut el, &mut |k, v| {
        if k.starts_with("r:") {
            if let Some((_, new)) = map.iter().find(|(old, _)| old == v) {
                v.clone_from(new);
            }
        }
    });
    parse_node(&el)
}

/// Relative target of part `to` from part `from` (ECMA-376 Part 2, §9.3.4.4).
#[must_use]
pub fn relative_target(from: &str, to: &str) -> String {
    let from: Vec<&str> = from.trim_start_matches('/').split('/').collect();
    let dir = from.split_last().map_or(&[][..], |(_, d)| d);
    let target: Vec<&str> = to.trim_start_matches('/').split('/').collect();
    let common = (dir.iter().zip(&target))
        .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
        .count();
    let mut out: Vec<&str> = vec![".."; dir.len() - common];
    out.extend(&target[common..]);
    out.join("/")
}

/// First relationship id `rIdN` not in `rels`.
#[must_use]
pub fn free_rel_id(rels: &[Rel]) -> String {
    (1..=rels.len() + 1)
        .map(|n| format!("rId{n}"))
        .find(|id| rels.iter().all(|r| &r.id != id))
        .unwrap_or_default()
}

fn find<'a>(parts: &'a [RawPart], name: &str) -> Option<&'a RawPart> {
    parts.iter().find(|p| p.name.eq_ignore_ascii_case(name))
}

/// The relationship of the drawing a diagram data part names (`dsp:dataModelExt@relId`,
/// [MS-ODRAWXML] 2.6.1): it belongs to the slide, though no shape of the slide names it.
#[must_use]
pub fn drawing_rel<'a>(
    data: &Rel,
    owner: &str,
    rels: &'a [Rel],
    parts: &[RawPart],
) -> Option<&'a Rel> {
    if kind(&data.rel_type) != "diagramData" || data.external {
        return None;
    }
    let part = find(parts, &bo_opc::resolve_target(owner, &data.target))?;
    let id = crate::diagram::drawing_rel_id(&part.data, &part.name)?;
    (rels.iter()).find(|r| r.id == id && kind(&r.rel_type) == "diagramDrawing")
}

/// The parts of `parts` that the frame parts `rels` of `owner` lead to, with the parts these use
/// in turn (the workbook of a chart, its style and colours) and the `.rels` parts between them.
#[must_use]
pub fn reachable(owner: &str, rels: &[Rel], parts: &[RawPart]) -> Vec<RawPart> {
    let mut out: Vec<RawPart> = Vec::new();
    let mut open: Vec<String> = (rels.iter().filter(|r| is_frame_part(r)))
        .map(|r| bo_opc::resolve_target(owner, &r.target))
        .collect();
    while let Some(name) = open.pop() {
        if find(&out, &name).is_some() {
            continue;
        }
        let Some(p) = find(parts, &name) else {
            continue;
        };
        out.push(p.clone());
        if let Some(r) = find(parts, &rels_part_name(&p.name)) {
            out.push(r.clone());
            for c in bo_opc::parse_relationships(&r.data, &r.name).unwrap_or_default() {
                if c.mode == bo_opc::TargetMode::Internal {
                    open.push(bo_opc::resolve_target(&p.name, &c.target));
                }
            }
        }
    }
    out
}

/// Gives copied frames parts of their own.
pub struct Copier<'a> {
    /// The parts copied from.
    pub parts: &'a [RawPart],
    /// A new part name like an old one.
    pub name: &'a mut dyn FnMut(&str) -> String,
    /// The copies.
    pub new: Vec<RawPart>,
}

impl Copier<'_> {
    /// Copies the part `old` and what it uses; returns the new name.
    fn part(&mut self, old: &str, depth: u8) -> Option<String> {
        let p = find(self.parts, old)?;
        let name = (self.name)(&p.name);
        self.new.push(RawPart {
            name: name.clone(),
            ..p.clone()
        });
        if let Some(r) = find(self.parts, &rels_part_name(&p.name)).filter(|_| depth < 4) {
            let mut list = bo_opc::parse_relationships(&r.data, &r.name).unwrap_or_default();
            for c in &mut list {
                if c.mode != bo_opc::TargetMode::Internal {
                    continue;
                }
                let child = bo_opc::resolve_target(&p.name, &c.target);
                if let Some(n) = self.part(&child, depth + 1) {
                    c.target = relative_target(&name, &n);
                }
            }
            self.new.push(RawPart {
                name: rels_part_name(&name),
                content_type: r.content_type.clone(),
                data: bo_opc::relationships_to_xml(&list).into_bytes(),
            });
        }
        Some(name)
    }

    /// Copies the chart and diagram parts behind the relationships `ids` of `from` (a slide part
    /// and its relationships) for the slide part `owner`, whose relationships `rels` get the new
    /// ones. Returns the ids old → new.
    pub fn frames(
        &mut self,
        ids: &[String],
        from: (&str, &[Rel]),
        owner: &str,
        rels: &mut Vec<Rel>,
    ) -> Vec<(String, String)> {
        let mut map = Vec::new();
        for r in from.1 {
            if !ids.contains(&r.id) || !is_frame_part(r) {
                continue;
            }
            let drawing = drawing_rel(r, from.0, from.1, self.parts);
            let at = self.new.len();
            let Some(id) = self.rel(r, from.0, owner, rels) else {
                continue;
            };
            if let Some(d) = drawing {
                if let Some(new) = self.rel(d, from.0, owner, rels) {
                    if let Some(p) = self.new.get_mut(at) {
                        name_drawing(&mut p.data, &d.id, &new);
                    }
                }
            }
            map.push((r.id.clone(), id));
        }
        map
    }

    /// One relationship of [`Copier::frames`].
    fn rel(&mut self, r: &Rel, from: &str, owner: &str, rels: &mut Vec<Rel>) -> Option<String> {
        let name = self.part(&bo_opc::resolve_target(from, &r.target), 0)?;
        let id = free_rel_id(rels);
        rels.push(Rel {
            id: id.clone(),
            target: relative_target(owner, &name),
            ..r.clone()
        });
        Some(id)
    }

    /// Relationships of a copied slide: the same ids, with parts of their own.
    pub fn slide(&mut self, owner: &str, rels: &mut [Rel]) {
        // Its comments (§13.3.2) are its own as well.
        let own = |r: &Rel| is_frame_part(r) || (kind(&r.rel_type) == "comments" && !r.external);
        for r in rels.iter_mut().filter(|r| own(r)) {
            if let Some(n) = self.part(&bo_opc::resolve_target(owner, &r.target), 0) {
                r.target = relative_target(owner, &n);
            }
        }
    }
}

/// `dsp:dataModelExt@relId` of a diagram data part.
fn name_drawing(data: &mut Vec<u8>, old: &str, new: &str) {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let Some(at) = text.find("dataModelExt") else {
        return;
    };
    let tail = text[at..].replacen(&format!("relId=\"{old}\""), &format!("relId=\"{new}\""), 1);
    *data = format!("{}{tail}", &text[..at]).into_bytes();
}

/// A free part name like `old`: the next number, among the names `used` (lower case).
fn free_name(used: &mut HashSet<String>, old: &str) -> String {
    let (stem, ext) = old.rsplit_once('.').unwrap_or((old, "bin"));
    let stem = stem.trim_end_matches(|c: char| c.is_ascii_digit());
    let name = (1..=u32::MAX)
        .map(|n| format!("{stem}{n}.{ext}"))
        .find(|n| !used.contains(&n.to_ascii_lowercase()))
        .unwrap_or_default();
    used.insert(name.to_ascii_lowercase());
    name
}

/// The main parts of the frames in `nodes` that another frame before used already.
fn repeated(
    nodes: &[ShapeNode],
    owner: &str,
    rels: &[Rel],
    seen: &mut HashSet<String>,
    out: &mut Vec<Vec<usize>>,
    path: &mut Vec<usize>,
) {
    for (i, n) in nodes.iter().enumerate() {
        path.push(i);
        match n {
            ShapeNode::Group(g) => repeated(&g.children, owner, rels, seen, out, path),
            ShapeNode::Frame(_) | ShapeNode::Other(_) => {
                let ids = rel_ids(n);
                let main: Vec<String> = (rels.iter())
                    .filter(|r| {
                        ids.contains(&r.id)
                            && !r.external
                            && matches!(
                                kind(&r.rel_type),
                                "chart" | "chartEx" | "diagramData" | "package" | "oleObject"
                            )
                    })
                    .map(|r| bo_opc::resolve_target(owner, &r.target).to_ascii_lowercase())
                    .collect();
                if main.iter().any(|m| seen.contains(m)) {
                    out.push(path.clone());
                }
                seen.extend(main);
            }
            _ => {}
        }
        path.pop();
    }
}

fn node_at<'a>(nodes: &'a mut [ShapeNode], path: &[usize]) -> Option<&'a mut ShapeNode> {
    let (first, rest) = path.split_first()?;
    let n = nodes.get_mut(*first)?;
    if rest.is_empty() {
        return Some(n);
    }
    match n {
        ShapeNode::Group(g) => node_at(&mut g.children, rest),
        _ => None,
    }
}

/// `pres` with parts of its own for every chart and diagram frame that shares them with a frame
/// before it, as decks saved by earlier versions have; `None` when there is none.
pub(crate) fn separated(pres: &Presentation) -> Option<Presentation> {
    let frame = |s: &bo_model::slide::Slide| s.info.rels.iter().any(is_frame_part);
    let mut seen = HashSet::new();
    let mut todo = Vec::new();
    for (i, s) in pres.slides.iter().enumerate().filter(|(_, s)| frame(s)) {
        let mut paths = Vec::new();
        let (owner, rels) = (&s.info.part_name, &s.info.rels);
        repeated(
            &s.data.shapes,
            owner,
            rels,
            &mut seen,
            &mut paths,
            &mut Vec::new(),
        );
        todo.extend(paths.into_iter().map(|p| (i, p)));
    }
    if todo.is_empty() {
        return None;
    }
    let mut out = pres.clone();
    let mut used: HashSet<String> = (pres.parts.iter())
        .map(|p| p.name.to_ascii_lowercase())
        .collect();
    let mut name = |old: &str| free_name(&mut used, old);
    let mut copier = Copier {
        parts: &pres.parts,
        name: &mut name,
        new: Vec::new(),
    };
    for (i, path) in todo {
        let Some(s) = out.slides.get_mut(i) else {
            continue;
        };
        let owner = s.info.part_name.clone();
        let Some(n) = node_at(&mut s.data.shapes, &path) else {
            continue;
        };
        let from = s.info.rels.clone();
        let map = copier.frames(&rel_ids(n), (&owner, &from), &owner, &mut s.info.rels);
        *n = remap_rels(n, &map);
    }
    let new = copier.new;
    out.parts.extend(new);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(id: &str, kind: &str, target: &str) -> Rel {
        Rel {
            id: id.into(),
            rel_type: format!("http://x/{kind}"),
            target: target.into(),
            external: false,
        }
    }

    fn part(name: &str, data: &str) -> RawPart {
        RawPart {
            name: name.into(),
            content_type: Some("t".into()),
            data: data.as_bytes().to_vec(),
        }
    }

    fn node(xml: &str) -> ShapeNode {
        parse_node(&bo_drawingml::dom::parse(xml.as_bytes(), "/t").unwrap())
    }

    // ECMA-376 Part 1, §14.2.1, §14.2.4: two frames on one part are separated.
    #[test]
    fn frames_that_share_a_part_get_their_own() {
        let chart = r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="2" name="C"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm/><a:graphic><a:graphicData uri="c"><c:chart r:id="rId1"/></a:graphicData></a:graphic></p:graphicFrame>"#;
        let art = r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="3" name="D"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm/><a:graphic><a:graphicData uri="d"><dgm:relIds r:dm="rId2"/></a:graphicData></a:graphic></p:graphicFrame>"#;
        let mut pres = Presentation {
            parts: vec![
                part("/ppt/charts/chart1.xml", "<c/>"),
                part(
                    "/ppt/charts/_rels/chart1.xml.rels",
                    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://x/package" Target="../embeddings/Book1.xlsx"/></Relationships>"#,
                ),
                part("/ppt/embeddings/Book1.xlsx", "book"),
                part(
                    "/ppt/diagrams/data1.xml",
                    r#"<d><dsp:dataModelExt relId="rId3"/></d>"#,
                ),
                part("/ppt/diagrams/drawing1.xml", "<s/>"),
            ],
            ..Presentation::default()
        };
        let mut s = bo_model::slide::Slide::default();
        s.info.part_name = "/ppt/slides/slide1.xml".into();
        s.info.rels = vec![
            rel("rId1", "chart", "../charts/chart1.xml"),
            rel("rId2", "diagramData", "../diagrams/data1.xml"),
            rel("rId3", "diagramDrawing", "../diagrams/drawing1.xml"),
        ];
        s.data.shapes = vec![node(chart), node(art)];
        pres.slides.push(s);
        assert!(separated(&pres).is_none());

        pres.slides[0].data.shapes.extend([node(chart), node(art)]);
        let out = separated(&pres).unwrap();
        assert!(separated(&out).is_none(), "nothing is left to do");
        let s = &out.slides[0];
        assert_eq!(s.data.shapes[..2], pres.slides[0].data.shapes[..2]);
        let target = |id: &str| &s.info.rels.iter().find(|r| r.id == id).unwrap().target;
        let id = rel_ids(&s.data.shapes[2]).remove(0);
        assert_eq!(target(&id), "../charts/chart2.xml");
        let text = |n: &str| {
            String::from_utf8(
                find(&out.parts, n)
                    .unwrap_or_else(|| panic!("{n}"))
                    .data
                    .clone(),
            )
            .unwrap()
        };
        assert!(text("/ppt/charts/_rels/chart2.xml.rels").contains("../embeddings/Book2.xlsx"));
        assert_eq!(text("/ppt/embeddings/Book2.xlsx"), "book");
        // The drawing of the copied diagram is the one its data names.
        let id = rel_ids(&s.data.shapes[3]).remove(0);
        assert_eq!(target(&id), "../diagrams/data2.xml");
        let drawing = s.info.rels.last().unwrap();
        assert_eq!(drawing.target, "../diagrams/drawing2.xml");
        assert!(text("/ppt/diagrams/data2.xml").contains(&format!("relId=\"{}\"", drawing.id)));
        assert!(text("/ppt/diagrams/data1.xml").contains("relId=\"rId3\""));
    }
}
