//! Links of the shapes and pictures over the cells: `a:hlinkClick` in the non-visual properties of
//! an object or in its text (ECMA-376 Part 1, §21.1.2.3.5). In the model the relationship is
//! replaced by where the link goes: an address, or `#Sheet2!B5` for a place in the workbook.

use crate::draw_order;
use bo_model::sheet::{OpaquePart, Workbook};
use bo_opc::xml::{escape, unescape};
use bo_opc::TargetMode;
use std::fmt::Write as _;

/// Relationship type of a link (§15.3 Hyperlinks).
pub(crate) const REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// Elements with a link: on a click and under the pointer (§21.1.2.3.6).
const ELEMENTS: [&str; 2] = ["<a:hlinkClick", "<a:hlinkHover"];

/// Whether an element of this local name carries a link.
pub(crate) fn is_link(local: &str) -> bool {
    matches!(local, "hlinkClick" | "hlinkHover")
}

/// Whether `target` is a place in the workbook.
fn inside(target: &str) -> bool {
    target.starts_with('#')
}

/// The relationship `id` to `target`.
fn relationship(id: &str, target: &str) -> String {
    let mode = if inside(target) {
        ""
    } else {
        " TargetMode=\"External\""
    };
    format!(
        "<Relationship Id=\"{id}\" Type=\"{REL_TYPE}\" Target=\"{}\"{mode}/>",
        escape(target)
    )
}

/// `xml` with the target of each link replaced by the relationship `rel` gives it.
fn with_relationships(xml: &str, rel: &mut dyn FnMut(&str) -> String) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(at) = ELEMENTS.iter().filter_map(|e| rest.find(e)).min() {
        let name = at + ELEMENTS[0].len();
        let end = rest[at..].find('>').map_or(rest.len(), |e| at + e);
        let value = rest[name..end].find(" r:id=\"").map(|i| {
            let start = name + i + " r:id=\"".len();
            let len = rest[start..end].find('"').unwrap_or(end - start);
            (start, start + len)
        });
        out.push_str(&rest[..name]);
        if let Some((start, stop)) = value {
            // The relationship namespace may be undeclared in the drawing part.
            let _ = write!(out, " xmlns:r=\"{R_NS}\"");
            out.push_str(&rest[name..start]);
            // Without a target: an action of its own (§21.1.2.3.5 action).
            if stop > start {
                out.push_str(&rel(&unescape(&rest[start..stop])));
            }
            out.push_str(&rest[stop..end]);
        } else {
            out.push_str(&rest[name..end]);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// A free relationship id of the part `rels`.
fn free_id(rels: &str) -> String {
    (1..=u32::MAX)
        .map(|n| format!("rIdH{n}"))
        .find(|id| !rels.contains(&format!("\"{id}\"")))
        .unwrap_or_default()
}

/// The id of the link to `target` in the `.rels` text, if it has one.
fn known(rels: &str, target: &str) -> Option<String> {
    let mut of_links = String::new();
    for r in (rels.split("<Relationship ")).filter(|r| r.contains(REL_TYPE)) {
        of_links.push_str("<Relationship ");
        of_links.push_str(r);
    }
    crate::chart_write::relationship_targets(&of_links)
        .into_iter()
        .find(|(_, t)| t == target)
        .map(|(id, _)| id)
}

fn with_line(rels: &str, line: &str) -> String {
    match rels.rfind("</Relationships>") {
        Some(i) => format!("{}{line}{}", &rels[..i], &rels[i..]),
        None => format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{line}</Relationships>"
        ),
    }
}

/// Object `xml` of the model as it is written: its links with relationships of the `.rels` text
/// `rels`, which gets the new ones.
pub(crate) fn finish(xml: &str, rels: &mut String) -> String {
    with_relationships(xml, &mut |target| {
        known(rels, target).unwrap_or_else(|| {
            let id = free_id(rels);
            *rels = with_line(rels, &relationship(&id, target));
            id
        })
    })
}

/// The relationship id to `target` in the drawing part that has object `index` of `sheet`, a new
/// one if there is none. `None`: the object is not in the file.
pub fn relationship_of(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    target: &str,
) -> Option<String> {
    let ws = wb.sheets.get(sheet)?;
    if !ws.shape_groups.get(index)?.in_file {
        return None;
    }
    let drawing = (ws.rels.iter())
        .filter(|r| !r.external && r.rel_type.ends_with("/drawing"))
        .find(|r| {
            let part = wb.opaque.parts.iter().find(|p| p.name == r.target);
            part.and_then(|p| draw_order::anchors(&p.data))
                .is_some_and(|list| draw_order::shapes_of(&list, ws).contains(&Some(index)))
        })?
        .target
        .clone();
    let name = bo_opc::rels_part_name(&drawing);
    let at = wb.opaque.parts.iter().position(|p| p.name == name);
    let text = match at {
        Some(i) => String::from_utf8(wb.opaque.parts[i].data.clone()).ok()?,
        None => String::new(),
    };
    if let Some(id) = known(&text, target) {
        return Some(id);
    }
    let id = free_id(&text);
    let data = with_line(&text, &relationship(&id, target)).into_bytes();
    match at {
        Some(i) => wb.opaque.parts[i].data = data,
        None => wb.opaque.parts.push(OpaquePart {
            name,
            content_type: None,
            data,
        }),
    }
    Some(id)
}

/// Where the link of relationship `rel` goes; `None`: it is no link, or one to a part.
pub(crate) fn target_of(rel: &bo_opc::Relationship) -> Option<String> {
    let known =
        rel.rel_type == REL_TYPE && (rel.mode == TargetMode::External || inside(&rel.target));
    known.then(|| rel.target.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_get_relationships() {
        let xml = r##"<xdr:sp><xdr:cNvPr id="2" name="A"><a:hlinkClick r:id="https://example.com/?a=1&amp;b=2" tooltip="t"/></xdr:cNvPr><a:rPr><a:hlinkClick r:id="#Two!B5"/><a:hlinkHover r:id="https://example.com/?a=1&amp;b=2"/></a:rPr></xdr:sp>"##;
        let mut rels = String::new();
        let out = finish(xml, &mut rels);
        assert_eq!(out.matches("r:id=\"rIdH1\"").count(), 2, "{out}");
        assert_eq!(out.matches("r:id=\"rIdH2\"").count(), 1, "{out}");
        assert_eq!(out.matches("xmlns:r=").count(), 3, "{out}");
        assert!(out.contains(r#"tooltip="t""#), "{out}");
        assert_eq!(rels.matches("<Relationship ").count(), 2, "{rels}");
        assert!(
            rels.contains(r#"Target="https://example.com/?a=1&amp;b=2" TargetMode="External""#),
            "{rels}"
        );
        assert!(rels.contains(r##"Target="#Two!B5"/>"##), "{rels}");
        // Known ones are used again.
        let before = rels.clone();
        finish(xml, &mut rels);
        assert_eq!(rels, before);
    }
}
