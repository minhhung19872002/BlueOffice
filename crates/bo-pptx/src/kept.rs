//! Objects a `.ppt` shows as a picture and keeps in newer terms beside it: the `metroBlob` of the
//! picture ([MS-ODRAW] §2.3.2.23) is a small package with the shape, the diagram or the ink the
//! picture stands for. The object goes to the slide with the parts it names.

use crate::build::Rels;
use bo_drawingml::dom;
use bo_model::slide::{XmlElement, XmlNode};
use bo_opc::{resolve_target, Limits, Package};
use std::collections::HashMap;

const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";

/// The element of the package in `blob`: its part, the last word of the relationship naming it
/// (`shapeXml`, `pictureXml`, `graphicFrameDoc`, `inkXml`) and the element.
fn main_part(pkg: &Package) -> Option<(String, String, XmlElement)> {
    pkg.relationships("/").ok()?.iter().find_map(|r| {
        let kind = r.rel_type.rsplit('/').next()?;
        if !matches!(
            kind,
            "shapeXml" | "pictureXml" | "graphicFrameDoc" | "inkXml"
        ) {
            return None;
        }
        let part = resolve_target("/", &r.target);
        let el = dom::parse(&pkg.part(&part)?.data, &part).ok()?;
        Some((part, kind.to_owned(), el))
    })
}

fn each(el: &mut XmlElement, f: &mut impl FnMut(&mut XmlElement)) {
    f(el);
    for c in &mut el.children {
        if let XmlNode::Element(c) = c {
            each(c, f);
        }
    }
}

/// Where the element is (§20.1.7.6 xfrm: off and ext, the first of each).
fn frame(el: &mut XmlElement) -> Option<[i64; 4]> {
    let (mut off, mut ext) = (None, None);
    each(el, &mut |e| {
        let num = |n: &str| dom::attr_int::<i64>(e, n);
        match e.local() {
            "off" if off.is_none() => off = num("x").zip(num("y")),
            "ext" if ext.is_none() => ext = num("cx").zip(num("cy")),
            _ => {}
        }
    });
    let ((x, y), (cx, cy)) = off.zip(ext)?;
    Some([x, y, cx, cy])
}

/// The object is where its picture is: an application that knows nothing of the package may have
/// moved the picture or put another in its place. The two differ by what effects add around it.
fn is_there(own: [i64; 4], pic: [i64; 4]) -> bool {
    (0..2).all(|i| {
        let (at, size) = (pic[i], pic[i + 2].max(1));
        let middle = own[i].saturating_add(own[i + 2] / 2);
        let near = size / 4 + 12_700;
        middle.saturating_sub(at.saturating_add(size / 2)).abs() <= near
            && own[i + 2] <= size.saturating_mul(2).saturating_add(25_400)
            && size <= own[i + 2].saturating_mul(3).saturating_add(914_400)
    })
}

/// The box the picture of the object was written with: that of the object and what its effects
/// added on each side (`a:downRevStg/a:preciseEffectOffsets`, a part beside the object; fractions
/// `n`/`d` whose `d` is the width or the height). The sides added to ink can be far off, by as much
/// as the coordinates of its strokes, and yet the picture was not moved.
fn written_at(pkg: &Package, own: [i64; 4]) -> Option<[i64; 4]> {
    let part = (pkg.relationships("/").ok()?.iter())
        .find(|r| r.rel_type.rsplit('/').next() == Some("downRev"))
        .map(|r| resolve_target("/", &r.target))?;
    let mut el = dom::parse(&pkg.part(&part)?.data, &part).ok()?;
    let mut sides = [None; 4];
    each(&mut el, &mut |e| {
        let i = match e.local() {
            "l" => 0,
            "t" => 1,
            "r" => 2,
            "b" => 3,
            _ => return,
        };
        let num = |n: &str| dom::attr_int::<i64>(e, n);
        sides[i] = num("n").zip(num("d")).and_then(|(n, d)| {
            let side = i128::from(n) * i128::from(own[2 + i % 2]);
            i64::try_from(side.checked_div(d.into())?).ok()
        });
    });
    let [l, t, r, b] = [sides[0]?, sides[1]?, sides[2]?, sides[3]?];
    Some([
        own[0].checked_add(l)?,
        own[1].checked_add(t)?,
        own[2].checked_add(r)?.checked_sub(l)?,
        own[3].checked_add(b)?.checked_sub(t)?,
    ])
}

