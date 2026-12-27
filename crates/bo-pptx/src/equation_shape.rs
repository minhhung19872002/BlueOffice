//! Text boxes with equations on slides: a shape (ECMA-376 Part 1, §19.3.1.43) with an `a14:m` zone
//! in its text ([MS-ODRAWXML] 2.6), wrapped by producers in `mc:AlternateContent` (ECMA-376 Part 3,
//! §10.2.1) whose choice requires `a14`; the fallback is the same box filled with a picture of the
//! equation.
//!
//! As with charts ([`crate::chartex_frame`]), the reader models the shape of the choice and keeps
//! the wrapper in [`Shape::alt`]; the writer puts the shape back and lets the fallback follow a
//! moved or renamed box. A table with an equation in a cell stands in the same wrapper; its fallback
//! is the table with the equations as linear text.

use bo_drawingml::dom::write_element;
use bo_model::slide::{
    GraphicContent, GraphicFrame, NonVisual, Shape, ShapeNode, TextBody, TextRun, XmlElement,
    XmlNode,
};

/// An element holding a paragraph with an equation (`a:p/a14:m`, [MS-ODRAWXML]).
pub(crate) fn has_math(e: &XmlElement) -> bool {
    (e.local() == "p" && e.elements().any(|c| c.local() == "m")) || e.elements().any(has_math)
}

/// The shape's text holds an equation.
#[must_use]
pub fn is_equation(s: &Shape) -> bool {
    s.text.as_ref().is_some_and(has_zone)
}

fn has_zone(t: &TextBody) -> bool {
    t.paragraphs
        .iter()
        .flat_map(|p| &p.runs)
        .any(|r| matches!(r, TextRun::Other(el) if el.local() == "m"))
}

/// A cell of the frame's table holds an equation.
#[must_use]
pub fn is_equation_table(f: &GraphicFrame) -> bool {
    let GraphicContent::Table(t) = &f.content else {
        return false;
    };
    t.rows
        .iter()
        .flat_map(|r| &r.cells)
        .filter_map(|c| c.text.as_ref())
        .any(has_zone)
}

/// The frame of an `mc:AlternateContent` whose choice holds just a table with an equation.
#[must_use]
pub fn alternate_equation_table(el: &XmlElement) -> Option<&XmlElement> {
    if el.local() != "AlternateContent" {
        return None;
    }
    let choice = el.elements().find(|c| c.local() == "Choice")?;
    let mut kids = choice.elements();
    let f = kids.next()?;
    let table = |f: &XmlElement| {
        let data = f.elements().find(|c| c.local() == "graphic")?;
        let data = data.elements().find(|c| c.local() == "graphicData")?;
        data.elements().find(|c| c.name == "a:tbl").map(has_math)
    };
    (kids.next().is_none() && f.name == "p:graphicFrame" && table(f) == Some(true)).then_some(f)
}

/// What to write for the table `f` with equations, `frame` its markup: the wrapper it was read
/// from while nothing has changed, else a new one with the equations as text in the fallback.
#[must_use]
pub fn write_table_alternate(f: &GraphicFrame, frame: XmlElement) -> XmlElement {
    if let Some(alt) = f.alt.as_deref() {
        let was = alternate_equation_table(alt).map(crate::parse_node);
        if let Some(ShapeNode::Frame(mut was)) = was {
            was.alt.clone_from(&f.alt);
            if *was == *f {
                return alt.clone();
            }
        }
    }
    let mut plain = frame.clone();
    as_text(&mut plain);
    let element = |name: &str, attrs: &[(&str, &str)], child: Vec<XmlElement>| XmlElement {
        attrs: attrs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        children: child.into_iter().map(XmlNode::Element).collect(),
        ..XmlElement::new(name)
    };
    // ECMA-376 Part 3, §10.2.1 AlternateContent; `a14` is the namespace of [MS-ODRAWXML] 2.6 m.
    let a14 = "http://schemas.microsoft.com/office/drawing/2010/main";
    element(
        "mc:AlternateContent",
        &[(
            "xmlns:mc",
            "http://schemas.openxmlformats.org/markup-compatibility/2006",
        )],
        vec![
            element(
                "mc:Choice",
                &[("xmlns:a14", a14), ("Requires", "a14")],
                vec![frame],
            ),
            element("mc:Fallback", &[], vec![plain]),
        ],
    )
}

