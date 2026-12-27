//! Text boxes with equations over the cells: a shape (ECMA-376 Part 1, §20.5.2.29 sp) with an Office
//! Math zone (§22.1.2.77 oMath) in an `a14:m` of its text ([MS-ODRAWXML] 2.6). The anchor holds
//! it in an `mc:AlternateContent` (ECMA-376 Part 3, §10.2.1) whose choice requires `a14`; the
//! fallback is the same box with the equation in the linear format as text.

use std::fmt::Write as _;

use crate::chart::Node;
use bo_opc::xml::escape;

const A14_NS: &str = "http://schemas.microsoft.com/office/drawing/2010/main";
const M_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
/// Start of an equation in an object's element.
const ZONE: &str = "<a14:m";

/// `n` is an `a14:m`: math in a paragraph (`a` has no element of that name).
pub(crate) fn is_zone(n: &Node) -> bool {
    n.name == "m" && (n.child("oMathPara").is_some() || n.child("oMath").is_some())
}

fn has_zone(n: &Node) -> bool {
    n.children.iter().any(|c| is_zone(c) || has_zone(c))
}

/// Whether the element of an object holds an equation.
#[must_use]
pub fn is_equation(xml: &str) -> bool {
    xml.contains("<a14:m>") || xml.contains("<a14:m ")
}

/// The object with an equation in the alternate content of `anchor`.
pub(crate) fn object(anchor: &Node) -> Option<&Node> {
    let choices = anchor.child("AlternateContent")?.children.iter();
    choices.filter(|c| c.name == "Choice").find_map(|c| {
        let [one] = c.children.as_slice() else {
            return None;
        };
        (matches!(one.name.as_str(), "sp" | "grpSp") && has_zone(one)).then_some(one)
    })
}

/// `rPr` of the math namespace (§22.1.2.91), not the DrawingML one that follows it in a run.
fn math_props(n: &Node) -> bool {
    n.attrs.is_empty()
        && (n.children.iter()).all(|c| {
            matches!(
                c.name.as_str(),
                "lit" | "nor" | "scr" | "sty" | "brk" | "aln"
            )
        })
}

/// Writes the zone `n` with the prefixes `a14` and `m`; `drawing` writes the DrawingML run
/// properties in it.
pub(crate) fn write_zone(
    n: &Node,
    drawing: &dyn Fn(&Node, &mut String) -> bool,
    out: &mut String,
) -> bool {
    fn math(
        n: &Node,
        root: bool,
        drawing: &dyn Fn(&Node, &mut String) -> bool,
        out: &mut String,
    ) -> bool {
        let _ = write!(out, "<m:{}", n.name);
        if root {
            let _ = write!(out, " xmlns:m=\"{M_NS}\"");
        }
        for (k, v) in &n.attrs {
            if k == "xmlns" || k.starts_with("xmlns:") {
                continue;
            }
            match k.rsplit_once(':') {
                Some(("xml", _)) | None => {
                    let _ = write!(out, " {k}=\"{}\"", escape(v));
                }
                Some((_, name)) => {
                    let _ = write!(out, " m:{name}=\"{}\"", escape(v));
                }
            }
        }
        if n.children.is_empty() && n.text.is_empty() {
            out.push_str("/>");
            return true;
        }
        out.push('>');
        if n.children.is_empty() {
            out.push_str(&escape(&n.text));
        }
        for c in &n.children {
            let of_drawing = c.name == "rPr" && (n.name == "ctrlPr" || !math_props(c));
            if !(if of_drawing {
                drawing(c, out)
            } else {
                math(c, false, drawing, out)
            }) {
                return false;
            }
        }
        let _ = write!(out, "</m:{}>", n.name);
        true
    }
    let _ = write!(out, "<a14:m xmlns:a14=\"{A14_NS}\">");
    let done = n.children.iter().all(|c| math(c, true, drawing, out));
    out.push_str("</a14:m>");
    done
}

/// An equation as one line of text, escaped: in the linear format, so that fractions and powers
/// still read as such, else the characters of its runs.
fn text_of(zone: &str) -> String {
    let math = zone.find("<m:oMath").map(|at| &zone[at..]);
    if let Some(nodes) = math.and_then(bo_math::from_omml).filter(|n| !n.is_empty()) {
        return escape(&bo_math::to_linear(&nodes));
    }
    let mut out = String::new();
    let mut zone = zone;
    while let Some(t) = zone.find("<m:t") {
        zone = &zone[t + "<m:t".len()..];
        // `m:t` itself, with text.
        let Some(open) = zone.find('>').filter(|_| zone.starts_with(['>', ' '])) else {
            continue;
        };
        if zone[..open].ends_with('/') {
            continue;
        }
        let Some(end) = zone.find("</m:t>") else {
            break;
        };
        out.push_str(&zone[open + 1..end]);
        zone = &zone[end..];
    }
    out
}

