//! Slide shapes as they are on the clipboard and back: the drawing package office programs share
//! ([`bo_drawingml::clipboard`]) has the shapes of `PresentationML` (ECMA-376 Part 1, §19.3.1)
//! under the names of `DrawingML` (§A.4.1 `CT_GvmlShape`), without placeholders: what a shape
//! has from its layout and master is written into it.

use crate::inherit::{self, Level, TextStyleStack};
use bo_drawingml::dom::El;
use bo_model::slide::{
    Attrs, GraphicContent, GraphicFrame, GroupShape, ListStyle, ParaProps, Paragraph, Presentation,
    Shape, ShapeNode, XmlElement, XmlNode,
};

/// `n`, a shape of slide `slide`, for the clipboard; `None` when there is no form for it (it goes
/// as a picture then).
#[must_use]
pub fn to_canvas(pres: &Presentation, slide: usize, n: &ShapeNode) -> Option<XmlElement> {
    let mut el = node(pres, slide, n)?;
    let roots: Vec<&Attrs> = (pres.slides.get(slide))
        .map(|s| &s.info.root_attrs)
        .into_iter()
        .collect();
    crate::write::declare_prefixes(&mut el, &roots);
    // The drawing itself declares these two.
    (el.attrs).retain(|(k, _)| k != "xmlns:a" && k != "xmlns:r");
    Some(el)
}

fn node(pres: &Presentation, slide: usize, n: &ShapeNode) -> Option<XmlElement> {
    match n {
        ShapeNode::Shape(s) => {
            let s = with_inherited(pres, slide, s);
            shape(&crate::write_node(&ShapeNode::Shape(Box::new(s))))
        }
        ShapeNode::Group(g) => {
            let plain = GroupShape {
                children: Vec::new(),
                ..(**g).clone()
            };
            let el = crate::write_node(&ShapeNode::Group(Box::new(plain)));
            let mut out = El::new("a:grpSp")
                .child(about(el.child("p:nvGrpSpPr")?)?)
                .child(renamed(el.child("p:grpSpPr")?, "a:grpSpPr"));
            for c in &g.children {
                out = out.child(node(pres, slide, c)?);
            }
            Some(out.done())
        }
        ShapeNode::Frame(f) => frame(n, f),
        ShapeNode::Picture(_) | ShapeNode::Connector(_) => shape(&crate::write_node(n)),
        ShapeNode::Other(el) => fallback(el),
    }
}

/// The picture other programs show for what they do not know (ECMA-376 Part 3, §10.2.1).
fn fallback(el: &XmlElement) -> Option<XmlElement> {
    let f = el.elements().find(|c| c.local() == "Fallback")?;
    let mut kids = f.elements();
    let one = kids.next().filter(|e| e.name == "p:pic")?;
    kids.next().is_none().then(|| shape(one))?
}

fn frame(n: &ShapeNode, f: &GraphicFrame) -> Option<XmlElement> {
    if let GraphicContent::Other(data) = &f.content {
        if f.alt.is_some() {
            return fallback(&crate::write_node(n))
                .filter(|_| !crate::chartex_frame::is_chartex(f));
        }
        // §19.3.2.4 oleObj: its picture.
        let mut picture = None;
        find(data, "p:pic", &mut |e| picture = shape(e));
        if picture.is_some() {
            return picture;
        }
    }
    let el = crate::write_node(n);
    // A table with an equation is written with a choice for programs that know them.
    let el = if el.name == "p:graphicFrame" {
        el
    } else {
        (crate::equation_shape::alternate_equation_table(&el))?.clone()
    };
    Some(
        El::new("a:graphicFrame")
            .child(about(el.child("p:nvGraphicFramePr")?)?)
            .child(el.child("a:graphic")?.clone())
            .child(renamed(el.child("p:xfrm")?, "a:xfrm"))
            .done(),
    )
}

fn find(el: &XmlElement, name: &str, f: &mut dyn FnMut(&XmlElement)) {
    for c in el.elements() {
        if c.name == name {
            f(c);
        }
        find(c, name, f);
    }
}

fn renamed(el: &XmlElement, name: &str) -> XmlElement {
    XmlElement {
        name: name.to_owned(),
        ..el.clone()
    }
}

