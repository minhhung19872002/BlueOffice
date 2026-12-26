//! Shape outline tools (CORE-SHAPE-001): edit points of a freeform
//! (ECMA-376 Part 1, §20.1.9.8 custGeom with literal coordinates, §20.1.9.15
//! path) and merging shapes with polygon boolean operations (union, combine,
//! fragment, intersect, subtract) into new freeforms.
//!
//! The geometry work lives in [`bo_drawingml::freeform`] and
//! [`bo_drawingml::boolean`] (shared with the other DrawingML hosts); this
//! module builds the undoable transactions. Points are edited by [`crate::point_edit`],
//! shared with the shapes of documents.

use super::connect::{flips, to_local, to_slide, visual};
use super::geom::{find, place_slide, BoxR, Placed, EMU_PT};
use super::ops::{self, Tx};
use super::{next_shape_id, node_clone, refuse, the_one, EditError, SlideSel, R};
use crate::point_edit::{self, Edited, Frame, PathOut};
use bo_drawingml::boolean::{self, BoolOp, Contour, Region};
use bo_drawingml::freeform::{editable, has_outline_sites, outline_sites};
use bo_drawingml::geom::FillMode;
use bo_model::slide::{
    CustomGeometry, GeomPath, Geometry, PathCommand, Presentation, ShapeNode, Xfrm,
};
use serde::{Deserialize, Serialize};

pub use crate::point_edit::{PointEdit, PointType};

/// Flattening tolerance of curves for merging, in points.
const FLATTEN_TOL: f64 = 0.05;

/// Merge operation on two or more selected shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MergeOp {
    /// One shape covering all of them.
    Union,
    /// Union without the overlaps (exclusive or).
    Combine,
    /// Every piece of the overlay as its own shape.
    Fragment,
    /// The area common to all of them.
    Intersect,
    /// The first selected shape minus the others.
    Subtract,
}

/// The selected freeform's editable outline.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeformOut {
    /// Shape id.
    pub id: u32,
    /// Paths.
    pub paths: Vec<PathOut>,
}

fn custom_of(n: &ShapeNode) -> Option<&CustomGeometry> {
    match n {
        ShapeNode::Shape(s) => match &s.props.geometry {
            Some(Geometry::Custom(c)) => Some(c),
            _ => None,
        },
        _ => None,
    }
}

/// Where a shape's own coordinates are on the slide.
fn frame_of(b: &BoxR, f: (bool, bool)) -> Frame<'static> {
    let (b, b2) = (*b, *b);
    Frame {
        w: b.w,
        h: b.h,
        to_page: Box::new(move |x, y| to_slide(&b, f, x, y)),
        to_local: Box::new(move |x, y| to_local(&b2, f, x, y)),
    }
}

/// Editable outline of a placed freeform (custom geometry with literal paths).
pub fn freeform_out(
    pres: &Presentation,
    slide: usize,
    p: &Placed,
    n: &ShapeNode,
) -> Option<FreeformOut> {
    let c = custom_of(n)?;
    let f = visual(p, flips(pres, slide, n));
    let paths = point_edit::outline(c, &frame_of(&p.b, f))?;
    Some(FreeformOut { id: p.id, paths })
}

/// Size of a shape in EMU (its own xfrm ext, else its visual box).
fn ext_emu(pres: &Presentation, slide: usize, p: &Placed, n: &ShapeNode) -> (i64, i64) {
    super::geom::node_xfrm(pres, slide, n)
        .and_then(|x| x.ext)
        .unwrap_or((
            (p.b.w * EMU_PT).round() as i64,
            (p.b.h * EMU_PT).round() as i64,
        ))
}

/// Replace a shape's geometry by its editable custom form.
fn editable_node(pres: &Presentation, slide: usize, p: &Placed, n: &ShapeNode) -> R<ShapeNode> {
    let ShapeNode::Shape(s) = n else {
        return refuse("noFreeform");
    };
    if p.b.w < 0.01 || p.b.h < 0.01 {
        return refuse("noFreeform");
    }
    let (w, h) = ext_emu(pres, slide, p, n);
    let c = editable(s.props.geometry.as_ref(), w, h);
    let mut out = s.clone();
    out.props.geometry = Some(Geometry::Custom(c));
    Ok(ShapeNode::Shape(out))
}

/// Edit points: turn the selected shape's outline into a freeform.
pub fn cmd_convert(tx: &mut Tx<'_>, sel: &SlideSel) -> R<()> {
    let (p, n) = the_one(tx, sel)?;
    let new = editable_node(tx.pres, sel.slide, &p, &n)?;
    if new != n {
        tx.replace_node(sel.slide, &p.path, new)?;
    }
    Ok(())
}