/// The two boxes are the same but for the rounding of a `.ppt`, whose unit is 1/576 of an inch.
fn is_same(a: [i64; 4], b: [i64; 4]) -> bool {
    (a.iter().zip(b)).all(|(a, b)| a.saturating_sub(b).unsigned_abs() <= 2 * 914_400 / 576)
}

/// The kinds of parts an object may name; anything else stays behind.
fn is_known(ty: &str) -> bool {
    matches!(
        ty.rsplit('/').next(),
        Some(
            "image"
                | "customXml"
                | "diagramData"
                | "diagramLayout"
                | "diagramQuickStyle"
                | "diagramColors"
                | "diagramDrawing"
        )
    )
}

/// Copies the part `name` of `from` with the parts it names itself; returns where it went.
fn copy(
    from: &Package,
    name: &str,
    n: usize,
    pkg: &mut Package,
    types: &mut Vec<(String, String)>,
    done: &mut HashMap<String, String>,
    depth: usize,
) -> Option<String> {
    if let Some(to) = done.get(name) {
        return Some(to.clone());
    }
    let part = from.part(name)?;
    let mut segs = name.rsplit('/');
    let (file, dir) = (segs.next()?, segs.next().filter(|d| !d.is_empty())?);
    let to = format!("/ppt/{dir}/kept{n}_{file}");
    done.insert(name.to_owned(), to.clone());
    pkg.put_part(&to, part.data.clone());
    if let Some(t) = from.content_types().ok()?.get(name) {
        // The type PowerPoint gives ink in the package is that of any XML part.
        let t = if dir == "ink" {
            "application/inkml+xml"
        } else {
            t
        };
        types.push((to.clone(), t.to_owned()));
    }
    let mut rels = from.relationships(name).unwrap_or_default();
    rels.retain(|r| r.mode == bo_opc::TargetMode::Internal && is_known(&r.rel_type));
    if depth < 4 && !rels.is_empty() {
        for r in &mut rels {
            let target = resolve_target(name, &r.target);
            r.target = copy(from, &target, n, pkg, types, done, depth + 1)?;
        }
        pkg.set_relationships(&to, &rels);
    }
    Some(to)
}

/// The first element called `name` in `el`, itself included.
fn first<'a>(el: &'a XmlElement, name: &str) -> Option<&'a XmlElement> {
    if el.local() == name {
        return Some(el);
    }
    el.children.iter().find_map(|c| match c {
        XmlNode::Element(c) => first(c, name),
        XmlNode::Text(_) => None,
    })
}

/// The links of a shape (§20.1.2.2.8 cNvPr: hlinkClick, hlinkHover).
fn links(plain: &XmlElement) -> Vec<XmlNode> {
    let own = first(plain, "cNvPr").map_or(&[][..], |e| &e.children);
    own.iter()
        .filter(|c| matches!(c, XmlNode::Element(c) if c.local().starts_with("hlink")))
        .cloned()
        .collect()
}

/// Puts the paragraphs of `plain` in the text of `el`: the package has `_` for every letter.
fn words(el: &mut XmlElement, plain: &XmlElement) {
    let is_text = |c: &XmlNode| matches!(c, XmlNode::Element(c) if c.name == "a:p");
    let Some(own) = first(plain, "txBody") else {
        return;
    };
    let text: Vec<XmlNode> = own
        .children
        .iter()
        .filter(|c| is_text(c))
        .cloned()
        .collect();
    each(el, &mut |e| {
        if e.local() == "txBody" && !text.is_empty() {
            e.children.retain(|c| !is_text(c));
            e.children.extend(text.iter().cloned());
        }
    });
}