/// `xml` with every equation as a run of text.
fn plain(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(s) = rest.find(ZONE) {
        let Some(e) = rest[s..].find("</a14:m>").map(|e| s + e) else {
            break;
        };
        out.push_str(&rest[..s]);
        out.push_str("<a:r><a:rPr lang=\"en-US\"/><a:t>");
        out.push_str(&text_of(&rest[s..e]));
        out.push_str("</a:t></a:r>");
        rest = &rest[e + "</a14:m>".len()..];
    }
    out.push_str(rest);
    out
}

/// What an anchor holds for `object`: the object itself, or the choice of it when it has an
/// equation.
pub(crate) fn in_anchor(object: String) -> String {
    if !is_equation(&object) {
        return object;
    }
    let text = plain(&object);
    format!(
        "<mc:AlternateContent xmlns:mc=\"{MC_NS}\"><mc:Choice xmlns:a14=\"{A14_NS}\" Requires=\"a14\">{object}</mc:Choice><mc:Fallback>{text}</mc:Fallback></mc:AlternateContent>"
    )
}

/// Makes the fallback after the object at `start..end` of drawing part `data` anew, up to
/// `limit` (the end of its anchor).
pub(crate) fn follow(data: &mut Vec<u8>, (start, end): (usize, usize), limit: usize) {
    let new = (|| {
        let text = std::str::from_utf8(data).ok()?;
        let object = text.get(start..end)?;
        if !is_equation(object) {
            return None;
        }
        let tail = text.get(end..limit)?;
        let tag = tail.find(":Fallback")?;
        let open = tag + tail[tag..].find('>')? + 1;
        if tail[..open].ends_with("/>") {
            return None;
        }
        let close = tail.rfind(":Fallback>")?;
        let close = tail[..close].rfind("</")?;
        (open <= close).then(|| (end + open, end + close, plain(object)))
    })();
    if let Some((s, e, with)) = new {
        data.splice(s..e, with.into_bytes());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::chart::parse_dom;

    const BOX: &str = r#"<xdr:sp><xdr:txBody><a:p><a14:m><m:oMath xmlns:m="m"><m:f><m:fPr><m:ctrlPr><a:rPr i="1"/></m:ctrlPr></m:fPr><m:num><m:r><m:rPr><m:sty m:val="p"/></m:rPr><a:rPr sz="1100"/><m:t>a&lt;b</m:t></m:r></m:num><m:den><m:r><m:t xml:space="preserve"> 2</m:t></m:r></m:den></m:f></m:oMath></a14:m></a:p></xdr:txBody></xdr:sp>"#;

    #[test]
    fn a_zone_keeps_its_namespaces() {
        let dom = parse_dom(BOX.as_bytes(), "x").unwrap();
        let p = dom.path(&["txBody", "p"]).unwrap();
        let zone = p.child("m").unwrap();
        assert!(is_zone(zone));
        let mut out = String::new();
        let drawing = |n: &Node, out: &mut String| {
            let _ = write!(out, "<a:{}/>", n.name);
            true
        };
        assert!(write_zone(zone, &drawing, &mut out));
        assert!(out.contains("<m:ctrlPr><a:rPr/></m:ctrlPr>"), "{out}");
        assert!(
            out.contains(r#"<m:rPr><m:sty m:val="p"/></m:rPr><a:rPr/><m:t>a&lt;b</m:t>"#),
            "{out}"
        );
        assert!(
            out.contains(r#"<m:t xml:space="preserve"> 2</m:t>"#),
            "{out}"
        );
    }

    #[test]
    fn the_fallback_is_the_linear_format_and_follows() {
        let xml = in_anchor(BOX.to_owned());
        // Upright text reads whole, so it needs no parentheses.
        assert!(xml.contains("<a:t>a&lt;b/( 2)</a:t>"), "{xml}");
        let start = xml.find("<xdr:sp>").unwrap();
        let end = start + BOX.len();
        let mut data = xml.replacen(" 2</m:t>", " 3</m:t>", 1).into_bytes();
        let limit = data.len();
        follow(&mut data, (start, end), limit);
        let now = String::from_utf8(data).unwrap();
        assert!(now.contains("<a:t>a&lt;b/( 3)</a:t>"), "{now}");
        assert_eq!(now.matches("Fallback").count(), 2);
        let plain_box = "<xdr:sp/>".to_owned();
        assert_eq!(in_anchor(plain_box.clone()), plain_box);
    }
}