/// `p:nvSpPr` and the like: the name and what may be done, without what belongs to a slide
/// (§19.3.1.33 nvPr).
fn about(el: &XmlElement) -> Option<XmlElement> {
    let mut out = El::new(&el.name.replacen("p:", "a:", 1));
    for c in el.elements().filter(|c| c.name != "p:nvPr") {
        out = out.child(renamed(c, &c.name.replacen("p:", "a:", 1)));
    }
    el.child("p:cNvPr").map(|_| out.done())
}

/// `p:sp`, `p:pic` or `p:cxnSp`.
fn shape(el: &XmlElement) -> Option<XmlElement> {
    let name = match el.name.as_str() {
        "p:sp" => "a:sp",
        "p:pic" => "a:pic",
        "p:cxnSp" => "a:cxnSp",
        _ => return None,
    };
    let mut out = El::new(name);
    for c in el.elements() {
        out = match c.name.as_str() {
            "p:nvSpPr" | "p:nvPicPr" | "p:nvCxnSpPr" => out.child(about(c)?),
            "p:spPr" => out.child(renamed(c, "a:spPr")),
            "p:blipFill" => out.child(renamed(c, "a:blipFill")),
            // §20.1.2.2.41 txSp: the text in the box of the shape itself.
            "p:txBody" => out,
            "p:style" => out,
            _ => continue,
        };
        // The order is that of a slide but for the text, which comes before the style there.
        if c.name == "p:spPr" {
            if let Some(t) = el.child("p:txBody") {
                let text = El::new("a:txSp")
                    .child(renamed(t, "a:txBody"))
                    .child(El::new("a:useSpRect").done());
                out = out.child(text.done());
            }
            if let Some(s) = el.child("p:style") {
                out = out.child(renamed(s, "a:style"));
            }
        }
    }
    Some(out.done())
}

/// The shape with all it has from its placeholder and the text styles of its slide.
fn with_inherited(pres: &Presentation, slide: usize, s: &Shape) -> Shape {
    let level = Level::Slide(slide);
    let chain = inherit::chain(pres, level, s);
    let mut out = s.clone();
    // Its wrapper for programs that know no equations: there is one form here.
    out.alt = None;
    if s.nv.placeholder.is_some() {
        let own = out.props.clone();
        out.props = inherit::effective_props(&chain);
        for e in own.extra {
            if !out.props.extra.iter().any(|x| x.xml.name == e.xml.name) {
                out.props.extra.push(e);
            }
        }
        if own.xfrm.is_some() {
            out.props.xfrm = own.xfrm;
        }
        out.nv.placeholder = None;
    }
    if let Some(t) = &mut out.text {
        if s.nv.placeholder.is_some() {
            let mut body = inherit::effective_body(&chain);
            for a in &t.body_pr.attrs {
                if !body.attrs.iter().any(|b| b.0 == a.0) {
                    body.attrs.push(a.clone());
                }
            }
            body.extra.clone_from(&t.body_pr.extra);
            t.body_pr = body;
        }
        let stack = TextStyleStack::new(pres, level, &chain);
        let mut styles = ListStyle::default();
        for (n, l) in styles.levels.iter_mut().enumerate() {
            let at = Paragraph {
                props: Some(ParaProps {
                    lvl: u8::try_from(n).ok(),
                    ..ParaProps::default()
                }),
                ..Paragraph::default()
            };
            let mut p = stack.paragraph(&at);
            p.lvl = None;
            *l = Some(p);
        }
        t.list_style = Some(styles);
    }
    out
}

/// A shape from the clipboard as one of a slide.
#[must_use]
pub fn from_canvas(el: &XmlElement) -> Option<ShapeNode> {
    Some(crate::parse_node(&slide_shape(el, 0)?))
}

