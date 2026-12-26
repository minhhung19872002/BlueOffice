//! Text boxes with equations on slides: a shape (ECMA-376 Part 1, §19.3.1.43) with an `a14:m` zone
//! in its text ([MS-ODRAWXML] 2.6), wrapped by producers in `mc:AlternateContent` (ECMA-376 Part 3,
//! §10.2.1) whose choice requires `a14`; the fallback is the same box filled with a picture of the
//! equation.
//!
//! As with charts ([`crate::chartex_frame`]), the reader models the shape of the choice and keeps
//! the wrapper in [`Shape::alt`]; the writer puts the shape back and lets the fallback follow a
//! moved or renamed box.

use bo_model::slide::{NonVisual, Shape, ShapeNode, TextRun, XmlElement, XmlNode};

/// An element holding a paragraph with an equation (`a:p/a14:m`, [MS-ODRAWXML]).
pub(crate) fn has_math(e: &XmlElement) -> bool {
    (e.local() == "p" && e.elements().any(|c| c.local() == "m")) || e.elements().any(has_math)
}

/// The shape's text holds an equation.
#[must_use]
pub fn is_equation(s: &Shape) -> bool {
    s.text.as_ref().is_some_and(|t| {
        t.paragraphs
            .iter()
            .flat_map(|p| &p.runs)
            .any(|r| matches!(r, TextRun::Other(el) if el.local() == "m"))
    })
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
