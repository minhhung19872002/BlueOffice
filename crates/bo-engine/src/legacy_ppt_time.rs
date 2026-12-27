//! The animations of a `.ppt` slide as the timing of a `.pptx` one (`bo_binary::PptTiming` has the
//! same nodes): shapes by their place, texts by paragraphs.

use bo_binary::{PptShape, PptTimeElement, PptTiming};
use bo_model::slide::{XmlElement, XmlNode};
use bo_pptx::build::ShapeSpec;

/// ECMA-376 Part 1, §19.3.1.48 `timing` with the shapes as [`bo_pptx::build::SlideSpec::timing`]
/// has them; `places`: each shape of the file with its index in the slide.
pub(super) fn timing(
    t: &PptTiming,
    places: &[(&PptShape, usize)],
    shapes: &[ShapeSpec],
) -> Option<XmlElement> {
    let mut out = XmlElement::new("p:timing");
    let mut nodes = XmlElement::new("p:tnLst");
    nodes
        .children
        .push(XmlNode::Element(element(&t.root, places, shapes)?));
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
        .filter_map(|b| Some(XmlNode::Element(element(b, places, shapes)?)))
        .collect();
    if !builds.is_empty() {
        let mut list = XmlElement::new("p:bldLst");
        list.children = builds;
        out.children.push(XmlNode::Element(list));
    }
    Some(out)
}

/// The same from the `timing` a newer version wrote; what plays a clip or a part of something that
/// is a picture now is left out.
pub(super) fn newer(
    xml: &str,
    places: &[(&PptShape, usize)],
    shapes: &[ShapeSpec],
) -> Option<XmlElement> {
    let mut out = bo_drawingml::dom::parse(xml.as_bytes(), "/timing").ok()?;
    if out.name != "p:timing" {
        return None;
    }
    own_ids(&mut out, places, shapes, false);
    Some(out)
}

fn own_ids(e: &mut XmlElement, places: &[(&PptShape, usize)], shapes: &[ShapeSpec], gone: bool) {
    let gone = gone
        || (matches!(e.name.as_str(), "p:audio" | "p:video" | "p:cmd")
            && !target(e).is_some_and(|id| {
                let own = |(s, _): &&(&PptShape, usize)| s.id & 0x3FF == id;
                places.iter().find(own).is_some_and(|p| plays(p.1, shapes))
            }));
    let part = e.name == "p:bldGraphic"
        || (e.children.iter()).any(|c| matches!(c, XmlNode::Element(c) if c.name == "p:graphicEl"));
    if let Some((_, v)) = e.attrs.iter_mut().find(|(k, _)| k == "spid") {
        let low = |id: u32| id & 0x3FF;
        let place = v.parse::<u32>().ok().filter(|_| !gone).and_then(|id| {
            let own = places
                .iter()
                .find(|(s, _)| low(s.id) == id || s.table.is_some_and(|t| low(t) == id));
            if let Some((_, k)) = own {
                let whole = shapes
                    .get(*k)
                    .is_some_and(|s| s.chart.is_some() || s.stands_for.is_some());
                return (!part || whole).then(|| format!("s{k}"));
            }
            let mut groups = places.iter().flat_map(|(s, _)| &s.group);
            groups.find(|g| low(**g) == id).map(|g| format!("g{g}"))
        });
        // An id that names no shape: the writer leaves the effect out.
        *v = place.unwrap_or_default();
    }
    for c in &mut e.children {
        if let XmlNode::Element(c) = c {
            own_ids(c, places, shapes, gone);
        }
    }
}

/// The shape is a clip whose data were read.
fn plays(place: usize, shapes: &[ShapeSpec]) -> bool {
    shapes.get(place).is_some_and(|s| s.media.is_some())
}

/// The shape a node acts on.
fn target(e: &XmlElement) -> Option<u32> {
    e.attr("spid").and_then(|v| v.parse().ok()).or_else(|| {
        e.children.iter().find_map(|c| match c {
            XmlNode::Element(c) => target(c),
            XmlNode::Text(_) => None,
        })
    })
}

fn clip(e: &PptTimeElement) -> Option<u32> {
    let own = e.get("spid").and_then(|v| v.parse().ok());
    own.or_else(|| e.children.iter().find_map(clip))
}

fn element(
    e: &PptTimeElement,
    places: &[(&PptShape, usize)],
    shapes: &[ShapeSpec],
) -> Option<XmlElement> {
    // A clip that is a picture now cannot be played.
    if matches!(e.name, "audio" | "video" | "cmd") {
        let id = clip(e)?;
        let (_, k) = places.iter().find(|(s, _)| s.id == id)?;
        if !plays(*k, shapes) {
            return None;
        }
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
        match element(c, places, shapes) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use bo_pptx::build::MediaSpec;

    /// What plays a clip stays when the clip was read and goes when it is only a picture.
    #[test]
    fn a_clip_that_was_read_is_played() {
        let of = |id: u32| PptShape {
            id,
            ..PptShape::default()
        };
        let (sound, film) = (of(2079), of(2080));
        let places = [(&sound, 0), (&film, 1)];
        let shapes = [
            ShapeSpec {
                media: Some(MediaSpec::default()),
                ..ShapeSpec::default()
            },
            ShapeSpec::default(),
        ];
        let node = |name, attrs, children| PptTimeElement {
            name,
            attrs,
            children,
        };
        let call = |id: &str| {
            let to = node("spTgt", vec![("spid", id.to_owned())], vec![]);
            node("cmd", vec![("cmd", "playFrom(0.0)".to_owned())], vec![to])
        };
        let list = node("childTnLst", vec![], vec![call("2079"), call("2080")]);
        let out = element(&list, &places, &shapes).expect("a list");
        assert_eq!(out.children.len(), 1);
        assert!(bo_drawingml::dom::canonical(&out).contains(r#"spid="s0""#));

        let xml = r#"<p:timing><p:cmd><p:spTgt spid="31"/></p:cmd><p:cmd><p:spTgt spid="32"/></p:cmd></p:timing>"#;
        let out = newer(xml, &places, &shapes).expect("a timing");
        let xml = bo_drawingml::dom::canonical(&out);
        assert!(
            xml.contains(r#"spid="s0""#) && xml.contains(r#"spid="""#),
            "{xml}"
        );
    }
}
