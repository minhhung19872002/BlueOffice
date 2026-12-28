//! Links, macros and default looks of the objects over the cells: `a:hlinkClick` (ECMA-376
//! Part 1, §21.1.2.3.5), the `macro` attribute of an object (§20.5.2.29 `xdr:sp`; kept, never
//! run) and `a:objectDefaults` of the workbook's theme (§20.1.6.7).

use super::cmd::Recalc;
use super::shape_xml::{self, attr, find, find_mut, local, set_attr};
use super::{theme_file, SheetEngine};
use crate::{EngineError, Result};
use bo_model::sheet::Workbook;
use bo_model::slide::{XmlElement, XmlNode};
use serde_json::{json, Value};

/// How a macro of the workbook itself is named in the file.
const OWN_BOOK: &str = "[0]!";

fn bad(msg: &str) -> EngineError {
    EngineError::Sheet(msg.into())
}

/// The link of object `xml` of the model: `{ target, location, tooltip }`, one of the first two.
pub(super) fn link_of(xml: &str) -> Value {
    let Some(at) = xml.find("<xdr:cNvPr ") else {
        return Value::Null;
    };
    let own = xml[at..].split("</xdr:cNvPr>").next().unwrap_or_default();
    if own[..own.find('>').unwrap_or(0)].ends_with('/') {
        return Value::Null;
    }
    let link = shape_xml::parse(&format!("{own}</xdr:cNvPr>"))
        .and_then(|p| find(&p, "hlinkClick").cloned());
    let Some(to) = link.as_ref().and_then(|l| attr(l, "r:id")) else {
        return Value::Null;
    };
    let place = to.strip_prefix('#');
    json!({
        "target": if place.is_some() { None } else { Some(to).filter(|t| !t.is_empty()) },
        "location": place,
        "tooltip": link.as_ref().and_then(|l| attr(l, "tooltip")),
    })
}

/// The macro of object `xml` (of a group: that of its first object), without the mark of the
/// workbook itself.
pub(super) fn macro_of(xml: &str) -> Option<String> {
    let start = xml.split(" macro=\"").nth(1)?;
    let name = bo_opc::xml::unescape(start.split('"').next()?);
    shown_macro(&name)
}

/// A macro name as it is shown; `None`: none.
pub(super) fn shown_macro(name: &str) -> Option<String> {
    let name = name.strip_prefix(OWN_BOOK).unwrap_or(name);
    (!name.is_empty()).then(|| name.to_owned())
}

/// Procedures of a module that can be assigned: a `Sub` without parameters that is not private
/// (\[MS-VBAL\] §5.3.1). The source is only read.
fn procedures(source: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in source.lines() {
        let line = line.trim();
        let mut words = line.split_whitespace().peekable();
        while (words.peek())
            .is_some_and(|w| w.eq_ignore_ascii_case("public") || w.eq_ignore_ascii_case("static"))
        {
            words.next();
        }
        if !words.next().is_some_and(|w| w.eq_ignore_ascii_case("sub")) {
            continue;
        }
        let rest: String = words.collect::<Vec<_>>().join(" ");
        let (name, params) = rest.split_once('(').unwrap_or((&rest, ")"));
        let name = name.trim();
        let plain = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_');
        if plain && params.trim_start().starts_with(')') && !out.iter().any(|n| n == name) {
            out.push(name.to_owned());
        }
    }
    out
}

/// Puts link `id` on the non-visual properties `p`, or takes the link away.
fn put_link(p: &mut XmlElement, id: Option<&str>, tooltip: Option<&str>) {
    p.children
        .retain(|c| !matches!(c, XmlNode::Element(e) if local(&e.name) == "hlinkClick"));
    let Some(id) = id else { return };
    let mut link = XmlElement {
        name: "a:hlinkClick".into(),
        attrs: vec![
            (
                "xmlns:r".into(),
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships".into(),
            ),
            ("r:id".into(), id.to_owned()),
        ],
        children: Vec::new(),
    };
    set_attr(&mut link, "tooltip", tooltip.map(str::to_owned));
    p.children.insert(0, XmlNode::Element(link));
}

