//! Editing the points of an outline (ECMA-376 Part 1, §20.1.9.8 custGeom with literal
//! coordinates, §20.1.9.15 path): what the hosts of a shape share. A slide and a document only
//! say where the shape is ([`Frame`]) and store the new geometry and size.
//!
//! The paths themselves are [`bo_drawingml::freeform::EditPath`]. The wrap polygon of a floating
//! object (§20.4.2.16) is edited by the same commands.

use bo_drawingml::freeform::{EditPath, PointKind};
use bo_drawingml::Seg;
use bo_model::slide::{CustomGeometry, GeomPath};
use serde::{Deserialize, Serialize};

/// Type of an anchor point (how its control points move together).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PointType {
    /// Independent control points.
    Corner,
    /// Collinear control points.
    Smooth,
    /// Collinear control points of equal length.
    Symmetric,
}

impl From<PointKind> for PointType {
    fn from(k: PointKind) -> Self {
        match k {
            PointKind::Corner => PointType::Corner,
            PointKind::Smooth => PointType::Smooth,
            PointKind::Symmetric => PointType::Symmetric,
        }
    }
}

impl From<PointType> for PointKind {
    fn from(k: PointType) -> Self {
        match k {
            PointType::Corner => PointKind::Corner,
            PointType::Smooth => PointKind::Smooth,
            PointType::Symmetric => PointKind::Symmetric,
        }
    }
}

/// One edit of a freeform's outline (points of the slide or page; `path` indexes the
/// geometry's paths, `point` / `segment` count across its subpaths).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PointEdit {
    /// Move an anchor point (its control points follow).
    Move {
        /// Path index.
        path: usize,
        /// Anchor index.
        point: usize,
        /// Target x in points of the slide or page.
        x: f64,
        /// Target y in points of the slide or page.
        y: f64,
    },
    /// Move a control point: `side` 0 = incoming, 1 = outgoing.
    Handle {
        /// Path index.
        path: usize,
        /// Anchor index.
        point: usize,
        /// 0 = incoming control point, 1 = outgoing.
        side: usize,
        /// Target x in points of the slide or page.
        x: f64,
        /// Target y in points of the slide or page.
        y: f64,
    },
    /// Add an anchor on the outline nearest to (x, y) (within `tolerance` points).
    Add {
        /// Pointer x in points of the slide or page.
        x: f64,
        /// Pointer y in points of the slide or page.
        y: f64,
        /// Largest distance to the outline, points (default: any).
        #[serde(default)]
        tolerance: Option<f64>,
    },
    /// Delete an anchor point.
    Delete {
        /// Path index.
        path: usize,
        /// Anchor index.
        point: usize,
    },
    /// Make a segment straight or curved.
    Segment {
        /// Path index.
        path: usize,
        /// Segment index.
        segment: usize,
        /// Curved (cubic Bézier) instead of straight.
        curved: bool,
    },
    /// Change the type of an anchor point.
    PointType {
        /// Path index.
        path: usize,
        /// Anchor index.
        point: usize,
        /// New type.
        point_type: PointType,
    },
}

/// An anchor point of the outline (points of the slide or page).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PointOut {
    /// Position.
    pub x: f64,
    /// Position.
    pub y: f64,
    /// Point type read from the control points.
    pub kind: PointType,
    /// Incoming and outgoing control points (`None` beside straight segments).
    pub handles: [Option<[f64; 2]>; 2],
}

/// A segment of the outline.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentOut {
    /// Curved (cubic Bézier).
    pub curved: bool,
    /// Its middle point (points of the slide or page).
    pub mid: [f64; 2],
}

/// One path of the outline.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathOut {
    /// Anchor points.
    pub points: Vec<PointOut>,
    /// Segments.
    pub segments: Vec<SegmentOut>,
    /// The outline as an SVG path in points of the slide or page (for the editing overlay).
    pub d: String,
}

/// A point in one coordinate system from another.
pub type Map<'a> = Box<dyn Fn(f64, f64) -> (f64, f64) + 'a>;

/// Where a shape of `w` × `h` points is: its own coordinates (before flips and the turn) on the
/// slide or page, and back.
pub struct Frame<'a> {
    /// Width of the shape, points.
    pub w: f64,
    /// Height of the shape, points.
    pub h: f64,
    /// A point of the shape on the page.
    pub to_page: Map<'a>,
    /// A point of the page in the shape.
    pub to_local: Map<'a>,
}

