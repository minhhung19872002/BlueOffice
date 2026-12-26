//! Lines, curves and scribbles drawn on the slide (Insert › Shapes › Lines).
//!
//! A line is a §19.3.1.19 `p:cxnSp`: an end near a connection site of a shape is glued to it
//! (§20.1.2.2.36 stCxn, §20.1.2.2.13 endCxn). A freeform is a §19.3.1.43 `p:sp` with a
//! §20.1.9.8 `a:custGeom` in the coordinates of its box.

use super::geom::{place_slide, EMU_PT};
use super::ops::Tx;
use super::{build, connect, defaults, insert_top, next_shape_id, refuse, SlideSel, R};
use bo_model::slide::{CustomGeometry, GeomPath, Geometry, Line, LineEnd, PathCommand, ShapeNode};
use bo_model::slide::{Fill, Xfrm};
use serde::Deserialize;

/// Most points of one freeform.
const MAX_POINTS: usize = 20_000;

/// A line drawn from one point to another (points of the slide).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewLine {
    /// Connector preset (`straightConnector1`, `bentConnector3`, `curvedConnector3`, …).
    pub preset: String,
    /// Start.
    pub from: [f64; 2],
    /// End.
    pub to: [f64; 2],
    /// An arrow at the start.
    #[serde(default)]
    pub head: bool,
    /// An arrow at the end.
    #[serde(default)]
    pub tail: bool,
    /// How near an end has to be to a connection site (points).
    #[serde(default)]
    pub tolerance: f64,
}

/// An outline drawn point by point (points of the slide).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewFreeform {
    /// Points in order.
    pub points: Vec<[f64; 2]>,
    /// The last point joins the first: the shape is filled.
    #[serde(default)]
    pub closed: bool,
    /// Curves through the points instead of straight lines.
    #[serde(default)]
    pub smooth: bool,
}

fn finite(p: &[f64; 2]) -> bool {
    p.iter().all(|v| v.is_finite() && v.abs() < 1e6)
}

/// Insert › Shapes › a line or connector.
pub fn cmd_line(tx: &mut Tx<'_>, sel: &mut SlideSel, l: &NewLine) -> R<()> {
    let known = l.preset == "line" || l.preset.contains("Connector");
    if !known || bo_drawingml::preset(&l.preset).is_none() {
        return refuse("unknownPreset");
    }
    if !finite(&l.from) || !finite(&l.to) {
        return refuse("badPoint");
    }
    let id = next_shape_id(tx.pres, sel.slide);
    let Some(mut node) = build::connector(id, &l.preset) else {
        return refuse("build");
    };
    let end = |on: bool| {
        on.then(|| LineEnd {
            kind: Some("triangle".into()),
            ..LineEnd::default()
        })
    };
    if let ShapeNode::Connector(c) = &mut node {
        c.props.line = None;
    }
    defaults::apply(tx.pres, sel.slide, &mut node);
    let ShapeNode::Connector(mut c) = node else {
        return refuse("build");
    };
    if l.head || l.tail {
        let line = c.props.line.get_or_insert_with(Line::default);
        line.head = end(l.head);
        line.tail = end(l.tail);
    }
    let placed = place_slide(tx.pres, sel.slide);
    let at = |p: [f64; 2]| {
        connect::nearest_site(tx.pres, sel.slide, &placed, p[0], p[1], l.tolerance, id)
    };
    let (a, b) = (at(l.from), at(l.to));
    connect::set_cxn_ref(&mut c, 0, a.map(|h| (h.0, h.1)));
    connect::set_cxn_ref(&mut c, 1, b.map(|h| (h.0, h.1)));
    let base = c.props.xfrm.clone().unwrap_or_default();
    c.props.xfrm = Some(connect::xfrm_between(
        &base,
        a.map_or((l.from[0], l.from[1]), |h| h.2),
        b.map_or((l.to[0], l.to[1]), |h| h.2),
    ));
    insert_top(tx, sel, Some(ShapeNode::Connector(c)))
}

fn emu(v: f64) -> i64 {
    #[allow(clippy::cast_possible_truncation)]
    let n = (v * EMU_PT).round() as i64;
    n
}

/// Insert › Shapes › Freeform and Scribble.
pub fn cmd_freeform(tx: &mut Tx<'_>, sel: &mut SlideSel, f: &NewFreeform) -> R<()> {
    let mut pts: Vec<[f64; 2]> = f.points.clone();
    pts.dedup();
    if pts.len() < 2 || pts.len() > MAX_POINTS || !pts.iter().all(finite) {
        return refuse("badPoint");
    }
    if f.closed && pts.len() > 2 && pts.first() == pts.last() {
        pts.pop();
    }
    let min = |i: usize| pts.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min);
    let max = |i: usize| pts.iter().map(|p| p[i]).fold(f64::NEG_INFINITY, f64::max);
    let (x, y) = (min(0), min(1));
    let (w, h) = (emu(max(0) - x), emu(max(1) - y));
    let at = |p: [f64; 2]| (emu(p[0] - x).to_string(), emu(p[1] - y).to_string());
    let closed = f.closed && pts.len() > 2;
    let n = pts.len();
    let mut commands = Vec::with_capacity(n + 2);
    let first = at(pts[0]);
    commands.push(PathCommand::MoveTo(first.0, first.1));
    for i in 1..if closed { n + 1 } else { n } {
        let to = pts[i % n];
        if f.smooth {
            // Catmull-Rom through the points as cubic curves.
            let near = |k: isize| -> [f64; 2] {
                let m = n as isize;
                let k = if closed {
                    k.rem_euclid(m)
                } else {
                    k.clamp(0, m - 1)
                };
                pts[usize::try_from(k).unwrap_or(0)]
            };
            let i = i as isize;
            let (p0, p1, p3) = (near(i - 2), near(i - 1), near(i + 1));
            let c1 = [0, 1].map(|k| p1[k] + (to[k] - p0[k]) / 6.0);
            let c2 = [0, 1].map(|k| to[k] - (p3[k] - p1[k]) / 6.0);
            let ((ax, ay), (bx, by), (tx_, ty)) = (at(c1), at(c2), at(to));
            commands.push(PathCommand::CubicTo([ax, ay, bx, by, tx_, ty]));
        } else {
            let (tx_, ty) = at(to);
            commands.push(PathCommand::LineTo(tx_, ty));
        }
    }
    if closed {
        commands.push(PathCommand::Close);
    }
    let id = next_shape_id(tx.pres, sel.slide);
    let Some(mut node) = build::preset_shape(id, "rect", x, y, 1.0, 1.0) else {
        return refuse("build");
    };
    defaults::apply(tx.pres, sel.slide, &mut node);
    if let ShapeNode::Shape(s) = &mut node {
        s.nv.name = format!("Freeform {id}");
        s.props.xfrm = Some(Xfrm {
            off: Some((emu(x), emu(y))),
            ext: Some((w, h)),
            ..Xfrm::default()
        });
        s.props.geometry = Some(Geometry::Custom(CustomGeometry {
            rect: Some(["l", "t", "r", "b"].map(String::from)),
            paths: vec![GeomPath {
                w: Some(w),
                h: Some(h),
                commands,
                ..GeomPath::default()
            }],
            ..CustomGeometry::default()
        }));
        if !closed {
            s.props.fill = Some(Fill::None);
        }
    }
    insert_top(tx, sel, Some(node))
}
