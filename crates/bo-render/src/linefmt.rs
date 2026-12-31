//! Round 27: drawing of a shape outline's line format ([`bo_layout::LineDeco`]) with the
//! plain display commands every backend has — compound lines (ECMA-376 Part 1, §20.1.10.15
//! ST_CompoundLine) as offset strokes, arrows (§20.1.8.38 headEnd / §20.1.8.57 tailEnd,
//! §20.1.10.33 ST_LineEndType) as filled or stroked paths, the cap and join on the stroke,
//! and a gradient line (§20.1.8.33 gradFill of `ln`) as bands clipped across the gradient,
//! each stroked in its colour.

use crate::{Command, Paint, PathSeg, Rgba, Stroke};
use bo_layout::{ArrowDeco, LineDeco, PathPaint};

/// Bands of a gradient line.
const BANDS: usize = 32;

/// Commands drawing `segs` with `stroke` and the line format `d`; `(x, y)` is the shape
/// box origin (the gradient paint is relative to it).
pub fn commands(
    segs: &[PathSeg],
    stroke: &Stroke,
    d: &LineDeco,
    alpha: f32,
    (x, y): (f32, f32),
    out: &mut Vec<Command>,
) {
    let mut stroke = stroke.clone();
    stroke.cap.clone_from(&d.cap);
    stroke.join.clone_from(&d.join);
    match &d.paint {
        Some(PathPaint::Linear {
            x1,
            y1,
            x2,
            y2,
            stops,
        }) => {
            let (ax, ay, bx, by) = (x + x1, y + y1, x + x2, y + y2);
            let (dx, dy) = (bx - ax, by - ay);
            let len = (dx * dx + dy * dy).sqrt().max(0.01);
            let (ux, uy) = (dx / len, dy / len);
            let (nx, ny) = (-uy, ux);
            // Far enough to cover the stroke, its arrows and the effects' room.
            let far = 1.0e4_f32;
            for i in 0..BANDS {
                #[allow(clippy::cast_precision_loss)]
                let (t0, t1) = (i as f32 / BANDS as f32, (i + 1) as f32 / BANDS as f32);
                // Neighbouring bands overlap by half a point so their anti-aliased clip
                // edges leave no light seams.
                let s0 = if i == 0 { -far } else { t0 * len - 0.5 };
                let s1 = if i + 1 == BANDS { far } else { t1 * len + 0.5 };
                let p = |s: f32, k: f32| (ax + ux * s + nx * k, ay + uy * s + ny * k);
                let corners = [p(s0, -far), p(s1, -far), p(s1, far), p(s0, far)];
                out.push(Command::PushClipPath {
                    segs: polygon(&corners),
                });
                let mut s = stroke.clone();
                s.color = sample(stops, f32::midpoint(t0, t1), alpha);
                line(segs, &s, d, out);
                out.push(Command::PopClip);
            }
        }
        Some(PathPaint::Radial {
            cx, cy, r, stops, ..
        }) => {
            // Outer rings first; each inner disc draws over the rings outside it.
            let (cx, cy, r) = (x + cx, y + cy, r.max(0.01));
            for i in (0..BANDS).rev() {
                #[allow(clippy::cast_precision_loss)]
                let t = (i as f32 + 0.5) / BANDS as f32;
                #[allow(clippy::cast_precision_loss)]
                let rr = if i + 1 == BANDS {
                    1.0e4
                } else {
                    r * (i + 1) as f32 / BANDS as f32
                };
                out.push(Command::PushClipPath {
                    segs: ellipse(cx, cy, rr, rr),
                });
                let mut s = stroke.clone();
                s.color = sample(stops, t, alpha);
                line(segs, &s, d, out);
                out.push(Command::PopClip);
            }
        }
        _ => line(segs, &stroke, d, out),
    }
}