/// Map between a path's coordinates and the page.
struct Space<'a> {
    f: &'a Frame<'a>,
    sx: f64,
    sy: f64,
}

impl<'a> Space<'a> {
    fn new(f: &'a Frame<'a>, p: &GeomPath) -> Self {
        // §20.1.9.15 path@w/@h: the path's own coordinate space; without them, EMU.
        let scale = |of: Option<i64>, len: f64| {
            of.filter(|v| *v > 0)
                .map_or(1.0 / bo_drawingml::geom::EMU_PT, |v| len / v as f64)
        };
        let (sx, sy) = (scale(p.w, f.w), scale(p.h, f.h));
        Space { f, sx, sy }
    }
    fn to_page(&self, q: (f64, f64)) -> [f64; 2] {
        let (x, y) = (self.f.to_page)(q.0 * self.sx, q.1 * self.sy);
        [x, y]
    }
    fn to_path(&self, x: f64, y: f64) -> (f64, f64) {
        let (lx, ly) = (self.f.to_local)(x, y);
        let d = |v: f64, s: f64| if s.abs() > 1e-12 { v / s } else { v };
        (d(lx, self.sx), d(ly, self.sy))
    }
}

fn path_out(ep: &EditPath, sp: &Space<'_>) -> PathOut {
    let points = (0..ep.point_count())
        .filter_map(|k| {
            let [x, y] = sp.to_page(ep.point(k)?);
            Some(PointOut {
                x,
                y,
                kind: ep.kind(k).into(),
                handles: ep.handles(k).map(|h| h.map(|h| sp.to_page(h))),
            })
        })
        .collect();
    let segments = (0..ep.segment_count())
        .map(|j| SegmentOut {
            curved: ep.is_curved(j),
            mid: ep.seg_at(j, 0.5).map_or([0.0, 0.0], |q| sp.to_page(q)),
        })
        .collect();
    let mut d = String::new();
    for s in ep.segs() {
        let pt = |x: f64, y: f64| {
            let [a, b] = sp.to_page((x, y));
            format!("{a:.3} {b:.3}")
        };
        match s {
            Seg::Move(x, y) => d.push_str(&format!("M{}", pt(x, y))),
            Seg::Line(x, y) => d.push_str(&format!("L{}", pt(x, y))),
            Seg::Quad(a, b, x, y) => d.push_str(&format!("Q{} {}", pt(a, b), pt(x, y))),
            Seg::Cubic(a, b, c, e, x, y) => {
                d.push_str(&format!("C{} {} {}", pt(a, b), pt(c, e), pt(x, y)));
            }
            Seg::Close => d.push('Z'),
        }
    }
    PathOut {
        points,
        segments,
        d,
    }
}

/// The editable outline of a geometry with literal paths; `None` for one with formulas or arcs.
pub fn outline(c: &CustomGeometry, f: &Frame<'_>) -> Option<Vec<PathOut>> {
    c.paths
        .iter()
        .map(|gp| Some(path_out(&EditPath::parse(gp)?, &Space::new(f, gp))))
        .collect()
}

/// What an edit did to the box of the shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edited {
    /// The new outline in the shape's old coordinates: left, top, right, bottom (points).
    pub bounds: [f64; 4],
    /// The box differs from the old one: the shape takes `bounds` as its new box.
    pub refit: bool,
}