/// The object in `blob` as an element of a slide with the shape id and at the place given, its parts put in `pkg` as
/// number `n` with their content types in `types` and its relationships in `rels`. The place is
/// that of its picture, `picture`: the element of the picture, for readers without ink. `None`: there is
/// no such object or it is not what the picture shows; the picture is all there is then.
pub(crate) fn write(
    blob: &[u8],
    (id, pic): (u32, [i64; 4]),
    picture: &str,
    n: usize,
    pkg: &mut Package,
    rels: &mut Rels,
    types: &mut Vec<(String, String)>,
) -> Option<String> {
    let limits = Limits {
        max_total_size: 64 << 20,
        ..Limits::default()
    };
    let from = Package::read(blob, &limits).ok()?;
    let (part, kind, mut el) = main_part(&from)?;
    let own = frame(&mut el)?;
    if !is_there(own, pic) && !written_at(&from, own).is_some_and(|at| is_same(at, pic)) {
        return None;
    }
    if kind == "graphicFrameDoc" {
        // §19.3.1.21 graphicFrame.
        "p:graphicFrame".clone_into(&mut el.name);
    }
    let mut ids = HashMap::new();
    let mut done = HashMap::new();
    for r in from.relationships(&part).ok()? {
        if r.mode != bo_opc::TargetMode::Internal || !is_known(&r.rel_type) {
            continue;
        }
        let target = resolve_target(&part, &r.target);
        let to = copy(&from, &target, n, pkg, types, &mut done, 0)?;
        let rid = format!("rId{}", rels.len() + 1);
        rels.push((
            rid.clone(),
            r.rel_type.clone(),
            format!("..{}", to.strip_prefix("/ppt")?),
        ));
        ids.insert(r.id, rid);
    }
    // The data of a diagram names its drawing by the relationship of the slide
    // ([MS-ODRAWXML] dataModelExt@relId).
    for to in done.values().filter(|t| t.contains("_data")) {
        let data = &pkg.part(to)?.data;
        if let Ok(mut x) = dom::parse(data, to) {
            each(&mut x, &mut |e| {
                if e.local() == "dataModelExt" {
                    for (k, v) in &mut e.attrs {
                        if let Some(own) = ids.get(v).filter(|_| k == "relId") {
                            v.clone_from(own);
                        }
                    }
                }
            });
            let xml = dom::to_part_xml(&x);
            pkg.put_part(to, xml);
        }
    }
    let plain = dom::parse(picture.as_bytes(), "shape").ok();
    let mut named = true;
    each(&mut el, &mut |e| {
        let own = e.local() == "cNvPr" && std::mem::take(&mut named);
        e.attrs.retain_mut(|(k, v)| {
            if own && k == "id" {
                *v = id.to_string();
            }
            if !k.starts_with("r:") {
                return true;
            }
            // What names a part left behind goes with it.
            ids.get(v).map(|own| v.clone_from(own)).is_some()
        });
        // Links are read from the records.
        e.children
            .retain(|c| !matches!(c, XmlNode::Element(c) if c.local().starts_with("hlink")));
    });
    // What the records say is put in last: its relationships are those of the slide already.
    if let Some(p) = &plain {
        if kind == "shapeXml" {
            words(&mut el, p);
        }
        let (links, mut done) = (links(p), false);
        each(&mut el, &mut |e| {
            if e.local() == "cNvPr" && !std::mem::replace(&mut done, true) {
                // §20.1.2.2.8 cNvPr: the links are first.
                e.children.splice(0..0, links.iter().cloned());
            }
        });
    }
    let mut xml = String::new();
    dom::write_element(&el, &mut xml);
    if kind == "inkXml" {
        // ECMA-376 Part 3, §10.2.1: the picture for readers without [MS-PPTX] p14 ink.
        return Some(format!(
            r#"<mc:AlternateContent xmlns:mc="{MC}"><mc:Choice xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main" Requires="p14">{xml}</mc:Choice><mc:Fallback>{picture}</mc:Fallback></mc:AlternateContent>"#
        ));
    }
    Some(xml)
}

