//! The Format Shape pane: fill, outline, size and position of the selected shape as numbers
//! (`shapeFormat`), and its box set to them (`setShapeBox`; §20.1.7.6 xfrm).

use super::geom::{find, place_slide, BoxR, EMU_PT};
use super::ops::{self, Tx};
use super::{apply_box, node_clone, refuse, SlideSel, R};
use bo_drawingml::color::{resolve, ColorContext};
use bo_model::slide::{Fill, Line, Presentation, ShapeNode, ShapeStyle};
use bo_pptx::inherit::{clr_map_of, theme_of, Level};
use serde::{Deserialize, Serialize};

/// Box of a shape before its rotation: points from the slide's corner, degrees.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShapeBox {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub w: f64,
    /// Height.
    pub h: f64,
    /// Clockwise rotation.
    pub rot: f64,
}

/// Answer of `shapeFormat`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeFormat {
    /// Shape id.
    pub id: u32,
    /// Its box.
    #[serde(rename = "box")]
    pub b: ShapeBox,
    /// `none`, `solid` or `other` (gradient, picture, pattern).
    pub fill: &'static str,
    /// `RRGGBB` of a solid fill.
    pub fill_color: Option<String>,
    /// `none`, `solid` or `other`.
    pub line: &'static str,
    /// `RRGGBB` of a solid outline.
    pub line_color: Option<String>,
    /// Outline width in points.
    pub line_width: f64,
    /// The shape can be filled (not a picture, a table, …).
    pub fillable: bool,
    /// It can have an outline of its own.
    pub lineable: bool,
}

fn paint(f: Option<&Fill>, cx: &ColorContext<'_>) -> (&'static str, Option<String>) {
    match f {
        None | Some(Fill::None) => ("none", None),
        Some(Fill::Solid(c)) => {
            let hex = resolve(c, cx).to_hex() & 0x00FF_FFFF;
            ("solid", Some(format!("{hex:06X}")))
        }
        Some(_) => ("other", None),
    }
}

/// Fill, outline and box of the one selected shape.
pub fn shape_format(pres: &Presentation, sel: &SlideSel) -> Option<ShapeFormat> {
    let [id] = sel.ids.as_slice() else {
        return None;
    };
    let placed = place_slide(pres, sel.slide);
    let p = find(&placed, *id)?;
    let node = ops::node_at(pres, sel.slide, &p.path)?;
    let level = Level::Slide(sel.slide);
    let theme = theme_of(pres, level);
    let map = clr_map_of(pres, level);
    let none = (None, None, None);
    let (fill, line, style): (Option<&Fill>, Option<&Line>, Option<&ShapeStyle>) = match node {
        ShapeNode::Shape(s) => (
            s.props.fill.as_ref(),
            s.props.line.as_ref(),
            s.style.as_ref(),
        ),
        ShapeNode::Picture(x) => (None, x.props.line.as_ref(), x.style.as_ref()),
        ShapeNode::Connector(c) => (None, c.props.line.as_ref(), c.style.as_ref()),
        _ => none,
    };
    let context = |ph_clr| ColorContext {
        theme,
        clr_map: &map,
        ph_clr,
    };
    let plain = context(None);
    // §20.1.4.2.10 fillRef, §20.1.4.2.19 lnRef: the theme's style where the shape sets none.
    let formats = theme.map(|t| &t.formats);
    let from_theme = |idx: u32| (idx as usize).checked_sub(1);
    let fill_ref = style.map(|s| &s.fill_ref);
    let theme_fill = fill_ref
        .and_then(|r| from_theme(r.idx))
        .and_then(|i| formats?.fill_styles.get(i));
    let (kind, color) = if let Some(f) = fill {
        paint(Some(f), &plain)
    } else {
        let ph = fill_ref.and_then(|r| r.color.as_ref());
        paint(theme_fill, &context(ph.map(|c| resolve(c, &plain))))
    };
    let ln_ref = style.map(|s| &s.ln_ref);
    let theme_line = ln_ref
        .and_then(|r| from_theme(r.idx))
        .and_then(|i| formats?.line_styles.get(i));
    let (line_kind, line_color) = if let Some(f) = line.and_then(|l| l.fill.as_ref()) {
        paint(Some(f), &plain)
    } else {
        let ph = ln_ref.and_then(|r| r.color.as_ref());
        paint(
            theme_line.and_then(|l| l.fill.as_ref()),
            &context(ph.map(|c| resolve(c, &plain))),
        )
    };
    // §20.1.2.2.24 ln@w: 9525 EMU by default.
    let w = line
        .and_then(|l| l.w)
        .or_else(|| theme_line.and_then(|l| l.w))
        .unwrap_or(9525);
    Some(ShapeFormat {
        id: *id,
        b: ShapeBox {
            x: p.b.cx - p.b.w / 2.0,
            y: p.b.cy - p.b.h / 2.0,
            w: p.b.w,
            h: p.b.h,
            rot: p.b.rot,
        },
        fill: kind,
        fill_color: color,
        line: line_kind,
        line_color,
        line_width: w as f64 / EMU_PT,
        fillable: matches!(node, ShapeNode::Shape(_)),
        lineable: matches!(
            node,
            ShapeNode::Shape(_) | ShapeNode::Picture(_) | ShapeNode::Connector(_)
        ),
    })
}

/// `setShapeBox`.
pub(super) fn cmd_set_box(tx: &mut Tx<'_>, sel: &SlideSel, b: ShapeBox) -> R<()> {
    let [id] = sel.ids.as_slice() else {
        return refuse("noSelection");
    };
    let ok = |v: f64| v.is_finite() && v.abs() <= 10_000.0;
    if ![b.x, b.y, b.w, b.h, b.rot].into_iter().all(ok) || b.w < 0.0 || b.h < 0.0 {
        return refuse("badBox");
    }
    let placed = place_slide(tx.pres, sel.slide);
    let Some(p) = find(&placed, *id) else {
        return refuse("noShape");
    };
    let mut n = node_clone(tx.pres, sel.slide, &p.path)?;
    let to = BoxR {
        cx: b.x + b.w / 2.0,
        cy: b.y + b.h / 2.0,
        w: b.w,
        h: b.h,
        rot: b.rot.rem_euclid(360.0),
    };
    apply_box(tx.pres, sel.slide, &mut n, p, &to);
    tx.replace_node(sel.slide, &p.path, n)?;
    Ok(())
}
