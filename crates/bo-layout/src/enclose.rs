//! Enclosed characters (an EQ field of the centred overstrike, ECMA-376 Part 1, §17.16.5.17;
//! see [`bo_model::enclose`]): the text centred in a drawn frame. The frame is an outline, not a
//! glyph, so it looks the same whatever font the text is in.

use crate::drawing::Drawing;
use crate::ruby::{boxed, line_metrics, shape_line};
use crate::style::RunStyle;
use crate::types::{Layer, LineSource, PageItem, PathCmd, ShapePath};
use bo_model::enclose::{EncloseShape, Enclosed};
use bo_model::{Image, Underline};
use bo_text::FontManager;
use std::sync::Arc;

/// Side of the frame over its font size: a frame character fills about this much of its em box.
const FRAME: f32 = 0.94;
/// Stroke width over the size of the text around the field.
const STROKE: f32 = 0.05;
/// Circle by cubic Béziers.
const KAPPA: f32 = 0.552_285;

/// Room for the text in a frame of side 1: its width, and how far its middle is below the
/// frame's (the triangle is wider at the bottom).
fn room(shape: EncloseShape) -> (f32, f32) {
    match shape {
        EncloseShape::Circle => (0.76, 0.0),
        EncloseShape::Square => (0.86, 0.0),
        EncloseShape::Triangle => (0.5, 0.17),
        EncloseShape::Diamond => (0.56, 0.0),
    }
}

/// The outline of a frame of side `s`, inside its box by half the stroke `w`.
fn outline(shape: EncloseShape, s: f32, w: f32) -> Vec<PathCmd> {
    let (a, b) = (w / 2.0, s - w / 2.0);
    let m = s / 2.0;
    match shape {
        EncloseShape::Circle => {
            let k = (m - a) * KAPPA;
            vec![
                PathCmd::M(b, m),
                PathCmd::C(b, m + k, m + k, b, m, b),
                PathCmd::C(m - k, b, a, m + k, a, m),
                PathCmd::C(a, m - k, m - k, a, m, a),
                PathCmd::C(m + k, a, b, m - k, b, m),
                PathCmd::Z,
            ]
        }
        EncloseShape::Square => vec![
            PathCmd::M(a, a),
            PathCmd::L(b, a),
            PathCmd::L(b, b),
            PathCmd::L(a, b),
            PathCmd::Z,
        ],
        EncloseShape::Triangle => vec![
            PathCmd::M(m, a),
            PathCmd::L(b, b),
            PathCmd::L(a, b),
            PathCmd::Z,
        ],
        EncloseShape::Diamond => vec![
            PathCmd::M(m, a),
            PathCmd::L(b, m),
            PathCmd::L(m, b),
            PathCmd::L(a, m),
            PathCmd::Z,
        ],
    }
}

/// The enclosed character `e` in the style `st` of its field, as an inline box.
pub(crate) fn enclosed_object(
    e: &Enclosed,
    st: &RunStyle,
    fonts: &mut FontManager,
) -> Option<(Image, Arc<Drawing>, f32)> {
    let first = e.text.chars().next()?;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (frame, text) = e.sizes((st.size * 2.0).round() as u32);
    let side = frame as f32 / 2.0 * FRAME;
    let (width, drop) = room(e.shape);
    let mut small = st.clone();
    small.size = text as f32 / 2.0;
    // The frame is not underlined or struck, so neither is what is in it.
    small.underline = Underline::None;
    small.strike = false;
    small.double_strike = false;
    let runs = |s: &RunStyle| [(e.text.clone(), s.clone())];
    let mut line = shape_line(fonts, &runs(&small));
    if line.width > side * width && line.width > 0.0 {
        // Two wide characters: smaller still.
        small.size *= side * width / line.width;
        line = shape_line(fonts, &runs(&small));
    }
    // The middle of the ink of the text goes to the middle of the room.
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for f in &line.frags {
        let k = f.size / f32::from(fonts.info(f.face).units_per_em);
        for g in f.glyphs.iter() {
            let x = fonts.glyph_extents(f.face, g.id);
            if x.y_max > x.y_min {
                lo = lo.min(f32::from(x.y_min) * k);
                hi = hi.max(f32::from(x.y_max) * k);
            }
        }
    }
    let ink = if hi > lo {
        lo.midpoint(hi)
    } else {
        small.size * 0.36
    };
    // The frame is centred on the line of the text around it.
    let (a, d) = line_metrics(fonts, st, first);
    let mid = (a - d) / 2.0;
    let asc = a.max(mid + side / 2.0);
    let desc = d.max(side / 2.0 - mid);
    let gap = st.size * 0.03;
    let dx = gap + (side - line.width) / 2.0;
    let dy = -(mid - drop * side) + ink;
    let stroke = (st.size * STROKE).max(0.4);
    let mut out = boxed(
        vec![(line, dx, dy)],
        side + 2.0 * gap,
        asc,
        desc,
        "enclosed characters",
    );
    Arc::make_mut(&mut out.1).items.push(PageItem::Shape {
        x: gap,
        y: asc - mid - side / 2.0,
        w: side,
        h: side,
        paths: vec![ShapePath {
            segs: outline(e.shape, side, stroke),
            fill: None,
            stroke: Some((stroke, st.color, None)),
            style: None,
        }],
        source: LineSource::Other,
        layer: Layer::Front,
        alpha: 1.0,
        z: 0,
    });
    Some(out)
}