#[cfg(test)]
mod tests {
    use super::*;

    const O: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

    fn package(kind: &str, main: &str, parts: &[(&str, &str, &str)]) -> Vec<u8> {
        let mut p = Package::new();
        p.put_part("/drs/main.xml", main.as_bytes().to_vec());
        let rels = |list: &[(String, String)]| {
            let mut s = String::from(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
            );
            for (i, (ty, target)) in list.iter().enumerate() {
                s += &format!(
                    r#"<Relationship Id="rId{}" Type="{ty}" Target="{target}"/>"#,
                    i + 1
                );
            }
            (s + "</Relationships>").into_bytes()
        };
        p.put_part(
            "/_rels/.rels",
            rels(&[(format!("x/{kind}"), "drs/main.xml".into())]),
        );
        let list: Vec<_> = parts
            .iter()
            .map(|(ty, name, _)| (format!("{O}/{ty}"), (*name).to_owned()))
            .collect();
        p.put_part("/drs/_rels/main.xml.rels", rels(&list));
        for (_, name, data) in parts {
            p.put_part(&format!("/drs/{name}"), data.as_bytes().to_vec());
        }
        p.set_content_types(&bo_opc::ContentTypes {
            defaults: vec![("xml".into(), "application/xml".into())],
            overrides: vec![],
        });
        p.write().unwrap()
    }

