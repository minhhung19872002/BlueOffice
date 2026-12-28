//! Gradients that run from a rectangle to the edges of a box (ECMA-376 Part 1, §20.1.8.46 path
//! `rect`; §18.8.24 gradientFill of type `path`): the lines of one colour are rectangles. They are
//! drawn as two linear gradients, one across the whole box and one from top to bottom over the
//! parts above and under the inner rectangle, so no backend needs a paint of its own for them.

use crate::{Command, GradientStop, Paint, PathSeg};

/// The box of the gradient and the rectangle it starts from.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    /// Top left, top right and bottom left corner of the box, turned as it is on the page.
    pub corners: [(f64, f64); 3],
    /// How far the inner rectangle is from the left, top, right and bottom edge (0..=1 of the box).
    pub inner: [f64; 4],
}

/// Fills the outline `segs`; the stops run from the inner rectangle (0) to the edges (1). `None` for
/// colours that let the page through, which the two layers would show twice.
#[must_use]
pub fn fill(segs: &[PathSeg], frame: &Frame, stops: &[GradientStop]) -> Option<Vec<Command>> {
    if stops.is_empty() || stops.iter().any(|s| s.color.3 != 255) {
        return None;
    }
    let [l, t, r, b] = frame.inner.map(|v| v.clamp(0.0, 1.0));
    let (r, b) = (1.0 - r, 1.0 - b);
    // Rectangles turned inside out start from their middle.
    let order = |a: f64, z: f64| {
        if a > z {
            let m = f64::midpoint(a, z);
            (m, m)
        } else {
            (a, z)
        }
    };
    let ((l, r), (t, b)) = (order(l, r), order(t, b));
    let [o, x, y] = frame.corners;
    let at = |u: f64, v: f64| {
        let along = |o: f64, x: f64, y: f64| (o + u * (x - o) + v * (y - o)) as f32;
        (along(o.0, x.0, y.0), along(o.1, x.1, y.1))
    };
    let paint = |from: (f32, f32), to: (f32, f32), a: f64, z: f64| Paint::Linear {
        x1: from.0,
        y1: from.1,
        x2: to.0,
        y2: to.1,
        stops: both_ways(stops, a, z),
    };
    let ring = |points: &[(f64, f64)]| {
        let mut segs: Vec<PathSeg> = Vec::with_capacity(points.len() + 1);
        for (i, (u, v)) in points.iter().enumerate() {
            let (x, y) = at(*u, *v);
            segs.push(if i == 0 {
                PathSeg::M(x, y)
            } else {
                PathSeg::L(x, y)
            });
        }
        segs.push(PathSeg::Z);
        segs
    };
    let mut ends = ring(&[(0.0, 0.0), (1.0, 0.0), (r, t), (l, t)]);
    ends.extend(ring(&[(0.0, 1.0), (l, b), (r, b), (1.0, 1.0)]));
    let part = |segs, fill| Command::Path {
        segs,
        fill: Some(fill),
        stroke: None,
    };
    // The first layer keeps away from the edges of the second, where it would shine through the smoothed
    // border; under the slanting sides they overlap a little.
    let (near, far) = (0.9 * t, 1.0 - 0.9 * (1.0 - b));
    let sides = ring(&[
        (0.0, 0.0),
        (l, near),
        (r, near),
        (1.0, 0.0),
        (1.0, 1.0),
        (r, far),
        (l, far),
        (0.0, 1.0),
    ]);
    Some(vec![
        Command::PushClipPath {
            segs: segs.to_vec(),
        },
        part(sides, paint(at(0.0, 0.5), at(1.0, 0.5), l, r)),
        part(ends, paint(at(0.5, 0.0), at(0.5, 1.0), t, b)),
        Command::PopClip,
    ])
}

/// The stops from one edge over the inner rectangle, between `a` and `z`, to the other edge.
fn both_ways(stops: &[GradientStop], a: f64, z: f64) -> Vec<GradientStop> {
    let place = |s: &GradientStop, at: f64| GradientStop {
        offset: at as f32,
        color: s.color,
    };
    let to = |s: &GradientStop| f64::from(s.offset);
    let mut out = Vec::with_capacity(2 * stops.len());
    // An edge the rectangle touches has no way to it.
    if a > 1e-6 {
        out.extend(stops.iter().rev().map(|s| place(s, a * (1.0 - to(s)))));
    }
    if z < 1.0 - 1e-6 {
        out.extend(stops.iter().map(|s| place(s, z + (1.0 - z) * to(s))));
    }
    if out.is_empty() {
        out.extend(stops.first().map(|s| place(s, 0.0)));
        out.extend(stops.first().map(|s| place(s, 1.0)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rgba;

    fn stops(alpha: u8) -> [GradientStop; 2] {
        [(0.0, 0), (1.0, 200)].map(|(offset, v)| GradientStop {
            offset,
            color: Rgba(v, v, v, alpha),
        })
    }

    fn offsets(c: &Command) -> Vec<(f32, u8)> {
        let Command::Path {
            fill: Some(Paint::Linear { stops, .. }),
            ..
        } = c
        else {
            panic!("{c:?}");
        };
        stops.iter().map(|s| (s.offset, s.color.0)).collect()
    }

    #[test]
    fn a_rectangle_runs_to_all_four_edges() {
        let frame = |inner| Frame {
            corners: [(0.0, 0.0), (40.0, 0.0), (0.0, 20.0)],
            inner,
        };
        let c = fill(&[], &frame([0.5; 4]), &stops(255)).unwrap_or_default();
        assert_eq!(c.len(), 4);
        // Light at both edges, dark in the middle.
        let want = [(0.0, 200), (0.5, 0), (0.5, 0), (1.0, 200)];
        assert_eq!(offsets(&c[1]), want);
        assert_eq!(offsets(&c[2]), want);
        // From the top left corner.
        let c = fill(&[], &frame([0.0, 0.0, 1.0, 1.0]), &stops(255)).unwrap_or_default();
        assert_eq!(offsets(&c[1]), [(0.0, 0), (1.0, 200)]);
        assert!(fill(&[], &frame([0.5; 4]), &stops(128)).is_none());
    }
}