fn slide_shape(el: &XmlElement, depth: usize) -> Option<XmlElement> {
    if depth > 64 {
        return None;
    }
    let mut out = El::new(&el.name.replacen("a:", "p:", 1));
    match el.name.as_str() {
        "a:sp" | "a:pic" | "a:cxnSp" => {
            for c in el.elements() {
                out = match c.name.as_str() {
                    "a:nvSpPr" | "a:nvPicPr" | "a:nvCxnSpPr" => out.child(slide_about(c)),
                    "a:spPr" | "a:blipFill" => {
                        out.child(renamed(c, &c.name.replacen("a:", "p:", 1)))
                    }
                    _ => continue,
                };
            }
            if let Some(s) = el.child("a:style") {
                out = out.child(renamed(s, "p:style"));
            }
            if let Some(t) = el.child("a:txSp").and_then(|t| t.child("a:txBody")) {
                out = out.child(renamed(t, "p:txBody"));
            }
        }
        "a:grpSp" => {
            for c in el.elements() {
                out = match c.name.as_str() {
                    "a:nvGrpSpPr" => out.child(slide_about(c)),
                    "a:grpSpPr" => out.child(renamed(c, "p:grpSpPr")),
                    "a:extLst" => continue,
                    _ => out.child(slide_shape(c, depth + 1)?),
                };
            }
        }
        "a:graphicFrame" => {
            out = out
                .child(slide_about(el.child("a:nvGraphicFramePr")?))
                .child(renamed(el.child("a:xfrm")?, "p:xfrm"))
                .child(el.child("a:graphic")?.clone());
        }
        _ => return None,
    }
    Some(out.done())
}

fn slide_about(el: &XmlElement) -> XmlElement {
    let mut out = El::new(&el.name.replacen("a:", "p:", 1));
    for c in el.elements() {
        let mut c = renamed(c, &c.name.replacen("a:", "p:", 1));
        // §20.1.2.2.34 spLocks: a placeholder there is a shape of its own here.
        for l in &mut c.children {
            if let XmlNode::Element(l) = l {
                if l.local() == "spLocks" {
                    l.attrs.retain(|a| a.0 != "noGrp");
                }
            }
        }
        out = out.child(c);
    }
    out.child(El::new("p:nvPr").done()).done()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck(name: &str) -> Presentation {
        let path = format!(
            "{}/../../tests/corpus/slide/{name}.pptx",
            env!("CARGO_MANIFEST_DIR")
        );
        crate::read_pptx(&std::fs::read(path).unwrap()).unwrap()
    }

    fn xml(el: &XmlElement) -> String {
        let mut s = String::new();
        bo_drawingml::dom::write_element(el, &mut s);
        s
    }

    #[test]
    fn a_placeholder_takes_the_look_of_its_master_along() {
        let p = deck("slide-text-bullets");
        let title = &p.slides[0].data.shapes[0];
        let el = to_canvas(&p, 0, title).unwrap();
        let x = xml(&el);
        assert!(!x.contains("<p:") && !x.contains("a:ph "), "{x}");
        assert!(x.contains("sz=\"6000\""), "{x}");
        assert!(x.contains("+mj-lt"), "{x}");
        // §A.4.1: name, properties, text, style.
        let order: Vec<&str> = el.elements().map(XmlElement::local).collect();
        assert_eq!(&order[..3], ["nvSpPr", "spPr", "txSp"]);
        let Some(ShapeNode::Shape(back)) = from_canvas(&el) else {
            panic!("no shape");
        };
        let ShapeNode::Shape(was) = title else {
            panic!("no title");
        };
        assert_eq!(back.nv.placeholder, None);
        assert!(back.props.xfrm.is_some());
        let text = |s: &Shape| s.text.as_ref().unwrap().paragraphs.clone();
        assert_eq!(text(&back), text(was));
    }

    #[test]
    fn shapes_of_a_slide_come_back() {
        for (name, all) in [
            ("slide-shapes-presets", true),
            ("slide-shapes-groups", true),
            ("slide-tables-merge", true),
            ("slide-images-crop", true),
            ("slide-equation", true),
            ("slide-media-video", true),
        ] {
            let p = deck(name);
            for n in &p.slides[0].data.shapes {
                let el = to_canvas(&p, 0, n);
                assert_eq!(el.is_some(), all, "{name}");
                let Some(el) = el else { continue };
                let x = xml(&el);
                assert!(!x.contains("<p:"), "{name}: {x}");
                let back = from_canvas(&el).unwrap();
                let same = std::mem::discriminant(&back) == std::mem::discriminant(n);
                assert!(same, "{name}: {x}");
                assert_eq!(back.nv().map(|v| &v.name), n.nv().map(|v| &v.name));
            }
        }
    }
}