    #[test]
    fn a_diagram_comes_with_its_parts() {
        let blob = package(
            "graphicFrameDoc",
            r#"<p:E2oFrame xmlns:p="p" xmlns:a="a" xmlns:r="r"><p:nvGraphicFramePr><p:cNvPr id="4" name="D"/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="900000" cy="900000"/></p:xfrm><dgm:relIds r:dm="rId1" r:lo="rId9"/></p:E2oFrame>"#,
            &[
                (
                    "diagramData",
                    "diagrams/data1.xml",
                    r#"<d><dsp:dataModelExt relId="rId2"/></d>"#,
                ),
                ("diagramDrawing", "diagrams/drawing1.xml", "<w/>"),
                ("oleObject", "embeddings/o.xml", "<o/>"),
            ],
        );
        let mut pkg = Package::new();
        let mut rels = vec![("rId1".into(), "slideLayout".into(), "l".into())];
        let mut types = Vec::new();
        let at = [0, 0, 900_000, 900_000];
        let xml = write(&blob, (7, at), "", 3, &mut pkg, &mut rels, &mut types).unwrap();
        assert!(xml.starts_with("<p:graphicFrame"), "{xml}");
        assert!(xml.contains(r#"<p:cNvPr id="7" name="D"/>"#), "{xml}");
        assert!(xml.contains(r#"<dgm:relIds r:dm="rId2"/>"#), "{xml}");
        assert_eq!(rels.len(), 3);
        assert_eq!(rels[2].2, "../diagrams/kept3_drawing1.xml");
        let data = &pkg.part("/ppt/diagrams/kept3_data1.xml").unwrap().data;
        assert!(String::from_utf8_lossy(data).contains(r#"relId="rId3""#));
        assert_eq!(types.len(), 2);

        // The picture was moved since: it is what counts.
        let moved = [5_000_000, 0, 900_000, 900_000];
        assert_eq!(
            write(&blob, (7, moved), "", 3, &mut pkg, &mut rels, &mut types),
            None
        );
        assert_eq!(
            write(
                b"no package",
                (7, at),
                "",
                3,
                &mut pkg,
                &mut rels,
                &mut types
            ),
            None
        );
    }

    #[test]
    fn the_picture_is_where_its_effects_put_it() {
        let mut p = Package::new();
        let own = [3_720_980, 1_346_080, 1_702_040, 355_601];
        assert_eq!(written_at(&p, own), None);
        // As the reference application writes it beside ink with a wide pen.
        p.put_part(
            "/_rels/.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="x/downRev" Target="drs/downrev.xml"/></Relationships>"#.to_vec(),
        );
        p.put_part(
            "/drs/downrev.xml",
            br#"<a:downRevStg xmlns:a="a"><a:preciseEffectOffsets><a:l n="-99892" d="1702040"/><a:t n="-175666280" d="355601"/><a:r n="98305" d="1702040"/><a:b n="175310919" d="355601"/></a:preciseEffectOffsets></a:downRevStg>"#.to_vec(),
        );
        let at = written_at(&p, own).unwrap();
        assert_eq!(at, [3_621_088, -174_320_200, 1_900_237, 351_332_800]);
        assert!(is_same(at, [at[0] + 1587, at[1], at[2] - 1587, at[3]]));
        assert!(!is_same(at, [at[0], at[1] + 20_000, at[2], at[3]]));
    }

    #[test]
    fn ink_keeps_the_picture_for_older_readers() {
        let blob = package(
            "inkXml",
            r#"<p:contentPart xmlns:p="p" xmlns:p14="q" xmlns:r="r" r:id="rId1"><p14:nvContentPartPr><p14:cNvPr id="4" name="I"/></p14:nvContentPartPr><p14:xfrm><a:off x="0" y="0"/><a:ext cx="900000" cy="90000"/></p14:xfrm></p:contentPart>"#,
            &[("customXml", "ink/ink1.xml", "<ink/>")],
        );
        let (mut pkg, mut rels, mut types) = (Package::new(), Vec::new(), Vec::new());
        let at = [0, 0, 920_000, 110_000];
        let xml = write(
            &blob,
            (5, at),
            "<p:pic/>",
            1,
            &mut pkg,
            &mut rels,
            &mut types,
        )
        .unwrap();
        assert!(xml.contains(r#"r:id="rId1""#), "{xml}");
        assert!(xml.contains(r#"<p14:cNvPr id="5""#), "{xml}");
        assert!(xml.ends_with("<mc:Fallback><p:pic/></mc:Fallback></mc:AlternateContent>"));
        assert_eq!(
            types,
            [(
                "/ppt/ink/kept1_ink1.xml".to_owned(),
                "application/inkml+xml".to_owned()
            )]
        );
    }

    #[test]
    fn a_shape_has_the_words_and_links_of_the_records() {
        let blob = package(
            "shapeXml",
            r#"<p:sp xmlns:p="p" xmlns:a="a"><p:nvSpPr><p:cNvPr id="4" name="G"><a:hlinkClick r:id="rId9"/><a:extLst/></p:cNvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="900" cy="900"/></a:xfrm><a:effectLst/></p:spPr><p:txBody><a:bodyPr anchor="ctr"/><a:p><a:r><a:t>____</a:t></a:r></a:p></p:txBody></p:sp>"#,
            &[],
        );
        let plain = r#"<p:sp><p:nvSpPr><p:cNvPr id="5" name="G"><a:hlinkClick r:id="rId3"/></p:cNvPr></p:nvSpPr><p:txBody><a:bodyPr/><a:p><a:r><a:rPr><a:hlinkClick r:id="rId4"/></a:rPr><a:t>Chữ</a:t></a:r></a:p></p:txBody></p:sp>"#;
        let (mut pkg, mut rels, mut types) = (Package::new(), Vec::new(), Vec::new());
        let at = [0, 0, 900, 900];
        let xml = write(&blob, (5, at), plain, 1, &mut pkg, &mut rels, &mut types).unwrap();
        assert!(
            xml.contains(r#"name="G"><a:hlinkClick r:id="rId3"/><a:extLst/>"#),
            "{xml}"
        );
        assert!(xml.contains("<a:effectLst/>"), "{xml}");
        let text = r#"<a:bodyPr anchor="ctr"/><a:p><a:r><a:rPr><a:hlinkClick r:id="rId4"/></a:rPr><a:t>Chữ</a:t></a:r></a:p></p:txBody>"#;
        assert!(xml.contains(text), "{xml}");
    }
}
