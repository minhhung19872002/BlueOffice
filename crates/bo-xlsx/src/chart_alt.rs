//! Alternative text of a chart, `descr` of its frame's `xdr:cNvPr` (ECMA-376 Part 1, §20.5.2.8),
//! and the macro assigned to the frame (`xdr:graphicFrame@macro`, §20.5.2.16; never run).

use crate::chart_write::{anchor_span, chart_anchor};
use bo_model::sheet::Workbook;
use bo_opc::xml::escape;

/// ` descr="…"`, or nothing.
pub(crate) fn attribute(descr: Option<&str>) -> String {
    descr
        .filter(|d| !d.is_empty())
        .map(|d| {
            let d = escape(d).replace('\n', "&#10;").replace('\r', "");
            format!(" descr=\"{d}\"")
        })
        .unwrap_or_default()
}

/// `xml` with `new` instead of attribute `name` in every start tag that has `tag` in it.
fn with_attribute(xml: &str, tag: &str, name: &str, new: &str) -> String {
    let needle = format!(" {name}=\"");
    let mut out = String::with_capacity(xml.len() + new.len());
    let mut rest = xml;
    while let Some(at) = rest.find(tag) {
        let Some(len) = rest[at..].find('>') else {
            break;
        };
        let tag = &rest[at..at + len];
        out.push_str(&rest[..at]);
        // The values are escaped: a quote in the tag ends one.
        if let Some(s) = tag.find(&needle) {
            let value = s + needle.len();
            let end = tag[value..].find('"').map_or(tag.len(), |e| value + e + 1);
            out.push_str(&tag[..s]);
            out.push_str(new);
            out.push_str(&tag[end..]);
        } else {
            let (head, close) = tag
                .strip_suffix('/')
                .map_or((tag, ""), |t| (t.trim_end(), "/"));
            out.push_str(head);
            out.push_str(new);
            out.push_str(close);
        }
        rest = &rest[at + len..];
    }
    out.push_str(rest);
    out
}

/// `xml` with `descr` in every `cNvPr` start tag (a chartex frame has a second one for
/// applications that do not know it).
fn with_descr(xml: &str, descr: &str) -> String {
    with_attribute(xml, "cNvPr ", "descr", descr)
}

/// Changes the anchor of chart `index` in the drawing part with `change`, if it is there.
/// `false`: there is no such chart, or it is in a group and has no frame of its own.
fn edit_anchor(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    change: &dyn Fn(&str) -> String,
) -> bool {
    let Some(chart) = wb.sheets.get(sheet).and_then(|s| s.charts.get(index)) else {
        return false;
    };
    if chart.in_group.is_some() {
        return false;
    }
    if let Some((drawing, rel_id)) = chart_anchor(wb, sheet, index) {
        let part = wb.opaque.parts.iter_mut().find(|p| p.name == drawing);
        let Some(part) = part else { return false };
        let Ok(text) = std::str::from_utf8(&part.data) else {
            return false;
        };
        let Some((s, e, _)) = anchor_span(text, &rel_id) else {
            return false;
        };
        let anchor = change(&text[s..e]);
        part.data = [&text[..s], &anchor, &text[e..]].concat().into_bytes();
    }
    true
}

/// Gives chart `index` of `sheet` an alternative text; an empty one takes it away. A chart in a
/// group has no frame of its own to describe: `false`.
pub fn set_chart_alt_text(wb: &mut Workbook, sheet: usize, index: usize, descr: &str) -> bool {
    let done = edit_anchor(wb, sheet, index, &|x| {
        with_descr(x, &attribute(Some(descr)))
    });
    if done {
        wb.sheets[sheet].charts[index].descr = (!descr.is_empty()).then(|| descr.to_owned());
    }
    done
}

/// Assigns macro `name` to chart `index` of `sheet`; an empty name takes it away.
pub fn set_chart_macro(wb: &mut Workbook, sheet: usize, index: usize, name: &str) -> bool {
    let new = format!(" macro=\"{}\"", escape(name));
    let done = edit_anchor(wb, sheet, index, &|x| {
        with_attribute(x, "graphicFrame ", "macro", &new)
    });
    if done {
        wb.sheets[sheet].charts[index].macro_name = (!name.is_empty()).then(|| name.to_owned());
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_frame_gets_the_text() {
        let xml = r#"<a:x><xdr:cNvPr id="2" name="Chart 1"/><xdr:cNvPr id="2" descr="old" name="B"><a:y/></xdr:cNvPr></a:x>"#;
        let set = with_descr(xml, &attribute(Some("a \"b\" & c")));
        assert_eq!(set.matches(" descr=\"").count(), 2, "{set}");
        assert!(!set.contains("old"), "{set}");
        assert!(
            set.contains(r#"name="Chart 1" descr="a &quot;b&quot; &amp; c"/>"#),
            "{set}"
        );
        let none = with_descr(&set, &attribute(Some("")));
        assert_eq!(none, xml.replace(r#" descr="old""#, ""));
        let frame = r#"<xdr:graphicFrame macro=""><xdr:nvGraphicFramePr/></xdr:graphicFrame>"#;
        let set = with_attribute(frame, "graphicFrame ", "macro", " macro=\"[0]!Go\"");
        assert_eq!(set, frame.replace("macro=\"\"", "macro=\"[0]!Go\""));
    }
}