/// Every equation below `e` as a run of its linear text, with the properties of its first run.
fn as_text(e: &mut XmlElement) {
    fn props(e: &XmlElement) -> Option<&XmlElement> {
        e.elements()
            .find_map(|c| (c.name == "a:rPr").then_some(c).or_else(|| props(c)))
    }
    let in_text = e.local() == "p";
    for c in &mut e.children {
        let XmlNode::Element(c) = c else { continue };
        if !(in_text && c.local() == "m") {
            as_text(c);
            continue;
        }
        let mut xml = String::new();
        for zone in c.elements() {
            write_element(zone, &mut xml);
        }
        let linear = bo_math::from_omml(&xml).map(|n| bo_math::to_linear(&n));
        // §21.1.2.3.8 r: the properties, then the text.
        let mut run = XmlElement::new("a:r");
        let own = props(c).cloned();
        run.children.extend(own.map(XmlNode::Element));
        let mut text = XmlElement::new("a:t");
        text.children
            .push(XmlNode::Text(linear.unwrap_or_default()));
        run.children.push(XmlNode::Element(text));
        *c = run;
    }
}

fn is_math_shape(e: &XmlElement) -> bool {
    e.name == "p:sp" && has_math(e)
}

/// The equation box of an `mc:AlternateContent` whose choice holds just that box.
#[must_use]
pub fn alternate_equation_shape(el: &XmlElement) -> Option<&XmlElement> {
    if el.local() != "AlternateContent" {
        return None;
    }
    el.elements()
        .filter(|c| c.local() == "Choice")
        .find_map(|c| {
            let mut kids = c.elements();
            let s = kids.next()?;
            (kids.next().is_none() && is_math_shape(s)).then_some(s)
        })
}

/// What to write for the shape `s` read from the wrapper `alt`: the wrapper with the box of its
/// choice replaced by `sp`, the shape itself once its text has no equation left.
#[must_use]
pub fn write_alternate(s: &Shape, alt: &XmlElement, sp: XmlElement) -> XmlElement {
    if !is_equation(s) {
        return sp;
    }
    let was = match alternate_equation_shape(alt).map(crate::parse_node) {
        Some(ShapeNode::Shape(o)) => Some(o),
        _ => None,
    };
    let moved = was.as_ref().is_none_or(|o| o.props.xfrm != s.props.xfrm);
    let named = |n: &NonVisual| (n.id, n.name.clone(), n.descr.clone());
    let renamed = was.as_ref().is_none_or(|o| named(&o.nv) != named(&s.nv));
    let mut out = alt.clone();
    for c in &mut out.children {
        let XmlNode::Element(c) = c else { continue };
        for n in &mut c.children {
            let XmlNode::Element(e) = n else { continue };
            if is_math_shape(e) {
                *e = sp.clone();
            } else if e.name == "p:sp" || e.name == "p:pic" {
                if let Some(x) = s.props.xfrm.as_ref().filter(|_| moved) {
                    crate::model3d::set_xfrm(e, x);
                }
                if renamed {
                    crate::model3d::set_cnv(e, &s.nv);
                    set_id(e, s.nv.id);
                }
            }
        }
    }
    out
}

/// §19.3.1.12 cNvPr `id` of a shape element.
fn set_id(e: &mut XmlElement, id: u32) -> bool {
    if e.local() == "cNvPr" {
        if let Some(a) = e.attrs.iter_mut().find(|(k, _)| k == "id") {
            a.1 = id.to_string();
        }
        return true;
    }
    e.children.iter_mut().any(|c| match c {
        XmlNode::Element(c) => set_id(c, id),
        XmlNode::Text(_) => false,
    })
}
