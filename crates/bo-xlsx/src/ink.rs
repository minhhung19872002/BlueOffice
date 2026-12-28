//! Ink over the cells (CORE-INK-001). Excel keeps the strokes in an InkML part an
//! `xdr:contentPart` names (ECMA-376 Part 1, §20.5.2.12), with the properties and the frame of
//! [MS-ODRAWXML] `xdr14:nvContentPartPr` / `xdr14:xfrm`, in an `mc:AlternateContent` (ECMA-376
//! Part 3, §10.2.1) of its anchor whose choice requires `xdr14`; the fallback is a picture of it.
//!
//! The model holds such an object as the shape that is drawn: freeforms filled with the outlines
//! of the strokes. An extension of its non-visual properties names the InkML part, so that
//! moving, turning, copying and undoing need to know nothing of ink. A save writes the content
//! part back, with the freeforms as the fallback.

use std::fmt::Write as _;

use bo_drawingml::geom::Seg;
use bo_drawingml::ink::{paint, InkDoc, InkPaint, Placement};
use bo_model::sheet::{OpaquePart, Workbook};
use bo_opc::xml::escape;
use bo_opc::{parse_relationships, rels_part_name, resolve_target, TargetMode};

use crate::chart::{parse_dom, Node};

const XDR14_NS: &str = "http://schemas.microsoft.com/office/excel/2010/spreadsheetDrawing";
const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// Start and end of the extension that names the InkML part; it is never written to a file.
const MARK: &str =
    r#"<a:extLst><a:ext uri="{5B0F5E0B-6D1C-4B7E-9A53-1E6C2F0A7D41}"><a:ink r:embed=""#;
const MARK_END: &str = r#""/></a:ext></a:extLst>"#;
/// Folder of the ink of a workbook.
const FOLDER: &str = "/xl/ink/";
const EMU_PT: f64 = 12_700.0;

/// The type of ink parts.
pub(crate) const CONTENT_TYPE: &str = bo_drawingml::ink::CONTENT_TYPE;
/// The relationship of a drawing to an ink part.
pub(crate) const REL_TYPE: &str = bo_drawingml::ink::REL_TYPE;

/// Whether `part` is the name of an ink part.
#[must_use]
pub fn is_ink_name(part: &str) -> bool {
    part.starts_with(FOLDER)
}

/// The name of ink part `n`.
#[must_use]
pub fn ink_name(n: usize) -> String {
    format!("{FOLDER}ink{n}.xml")
}

/// What names the ink of the object `xml` of the model: where it is and what it says.
fn mark(xml: &str) -> Option<(std::ops::Range<usize>, &str)> {
    let start = xml.find(MARK)?;
    let name = start + MARK.len();
    let end = name + xml[name..].find(MARK_END)?;
    Some((start..end + MARK_END.len(), &xml[name..end]))
}

/// The ink part of the object `xml` of the model; `None`: it is not ink.
#[must_use]
pub fn part_of(xml: &str) -> Option<&str> {
    let (at, name) = mark(xml)?;
    // In the properties of the object itself, not of one in a group.
    (at.start < xml.find("</xdr:nv")?).then_some(name)
}

/// `xml` without what makes its objects ink: they are shapes from now on.
#[must_use]
pub fn as_shapes(xml: &str) -> String {
    let mut out = xml.to_owned();
    while let Some((at, _)) = mark(&out) {
        out.replace_range(at, "");
    }
    out
}

#[allow(clippy::cast_possible_truncation)]
fn emu(pt: f64) -> i64 {
    (pt * EMU_PT).round() as i64
}