/// Gives every object in `el` the macro `name`.
fn put_macro(el: &mut XmlElement, name: &str) {
    if local(&el.name) == "grpSp" {
        for c in &mut el.children {
            if let XmlNode::Element(c) = c {
                put_macro(c, name);
            }
        }
    } else if matches!(local(&el.name), "sp" | "pic" | "cxnSp" | "graphicFrame") {
        set_attr(el, "macro", Some(name.to_owned()));
    }
}

/// The kind of default (§20.1.6.7) object `el` takes and gives.
fn default_kind(el: &XmlElement) -> Option<&'static str> {
    match local(&el.name) {
        "cxnSp" => Some("a:lnDef"),
        "sp" => {
            let boxed = shape_xml::elements(el)
                .filter_map(|e| find(e, "cNvSpPr"))
                .any(|p| matches!(attr(p, "txBox"), Some("1" | "true")));
            Some(if boxed { "a:txDef" } else { "a:spDef" })
        }
        _ => None,
    }
}

fn element(name: &str, attrs: Vec<(String, String)>, children: Vec<XmlNode>) -> XmlElement {
    XmlElement {
        name: name.into(),
        attrs,
        children,
    }
}

/// `el` under the name `name`.
fn named(el: &XmlElement, name: &str) -> XmlElement {
    element(name, el.attrs.clone(), el.children.clone())
}

/// Whether a property of a shape is its place or outline: a default says nothing of those.
fn of_geometry(c: &XmlNode) -> bool {
    matches!(c, XmlNode::Element(e) if matches!(local(&e.name), "xfrm" | "prstGeom" | "custGeom"))
}

/// The look of `el` as the default of its kind; a picture in the fill belongs to its drawing
/// and stays out.
fn default_of(el: &XmlElement) -> Option<XmlElement> {
    let kind = default_kind(el)?;
    let mut sp_pr = named(find(el, "spPr")?, "a:spPr");
    sp_pr.attrs.clear();
    sp_pr.children.retain(|c| {
        !of_geometry(c)
            && !matches!(c, XmlNode::Element(e) if matches!(local(&e.name), "blipFill" | "extLst"))
    });
    let mut children = vec![sp_pr];
    let body = find(el, "txBody");
    let body_pr = body.and_then(|b| find(b, "bodyPr")).cloned();
    children.push(body_pr.unwrap_or_else(|| element("a:bodyPr", vec![], vec![])));
    let mut list = element("a:lstStyle", vec![], vec![]);
    if let Some(p) = body.and_then(|b| find(b, "p")) {
        // The first text, else what a text would look like.
        let run = shape_xml::elements(p)
            .find_map(|r| find(r, "rPr"))
            .or_else(|| find(p, "endParaRPr"));
        let mut level = find(p, "pPr").map_or_else(
            || element("a:defPPr", vec![], vec![]),
            |p| named(p, "a:defPPr"),
        );
        level.children.retain(
            |c| !matches!(c, XmlNode::Element(e) if matches!(local(&e.name), "defRPr" | "extLst")),
        );
        if let Some(r) = run {
            let mut r = named(r, "a:defRPr");
            // Proofing and links belong to that text only.
            r.attrs
                .retain(|(k, _)| !matches!(k.as_str(), "lang" | "altLang" | "dirty" | "err"));
            r.children.retain(
                |c| !matches!(c, XmlNode::Element(e) if local(&e.name).starts_with("hlink")),
            );
            level.children.push(XmlNode::Element(r));
        }
        list.children.push(XmlNode::Element(level));
    }
    children.push(list);
    if let Some(s) = find(el, "style") {
        children.push(named(s, "a:style"));
    }
    Some(element(
        kind,
        vec![],
        children.into_iter().map(XmlNode::Element).collect(),
    ))
}