/// The colour of the gradient `stops` at `t` (0..=1) with the line's opacity.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn sample(stops: &[bo_layout::PaintStop], t: f32, alpha: f32) -> Rgba {
    // Mixed in linear light, as the reference draws a red → blue line through magenta
    // rather than a dark purple.
    let lin = |c: u8| (f32::from(c) / 255.0).powf(2.2);
    let mix = |a: u8, b: u8, k: f32| {
        ((lin(a) + (lin(b) - lin(a)) * k).powf(1.0 / 2.2) * 255.0).round() as u8
    };
    let Some(first) = stops.first() else {
        return Rgba(0, 0, 0, 255);
    };
    let mut lo = first;
    let mut hi = first;
    for s in stops {
        if s.0 <= t {
            lo = s;
        }
        if s.0 >= t {
            hi = s;
            break;
        }
        hi = s;
    }
    let k = if (hi.0 - lo.0).abs() < 1e-6 {
        0.0
    } else {
        ((t - lo.0) / (hi.0 - lo.0)).clamp(0.0, 1.0)
    };
    let a = (lo.2 + (hi.2 - lo.2) * k) * alpha;
    Rgba(
        mix(lo.1.r, hi.1.r, k),
        mix(lo.1.g, hi.1.g, k),
        mix(lo.1.b, hi.1.b, k),
        (a.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

/// One colour of the line: the compound strokes and the arrows.
fn line(segs: &[PathSeg], stroke: &Stroke, d: &LineDeco, out: &mut Vec<Command>) {
    let w = stroke.width;
    let ends = open_ends(segs);
    // The line stops where a pointed arrow begins (its tip stays at the end point).
    let mut body = segs.to_vec();
    if let Some((s, e)) = ends {
        if let Some(a) = &d.head {
            shorten(&mut body, s, inset(a, w) + overhang(a, w, d));
        }
        if let Some(a) = &d.tail {
            shorten(&mut body, e, inset(a, w) + overhang(a, w, d));
        }
    }
    for (off, k) in bands(&d.compound) {
        let mut s = stroke.clone();
        s.width = (w * k).max(0.1);
        out.push(Command::Path {
            segs: if off.abs() < 1e-6 {
                body.clone()
            } else {
                offset(&body, off * w)
            },
            fill: None,
            stroke: Some(s),
        });
    }
    if let Some((s, e)) = ends {
        for (a, at) in [(&d.head, s), (&d.tail, e)] {
            if let Some(a) = a {
                let ((px, py), (ux, uy), i) = at;
                let by = overhang(a, w, d);
                let at = ((px - ux * by, py - uy * by), (ux, uy), i);
                arrow(a, at, stroke, out);
            }
        }
    }
}

/// How far the mitred tip of the open arrow `a` reaches beyond its point, where the line wants it
/// at its end ([`LineDeco::tip_at_end`]).
fn overhang(a: &ArrowDeco, w: f32, d: &LineDeco) -> f32 {
    if !d.tip_at_end || a.kind != "arrow" {
        return 0.0;
    }
    // The miter ratio 1 / sin(half the angle), up to the limit the renderers join with.
    let half = a.width / 2.0;
    let ratio = (a.length * a.length + half * half).sqrt() / half.max(0.01);
    if ratio > 10.0 {
        return 0.0;
    }
    ratio * w / 2.0
}

/// How far the line is pulled back under an arrow.
fn inset(a: &ArrowDeco, w: f32) -> f32 {
    match a.kind.as_str() {
        "triangle" => a.length * 0.75,
        "stealth" => a.length * 0.5,
        "arrow" => w * 0.5,
        _ => 0.0,
    }
}

/// Compound bands: (offset from the centre, width) in line widths (positive = inwards).
fn bands(compound: &str) -> Vec<(f32, f32)> {
    match compound {
        "dbl" => vec![(-1.0 / 3.0, 1.0 / 3.0), (1.0 / 3.0, 1.0 / 3.0)],
        // Measured on the reference (9 pt rectangles): thick 3 : gap 1 : thin 1.
        "thickThin" => vec![(-0.2, 0.6), (0.4, 0.2)],
        "thinThick" => vec![(-0.4, 0.2), (0.2, 0.6)],
        // 1 : 1 : 2 : 1 : 1.
        "tri" => vec![
            (-5.0 / 12.0, 1.0 / 6.0),
            (0.0, 1.0 / 3.0),
            (5.0 / 12.0, 1.0 / 6.0),
        ],
        _ => vec![(0.0, 1.0)],
    }
}

/// An end of an open path: the point, the direction out of the line (unit), and the
/// index of the segment whose end point it is (or of the `M` for the start).
type End = ((f32, f32), (f32, f32), usize);

fn end_point(s: &PathSeg) -> Option<(f32, f32)> {
    match *s {
        PathSeg::M(x, y)
        | PathSeg::L(x, y)
        | PathSeg::Q(_, _, x, y)
        | PathSeg::C(_, _, _, _, x, y) => Some((x, y)),
        PathSeg::Z => None,
    }
}

fn unit(dx: f32, dy: f32) -> Option<(f32, f32)> {
    let l = (dx * dx + dy * dy).sqrt();
    (l > 1e-4).then(|| (dx / l, dy / l))
}

/// The start of the first and the end of the last subpath when they are open.
fn open_ends(segs: &[PathSeg]) -> Option<(End, End)> {
    let first_m = segs.iter().position(|s| matches!(s, PathSeg::M(..)))?;
    // The first subpath: from first_m to the next M / Z.
    let first_end = segs[first_m + 1..]
        .iter()
        .position(|s| matches!(s, PathSeg::M(..) | PathSeg::Z))
        .map_or(segs.len(), |i| first_m + 1 + i);
    if segs.get(first_end).is_some_and(|s| matches!(s, PathSeg::Z)) || first_end == first_m + 1 {
        return None;
    }
    let last_m = segs.iter().rposition(|s| matches!(s, PathSeg::M(..)))?;
    if segs[last_m..].iter().any(|s| matches!(s, PathSeg::Z)) || last_m + 1 >= segs.len() {
        return None;
    }
    let start = end_point(&segs[first_m])?;
    // Direction at the start: towards the first point that differs.
    let toward = match segs[first_m + 1] {
        PathSeg::C(a, b, c, d, e, f) => [(a, b), (c, d), (e, f)],
        PathSeg::Q(a, b, e, f) => [(a, b), (e, f), (e, f)],
        PathSeg::L(e, f) | PathSeg::M(e, f) => [(e, f); 3],
        PathSeg::Z => return None,
    };
    let ds = toward
        .iter()
        .find_map(|p| unit(start.0 - p.0, start.1 - p.1))?;
    let li = segs.len() - 1;
    let end = end_point(&segs[li])?;
    let prev = end_point(&segs[li - 1])?;
    let back = match segs[li] {
        PathSeg::C(a, b, c, d, _, _) => [(c, d), (a, b), prev],
        PathSeg::Q(a, b, _, _) => [(a, b), prev, prev],
        _ => [prev; 3],
    };
    let de = back.iter().find_map(|p| unit(end.0 - p.0, end.1 - p.1))?;
    Some(((start, ds, first_m), (end, de, li)))
}

/// Move end `e` of the path back along the line by `by` points.
fn shorten(segs: &mut [PathSeg], e: End, by: f32) {
    if by <= 0.0 {
        return;
    }
    let ((px, py), (ux, uy), i) = e;
    let (nx, ny) = (px - ux * by, py - uy * by);
    if let Some(s) = segs.get_mut(i) {
        match s {
            PathSeg::M(x, y)
            | PathSeg::L(x, y)
            | PathSeg::Q(_, _, x, y)
            | PathSeg::C(_, _, _, _, x, y) => {
                *x = nx;
                *y = ny;
            }
            PathSeg::Z => {}
        }
    }
}

/// `segs` moved `d` points inwards: closed subpaths shrink about their box centre, open
/// ones move along the normal of their chord.
fn offset(segs: &[PathSeg], d: f32) -> Vec<PathSeg> {
    let mut out = Vec::with_capacity(segs.len());
    let mut i = 0;
    while i < segs.len() {
        let start = i;
        i += 1;
        while i < segs.len() && !matches!(segs[i], PathSeg::M(..)) {
            i += 1;
        }
        let sub = &segs[start..i];
        let closed = sub.iter().any(|s| matches!(s, PathSeg::Z));
        let pts: Vec<(f32, f32)> = sub.iter().filter_map(end_point).collect();
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for (x, y) in &pts {
            x0 = x0.min(*x);
            y0 = y0.min(*y);
            x1 = x1.max(*x);
            y1 = y1.max(*y);
        }
        let map: Box<dyn Fn(f32, f32) -> (f32, f32)> = if closed {
            let (cx, cy) = (f32::midpoint(x0, x1), f32::midpoint(y0, y1));
            let (bw, bh) = ((x1 - x0).max(0.01), (y1 - y0).max(0.01));
            let (kx, ky) = (
                ((bw - 2.0 * d) / bw).max(0.0),
                ((bh - 2.0 * d) / bh).max(0.0),
            );
            Box::new(move |x, y| (cx + (x - cx) * kx, cy + (y - cy) * ky))
        } else {
            let (a, b) = (
                pts.first().copied().unwrap_or_default(),
                pts.last().copied().unwrap_or_default(),
            );
            let (ux, uy) = unit(b.0 - a.0, b.1 - a.1).unwrap_or((1.0, 0.0));
            let (nx, ny) = (-uy * d, ux * d);
            Box::new(move |x, y| (x + nx, y + ny))
        };
        for s in sub {
            out.push(match *s {
                PathSeg::M(x, y) => {
                    let (x, y) = map(x, y);
                    PathSeg::M(x, y)
                }
                PathSeg::L(x, y) => {
                    let (x, y) = map(x, y);
                    PathSeg::L(x, y)
                }
                PathSeg::Q(a, b, x, y) => {
                    let ((a, b), (x, y)) = (map(a, b), map(x, y));
                    PathSeg::Q(a, b, x, y)
                }
                PathSeg::C(a, b, c, e, x, y) => {
                    let ((a, b), (c, e), (x, y)) = (map(a, b), map(c, e), map(x, y));
                    PathSeg::C(a, b, c, e, x, y)
                }
                PathSeg::Z => PathSeg::Z,
            });
        }
    }
    out
}

fn polygon(p: &[(f32, f32)]) -> Vec<PathSeg> {
    let mut v: Vec<PathSeg> = p
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| {
            if i == 0 {
                PathSeg::M(x, y)
            } else {
                PathSeg::L(x, y)
            }
        })
        .collect();
    v.push(PathSeg::Z);
    v
}

/// An axis-aligned ellipse as four cubic arcs.
fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<PathSeg> {
    rotated_ellipse(cx, cy, rx, ry, (1.0, 0.0))
}

/// An ellipse with radius `rx` along unit vector `u` and `ry` across it.
fn rotated_ellipse(cx: f32, cy: f32, rx: f32, ry: f32, (ux, uy): (f32, f32)) -> Vec<PathSeg> {
    const K: f32 = 0.552_284_8;
    let p = |a: f32, b: f32| (cx + ux * a - uy * b, cy + uy * a + ux * b);
    let q = [p(rx, 0.0), p(0.0, ry), p(-rx, 0.0), p(0.0, -ry)];
    let c = [
        (p(rx, ry * K), p(rx * K, ry)),
        (p(-rx * K, ry), p(-rx, ry * K)),
        (p(-rx, -ry * K), p(-rx * K, -ry)),
        (p(rx * K, -ry), p(rx, -ry * K)),
    ];
    let mut v = vec![PathSeg::M(q[0].0, q[0].1)];
    for i in 0..4 {
        let e = q[(i + 1) % 4];
        let (a, b) = c[i];
        v.push(PathSeg::C(a.0, a.1, b.0, b.1, e.0, e.1));
    }
    v.push(PathSeg::Z);
    v
}

/// The arrow `a` at end `e` in the stroke's colour.
fn arrow(a: &ArrowDeco, e: End, stroke: &Stroke, out: &mut Vec<Command>) {
    let ((px, py), (ux, uy), _) = e;
    let (nx, ny) = (-uy, ux);
    let (l, hw) = (a.length, a.width / 2.0);
    let p =
        |along: f32, across: f32| (px + ux * along + nx * across, py + uy * along + ny * across);
    let fill = Some(Paint::Solid {
        color: stroke.color,
    });
    let segs = match a.kind.as_str() {
        "triangle" => polygon(&[p(0.0, 0.0), p(-l, hw), p(-l, -hw)]),
        "stealth" => polygon(&[p(0.0, 0.0), p(-l, hw), p(-l * 0.6, 0.0), p(-l, -hw)]),
        "diamond" => polygon(&[p(l / 2.0, 0.0), p(0.0, hw), p(-l / 2.0, 0.0), p(0.0, -hw)]),
        "oval" => rotated_ellipse(px, py, l / 2.0, hw, (ux, uy)),
        "arrow" => {
            let (a1, t, a2) = (p(-l, hw), p(0.0, 0.0), p(-l, -hw));
            out.push(Command::Path {
                segs: vec![
                    PathSeg::M(a1.0, a1.1),
                    PathSeg::L(t.0, t.1),
                    PathSeg::L(a2.0, a2.1),
                ],
                fill: None,
                stroke: Some(Stroke {
                    width: stroke.width,
                    color: stroke.color,
                    dash: Vec::new(),
                    cap: "round".into(),
                    join: "miter".into(),
                }),
            });
            return;
        }
        _ => return,
    };
    out.push(Command::Path {
        segs,
        fill,
        stroke: None,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(w: f32) -> Stroke {
        Stroke {
            width: w,
            color: Rgba(0, 0, 0, 255),
            dash: Vec::new(),
            cap: "butt".into(),
            join: "miter".into(),
        }
    }

    fn deco() -> LineDeco {
        LineDeco {
            cap: "round".into(),
            join: "round".into(),
            compound: "sng".into(),
            head: None,
            tail: None,
            tip_at_end: false,
            paint: None,
        }
    }

    #[test]
    fn triangle_arrow_ends_the_line_at_its_tip() {
        let mut d = deco();
        d.tail = Some(ArrowDeco {
            kind: "triangle".into(),
            width: 9.0,
            length: 9.0,
        });
        let segs = [PathSeg::M(0.0, 0.0), PathSeg::L(100.0, 0.0)];
        let mut out = Vec::new();
        commands(&segs, &stroke(3.0), &d, 1.0, (0.0, 0.0), &mut out);
        assert_eq!(out.len(), 2);
        let Command::Path {
            segs: body, stroke, ..
        } = &out[0]
        else {
            panic!("line")
        };
        assert_eq!(stroke.as_ref().map(|s| s.cap.as_str()), Some("round"));
        assert_eq!(body[1], PathSeg::L(100.0 - 6.75, 0.0));
        let Command::Path {
            segs: head, fill, ..
        } = &out[1]
        else {
            panic!("arrow")
        };
        assert!(fill.is_some());
        assert_eq!(head[0], PathSeg::M(100.0, 0.0));
        assert_eq!(head[1], PathSeg::L(91.0, 4.5));
    }

    #[test]
    fn open_arrow_tip_stands_at_the_end_of_the_line() {
        let mut d = deco();
        d.tail = Some(ArrowDeco {
            kind: "arrow".into(),
            width: 8.0,
            length: 3.0,
        });
        let segs = [PathSeg::M(0.0, 0.0), PathSeg::L(100.0, 0.0)];
        // Half the angle at the tip has the sine 4/5: the miter of a 4 pt stroke is 2.5 pt long.
        for (at_end, tip) in [(false, 100.0), (true, 97.5)] {
            d.tip_at_end = at_end;
            let mut out = Vec::new();
            commands(&segs, &stroke(4.0), &d, 1.0, (0.0, 0.0), &mut out);
            let Command::Path { segs: body, .. } = &out[0] else {
                panic!("line")
            };
            assert_eq!(body[1], PathSeg::L(tip - 2.0, 0.0));
            let Command::Path { segs: head, .. } = &out[1] else {
                panic!("arrow")
            };
            assert_eq!(head[1], PathSeg::L(tip, 0.0));
        }
    }

    #[test]
    fn closed_paths_take_no_arrows_and_double_lines_are_two_strokes() {
        let mut d = deco();
        d.compound = "dbl".into();
        d.head = Some(ArrowDeco {
            kind: "oval".into(),
            width: 9.0,
            length: 9.0,
        });
        let segs = [
            PathSeg::M(0.0, 0.0),
            PathSeg::L(90.0, 0.0),
            PathSeg::L(90.0, 30.0),
            PathSeg::L(0.0, 30.0),
            PathSeg::Z,
        ];
        let mut out = Vec::new();
        commands(&segs, &stroke(6.0), &d, 1.0, (0.0, 0.0), &mut out);
        assert_eq!(out.len(), 2);
        let Command::Path {
            segs: outer,
            stroke: s,
            ..
        } = &out[0]
        else {
            panic!("outer")
        };
        assert_eq!(s.as_ref().map(|s| s.width), Some(2.0));
        assert_eq!(outer[0], PathSeg::M(-2.0, -2.0));
    }

    #[test]
    fn gradient_line_is_banded() {
        let mut d = deco();
        d.paint = Some(PathPaint::Linear {
            x1: 0.0,
            y1: 0.0,
            x2: 100.0,
            y2: 0.0,
            stops: vec![
                (0.0, bo_model::Color { r: 255, g: 0, b: 0 }, 1.0),
                (1.0, bo_model::Color { r: 0, g: 0, b: 255 }, 1.0),
            ],
        });
        let segs = [PathSeg::M(0.0, 0.0), PathSeg::L(100.0, 0.0)];
        let mut out = Vec::new();
        commands(&segs, &stroke(2.0), &d, 1.0, (0.0, 0.0), &mut out);
        assert_eq!(out.len(), BANDS * 3);
        let colors: Vec<Rgba> = out
            .iter()
            .filter_map(|c| match c {
                Command::Path {
                    stroke: Some(s), ..
                } => Some(s.color),
                _ => None,
            })
            .collect();
        assert!(colors[0].0 > 240 && colors[0].2 < 60);
        assert!(colors[BANDS - 1].2 > 240);
    }
}