/// §20.1.9.15 path of the outlines `list`, filled, in a box of `w` by `h` points.
fn path(list: &[InkPaint], (w, h): (f64, f64), out: &mut String) {
    for p in list {
        let _ = write!(out, r#"<a:path w="{}" h="{}">"#, emu(w), emu(h));
        let pt = |x: f64, y: f64| format!(r#"<a:pt x="{}" y="{}"/>"#, emu(x), emu(y));
        for s in &p.segs {
            let _ = match *s {
                Seg::Move(x, y) => write!(out, "<a:moveTo>{}</a:moveTo>", pt(x, y)),
                Seg::Line(x, y) => write!(out, "<a:lnTo>{}</a:lnTo>", pt(x, y)),
                Seg::Quad(a, b, x, y) => {
                    write!(out, "<a:quadBezTo>{}{}</a:quadBezTo>", pt(a, b), pt(x, y))
                }
                Seg::Cubic(a, b, c, d, x, y) => write!(
                    out,
                    "<a:cubicBezTo>{}{}{}</a:cubicBezTo>",
                    pt(a, b),
                    pt(c, d),
                    pt(x, y)
                ),
                Seg::Close => write!(out, "<a:close/>"),
            };
        }
        out.push_str("</a:path>");
    }
}

/// Strokes of one look in a row: they are one freeform, as a shape has one fill.
fn looks(strokes: Vec<InkPaint>) -> Vec<Vec<InkPaint>> {
    let mut looks: Vec<Vec<InkPaint>> = Vec::new();
    for p in strokes {
        match looks.last_mut() {
            Some(l)
                if l.first().is_some_and(|q| {
                    q.color == p.color
                        && (q.opacity - p.opacity).abs() < 1e-3
                        && q.multiply.is_some() == p.multiply.is_some()
                }) =>
            {
                l.push(p);
            }
            _ => looks.push(vec![p]),
        }
    }
    looks
}

/// For each freeform of the object of `doc` ([`object`]): the opacity of a highlighter, whose
/// colour multiplies with the cells below; `None` for a pen.
#[must_use]
pub fn multiplies(doc: &InkDoc) -> Vec<Option<f64>> {
    let traces = doc.traces();
    let Some((place, _)) = Placement::natural(&traces) else {
        return Vec::new();
    };
    let all = looks(paint(&traces, &place));
    all.iter().map(|l| l.first()?.multiply).collect()
}

/// The ink `doc` of part `part` as an object of the model: `props` are the attributes of its
/// `cNvPr` (§20.5.2.8), `turn` those of its `a:xfrm` (§20.1.7.6), `(x, y, w, h)` its frame in
/// points. `None` without a stroke.
#[must_use]
pub fn object(
    doc: &InkDoc,
    part: &str,
    props: &[(&str, &str)],
    turn: &[(&str, &str)],
    (x, y, w, h): (f64, f64, f64, f64),
) -> Option<String> {
    let traces = doc.traces();
    if traces.iter().all(|t| t.samples.is_empty()) {
        return None;
    }
    let (w, h) = (w.max(0.01), h.max(0.01));
    // The outlines reach over the frame by half a pen.
    let place = Placement::fit(&traces, w, h)?;
    let looks = looks(paint(&traces, &place));
    let attrs = |list: &[(&str, &str)]| {
        list.iter().fold(String::new(), |mut s, (k, v)| {
            let _ = write!(s, r#" {k}="{}""#, escape(v));
            s
        })
    };
    let ink = format!("{MARK}{}{MARK_END}", escape(part));
    let frame = format!(
        r#"<a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/>"#,
        emu(x),
        emu(y),
        emu(w).max(1),
        emu(h).max(1)
    );
    let freeform = |list: &[InkPaint], turn: &str| {
        let first = list.first()?;
        let mut d = String::new();
        path(list, (w, h), &mut d);
        let [r, g, b] = first.color;
        // §20.1.2.3.1 alpha: the ink of a highlighter shows what is under it.
        let alpha = if first.opacity < 1.0 {
            #[allow(clippy::cast_possible_truncation)]
            let v = (first.opacity.clamp(0.0, 1.0) * 100_000.0).round() as i64;
            format!(r#"<a:alpha val="{v}"/>"#)
        } else {
            String::new()
        };
        Some(format!(
            concat!(
                "<xdr:spPr><a:xfrm{}>{}</a:xfrm>",
                // §20.1.9.8 custGeom.
                r#"<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst>{}</a:pathLst></a:custGeom>"#,
                r#"<a:solidFill><a:srgbClr val="{:02X}{:02X}{:02X}">{}</a:srgbClr></a:solidFill><a:ln><a:noFill/></a:ln></xdr:spPr>"#
            ),
            turn, frame, d, r, g, b, alpha
        ))
    };
    if let [one] = looks.as_slice() {
        return Some(format!(
            r#"<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr{}/><xdr:cNvSpPr>{ink}</xdr:cNvSpPr></xdr:nvSpPr>{}</xdr:sp>"#,
            attrs(props),
            freeform(one, &attrs(turn))?
        ));
    }
    // Ink of several looks is a group of them.
    let id = props.iter().find(|(k, _)| *k == "id");
    let id = id.map_or("0", |(_, v)| v);
    let child = frame
        .replace("<a:off ", "<a:chOff ")
        .replace("<a:ext ", "<a:chExt ");
    let mut out = format!(
        "<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr{}/><xdr:cNvGrpSpPr>{ink}</xdr:cNvGrpSpPr></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm{}>{frame}{child}</a:xfrm></xdr:grpSpPr>",
        attrs(props),
        attrs(turn)
    );
    for l in &looks {
        let _ = write!(
            out,
            r#"<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="{id}" name=""/><xdr:cNvSpPr/></xdr:nvSpPr>{}</xdr:sp>"#,
            freeform(l, "")?
        );
    }
    out.push_str("</xdr:grpSp>");
    Some(out)
}

/// The content part with ink in `anchor`: itself, or in a choice of its alternate content.
pub(crate) fn content_part(anchor: &Node) -> Option<&Node> {
    anchor.child("contentPart").or_else(|| {
        let choices = anchor.child("AlternateContent")?.children.iter();
        choices
            .filter(|c| c.name == "Choice")
            .find_map(|c| c.child("contentPart"))
    })
}

/// `cNvPr` of a content part ([MS-ODRAWXML] `xdr14:nvContentPartPr`).
fn props(cp: &Node) -> Option<&Node> {
    cp.child("nvContentPartPr")?.child("cNvPr")
}

/// Whether the content part `cp` is hidden (`cNvPr@hidden`).
pub(crate) fn is_hidden(cp: &Node) -> bool {
    props(cp)
        .and_then(|p| p.attr("hidden"))
        .is_some_and(|v| matches!(v.trim(), "1" | "true"))
}

/// `r:id` of a content part.
pub(crate) fn rid(cp: &Node) -> Option<&str> {
    let id = cp.attrs.iter().find(|(k, _)| k.ends_with(":id"));
    id.map(|(_, v)| v.as_str())
}

/// The attributes `keep` of `n`.
fn list<'a>(n: &'a Node, keep: &[&str]) -> Vec<(&'a str, &'a str)> {
    let kept = n.attrs.iter().filter(|(k, _)| keep.contains(&k.as_str()));
    kept.map(|(k, v)| (k.as_str(), v.as_str())).collect()
}

/// The object of the model for content part `cp`, whose ink is `bytes` of part `part`.
pub(crate) fn read(cp: &Node, part: &str, bytes: &[u8]) -> Option<String> {
    let doc = InkDoc::parse(bytes)?;
    let x = cp.child("xfrm")?;
    let num = |n: &str, k: &str| -> Option<f64> {
        let v: f64 = x.child(n)?.attr(k)?.trim().parse().ok()?;
        v.is_finite().then_some(v / EMU_PT)
    };
    let own = list(props(cp)?, &["id", "name", "descr", "hidden", "title"]);
    let turn = list(x, &["rot", "flipH", "flipV"]);
    let at = (
        num("off", "x")?,
        num("off", "y")?,
        num("ext", "cx")?,
        num("ext", "cy")?,
    );
    object(&doc, part, &own, &turn, at)
}

/// Takes the ink of `anchor`, which is no longer in drawing part `drawing`, out of the workbook:
/// its relationships there and the parts (strokes, fallback picture) nothing else has. What was
/// erased is not to be found in the file.
pub(crate) fn forget(wb: &mut Workbook, drawing: &str, anchor: &[u8]) {
    let anchor = String::from_utf8_lossy(anchor);
    let rels_name = rels_part_name(drawing);
    let parts = &mut wb.opaque.parts;
    let text_of = |parts: &[OpaquePart], name: &str| {
        let part = parts.iter().find(|p| p.name == name)?;
        String::from_utf8(part.data.clone()).ok()
    };
    let (Some(left), Some(mut rels)) = (text_of(parts, drawing), text_of(parts, &rels_name)) else {
        return;
    };
    let list = parse_relationships(rels.as_bytes(), &rels_name).unwrap_or_default();
    let named = |text: &str, id: &str| text.contains(&format!("=\"{}\"", escape(id)));
    let mut targets = Vec::new();
    for r in &list {
        if !named(&anchor, &r.id) || named(&left, &r.id) {
            continue;
        }
        let id = format!("Id=\"{}\"", escape(&r.id));
        let Some(at) = rels.find(&id) else { continue };
        let Some(start) = rels[..at].rfind('<') else {
            continue;
        };
        let Some(end) = rels[at..].find('>').map(|e| at + e + 1) else {
            continue;
        };
        if rels[..end].ends_with("/>") {
            rels.replace_range(start..end, "");
            if r.mode == TargetMode::Internal {
                targets.push(resolve_target(drawing, &r.target));
            }
        }
    }
    if let Some(p) = parts.iter_mut().find(|p| p.name == rels_name) {
        p.data = rels.into_bytes();
    }
    let shapes = || wb.sheets.iter().flat_map(|s| &s.shape_groups);
    targets.retain(|t| {
        // A copy that is not written yet has the same ink.
        !shapes().any(|g| g.grp_sp.contains(&format!("\"{t}\"")))
            && parts.iter().filter(|p| p.name.ends_with(".rels")).all(|p| {
                let owner = p.name.replacen("/_rels/", "/", 1);
                let owner = owner.trim_end_matches(".rels");
                parse_relationships(&p.data, &p.name)
                    .unwrap_or_default()
                    .iter()
                    .all(|r| resolve_target(owner, &r.target) != *t)
            })
    });
    parts.retain(|p| !targets.contains(&p.name));
}

/// What an anchor holds for `object` of the model, whose ink part is named by its relationship:
/// the content part and the freeforms as its fallback; any other object as it is.
pub(crate) fn in_anchor(object: String) -> String {
    let Some(rid) = part_of(&object) else {
        return object;
    };
    let plain = as_shapes(&object);
    let whole = format!(r#"<x xmlns:xdr="x" xmlns:a="a" xmlns:r="r">{plain}</x>"#);
    let Some(dom) = parse_dom(whole.as_bytes(), "drawing") else {
        return plain;
    };
    let Some(sp) = dom.children.first() else {
        return plain;
    };
    let named = sp.children.iter().find_map(|c| c.child("cNvPr"));
    let shape = sp.child("spPr").or_else(|| sp.child("grpSpPr"));
    let (Some(named), Some(x)) = (named, shape.and_then(|p| p.child("xfrm"))) else {
        return plain;
    };
    let attrs = |n: &Node| {
        n.attrs.iter().fold(String::new(), |mut s, (k, v)| {
            let _ = write!(s, r#" {k}="{}""#, escape(v));
            s
        })
    };
    let corner = |n: &str| {
        x.child(n)
            .map_or(String::new(), |c| format!("<a:{n}{}/>", attrs(c)))
    };
    format!(
        concat!(
            r#"<mc:AlternateContent xmlns:mc="{mc}"><mc:Choice xmlns:xdr14="{xdr14}" Requires="xdr14">"#,
            r#"<xdr:contentPart xmlns:r="{r}" r:id="{rid}"><xdr14:nvContentPartPr><xdr14:cNvPr{props}/><xdr14:cNvContentPartPr/></xdr14:nvContentPartPr>"#,
            r#"<xdr14:nvPr macro=""/><xdr14:xfrm{turn}>{off}{ext}</xdr14:xfrm></xdr:contentPart></mc:Choice><mc:Fallback>{plain}</mc:Fallback></mc:AlternateContent>"#
        ),
        mc = MC_NS,
        xdr14 = XDR14_NS,
        r = R_NS,
        rid = rid,
        props = attrs(named),
        turn = attrs(x),
        off = corner("off"),
        ext = corner("ext"),
        plain = plain,
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use bo_drawingml::ink::NewStroke;

    fn stroke(color: &str, highlighter: bool) -> NewStroke {
        NewStroke {
            points: vec![[10.0, 10.0], [40.0, 30.0], [70.0, 10.0]],
            pressure: None,
            times: None,
            color: color.into(),
            width: 2.0,
            highlighter,
        }
    }

    fn drawn(list: &[NewStroke]) -> String {
        let doc = InkDoc::from_strokes(list);
        let props = [("id", "7"), ("name", "Ink & 6")];
        let at = (9.0, 9.0, 62.0, 22.0);
        object(&doc, "/xl/ink/ink1.xml", &props, &[("rot", "60000")], at).unwrap()
    }

    #[test]
    fn a_stroke_is_a_freeform_that_knows_its_ink() {
        let xml = drawn(&[stroke("FF0000", false)]);
        assert!(xml.starts_with("<xdr:sp "), "{xml}");
        assert_eq!(part_of(&xml), Some("/xl/ink/ink1.xml"));
        assert!(xml.contains(r#"<a:srgbClr val="FF0000"></a:srgbClr>"#));
        let shape = as_shapes(&xml);
        assert_eq!(part_of(&shape), None);
        assert!(!shape.contains("ink1"), "{shape}");
        assert_eq!(in_anchor(shape.clone()), shape);
    }

    #[test]
    fn a_content_part_goes_into_the_file_and_comes_back() {
        for list in [
            vec![stroke("FF0000", false)],
            vec![stroke("FF0000", false), stroke("FFFF00", true)],
        ] {
            let bytes = InkDoc::from_strokes(&list).to_bytes();
            let xml = drawn(&list);
            assert_eq!(part_of(&xml), Some("/xl/ink/ink1.xml"), "{xml}");
            let anchor = format!(
                "<xdr:twoCellAnchor>{}</xdr:twoCellAnchor>",
                in_anchor(xml.replace("/xl/ink/ink1.xml", "rId5"))
            );
            assert!(!anchor.contains("a:ink"), "{anchor}");
            assert!(anchor.contains(r#"name="Ink &amp; 6""#), "{anchor}");
            let dom = parse_dom(anchor.as_bytes(), "x").unwrap();
            let cp = content_part(&dom).unwrap();
            assert_eq!(rid(cp), Some("rId5"));
            assert!(!is_hidden(cp));
            assert_eq!(read(cp, "/xl/ink/ink1.xml", &bytes).unwrap(), xml);
        }
    }
}