/// Gives the new object `el` the look `def`; a line keeps its arrow heads where that has none.
fn take_default(el: &mut XmlElement, def: &XmlElement) {
    if let (Some(own), Some(look)) = (find_mut(el, "spPr"), find(def, "spPr")) {
        let heads: Vec<XmlNode> = find(own, "ln")
            .map(|l| {
                l.children
                    .iter()
                    .filter(|c| {
                        matches!(c, XmlNode::Element(e) if matches!(local(&e.name), "headEnd" | "tailEnd"))
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        own.children.retain(of_geometry);
        own.children
            .extend(look.children.iter().filter(|c| !of_geometry(c)).cloned());
        if !heads.is_empty() {
            if let Some(ln) = find_mut(own, "ln") {
                if find(ln, "headEnd").is_none() && find(ln, "tailEnd").is_none() {
                    ln.children.extend(heads);
                }
            } else {
                own.children
                    .push(XmlNode::Element(element("a:ln", vec![], heads)));
            }
        }
    }
    if let (Some(own), Some(s)) = (find_mut(el, "style"), find(def, "style")) {
        *own = named(s, "xdr:style");
    }
    let Some(body) = find_mut(el, "txBody") else {
        return;
    };
    if let (Some(own), Some(b)) = (find_mut(body, "bodyPr"), find(def, "bodyPr")) {
        *own = b.clone();
    }
    let level =
        find(def, "lstStyle").and_then(|l| find(l, "defPPr").or_else(|| find(l, "lvl1pPr")));
    let (Some(level), Some(p)) = (level, find_mut(body, "p")) else {
        return;
    };
    let mut props = named(level, "a:pPr");
    let run = find(level, "defRPr").cloned();
    props
        .children
        .retain(|c| !matches!(c, XmlNode::Element(e) if local(&e.name) == "defRPr"));
    let mut children = vec![XmlNode::Element(props)];
    if let Some(r) = run {
        let mut end = named(&r, "a:endParaRPr");
        end.attrs.insert(0, ("lang".into(), "en-US".into()));
        children.push(XmlNode::Element(end));
    } else {
        children.extend(find(p, "endParaRPr").cloned().map(XmlNode::Element));
    }
    p.children = children;
}

/// Gives the new object `el` the default look the workbook has for its kind.
pub(super) fn apply_default(wb: &Workbook, el: &mut XmlElement) {
    let Some(kind) = default_kind(el) else { return };
    // Most workbooks have none: that is seen without reading the theme.
    let has = theme_file::theme_bytes(wb).is_some_and(|b| {
        let tag = format!("<{kind}");
        b.windows(tag.len()).any(|w| w == tag.as_bytes())
    });
    if !has {
        return;
    }
    let theme = theme_file::parsed_theme(wb);
    if let Some(def) = (theme.as_ref()).and_then(|t| bo_drawingml::theme::object_default(t, kind)) {
        take_default(el, def);
    }
}

impl SheetEngine {
    /// Links objects `indexes` to an address or a place in the workbook (`Sheet2!B5`, a name);
    /// neither takes their link away. One undo step.
    pub(super) fn set_shape_link(
        &mut self,
        sheet: usize,
        indexes: &[usize],
        target: Option<&str>,
        location: Option<&str>,
        tooltip: Option<&str>,
    ) -> Result<Value> {
        let clean = |s: Option<&str>| {
            s.map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let to = match (clean(target), clean(location)) {
            (Some(t), _) => Some(t.replace(' ', "%20")),
            (None, Some(l)) => Some(format!("#{}", l.trim_start_matches('#'))),
            (None, None) => None,
        };
        let tip = clean(tooltip);
        if indexes.is_empty() {
            return Err(bad("no such object"));
        }
        self.edit(sheet, Recalc::No, |wb, _| {
            for &i in indexes {
                if wb.sheets[sheet].shape_groups.len() <= i {
                    return Err(bad("no such object"));
                }
                let rel = to
                    .as_deref()
                    .and_then(|t| bo_xlsx::shape_link::relationship_of(wb, sheet, i, t));
                // First the drawn copy, which says where the link goes; the file has a
                // relationship.
                let drawn = std::cell::Cell::new(true);
                let done = bo_xlsx::group::edit_object(wb, sheet, i, &|xml| {
                    let mut e = shape_xml::parse(xml)?;
                    let id = if drawn.replace(false) { &to } else { &rel };
                    if id.is_none() && to.is_some() {
                        return None;
                    }
                    put_link(shape_xml::props_mut(&mut e)?, id.as_deref(), tip.as_deref());
                    Some(shape_xml::to_text(&e))
                });
                if !done {
                    return Err(bad("the object cannot be changed so"));
                }
            }
            Ok(json!({ "ok": true }))
        })
    }

    /// The macros of the open file that can be assigned to an object, as they are named there.
    pub(super) fn macro_names(&self) -> Vec<String> {
        let Some(project) = self.vba.as_deref() else {
            return Vec::new();
        };
        let all: Vec<(String, bool, Vec<String>)> = (project.modules.iter())
            .filter(|m| matches!(m.kind, "standard" | "document"))
            .map(|m| (m.name.clone(), m.kind == "standard", procedures(&m.source)))
            .collect();
        let mut out = Vec::new();
        for (module, standard, subs) in &all {
            for s in subs {
                let same = |(m, std, l): &(String, bool, Vec<String>)| {
                    *std && m != module && l.iter().any(|n| n.eq_ignore_ascii_case(s))
                };
                // A name that several modules have says which one is meant.
                if *standard && !all.iter().any(same) {
                    out.push(s.clone());
                } else {
                    out.push(format!("{module}.{s}"));
                }
            }
        }
        out.sort_by_key(|n| n.to_lowercase());
        out
    }

    /// Assigns macro `name` (empty: none) to objects and charts. It is kept, never run.
    pub(super) fn assign_macro(
        &mut self,
        sheet: usize,
        indexes: &[usize],
        charts: &[usize],
        name: &str,
    ) -> Result<Value> {
        let name = name.trim();
        if indexes.is_empty() && charts.is_empty() {
            return Err(bad("no such object"));
        }
        let own = (self.macro_names().iter()).any(|n| {
            n.eq_ignore_ascii_case(name)
                || (n.rsplit('.').next()).is_some_and(|n| n.eq_ignore_ascii_case(name))
        });
        let stored = if own {
            format!("{OWN_BOOK}{name}")
        } else {
            name.to_owned()
        };
        self.edit(sheet, Recalc::No, |wb, _| {
            for &i in indexes {
                let done = bo_xlsx::group::edit_object(wb, sheet, i, &|xml| {
                    let mut e = shape_xml::parse(xml)?;
                    put_macro(&mut e, &stored);
                    Some(shape_xml::to_text(&e))
                });
                if !done {
                    return Err(bad("the object cannot be changed so"));
                }
            }
            for &i in charts {
                if !bo_xlsx::chart_alt::set_chart_macro(wb, sheet, i, &stored) {
                    return Err(bad("no such chart"));
                }
            }
            Ok(json!({ "ok": true }))
        })
    }

    /// The look of object `index` becomes the one new objects of its kind in this workbook get.
    pub(super) fn set_shape_default(&mut self, sheet: usize, index: usize) -> Result<Value> {
        let g =
            (self.sheet(sheet)?.shape_groups.get(index)).ok_or_else(|| bad("no such object"))?;
        let def = shape_xml::parse(&g.grp_sp)
            .as_ref()
            .and_then(default_of)
            .ok_or_else(|| bad("a group, picture or chart has no default"))?;
        self.edit(sheet, Recalc::No, |wb, _| {
            theme_file::add_default_theme(wb);
            let mut theme = theme_file::parsed_theme(wb).ok_or_else(|| bad("no theme"))?;
            bo_drawingml::theme::set_object_default(&mut theme, def);
            theme_file::put_theme_part(wb, bo_drawingml::theme::write_theme(&theme));
            Ok(json!({ "ok": true }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_procedures_that_can_be_assigned() {
        let src = "Option Explicit\nSub A()\nEnd Sub\nPublic Sub B ()\n'Sub X()\nPrivate Sub C()\nSub D(n As Long)\nFunction E()\nPublic Static Sub F()\nEnd Sub";
        assert_eq!(procedures(src), ["A", "B", "F"]);
    }

    #[test]
    fn the_link_of_an_object() {
        let xml = r##"<xdr:sp macro="[0]!Go"><xdr:nvSpPr><xdr:cNvPr id="2" name="A"><a:hlinkClick r:id="#Two!B5" tooltip="t"/></xdr:cNvPr></xdr:nvSpPr></xdr:sp>"##;
        assert_eq!(
            link_of(xml),
            json!({ "target": null, "location": "Two!B5", "tooltip": "t" })
        );
        assert_eq!(macro_of(xml).as_deref(), Some("Go"));
        // A link in the text is not one of the object.
        let xml = r#"<xdr:sp macro=""><xdr:nvSpPr><xdr:cNvPr id="2" name="A"/></xdr:nvSpPr><xdr:txBody><a:rPr><a:hlinkClick r:id="https://example.com"/></a:rPr></xdr:txBody></xdr:sp>"#;
        assert_eq!(link_of(xml), Value::Null);
        assert_eq!(macro_of(xml), None);
    }
}
