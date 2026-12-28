//! What of a shape the pointer meets: a click on its text puts the caret there, one on its fill or
//! its edge takes the shape, and through the inside of a shape without a fill it goes on to what
//! is behind (measured on the reference app).

use super::geom::{BoxR, Placed};
use super::{ops, rich};
use bo_model::slide::{Fill, Geometry, Presentation, Shape, ShapeNode};
use bo_pptx::inherit::{chain, effective_props, Level};
use bo_text::FontManager;

/// The text and the inside of a shape, for [`super::HitBoxes`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Zones {
    /// Where a click goes into the text: the box around its lines, the whole shape while a text
    /// placeholder is empty.
    pub text: Option<BoxR>,
    /// Nothing is painted inside a rectangular outline: only the edge and the text are met.
    pub hollow: bool,
}

/// Zones of the top-level shape `p`; none for groups, pictures, tables and the like.
pub fn zones(pres: &Presentation, slide: usize, p: &Placed, fonts: &mut FontManager) -> Zones {
    let Some(node @ ShapeNode::Shape(s)) = ops::node_at(pres, slide, &p.path) else {
        return Zones::default();
    };
    // An equation is content without a character of its own.
    let empty =
        s.text.as_ref().is_none_or(|t| t.text().is_empty()) && !super::has_equation(node, None);
    let text = if empty {
        s.nv.placeholder.is_some().then_some(p.b)
    } else {
        lines_box(pres, slide, s, &rich::text_box(pres, slide, p, node), fonts)
    };
    Zones {
        text,
        hollow: is_hollow(pres, slide, s),
    }
}

pub(super) fn is_text_box(s: &Shape) -> bool {
    let props = s.nv.drawing_props.as_ref();
    props.is_some_and(|e| {
        e.attrs
            .iter()
            .any(|(k, v)| k == "txBox" && matches!(v.as_str(), "1" | "true"))
    })
}

/// The box around the lines of the text, turned with the shape.
fn lines_box(
    pres: &Presentation,
    slide: usize,
    s: &Shape,
    b: &BoxR,
    fonts: &mut FontManager,
) -> Option<BoxR> {
    let g = rich::geometry(pres, slide, s, b, fonts)?;
    let (mut x0, mut x1) = (f64::MAX, f64::MIN);
    for l in &g.lines {
        for x in l.xs.iter().chain([&l.right]) {
            x0 = x0.min(*x);
            x1 = x1.max(*x);
        }
    }
    let top = g.lines.iter().map(|l| l.top).fold(f64::MAX, f64::min);
    let end = g
        .lines
        .iter()
        .map(|l| l.top + l.height)
        .fold(f64::MIN, f64::max);
    if x1 < x0 || end < top {
        return None;
    }
    let (cx, cy) = b.to_slide(
        f64::midpoint(x0, x1) - b.w / 2.0,
        f64::midpoint(top, end) - b.h / 2.0,
    );
    Some(BoxR {
        cx,
        cy,
        w: x1 - x0,
        h: end - top,
        rot: b.rot,
    })
}

/// No fill (§20.1.8.44 noFill, or none given and none from the style, §20.1.4.1.10 fillRef) in a
/// rectangle. Other outlines are not their box, so their edge cannot be told from it. A text box
/// (§19.3.1.13 cNvSpPr@txBox) that says `noFill` itself is solid to the pointer; one without a
/// fill element, a shape and a placeholder are not (measured on the reference app).
fn is_hollow(pres: &Presentation, slide: usize, s: &Shape) -> bool {
    if is_text_box(s) && matches!(s.props.fill, Some(Fill::None)) {
        return false;
    }
    let ch = chain(pres, Level::Slide(slide), s);
    let props = effective_props(&ch);
    let filled = match &props.fill {
        Some(f) => !matches!(f, Fill::None),
        None => ch
            .iter()
            .find_map(|s| s.style.as_ref())
            .is_some_and(|st| st.fill_ref.idx != 0),
    };
    let rect = match &props.geometry {
        None => true,
        Some(Geometry::Preset { name, .. }) => name == "rect",
        Some(Geometry::Custom(_)) => false,
    };
    !filled && rect
}