/// Applies one edit to the paths of `c` and fits its box to the new outline, so the frame and
/// the handles of the shape follow the points. The error is a refusal code.
pub fn apply(
    c: &mut CustomGeometry,
    f: &Frame<'_>,
    edit: &PointEdit,
) -> Result<Edited, &'static str> {
    let mut eps = parsed(c)?;
    let spaces: Vec<Space<'_>> = c.paths.iter().map(|g| Space::new(f, g)).collect();
    edit_paths(&mut eps, &spaces, edit)?;
    let mut bb: Option<[f64; 4]> = None;
    for (ep, sp) in eps.iter().zip(&spaces) {
        if let Some([x0, y0, x1, y1]) = ep.bounds() {
            let r = [x0 * sp.sx, y0 * sp.sy, x1 * sp.sx, y1 * sp.sy];
            let e = bb.get_or_insert(r);
            e[0] = e[0].min(r[0]);
            e[1] = e[1].min(r[1]);
            e[2] = e[2].max(r[2]);
            e[3] = e[3].max(r[3]);
        }
    }
    let [x0, y0, x1, y1] = bb.ok_or("noPoint")?;
    let (nw, nh) = ((x1 - x0).max(0.01), (y1 - y0).max(0.01));
    let refit =
        x0.abs() > 1e-3 || y0.abs() > 1e-3 || (x1 - f.w).abs() > 1e-3 || (y1 - f.h).abs() > 1e-3;
    for ((ep, sp), gp) in eps.iter_mut().zip(&spaces).zip(c.paths.iter_mut()) {
        if refit {
            let (dx, dy) = (x0 / sp.sx, y0 / sp.sy);
            ep.map(&|(x, y)| (x - dx, y - dy));
            // Same scale: the path space grows with the box.
            if gp.w.is_some_and(|v| v > 0) {
                gp.w = Some((nw / sp.sx).round().max(1.0) as i64);
            }
            if gp.h.is_some_and(|v| v > 0) {
                gp.h = Some((nh / sp.sy).round().max(1.0) as i64);
            }
        }
        *gp = ep.write(gp);
    }
    Ok(Edited {
        bounds: [x0, y0, x0 + nw, y0 + nh],
        refit,
    })
}

/// Applies one edit to the paths of `c`; the box stays (a wrap polygon).
pub fn change(c: &mut CustomGeometry, f: &Frame<'_>, edit: &PointEdit) -> Result<(), &'static str> {
    let mut eps = parsed(c)?;
    let spaces: Vec<Space<'_>> = c.paths.iter().map(|g| Space::new(f, g)).collect();
    edit_paths(&mut eps, &spaces, edit)?;
    for (ep, gp) in eps.iter().zip(c.paths.iter_mut()) {
        *gp = ep.write(gp);
    }
    Ok(())
}

fn parsed(c: &CustomGeometry) -> Result<Vec<EditPath>, &'static str> {
    c.paths
        .iter()
        .map(EditPath::parse)
        .collect::<Option<_>>()
        .ok_or("noFreeform")
}

fn edit_paths(
    eps: &mut [EditPath],
    spaces: &[Space<'_>],
    edit: &PointEdit,
) -> Result<(), &'static str> {
    let known = |i: usize| if i < eps.len() { Ok(i) } else { Err("noPoint") };
    let ok = match *edit {
        PointEdit::Move { path, point, x, y } => {
            let i = known(path)?;
            let q = spaces[i].to_path(x, y);
            eps[i].move_point(point, q.0, q.1)
        }
        PointEdit::Handle {
            path,
            point,
            side,
            x,
            y,
        } => {
            let i = known(path)?;
            let q = spaces[i].to_path(x, y);
            eps[i].move_handle(point, side, q.0, q.1)
        }
        PointEdit::Add { x, y, tolerance } => {
            // Nearest segment over all paths, measured on the page.
            let mut best: Option<(usize, usize, f64, f64)> = None;
            for (i, ep) in eps.iter().enumerate() {
                let q = spaces[i].to_path(x, y);
                if let Some((j, t, _)) = ep.nearest_segment(q.0, q.1) {
                    let at = ep.seg_at(j, t).map(|v| spaces[i].to_page(v));
                    let d = at.map_or(f64::MAX, |[ax, ay]| (ax - x).hypot(ay - y));
                    if best.is_none_or(|b| d < b.3) {
                        best = Some((i, j, t, d));
                    }
                }
            }
            match best {
                Some((i, j, t, d)) if tolerance.is_none_or(|tol| d <= tol) => {
                    eps[i].insert_point(j, t).is_some()
                }
                _ => return Err("noSegment"),
            }
        }
        PointEdit::Delete { path, point } => {
            let i = known(path)?;
            eps[i].delete_point(point)
        }
        PointEdit::Segment {
            path,
            segment,
            curved,
        } => {
            let i = known(path)?;
            eps[i].set_curved(segment, curved)
        }
        PointEdit::PointType {
            path,
            point,
            point_type,
        } => {
            let i = known(path)?;
            eps[i].set_kind(point, point_type.into())
        }
    };
    if ok {
        Ok(())
    } else {
        Err("noPoint")
    }
}
