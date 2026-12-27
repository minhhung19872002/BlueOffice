//! The animations of a `.ppt` slide as the timing of a `.pptx` one (`bo_binary::PptTiming` has the
//! same nodes): shapes by their place, texts by paragraphs.

use bo_binary::{PptShape, PptTimeElement, PptTiming};
use bo_model::slide::{XmlElement, XmlNode};

/// ECMA-376 Part 1, §19.3.1.48 `timing` with the shapes as [`bo_pptx::build::SlideSpec::timing`]
/// has them; `places`: each shape of the file with its index in the slide.
pub(super) fn timing(t: &PptTiming, places: &[(&PptShape, usize)]) -> Option<XmlElement> {
    let mut out = XmlElement::new("p:timing");
    let mut nodes = XmlElement::new("p:tnLst");
    nodes
        .children
        .push(XmlNode::Element(element(&t.root, places)?));
    out.children.push(XmlNode::Element(nodes));
    // §19.5.14 bldLst: each shape and group of effects once.
    let mut seen = Vec::new();
    let builds: Vec<XmlNode> = t
        .builds
        .iter()
        .filter(|b| {
            let key = (b.get("spid"), b.get("grpId"));
            let new = !seen.contains(&key);
            seen.push(key);
            new
        })
        .filter_map(|b| Some(XmlNode::Element(element(b, places)?)))
        .collect();
    if !builds.is_empty() {
        let mut list = XmlElement::new("p:bldLst");
        list.children = builds;
        out.children.push(XmlNode::Element(list));
    }
    Some(out)
}

fn element(e: &PptTimeElement, places: &[(&PptShape, usize)]) -> Option<XmlElement> {
    // The clips of a `.ppt` are not read, so nothing can play them.
    if matches!(e.name, "audio" | "video" | "cmd") {
        return None;
    }
    let prefix = if matches!(e.name, "srgbClr" | "schemeClr") {
        "a"
    } else {
        "p"
    };
    let mut out = XmlElement::new(&format!("{prefix}:{}", e.name));
    let shape = e.get("spid").and_then(|v| v.parse::<u32>().ok());
    for (k, v) in &e.attrs {
        match *k {
            "" => out.children.push(XmlNode::Text(v.clone())),
            "spid" => out.attrs.push(("spid".into(), place(shape?, places)?)),
            _ => out.attrs.push(((*k).to_owned(), v.clone())),
        }
    }
    for c in &e.children {
        // §19.5.92 txEl: whole paragraphs are named as such.
        let text = shape
            .filter(|_| c.name == "txEl")
            .and_then(|id| places.iter().find(|(s, _)| s.id == id));
        if let Some((s, _)) = text {
            let mut el = XmlElement::new("p:txEl");
            el.children = c
                .children
                .iter()
                .map(|r| XmlNode::Element(range(r, s)))
                .collect();
            out.children.push(XmlNode::Element(el));
            continue;
        }
        // A list without the node, a node without its list.
        match element(c, places) {
            Some(x) => out.children.push(XmlNode::Element(x)),
            None if e.name.ends_with("Lst") => {}
            None if c.name == "subTnLst" => {}
            None => return None,
        }
    }
    let empty = e.name.ends_with("Lst") && out.children.is_empty();
    (!empty).then_some(out)
}

fn place(id: u32, places: &[(&PptShape, usize)]) -> Option<String> {
    if let Some((_, k)) = places
        .iter()
        .find(|(s, _)| s.id == id || s.table == Some(id))
    {
        return Some(format!("s{k}"));
    }
    let group = places.iter().any(|(s, _)| s.group.contains(&id));
    group.then(|| format!("g{id}"))
}

/// The characters of a range as paragraphs when it starts at one and ends at the end of one
/// (§19.5.65 pRg), else as they are (§19.5.15 charRg).
fn range(r: &PptTimeElement, s: &PptShape) -> XmlElement {
    let at = |k: &str| r.get(k).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let (st, end) = (at("st"), at("end"));
    let mut from = 0;
    let (mut first, mut last) = (None, None);
    for (i, p) in s.text.iter().flat_map(|t| &t.paragraphs).enumerate() {
        let len: usize = p.runs.iter().map(|r| r.text.encode_utf16().count()).sum();
        if from == st {
            first = Some(i);
        }
        // With or without the mark at the end of the paragraph.
        if end == from + len || end == from + len + 1 {
            last = last.or(Some(i));
        }
        from += len + 1;
    }
    let (name, a, b) = match first.zip(last) {
        Some((a, b)) if a <= b => ("p:pRg", a, b),
        _ => ("p:charRg", st, end),
    };
    let mut out = XmlElement::new(name);
    out.attrs.push(("st".into(), a.to_string()));
    out.attrs.push(("end".into(), b.to_string()));
    out
}