/// Apply one point edit to the selected shape (converted to a freeform first).
pub fn cmd_point_edit(tx: &mut Tx<'_>, sel: &SlideSel, edit: &PointEdit) -> R<()> {
    let (p, n) = the_one(tx, sel)?;
    let node = editable_node(tx.pres, sel.slide, &p, &n)?;
    let ShapeNode::Shape(mut s) = node else {
        return refuse("noFreeform");
    };
    let Some(Geometry::Custom(mut c)) = s.props.geometry.take() else {
        return refuse("noFreeform");
    };
    let f = visual(&p, flips(tx.pres, sel.slide, &n));
    // Vertex sites keep their order when the points stay the same (a moved point keeps the
    // connectors glued to it); other edits glue them to the nearest new site.
    let same_points = has_outline_sites(&c)
        && matches!(
            edit,
            PointEdit::Move { .. }
                | PointEdit::Handle { .. }
                | PointEdit::Segment { .. }
                | PointEdit::PointType { .. }
        );
    let Edited {
        bounds: [x0, y0, x1, y1],
        refit,
    } = point_edit::apply(&mut c, &frame_of(&p.b, f), edit).map_err(EditError::Refused)?;
    let (nw, nh) = (x1 - x0, y1 - y0);
    // CORE-SHAPE-001: the glue points follow the new outline (§20.1.9.10 cxnLst).
    outline_sites(&mut c);
    s.props.geometry = Some(Geometry::Custom(c));
    if refit {
        let base = super::geom::node_xfrm(tx.pres, sel.slide, &n).unwrap_or_default();
        let (cx, cy) = to_slide(&p.b, f, f64::midpoint(x0, x1), f64::midpoint(y0, y1));
        let nb = BoxR {
            cx,
            cy,
            w: nw,
            h: nh,
            rot: p.b.rot,
        };
        s.props.xfrm = Some(p.frame.to_xfrm(&nb, &base));
    }
    tx.replace_node(sel.slide, &p.path, ShapeNode::Shape(s))?;
    if !same_points {
        super::reglue(tx, sel.slide, &[p.id], &[p.id])?;
    }
    Ok(())
}

/// Filled region of a placed shape in slide points (paths with `fill="none"`
/// only outline, §20.1.9.15).
fn region_of(pres: &Presentation, slide: usize, p: &Placed, n: &ShapeNode) -> Option<Region> {
    let ShapeNode::Shape(s) = n else { return None };
    let f = visual(p, flips(pres, slide, n));
    let mut warn = Vec::new();
    let e = bo_drawingml::evaluate_geometry_pt(s.props.geometry.as_ref(), p.b.w, p.b.h, &mut warn);
    let polys: Vec<Vec<Contour>> = e
        .paths
        .iter()
        .filter(|q| q.fill != FillMode::None)
        .map(|q| {
            boolean::flatten(&q.segs, FLATTEN_TOL)
                .into_iter()
                .map(|c| {
                    c.into_iter()
                        .map(|(x, y)| to_slide(&p.b, f, x, y))
                        .collect()
                })
                .collect()
        })
        .collect();
    Some(Region { polys })
}

/// Custom geometry and box (slide points) of contours.
fn geometry_of(cs: &[Contour]) -> Option<(CustomGeometry, Xfrm)> {
    let mut b: Option<[f64; 4]> = None;
    for &(x, y) in cs.iter().flatten() {
        let e = b.get_or_insert([x, y, x, y]);
        e[0] = e[0].min(x);
        e[1] = e[1].min(y);
        e[2] = e[2].max(x);
        e[3] = e[3].max(y);
    }
    let [x0, y0, x1, y1] = b?;
    let emu = |v: f64| (v * EMU_PT).round() as i64;
    let (w, h) = (emu(x1 - x0).max(1), emu(y1 - y0).max(1));
    let mut cmds = Vec::new();
    for c in cs {
        for (i, &(x, y)) in c.iter().enumerate() {
            let (px, py) = (emu(x - x0).to_string(), emu(y - y0).to_string());
            // §20.1.9.16 moveTo, §20.1.9.13 lnTo, §20.1.9.4 close.
            cmds.push(if i == 0 {
                PathCommand::MoveTo(px, py)
            } else {
                PathCommand::LineTo(px, py)
            });
        }
        cmds.push(PathCommand::Close);
    }
    let geom = CustomGeometry {
        rect: Some(["l".into(), "t".into(), "r".into(), "b".into()]),
        paths: vec![GeomPath {
            w: Some(w),
            h: Some(h),
            commands: cmds,
            ..GeomPath::default()
        }],
        ..CustomGeometry::default()
    };
    let x = Xfrm {
        off: Some((emu(x0), emu(y0))),
        ext: Some((w, h)),
        ..Xfrm::default()
    };
    Some((geom, x))
}

/// Merge the selected shapes (selection order: the first one gives the
/// formatting and is what `subtract` subtracts from).
pub fn cmd_merge(tx: &mut Tx<'_>, sel: &mut SlideSel, op: MergeOp) -> R<()> {
    let placed = place_slide(tx.pres, sel.slide);
    let items: Vec<Placed> = sel
        .ids
        .iter()
        .filter_map(|id| find(&placed, *id).cloned())
        .collect();
    if items.len() < 2 {
        return refuse("mergeNeedsTwo");
    }
    // Shapes side by side in the same container: the slide, or one group (CORE-SHAPE-001).
    let parent: Vec<usize> = items[0].path[..items[0].path.len() - 1].to_vec();
    let mut regions = Vec::new();
    let mut nodes = Vec::new();
    for p in &items {
        if p.path.len() != parent.len() + 1 || p.path[..parent.len()] != parent[..] {
            return refuse("mergeSameGroup");
        }
        let n = node_clone(tx.pres, sel.slide, &p.path)?;
        let r =
            region_of(tx.pres, sel.slide, p, &n).ok_or(EditError::Refused("mergeShapesOnly"))?;
        regions.push(r);
        nodes.push(n);
    }
    let bop = match op {
        MergeOp::Union => Some(BoolOp::Union),
        MergeOp::Combine => Some(BoolOp::Xor),
        MergeOp::Intersect => Some(BoolOp::Intersect),
        MergeOp::Subtract => Some(BoolOp::Subtract),
        MergeOp::Fragment => None,
    };
    let pieces: Vec<Vec<Contour>> = if let Some(bop) = bop {
        let r = boolean::combine(&regions, bop);
        if r.is_empty() {
            Vec::new()
        } else {
            vec![r]
        }
    } else {
        boolean::fragment(&regions)
    };
    if pieces.is_empty() {
        return refuse("mergeEmpty");
    }
    let mut out = Vec::new();
    for (next, piece) in (next_shape_id(tx.pres, sel.slide)..).zip(pieces.iter()) {
        // Formatting: the first selected shape covering the piece.
        let from = boolean::sample_inside(piece)
            .and_then(|pt| regions.iter().position(|r| r.contains(pt)))
            .unwrap_or(0);
        let ShapeNode::Shape(mut s) = nodes[from].clone() else {
            return refuse("mergeShapesOnly");
        };
        let (mut geom, mut xfrm) = geometry_of(piece).ok_or(EditError::Refused("mergeEmpty"))?;
        if !parent.is_empty() {
            // Into the group's child space (§20.1.7.5 chOff / chExt), as the shapes were.
            let (ox, oy) = xfrm.off.unwrap_or((0, 0));
            let (w, h) = xfrm.ext.unwrap_or((0, 0));
            let nb = BoxR {
                cx: (ox as f64 + w as f64 / 2.0) / EMU_PT,
                cy: (oy as f64 + h as f64 / 2.0) / EMU_PT,
                w: w as f64 / EMU_PT,
                h: h as f64 / EMU_PT,
                rot: 0.0,
            };
            xfrm = items[0].frame.to_xfrm(&nb, &Xfrm::default());
        }
        // Glue points at the vertices of the result (CORE-SHAPE-001).
        outline_sites(&mut geom);
        s.nv.id = next;
        s.nv.name = format!("Freeform {next}");
        s.nv.placeholder = None;
        s.props.xfrm = Some(xfrm);
        s.props.geometry = Some(Geometry::Custom(geom));
        if op == MergeOp::Fragment && from != 0 {
            s.text = None;
        }
        out.push(ShapeNode::Shape(s));
    }
    // Replace the merged shapes: the result goes where the lowest one was.
    let mut idx: Vec<usize> = items.iter().map(|p| p.path[parent.len()]).collect();
    idx.sort_unstable();
    idx.dedup();
    let at = idx[0];
    for i in idx.iter().rev() {
        let mut path = parent.clone();
        path.push(*i);
        tx.remove_node(sel.slide, &path)?;
    }
    let merged: Vec<u32> = items.iter().map(|p| p.id).collect();
    sel.ids = out.iter().filter_map(|n| n.nv().map(|nv| nv.id)).collect();
    tx.insert_nodes(sel.slide, &parent, at, out)?;
    // Connectors glued to a merged shape glue to the result.
    super::reglue(tx, sel.slide, &merged, &sel.ids)?;
    Ok(())
}

/// Points of a connector's drawn path on the slide (first path, curves by
/// their end points): for tests and hit testing.
pub fn connector_points(pres: &Presentation, slide: usize, id: u32) -> Option<Vec<(f64, f64)>> {
    let placed = place_slide(pres, slide);
    let p = find(&placed, id)?;
    let n = ops::node_at(pres, slide, &p.path)?;
    let ShapeNode::Connector(c) = n else {
        return None;
    };
    let f = visual(p, flips(pres, slide, n));
    let mut warn = Vec::new();
    let e = bo_drawingml::evaluate_geometry_pt(c.props.geometry.as_ref(), p.b.w, p.b.h, &mut warn);
    let path = e.paths.first()?;
    Some(
        path.segs
            .iter()
            .filter_map(|s| match *s {
                bo_drawingml::Seg::Move(x, y)
                | bo_drawingml::Seg::Line(x, y)
                | bo_drawingml::Seg::Quad(_, _, x, y)
                | bo_drawingml::Seg::Cubic(_, _, _, _, x, y) => Some(to_slide(&p.b, f, x, y)),
                bo_drawingml::Seg::Close => None,
            })
            .collect(),
    )
}
