//! 3-D charts (ECMA-376 Part 1, §21.2.2.15 bar3DChart, §21.2.2.96 line3DChart, §21.2.2.4 area3DChart,
//! §21.2.2.140 pie3DChart, §21.2.2.202 surface3DChart) drawn as projected solids: the scene (categories
//! across, values up, series one behind the other) is built from boxes, cylinders, cones and pyramids
//! (§21.2.2.177 shape), tapes, slabs, pie wedges and a surface, seen through the §21.2.2.228 view3D
//! camera (rotX, rotY, perspective, or right-angle axes as an oblique drawing), its hidden faces culled
//! and sorted back to front. The floor, side and back walls carry the grid lines of the value axis.
//!
//! Proportions, camera and shades were measured on exports of the reference spreadsheet: 40 charts in
//! perspective (rotations of 0 – 300°, elevations of −30 – 89°, perspective 0 – 100), 20 with right-angle
//! axes and 11 pies.

use super::{
    auto_layout, cat_axis, elements, scales, text_width, Align, ColorFn, LabelFn, Look, Ser, AXIS,
    GRID, TEXT,
};
use crate::numfmt::Locale;
use bo_model::sheet::{ChartAxes, ChartKind, ChartPlot, View3D};
use bo_render::{Command, GradientStop, Paint, PathSeg, Rgba, Stroke};

/// A point of the scene: x right, y up, z away from the viewer.
pub(super) type P3 = [f64; 3];

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn norm(a: P3) -> P3 {
    let l = dot(a, a).sqrt();
    if l > 0.0 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        a
    }
}

/// How points of the view (x right, y up, z away) come to the page.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Lens {
    /// Parallel: scale and the page position of the scene's centre. With right-angle axes the depth is
    /// drawn along the screen direction (x, up) per unit instead of being turned.
    Flat {
        oblique: Option<(f64, f64)>,
        s: f64,
        at: (f64, f64),
    },
    /// An eye `d` in front of the centre: focal length in points, the shift of the view that centres
    /// the scene in the plot, whose middle is `at`.
    Eye {
        f: f64,
        d: f64,
        shift: (f64, f64),
        at: (f64, f64),
    },
}

/// The camera of a §21.2.2.228 view3D, set up for a scene and a plot area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Cam {
    /// rotY and rotX (radians).
    turn: f64,
    tilt: f64,
    /// Middle of the scene.
    centre: P3,
    lens: Lens,
}

/// `lo..hi` of `v`.
fn span(v: impl Iterator<Item = f64>) -> (f64, f64) {
    v.fold((f64::MAX, f64::MIN), |(a, z), x| (a.min(x), z.max(x)))
}

/// The shift along one axis that puts the middle of the points `(v, z)` seen from `d` in front at zero.
fn centring(pts: &[(f64, f64)], d: f64) -> f64 {
    let (a, z) = span(pts.iter().map(|p| p.0));
    let reach = (z - a).max(1e-9) * 2.0;
    let middle = |t: f64| {
        let (a, z) = span(pts.iter().map(|(v, z)| (v + t) / (d + z)));
        a + z
    };
    let mid = -f64::midpoint(a, z);
    let (mut lo, mut hi) = (mid - reach, mid + reach);
    for _ in 0..50 {
        let t = f64::midpoint(lo, hi);
        if middle(t) > 0.0 {
            hi = t;
        } else {
            lo = t;
        }
    }
    f64::midpoint(lo, hi)
}

impl Cam {
    /// The camera that shows `pts` as large as `[l, t, r, b]` lets it.
    pub(super) fn new(v: &View3D, centre: P3, pts: &[P3], [l, t, r, b]: [f64; 4]) -> Cam {
        let (turn, tilt) = (
            f64::from(v.rot_y).to_radians(),
            f64::from(v.rot_x).to_radians(),
        );
        let (w, h) = ((r - l).max(1.0), (b - t).max(1.0));
        let at = (f64::midpoint(l, r), f64::midpoint(t, b));
        let mut cam = Cam {
            turn,
            tilt,
            centre,
            lens: Lens::Flat {
                oblique: v.r_ang_ax.then(|| (turn.sin(), tilt.sin())),
                s: 1.0,
                at: (0.0, 0.0),
            },
        };
        let seen: Vec<P3> = pts.iter().map(|p| cam.view(*p)).collect();
        if seen.is_empty() {
            return cam;
        }
        // §21.2.2.135 perspective is twice the field of view, that of the height of the plot.
        if !v.r_ang_ax && v.perspective > 1 {
            let f = h / 2.0 / (f64::from(v.perspective.min(240)) / 4.0).to_radians().tan();
            let flat = |k: usize| seen.iter().map(|p| (p[k], p[2])).collect::<Vec<_>>();
            let (xs, ys) = (flat(0), flat(1));
            let size = |pts: &[(f64, f64)], d: f64| {
                let s = centring(pts, d);
                let (a, z) = span(pts.iter().map(|(v, z)| (v + s) / (d + z)));
                f * (z - a)
            };
            let near = -span(seen.iter().map(|p| p[2])).0;
            let reach = seen.iter().map(|p| dot(*p, *p).sqrt()).fold(1e-6, f64::max);
            // The nearest eye that still takes in everything.
            let (mut lo, mut hi) = (
                near + 1e-3 * reach,
                near + reach * (4.0 * f / w.min(h) + 4.0),
            );
            for _ in 0..50 {
                let d = f64::midpoint(lo, hi);
                if size(&xs, d) <= w && size(&ys, d) <= h {
                    hi = d;
                } else {
                    lo = d;
                }
            }
            cam.lens = Lens::Eye {
                f,
                d: hi,
                shift: (centring(&xs, hi), centring(&ys, hi)),
                at,
            };
            return cam;
        }
        let ((x0, x1), (y0, y1)) = (
            span(seen.iter().map(|p| p[0])),
            span(seen.iter().map(|p| p[1])),
        );
        let k = (w / (x1 - x0).max(1e-9)).min(h / (y1 - y0).max(1e-9));
        if let Lens::Flat { s, at: to, .. } = &mut cam.lens {
            *s = k;
            *to = (
                at.0 - f64::midpoint(x0, x1) * k,
                at.1 + f64::midpoint(y0, y1) * k,
            );
        }
        cam
    }

    /// The direction `v` of the scene as it is seen: turned about the vertical axis (rotY: the depth
    /// recedes to the right), then tilted (rotX: seen from above, the far side shows higher).
    fn turned(&self, v: P3) -> P3 {
        let (st, ct) = self.turn.sin_cos();
        let (sx, cx) = self.tilt.sin_cos();
        let d = -v[0] * st + v[2] * ct;
        [
            v[0] * ct + v[2] * st,
            v[1] * cx + d * sx,
            d * cx - v[1] * sx,
        ]
    }

    /// Position in the view (x right, y up, depth) of a scene point relative to the centre.
    fn view(&self, p: P3) -> P3 {
        let p = sub(p, self.centre);
        if let Lens::Flat {
            oblique: Some((ox, oy)),
            ..
        } = self.lens
        {
            return [p[0] + p[2] * ox, p[1] + p[2] * oy, p[2]];
        }
        self.turned(p)
    }

    /// Position on the page of a scene point.
    pub(super) fn at(&self, p: P3) -> (f64, f64) {
        let v = self.view(p);
        match self.lens {
            Lens::Flat { s, at, .. } => (at.0 + v[0] * s, at.1 - v[1] * s),
            Lens::Eye { f, d, shift, at } => {
                let k = f / (d + v[2]).max(d * 1e-3);
                (at.0 + (v[0] + shift.0) * k, at.1 - (v[1] + shift.1) * k)
            }
        }
    }

    /// Where the eye is in the scene, along each axis; far away for a parallel lens.
    fn eye(&self) -> P3 {
        let far = 1e6;
        let (st, ct) = self.turn.sin_cos();
        let (sx, cx) = self.tilt.sin_cos();
        // The view turned back.
        let back = |v: P3| {
            let d = v[1] * sx + v[2] * cx;
            [
                v[0] * ct - d * st,
                v[1] * cx - v[2] * sx,
                v[0] * st + d * ct,
            ]
        };
        let v = match self.lens {
            Lens::Flat {
                oblique: Some((ox, oy)),
                ..
            } => [ox * far, oy * far, -far],
            Lens::Flat { .. } => back([0.0, 0.0, -far]),
            Lens::Eye { d, shift, .. } => back([-shift.0, -shift.1, -d]),
        };
        [
            v[0] + self.centre[0],
            v[1] + self.centre[1],
            v[2] + self.centre[2],
        ]
    }
}

/// One polygon of the scene.
#[derive(Debug, Clone)]
pub(super) struct Face {
    pts: Vec<P3>,
    color: Rgba,
    /// Outward direction of a face of a closed solid (hidden when turned away); `None`: seen from both
    /// sides.
    out: Option<P3>,
    /// Only the outline (surface wireframe).
    wire: bool,
    lit: Lit,
    /// A bent face: places along it with their outward directions, for a colour that runs.
    bend: Vec<(P3, P3)>,
}

/// What the light does to a face.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Lit {
    /// By the direction in the scene, however it is turned: 1 for fronts and backs, .753 for tops and
    /// bottoms, .627 for sides (columns, bars and areas).
    Axes,
    /// By a lamp beside the viewer (pies).
    Lamp,
    /// By that lamp from the other side (the cuts of a pie).
    Behind,
    /// The upper side of a tape.
    Tape,
    /// By a lamp on the right, which a surface reflects.
    Sheet,
}

impl Face {
    fn solid(pts: Vec<P3>, color: Rgba, out: P3) -> Face {
        Face {
            pts,
            color,
            out: Some(out),
            wire: false,
            lit: Lit::Axes,
            bend: Vec::new(),
        }
    }

    fn open(pts: Vec<P3>, color: Rgba) -> Face {
        Face {
            pts,
            color,
            out: None,
            wire: false,
            lit: Lit::Sheet,
            bend: Vec::new(),
        }
    }
}

/// Newell's method.
fn newell(pts: &[P3]) -> P3 {
    let mut n = [0.0; 3];
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

fn shoelace(p: &[(f64, f64)]) -> f64 {
    (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum::<f64>()
        / 2.0
}

/// A colour `k` times as bright.
fn scaled(c: Rgba, k: f64) -> Rgba {
    let ch = |v: u8| (f64::from(v) * k).round().clamp(0.0, 255.0) as u8;
    Rgba(ch(c.0), ch(c.1), ch(c.2), c.3)
}

/// The colour of a face with the outward direction `n`.
fn shade(c: Rgba, n: P3, lit: Lit, cam: &Cam) -> Rgba {
    let n = norm(n);
    let k = match lit {
        Lit::Axes => 0.627 * n[0] * n[0] + 0.753 * n[1] * n[1] + n[2] * n[2],
        Lit::Lamp | Lit::Behind => {
            // Fitted to the rims and tops of pies seen from 10° to 80° above.
            let v = cam.turned(n.map(|k| if lit == Lit::Behind { -k } else { k }));
            0.394 + (-0.42 * v[0] + 0.434 * v[1] - 0.433 * v[2]).max(0.0)
        }
        // Fitted to six tapes, which are lit from above whichever side is seen; it gives tops, sides
        // and fronts the light they have on columns.
        Lit::Tape => {
            let up = n[1].signum();
            0.394 + up * (0.233 * n[0] + 0.359 * n[1] - 0.606 * n[2])
        }
        // Fitted to 17 parts of a surface seen from the side and from above (± .01): a lamp to the
        // right of the viewer and its reflection.
        Lit::Sheet => {
            let v = cam.turned(n);
            let light = dot(v, [0.585, 0.577, -0.57]).max(0.0);
            let glare = dot(v, [0.33, 0.326, -0.886]).max(0.0);
            0.398 + 0.747 * light + 0.454 * glare.powf(32.9)
        }
    };
    scaled(c, k)
}

/// A projected face ready to draw.
struct Drawn {
    pts: Vec<(f64, f64)>,
    color: Rgba,
    /// A colour that runs across.
    paint: Option<Paint>,
    wire: bool,
}

/// One solid: its faces and its place, by which the solids are sorted.
#[derive(Debug, Clone)]
pub(super) struct Solid {
    /// Place along the axes in the order in which they part the solids: depth first, …
    place: P3,
    faces: Vec<Face>,
}

/// Draws `solids` back to front. Each axis of `order` (indices of scene axes) parts them all, so that
/// the distance from the eye along the first in which two differ tells which is behind.
fn draw_solids(
    cam: &Cam,
    solids: Vec<Solid>,
    order: [usize; 3],
    edge: Option<Rgba>,
    out: &mut Vec<Command>,
) {
    let eye = cam.eye();
    let mut objs: Vec<(P3, Vec<Drawn>)> = Vec::new();
    for o in solids {
        let mut drawn: Vec<(f64, Drawn)> = Vec::new();
        for f in &o.faces {
            let depth =
                f.pts.iter().map(|p| cam.view(*p)[2]).sum::<f64>() / f.pts.len().max(1) as f64;
            let screen: Vec<(f64, f64)> = f.pts.iter().map(|p| cam.at(*p)).collect();
            let nw = newell(&f.pts);
            // On the page (y down) a face seen from its outer side has a positive area.
            let area = shoelace(&screen);
            let n = match f.out {
                Some(d) => {
                    let flip = dot(nw, d) < 0.0;
                    let seen = if flip { area < 0.0 } else { area > 0.0 };
                    if !seen || area.abs() < 1e-9 {
                        continue;
                    }
                    if flip {
                        [-nw[0], -nw[1], -nw[2]]
                    } else {
                        nw
                    }
                }
                // A two-sided face is lit on the side that is seen.
                None if area > 0.0 => nw,
                None => [-nw[0], -nw[1], -nw[2]],
            };
            let paint = f.bend.first().zip(f.bend.last()).and_then(|(a, z)| {
                let (from, to) = (cam.at(a.0), cam.at(z.0));
                let long = to.0 - from.0;
                (long.abs() > 1e-6).then(|| Paint::Linear {
                    x1: from.0 as f32,
                    y1: from.1 as f32,
                    x2: to.0 as f32,
                    y2: from.1 as f32,
                    stops: f
                        .bend
                        .iter()
                        .map(|(p, n)| GradientStop {
                            offset: ((cam.at(*p).0 - from.0) / long).clamp(0.0, 1.0) as f32,
                            color: shade(f.color, *n, f.lit, cam),
                        })
                        .collect(),
                })
            });
            drawn.push((
                depth,
                Drawn {
                    paint,
                    pts: screen,
                    color: if f.wire {
                        f.color
                    } else {
                        shade(f.color, n, f.lit, cam)
                    },
                    wire: f.wire,
                },
            ));
        }
        drawn.sort_by(|a, b| b.0.total_cmp(&a.0));
        let far = order.map(|k| (o.place[k] - eye[k]).abs());
        objs.push((far, drawn.into_iter().map(|d| d.1).collect()));
    }
    objs.sort_by(|a, b| {
        (0..3)
            .find(|k| (a.0[*k] - b.0[*k]).abs() > 1e-6)
            .map_or(std::cmp::Ordering::Equal, |k| b.0[k].total_cmp(&a.0[k]))
    });
    for d in objs.into_iter().flat_map(|o| o.1) {
        let mut segs = path(&d.pts);
        segs.push(PathSeg::Z);
        let (width, color) = match edge {
            _ if d.wire => (0.75, d.color),
            Some(c) => (0.75, c),
            // Closes the seams between the faces.
            None => (0.35, d.color),
        };
        let seam = d.paint.is_none();
        out.push(Command::Path {
            segs,
            fill: d
                .paint
                .or_else(|| (!d.wire).then_some(Paint::Solid { color: d.color })),
            stroke: seam.then(|| stroke(color, width)),
        });
    }
}

fn path(pts: &[(f64, f64)]) -> Vec<PathSeg> {
    pts.iter()
        .enumerate()
        .map(|(k, (x, y))| {
            if k == 0 {
                PathSeg::M(*x as f32, *y as f32)
            } else {
                PathSeg::L(*x as f32, *y as f32)
            }
        })
        .collect()
}

fn stroke(color: Rgba, width: f32) -> Stroke {
    Stroke {
        width,
        color,
        dash: vec![],
        cap: "butt".into(),
        join: "round".into(),
    }
}

/// An upright prism or pyramid of `sides` (4: box, more: cylinder / cone) standing on the (x, z) base
/// centred at (`cx`, `cz`), half sizes `hx`, `hz`, from `y0` to `y1`; `taper` is the top's share of
/// the base (0: cone / pyramid). `axes` maps the logical (x, y, z) to the scene.
#[allow(clippy::too_many_arguments)]
fn prism(
    (cx, cz): (f64, f64),
    (hx, hz): (f64, f64),
    (y0, y1): (f64, f64),
    sides: usize,
    taper: f64,
    color: Rgba,
    axes: &dyn Fn(P3) -> P3,
    out: &mut Vec<Face>,
) {
    let ring = |scale: f64, y: f64| -> Vec<P3> {
        (0..sides)
            .map(|k| {
                let a = if sides == 4 {
                    std::f64::consts::FRAC_PI_4 + std::f64::consts::FRAC_PI_2 * k as f64
                } else {
                    std::f64::consts::TAU * k as f64 / sides as f64
                };
                let r = if sides == 4 {
                    std::f64::consts::SQRT_2
                } else {
                    1.0
                };
                [
                    cx + a.cos() * hx * r * scale,
                    y,
                    cz + a.sin() * hz * r * scale,
                ]
            })
            .collect()
    };
    let (bottom, top) = (ring(1.0, y0), ring(taper, y1));
    let up = if y1 >= y0 { 1.0 } else { -1.0 };
    let dir = |v: P3| {
        let o = axes(v);
        let z = axes([0.0, 0.0, 0.0]);
        [o[0] - z[0], o[1] - z[1], o[2] - z[2]]
    };
    for k in 0..sides {
        let j = (k + 1) % sides;
        let mid = [
            f64::midpoint(bottom[k][0], bottom[j][0]) - cx,
            0.0,
            f64::midpoint(bottom[k][2], bottom[j][2]) - cz,
        ];
        out.push(Face::solid(
            vec![axes(bottom[k]), axes(bottom[j]), axes(top[j]), axes(top[k])],
            color,
            dir(mid),
        ));
    }
    out.push(Face::solid(
        bottom.iter().map(|p| axes(*p)).collect(),
        color,
        dir([0.0, -up, 0.0]),
    ));
    if taper > 0.0 {
        out.push(Face::solid(
            top.iter().map(|p| axes(*p)).collect(),
            color,
            dir([0.0, up, 0.0]),
        ));
    }
}

/// The scale of the value axis of `plot` along a wall `length` points long, of which each label takes
/// `room`: nothing is free above the data; without a stack a narrow band away from zero keeps its own
/// minimum (measured on 3-D columns, bars, lines, areas and surfaces).
fn value_scale(
    plot: &ChartPlot,
    ss: &[Ser],
    axes: &ChartAxes,
    (length, room): (f64, f64),
) -> elements::ValScale {
    let percent =
        plot.grouping.as_deref() == Some("percentStacked") && plot.kind != ChartKind::Line;
    let n = ss.iter().map(|s| s.vals.len()).max().unwrap_or(0);
    let (mut lo, mut hi, mut low) = (0.0_f64, 0.0_f64, f64::INFINITY);
    if percent {
        (hi, low) = (100.0, 0.0);
    } else if stacks(plot) {
        for i in 0..n {
            let vs = || ss.iter().filter_map(|s| s.vals.get(i).copied().flatten());
            hi = hi.max(vs().filter(|v| *v > 0.0).sum());
            lo = lo.min(vs().filter(|v| *v < 0.0).sum());
        }
        low = lo;
    } else {
        for v in ss.iter().flat_map(|s| s.vals.iter().flatten()) {
            hi = hi.max(*v);
            lo = lo.min(*v);
            low = low.min(*v);
        }
    }
    let share = |v: Option<f64>| v.map(|v| if percent { v * 100.0 } else { v });
    let (min, max, unit) = (share(axes.min), share(axes.max), share(axes.val.major_unit));
    if min.is_none() && max.is_none() && unit.is_none() && axes.log_base.is_none() {
        if let Some(s) = scales::tight_scale(low.min(hi), hi, length, room) {
            return scales::fixed(s);
        }
    }
    let positive = ss
        .iter()
        .flat_map(|s| s.vals.iter().flatten().copied())
        .filter(|v| *v > 0.0)
        .fold(f64::MAX, f64::min);
    elements::val_scale(
        lo,
        hi.max(lo + 1e-9),
        positive,
        (min, max),
        axes.log_base,
        unit,
    )
}

/// The value axis of a surface with `h` points of the chart left under its title and beside its
/// legend: its divisions are the bands of the legend, which stands before the walls do. The walls
/// are 0.605 of what the names of the categories leave (measured at 9 and 14 pt with and without title
/// and legend: up to 60 by 10 from 121 pt of plot, not in 117). From above there is no axis and the
/// unit is the next coarser one at every height from 80 to 620 pt.
pub(super) fn surface_scale(
    plot: &ChartPlot,
    ss: &[Ser],
    axes: &ChartAxes,
    h: f64,
    font: f64,
) -> elements::ValScale {
    let above = !plot.three_d
        || axes
            .view3d
            .as_ref()
            .is_some_and(|v| !v.r_ang_ax && v.rot_x.abs() > 85);
    let room = scales::WALL_EM * font;
    let wall = if above {
        5.5 * room
    } else {
        0.605 * (h - 12.5 - 1.72 * font).max(0.0)
    };
    value_scale(plot, ss, axes, (wall, room))
}

/// The series stand on each other.
fn stacks(plot: &ChartPlot) -> bool {
    super::stacked(plot) && plot.kind != ChartKind::Line
}

/// Size of the scene in category widths: height of the value axis and depth, for `n` categories and
/// `k` series, `ratio` being the height of the plot against its width (measured, see the module).
fn proportions(
    plot: &ChartPlot,
    view: &View3D,
    (n, k, edges): (usize, usize, bool),
    ratio: f64,
    gap: f64,
) -> (f64, f64) {
    let (nf, kf) = (n.max(1) as f64, k.max(1) as f64);
    let deep = f64::from(view.depth_percent.clamp(20, 2000)) / 100.0;
    let side_by_side = plot.kind == ChartKind::Bar && plot.grouping.as_deref() != Some("standard");
    let (high, depth) = if side_by_side {
        // The bars are as deep as wide, with §21.2.2.74 gapDepth around them.
        let bars = if stacks(plot) { 1.0 } else { kf };
        (1.0, (1.0 + gap_depth(plot)) / (bars + gap) * deep)
    } else {
        let rows = if stacks(plot) { 1.0 } else { kf };
        // Points that stand on the edges span one step less.
        let steps = if edges { (nf - 1.0).max(1.0) } else { nf };
        (
            if stacks(plot) {
                steps / nf
            } else {
                f64::midpoint(steps, kf).floor().max(1.0) / nf.max(kf)
            },
            nf * nf.min(rows) / nf.max(rows) * deep,
        )
    };
    // §21.2.2.79 hPercent of the width.
    let height = nf
        * high
        * view
            .h_percent
            .map_or(ratio, |h| 1.04 * f64::from(h) / 100.0);
    (height, depth)
}

fn gap_depth(plot: &ChartPlot) -> f64 {
    f64::from(plot.gap_depth.unwrap_or(150).min(500)) / 100.0
}

/// Cuts the polygon `pts` (points with their values) to the values from `lo` to `hi`.
fn band_part(pts: &[(P3, f64)], lo: f64, hi: f64) -> Vec<(P3, f64)> {
    let half = |pts: &[(P3, f64)], at: f64, up: bool| {
        let inside = |v: f64| if up { v >= at } else { v <= at };
        let mut out = Vec::new();
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            if inside(a.1) {
                out.push(a);
            }
            if inside(a.1) != inside(b.1) {
                let t = (at - a.1) / (b.1 - a.1);
                let p = [0, 1, 2].map(|k| a.0[k] + (b.0[k] - a.0[k]) * t);
                out.push((p, at));
            }
        }
        out
    };
    half(&half(pts, lo, true), hi, false)
}

/// The lines of a cell of a surface without areas (§21.2.2.227 wireframe) and their bands: its
/// `sides`, each part in the band it is in, and the lines where one band meets the next, in the
/// colour of the lower one. The fold between the `halves` is no line (read off the reference app).
fn wires<'a, I: Iterator<Item = (usize, &'a [f64])>>(
    sides: &[[(P3, f64); 2]; 4],
    halves: &[[(P3, f64); 3]; 2],
    bands: impl Fn() -> I,
) -> Vec<(Vec<P3>, usize)> {
    let mut out = Vec::new();
    for side in sides {
        if side[0].1 == side[1].1 {
            // A level side is in the band above it.
            let v = side[0].1;
            let band = bands().filter(|(_, w)| w[0] <= v && v <= w[1]).last();
            out.extend(band.map(|(k, _)| (vec![side[0].0, side[1].0], k)));
            continue;
        }
        for (k, w) in bands() {
            let part = band_part(side, w[0], w[1]);
            let (Some(p), Some(q)) = (
                part.iter().min_by(|a, b| a.1.total_cmp(&b.1)),
                part.iter().max_by(|a, b| a.1.total_cmp(&b.1)),
            ) else {
                continue;
            };
            if p.1 < q.1 {
                out.push((vec![p.0, q.0], k));
            }
        }
    }
    for half in halves {
        for (k, w) in bands() {
            let part = band_part(half, w[0], w[1]);
            if part.iter().all(|p| p.1 == w[1]) {
                continue;
            }
            for i in 0..part.len() {
                let (p, q) = (part[i], part[(i + 1) % part.len()]);
                if p.1 == w[1] && q.1 == w[1] && p.0 != q.0 {
                    out.push((vec![p.0, q.0], k));
                }
            }
        }
    }
    out
}

/// Draws a 3-D chart group `plot` with its series `ss` into `area`; `bands` is the scale of a surface
/// ([`surface_scale`]).
#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
pub(super) fn draw(
    plot: &ChartPlot,
    ss: &[Ser],
    view: &View3D,
    (chart_axes, bands): (&ChartAxes, Option<elements::ValScale>),
    [l, t, r, b]: [f64; 4],
    (font, look): (f64, &Look),
    locale: &Locale,
    color: &ColorFn<'_>,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    if plot.kind == ChartKind::Pie {
        draw_pie(
            ss.first(),
            view,
            [l, t, r, b],
            (font, look, locale),
            label,
            out,
        );
        return;
    }
    let n = ss.iter().map(|s| s.vals.len()).max().unwrap_or(0);
    if n == 0 {
        return;
    }
    let horizontal = plot.kind == ChartKind::Bar && plot.bar_dir.as_deref() == Some("bar");
    let stacked = stacks(plot);
    let percent = stacked && plot.grouping.as_deref() == Some("percentStacked");
    // Series one behind the other: line and surface groups, standard bar and area groups.
    let rows_each = match plot.kind {
        ChartKind::Bar => plot.grouping.as_deref() == Some("standard"),
        _ => !stacked,
    };
    let rows = if rows_each { ss.len().max(1) } else { 1 };
    let nf = n as f64;
    // Lines, areas and surfaces from the first category to the last (§21.2.2.32 `midCat`).
    let edges = n > 1
        && match plot.kind {
            ChartKind::Bar => false,
            _ => chart_axes.val.cross_mid,
        };
    let cx = |i: usize| {
        if edges {
            i as f64 * nf / (nf - 1.0)
        } else {
            i as f64 + 0.5
        }
    };
    let cats: Vec<String> = (0..n)
        .map(|i| {
            ss.iter()
                .find_map(|s| s.cats.get(i).filter(|c| !c.is_empty()).cloned())
                .unwrap_or_else(|| (i + 1).to_string())
        })
        .collect();
    let shown =
        |o: &bo_model::sheet::AxisOptions| !o.deleted && o.label_pos.as_deref() != Some("none");
    let (val_labels, cat_labels) = (shown(&chart_axes.val), shown(&chart_axes.cat));
    // From straight above there is no value axis.
    let top_view = !view.r_ang_ax && view.rot_x.abs() > 85;
    let val_labels = val_labels && !top_view;
    let text_of = |v: f64| {
        if percent {
            elements::fmt_share(v, &chart_axes.val, locale)
        } else {
            elements::fmt_tick(v, &chart_axes.val, locale)
        }
    };
    // The room around the plot is that of a flat chart; names of series stand at the right.
    let gap = auto_layout::label_gap(font);
    let wide = |label: &mut LabelFn<'_>, i: usize| text_width(label, &cats[i], font);
    let row_names = if rows > 1 {
        ss.iter()
            .fold(0.0_f64, |w, s| w.max(text_width(label, &s.name, font)))
            + 0.1 * font
    } else {
        0.0
    };
    let below = if look.page || !look.classic {
        auto_layout::labels_below(font)
    } else {
        1.486 * font + 8.66
    };
    let level = if if horizontal { val_labels } else { cat_labels } {
        below
    } else {
        0.0
    };
    let lay = |scale: &elements::ValScale, level: f64, label: &mut LabelFn<'_>| -> [f64; 4] {
        let vals = if val_labels {
            scale.ticks().into_iter().fold(0.0_f64, |w, v| {
                w.max(text_width(label, &text_of(scale.untf(v)), font))
            })
        } else {
            0.0
        };
        let side = |w: f64| if w > 0.0 { w + gap } else { 0.0 };
        let (left, right) = if horizontal {
            let names = if cat_labels {
                (0..n)
                    .fold(0.0_f64, |w, i| w.max(wide(label, i)))
                    .min((r - l) * 0.4)
            } else {
                0.0
            };
            (side(names), vals / 2.0)
        } else if edges && cat_labels {
            (
                side(vals).max(wide(label, 0) / 2.0),
                row_names.max(wide(label, n - 1) / 2.0),
            )
        } else {
            (side(vals), row_names)
        };
        let top = t + if val_labels {
            auto_layout::half_label(font)
        } else {
            0.0
        };
        [
            l + left,
            top,
            (r - right).max(l + left + 1.0),
            (b - level).max(top + 1.0),
        ]
    };
    let set_up = |[pl, pt, pr, pb]: [f64; 4]| {
        let (height, depth) = proportions(
            plot,
            view,
            (n, ss.len(), edges),
            (pb - pt) / (pr - pl),
            look.gap,
        );
        let (sw, sh) = if horizontal {
            // The value axis runs across.
            (nf * nf / height, nf)
        } else {
            (nf, height)
        };
        let corners: Vec<P3> = (0..8)
            .map(|k| {
                [
                    if k & 1 == 0 { 0.0 } else { sw },
                    if k & 2 == 0 { 0.0 } else { sh },
                    if k & 4 == 0 { 0.0 } else { depth },
                ]
            })
            .collect();
        // Free space between the scene and the plot area.
        let m = if view.r_ang_ax {
            [1.5, 3.4, 2.4, 0.5]
        } else {
            [5.5, 5.4, 4.5, 2.5]
        };
        let area = [pl + m[0], pt + m[1], pr - m[2], pb - m[3]];
        let cam = Cam::new(view, [sw / 2.0, sh / 2.0, depth / 2.0], &corners, area);
        (cam, if horizontal { sw } else { sh }, depth)
    };
    let room = if horizontal {
        scales::BAR_LABEL_EM
    } else {
        scales::wall_em(&plot.kind)
    } * font;
    // The walls depend on the width of the labels, these on the length of the walls.
    let mut scale = bands.unwrap_or_else(|| value_scale(plot, ss, chart_axes, (b - t, room)));
    let mut area = lay(&scale, level, label);
    let (mut cam, mut height, mut depth) = set_up(area);
    // Names are wrapped or turned as under a flat chart, by the width of a category along the front edge
    // less 0.4 em (measured: 41.2 pt fit in 46.1, not in 42.6).
    let mut names: Option<cat_axis::Names> = None;
    let turned = |cam: &Cam, label: &mut LabelFn<'_>| {
        let (a, z) = (cam.at([cx(0), 0.0, 0.0]), cam.at([cx(1), 0.0, 0.0]));
        let slot = (z.0 - a.0).abs();
        let level = !horizontal && cat_labels && n > 1 && slot > (z.1 - a.1).abs();
        level.then(|| cat_axis::set(&cats, (slot - 0.4 * font).max(1.0), b - t, font, label))
    };
    for turn in 0..2 {
        names = turned(&cam, label);
        if let Some(n) = &names {
            let more = n.below - auto_layout::labels_below(font);
            area = lay(&scale, level + more, label);
            (cam, height, depth) = set_up(area);
        }
        // The unit is that of walls over names on one line (measured: tenths on a wall of 124 pt over
        // names on two, with 10 pt labels).
        if bands.is_none() && turn == 0 {
            (cam, height, _) = set_up(lay(&scale, level, label));
            let (a, z) = if horizontal {
                (cam.at([0.0; 3]), cam.at([height, 0.0, 0.0]))
            } else {
                (cam.at([0.0; 3]), cam.at([0.0, height, 0.0]))
            };
            let length = (a.0 - z.0).hypot(a.1 - z.1);
            scale = value_scale(plot, ss, chart_axes, (length, room));
            let more = names
                .as_ref()
                .map_or(0.0, |n| n.below - auto_layout::labels_below(font));
            area = lay(&scale, level + more, label);
            (cam, height, depth) = set_up(area);
        }
    }
    let rd = depth / rows as f64;
    let (vmin, vmax) = (scale.untf(scale.lo), scale.untf(scale.hi));
    let vs = |v: f64| scale.pos(v).clamp(0.0, 1.0) * height;
    // Logical (category, value, depth) → scene.
    let axes = move |p: P3| -> P3 {
        if horizontal {
            // The first category stands at the bottom, as in flat bar charts.
            [p[1], p[0], p[2]]
        } else {
            p
        }
    };
    let base = if scale.log.is_some() { 0.0 } else { vs(0.0) };
    let q = |a: P3, b: P3, c: P3, d: P3| vec![axes(a), axes(b), axes(c), axes(d)];
    let at = |p: P3| cam.at(axes(p));
    // The walls behind the scene: at the back or the front, at the left or the right.
    let turn = f64::from(view.rot_y % 360);
    let behind = !(90.0..=270.0).contains(&turn) || view.r_ang_ax;
    let (z_near, z_far) = if behind { (0.0, depth) } else { (depth, 0.0) };
    let at_left = turn <= 180.0;
    let (across, inner) = if horizontal {
        (height, nf)
    } else {
        (nf, height)
    };
    let (x_wall, x_open) = if at_left {
        (0.0, across)
    } else {
        (across, 0.0)
    };
    let line = |pts: &[(f64, f64)], c: Rgba, w: f32| Command::Path {
        segs: path(pts),
        fill: None,
        stroke: Some(stroke(c, w)),
    };
    // Grid lines along the wall (or the floor, under bars) and the back.
    let text_gap = auto_layout::text_gap(font);
    // Lines in a scene are half as wide again as flat ones, not those behind a surface.
    let wider = if plot.kind == ChartKind::Surface {
        1.0
    } else {
        1.5
    };
    let grid_w = wider * look.grid_w.unwrap_or(0.75);
    for tv in scale.ticks() {
        let v = scale.untf(tv);
        let y = scale.frac(tv) * height;
        let pts = if horizontal {
            [
                cam.at([y, 0.0, z_near]),
                cam.at([y, 0.0, z_far]),
                cam.at([y, inner, z_far]),
            ]
        } else {
            [
                cam.at([x_wall, y, z_near]),
                cam.at([x_wall, y, z_far]),
                cam.at([x_open, y, z_far]),
            ]
        };
        if look.val_grid && !top_view {
            out.push(line(&pts, look.grid.unwrap_or(GRID), grid_w as f32));
        }
        if !val_labels {
            continue;
        }
        let (x, y) = pts[0];
        let half = 0.8 * font;
        if horizontal {
            let mid = y + auto_layout::label_middle(font);
            let r = [x - font * 4.0, mid - half, x + font * 4.0, mid + half];
            label(&text_of(v), r, Align::Center, font, TEXT, out);
        } else {
            let y = y - auto_layout::LIFT * font;
            let (r, side) = if at_left {
                (
                    [x - font * 12.0, y - half, x - text_gap, y + half],
                    Align::Right,
                )
            } else {
                (
                    [x + text_gap, y - half, x + font * 12.0, y + half],
                    Align::Left,
                )
            };
            label(&text_of(v), r, side, font, TEXT, out);
        }
    }
    // The lines of the category and the series axis at the edges of the floor.
    if chart_axes.cat.line.unwrap_or(true) && !chart_axes.cat.deleted {
        let mut edge = vec![at([0.0, base, z_near]), at([nf, base, z_near])];
        if !at_left {
            edge.reverse();
        }
        if rows > 1 && !horizontal {
            edge.push(at([x_open, base, z_far]));
        }
        out.push(line(&edge, AXIS, 0.75));
    }
    // The line of the value axis at the edge of the wall, and the tick marks of both.
    let val_line =
        !chart_axes.val.deleted && chart_axes.val.line.unwrap_or(look.axis_auto) && !top_view;
    if val_line {
        let foot = |v: f64| {
            if horizontal {
                cam.at([v, 0.0, z_near])
            } else {
                cam.at([x_wall, v, z_near])
            }
        };
        out.push(line(&[foot(0.0), foot(height)], AXIS, 0.75));
        let inward = if horizontal || !at_left { -1.0 } else { 1.0 };
        for tv in scale.ticks() {
            let kind = elements::major_tick(&chart_axes.val);
            let len = elements::tick_len(false, font);
            let spot = foot(scale.frac(tv) * height);
            elements::tick(kind, spot, horizontal, inward, len, out);
        }
    }
    if !chart_axes.cat.deleted && chart_axes.cat.line.unwrap_or(true) {
        let kind = elements::major_tick(&chart_axes.cat);
        let len = elements::tick_len(false, font);
        // Between the categories, or at each where they stand on the edges.
        for i in 0..n + usize::from(!edges) {
            let x = if edges { cx(i) } else { i as f64 };
            let spot = at([x, if horizontal { 0.0 } else { base }, z_near]);
            let inward = if horizontal && at_left { 1.0 } else { -1.0 };
            elements::tick(kind, spot, !horizontal, inward, len, out);
        }
        // The series axis has those of the categories (measured on a surface).
        if rows > 1 && !horizontal && plot.kind == ChartKind::Surface {
            let inward = if at_left { -1.0 } else { 1.0 };
            for j in 0..rows {
                let z = depth * j as f64 / (rows - 1) as f64;
                elements::tick(kind, at([x_open, base, z]), false, inward, len, out);
            }
        }
    }
    // Objects.
    let mut objs: Vec<Solid> = Vec::new();
    // §21.2.2.49 data labels: which point, and where in the box.
    let mut marks: Vec<(usize, usize, P3)> = Vec::new();
    let place = |x: f64, y: f64, z: f64| axes([x, y, z]);
    let shape = plot.style.as_deref().unwrap_or("box");
    let (sides, taper) = match shape {
        "cylinder" => (24, 1.0),
        "cone" | "coneToMax" => (24, 0.0),
        "pyramid" | "pyramidToMax" => (4, 0.0),
        _ => (4, 1.0),
    };
    let to_max = shape.ends_with("ToMax");
    let totals: Vec<f64> = (0..n)
        .map(|i| {
            ss.iter()
                .filter_map(|s| s.vals.get(i).copied().flatten())
                .map(f64::abs)
                .sum()
        })
        .collect();
    match plot.kind {
        ChartKind::Bar => {
            let per_slot = if stacked || rows_each {
                1
            } else {
                ss.len().max(1)
            };
            // §21.2.2.75 gapWidth in bars.
            let bw = 1.0 / (per_slot as f64 + look.gap);
            // §21.2.2.74 gapDepth: half before and half behind the bar.
            let hz = rd / (1.0 + gap_depth(plot)) / 2.0;
            let mut pos = vec![0.0; n];
            let mut neg = vec![0.0; n];
            for (j, s) in ss.iter().enumerate() {
                let row = if rows_each { j } else { 0 };
                let cz = (row as f64 + 0.5) * rd;
                for i in 0..n {
                    let Some(mut v) = s.vals.get(i).copied().flatten() else {
                        continue;
                    };
                    if percent && totals[i] > 0.0 {
                        v = v / totals[i] * 100.0;
                    }
                    let cx = if per_slot > 1 {
                        i as f64 + bw * (look.gap / 2.0 + j as f64 + 0.5)
                    } else {
                        i as f64 + 0.5
                    };
                    let (v0, v1) = if stacked {
                        let acc = if v >= 0.0 { &mut pos[i] } else { &mut neg[i] };
                        let from = *acc;
                        *acc += v;
                        (from, *acc)
                    } else {
                        (0.0, v)
                    };
                    let (y0, y1) = (vs(v0.clamp(vmin, vmax)), vs(v1.clamp(vmin, vmax)));
                    let high = if stacked { f64::midpoint(y0, y1) } else { y1 };
                    // On the front of the bar.
                    let front = if z_near < z_far { cz - hz } else { cz + hz };
                    marks.push((j, i, [cx, high, front]));
                    if (y1 - y0).abs() < 1e-9 {
                        continue;
                    }
                    // "To max" shapes narrow towards the axis maximum: the top keeps the share left.
                    let tp = if to_max && taper == 0.0 {
                        1.0 - (y1 - base).abs() / (height - base).max(1e-9)
                    } else {
                        taper
                    };
                    let mut faces = Vec::new();
                    prism(
                        (cx, cz),
                        (bw / 2.0, hz),
                        (y0, y1),
                        sides,
                        tp.clamp(0.0, 1.0),
                        s.pts.get(i).copied().unwrap_or(s.color),
                        &axes,
                        &mut faces,
                    );
                    objs.push(Solid {
                        place: place(cx, f64::midpoint(y0, y1), cz),
                        faces,
                    });
                }
            }
        }
        ChartKind::Line => {
            // A tape along each row, 2.2 pt thick on a wall of 121.
            let thick = 0.018 * height;
            let half = rd / (1.0 + gap_depth(plot)) / 2.0;
            for (j, s) in ss.iter().enumerate() {
                let z = (j as f64 + 0.5) * rd;
                let (z0, z1) = (z - half, z + half);
                let point = |i: usize| {
                    let v = s.vals.get(i).copied().flatten()?;
                    Some((cx(i), vs(v)))
                };
                marks.extend((0..n).filter_map(|i| point(i).map(|p| (j, i, [p.0, p.1, z]))));
                for i in 1..n {
                    let (Some(a), Some(c)) = (point(i - 1), point(i)) else {
                        continue;
                    };
                    objs.push(Solid {
                        place: place(f64::midpoint(a.0, c.0), f64::midpoint(a.1, c.1), z),
                        faces: vec![
                            Face {
                                lit: Lit::Tape,
                                ..Face::open(
                                    q(
                                        [a.0, a.1 + thick, z0],
                                        [c.0, c.1 + thick, z0],
                                        [c.0, c.1 + thick, z1],
                                        [a.0, a.1 + thick, z1],
                                    ),
                                    s.color,
                                )
                            },
                            Face::solid(
                                q(
                                    [a.0, a.1, z0],
                                    [c.0, c.1, z0],
                                    [c.0, c.1 + thick, z0],
                                    [a.0, a.1 + thick, z0],
                                ),
                                s.color,
                                axes_dir(&axes, [0.0, 0.0, -1.0]),
                            ),
                        ],
                    });
                }
            }
        }
        ChartKind::Area => {
            let mut acc = vec![0.0; n];
            for (j, s) in ss.iter().enumerate() {
                let row = if rows_each { j } else { 0 };
                let half = rd / (1.0 + gap_depth(plot)) / 2.0;
                let z = (row as f64 + 0.5) * rd;
                let (z0, z1) = (z - half, z + half);
                let mut lower = Vec::with_capacity(n);
                let mut upper = Vec::with_capacity(n);
                for i in 0..n {
                    let mut v = s.vals.get(i).copied().flatten().unwrap_or(0.0);
                    if percent && totals[i] > 0.0 {
                        v = v / totals[i] * 100.0;
                    }
                    let from = if stacked { acc[i] } else { 0.0 };
                    if stacked {
                        acc[i] += v;
                    }
                    let x = cx(i);
                    lower.push((x, vs(from.clamp(vmin, vmax))));
                    upper.push((x, vs((from + v).clamp(vmin, vmax))));
                }
                marks.extend((0..n).map(|i| {
                    let y = f64::midpoint(lower[i].1, upper[i].1);
                    (j, i, [cx(i), y, z])
                }));
                let c = s.color;
                let mut faces = Vec::new();
                let outline: Vec<(f64, f64)> = upper
                    .iter()
                    .copied()
                    .chain(lower.iter().rev().copied())
                    .collect();
                faces.push(Face::solid(
                    outline.iter().map(|p| axes([p.0, p.1, z0])).collect(),
                    c,
                    axes_dir(&axes, [0.0, 0.0, -1.0]),
                ));
                faces.push(Face::solid(
                    outline.iter().map(|p| axes([p.0, p.1, z1])).collect(),
                    c,
                    axes_dir(&axes, [0.0, 0.0, 1.0]),
                ));
                for k in 0..n.saturating_sub(1) {
                    for (edge, up) in [(&upper, 1.0), (&lower, -1.0)] {
                        let (a, e) = (edge[k], edge[k + 1]);
                        let o = [-(e.1 - a.1) * up, (e.0 - a.0) * up, 0.0];
                        faces.push(Face::solid(
                            q(
                                [a.0, a.1, z0],
                                [e.0, e.1, z0],
                                [e.0, e.1, z1],
                                [a.0, a.1, z1],
                            ),
                            c,
                            axes_dir(&axes, o),
                        ));
                    }
                }
                for (k, side) in [(0usize, -1.0), (n - 1, 1.0)] {
                    let (lo, hi) = (lower[k], upper[k]);
                    faces.push(Face::solid(
                        q(
                            [lo.0, lo.1, z0],
                            [hi.0, hi.1, z0],
                            [hi.0, hi.1, z1],
                            [lo.0, lo.1, z1],
                        ),
                        c,
                        axes_dir(&axes, [side, 0.0, 0.0]),
                    ));
                }
                let mid = f64::midpoint(vs(acc[0]), 0.0) + j as f64 * 1e-3;
                objs.push(Solid {
                    place: place(nf / 2.0, mid, z),
                    faces,
                });
            }
        }
        ChartKind::Surface => {
            // Each cell is folded along the diagonal with the higher ends and coloured by the
            // divisions of the value axis.
            let m = ss.len();
            let row = |j: usize| &ss[if m == 1 { 0 } else { j }];
            let last = m.max(2) - 1;
            let z = |j: usize| j as f64 * depth / last as f64;
            let ticks = scale.ticks();
            for j in 0..last {
                for i in 1..n {
                    let corner = |i: usize, j: usize| {
                        let v = row(j).vals.get(i).copied().flatten()?;
                        Some(([cx(i), vs(v), z(j)], scale.tf(v)))
                    };
                    let (Some(a), Some(c), Some(d), Some(e)) = (
                        corner(i - 1, j),
                        corner(i, j),
                        corner(i, j + 1),
                        corner(i - 1, j + 1),
                    ) else {
                        continue;
                    };
                    let halves = if a.1 + d.1 >= c.1 + e.1 {
                        [[a, c, d], [a, d, e]]
                    } else {
                        [[a, c, e], [c, d, e]]
                    };
                    let mut faces = Vec::new();
                    let bands = || ticks.windows(2).enumerate();
                    if plot.flag {
                        let sides = [[a, c], [c, d], [d, e], [e, a]];
                        for (line, k) in wires(&sides, &halves, bands) {
                            let mut f = Face::open(line, color(None, k));
                            f.wire = true;
                            faces.push(f);
                        }
                    } else {
                        for (part, (k, w)) in
                            halves.iter().flat_map(|p| bands().map(move |b| (p, b)))
                        {
                            let pts = band_part(part, w[0], w[1]);
                            if pts.len() >= 3 {
                                let pts = pts.iter().map(|p| p.0).collect();
                                faces.push(Face::open(pts, color(None, k)));
                            }
                        }
                    }
                    objs.push(Solid {
                        place: [cx(i) - 0.5, 0.0, f64::midpoint(z(j), z(j + 1))],
                        faces,
                    });
                }
            }
        }
        _ => {}
    }
    // Rows part the solids first, then the categories, then what stands on each other.
    let order = if horizontal { [2, 1, 0] } else { [2, 0, 1] };
    draw_solids(&cam, objs, order, None, out);
    // Labels stand in the middle of a part of a stack, over a column, and beside a bar that lies or a
    // point of a line, 5.2 pt from it (measured at 12 pt).
    let over = plot.kind == ChartKind::Bar && !stacked && !horizontal;
    let beside = plot.kind == ChartKind::Line || (horizontal && !stacked);
    for (j, i, p) in marks {
        let s = &ss[j];
        let labels = elements::labels_at(look.labels.as_ref(), s, i).filter(|_| s.shown(i));
        let v = s.vals.get(i).copied().flatten();
        let Some((d, v)) = labels.zip(v) else {
            continue;
        };
        let cat = s.cats.get(i).map_or("", String::as_str);
        if let Some(text) = elements::label_text(d, &s.name, cat, v, None, locale) {
            let (mut x, mut y) = at(p);
            if over {
                y -= auto_layout::line(font) / 2.0 + 5.2;
            } else if beside {
                x += text_width(label, &text, font) / 2.0 + 5.2;
            }
            super::look::put_label(&text, x, y, font, elements::ink(d), label, out);
        }
    }
    // The names of the categories along the front edge, those of the series along the open side.
    if cat_labels {
        for (i, text) in cats.iter().enumerate() {
            if horizontal {
                let (x, y) = cam.at([0.0, i as f64 + 0.5, z_near]);
                let (y, half) = (y - auto_layout::LIFT * font, 0.8 * font);
                let r = [0.0_f64.min(x - font), y - half, x - text_gap, y + half];
                label(text, r, Align::Right, font, TEXT, out);
            } else {
                let (x, y) = at([cx(i), 0.0, z_near]);
                // Names seen in perspective stand a little lower.
                let more = if view.r_ang_ax || top_view {
                    0.0
                } else {
                    0.2 * font
                };
                if let Some(names) = &names {
                    names.draw(i, (x, y + more), font, label, out);
                    continue;
                }
                let mid = y + auto_layout::label_middle(font) + more;
                let half = (0.5 * text_width(label, text, font) + font, 0.6 * font);
                let r = [x - half.0, mid - half.1, x + half.0, mid + half.1];
                label(text, r, Align::Center, font, TEXT, out);
            }
        }
    }
    if rows > 1 && !horizontal {
        let foot = |j: usize| {
            let z = if plot.kind == ChartKind::Surface {
                j as f64 * depth / (rows - 1) as f64
            } else {
                (j as f64 + 0.5) * rd
            };
            at([x_open, 0.0, z])
        };
        // Names that stand close are left out. Measured on 40 surfaces of 8 to 12.5 pt letters: the
        // reference app decides between 1.5 and 2 em, mostly as if at 1.75; columns, lines and areas
        // 1.69 em apart still have all of them.
        let close = if plot.kind == ChartKind::Surface {
            1.75
        } else {
            1.65
        };
        let pitch = (foot(1).1 - foot(0).1).abs().max(1e-6);
        let every = (close * font / pitch).ceil().clamp(1.0, 1e6) as usize;
        for (j, s) in ss.iter().enumerate().step_by(every) {
            let (x, y) = foot(j);
            // Seen from above they stand nearer.
            let gap = if top_view { 0.45 * font } else { 0.9 * font };
            let (r, side) = if at_left {
                // On a page they do not leave the room inside the chart's edge.
                let edge = r + auto_layout::MARGIN - auto_layout::EDGE;
                let from = if look.page {
                    let wide = text_width(label, &s.name, font);
                    (x + gap).min((edge - wide).max(l))
                } else {
                    x + gap
                };
                ([from, y - font, from + font * 14.0, y + font], Align::Left)
            } else {
                ([x - font * 14.0, y - font, x - gap, y + font], Align::Right)
            };
            label(&s.name, r, side, font, TEXT, out);
        }
    }
}

fn axes_dir(axes: &dyn Fn(P3) -> P3, v: P3) -> P3 {
    let (o, z) = (axes(v), axes([0.0, 0.0, 0.0]));
    [o[0] - z[0], o[1] - z[1], o[2] - z[2]]
}

/// §21.2.2.140 pie3DChart: wedges of a tilted disc (rotX: tilt, rotY: angle of the first slice),
/// exploded slices pushed out along their middle.
fn draw_pie(
    s: Option<&Ser>,
    view: &View3D,
    [l, t, r, b]: [f64; 4],
    (font, look, locale): (f64, &Look, &Locale),
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let Some(s) = s else {
        return;
    };
    let vals: Vec<f64> = s.vals.iter().map(|v| v.unwrap_or(0.0).max(0.0)).collect();
    let total: f64 = vals.iter().sum();
    if total <= 0.0 {
        return;
    }
    // §21.2.2.79 hPercent: 100 unless said (a quarter of the radius measured).
    let thick = 0.247 * f64::from(view.h_percent.unwrap_or(100)) / 100.0;
    let mut tops: Vec<Solid> = Vec::new();
    let mut sides: Vec<Solid> = Vec::new();
    let mut walls: Vec<(Vec<f64>, (f64, f64), Rgba)> = Vec::new();
    // Each face by itself, sorted by its middle.
    let single = |f: Face| {
        let k = 1.0 / f.pts.len().max(1) as f64;
        Solid {
            place: [0, 1, 2].map(|a| f.pts.iter().map(|p| p[a]).sum::<f64>() * k),
            faces: vec![Face {
                lit: if f.lit == Lit::Axes { Lit::Lamp } else { f.lit },
                ..f
            }],
        }
    };
    let mut a0 = f64::from(view.rot_y).to_radians();
    // Clockwise from 12 o'clock seen from above: the far side (+z) is 12 o'clock.
    let at = |a: f64, rad: f64, y: f64, (ox, oz): (f64, f64)| {
        [ox + a.sin() * rad, y, oz + a.cos() * rad]
    };
    for (i, v) in vals.iter().enumerate() {
        if *v <= 0.0 {
            continue;
        }
        let sweep = v / total * std::f64::consts::TAU;
        let a1 = a0 + sweep;
        let mid = f64::midpoint(a0, a1);
        let ex = f64::from(s.explosion) / 100.0;
        let off = (mid.sin() * ex, mid.cos() * ex);
        let c = s.pts.get(i).copied().unwrap_or(s.color);
        let steps = ((sweep / std::f64::consts::TAU * 72.0).ceil() as usize).max(2);
        let arc: Vec<f64> = (0..=steps)
            .map(|k| a0 + sweep * k as f64 / steps as f64)
            .collect();
        let centre_top = [off.0, thick, off.1];
        let mut top = vec![centre_top];
        top.extend(arc.iter().map(|a| at(*a, 1.0, thick, off)));
        let mut bottom = vec![[off.0, 0.0, off.1]];
        bottom.extend(arc.iter().map(|a| at(*a, 1.0, 0.0, off)));
        tops.push(single(Face::solid(top, c, [0.0, 1.0, 0.0])));
        let mut faces = vec![Face::solid(bottom, c, [0.0, -1.0, 0.0])];
        walls.push((arc.clone(), off, c));
        for (a, turn) in [
            (a0, -std::f64::consts::FRAC_PI_2),
            (a1, std::f64::consts::FRAC_PI_2),
        ] {
            let n = a + turn;
            faces.push(Face {
                lit: Lit::Behind,
                ..Face::solid(
                    vec![
                        [off.0, 0.0, off.1],
                        at(a, 1.0, 0.0, off),
                        at(a, 1.0, thick, off),
                        [off.0, thick, off.1],
                    ],
                    c,
                    [n.sin(), 0.0, n.cos()],
                )
            });
        }
        sides.extend(faces.into_iter().map(single));
        a0 = a1;
    }
    // The turn is the angle of the first slice.
    let cam_view = View3D {
        rot_y: 0,
        r_ang_ax: false,
        rot_x: view.rot_x.clamp(10, 90),
        ..view.clone()
    };
    let pts: Vec<P3> = sides
        .iter()
        .chain(&tops)
        .flat_map(|s| s.faces.iter().flat_map(|f| f.pts.iter().copied()))
        .collect();
    let room = super::pie_room(s, false, look, (r - l).min(b - t));
    let area = [
        l + 6.4 + room,
        t + 2.0 + room,
        r - 6.4 - room,
        b - 4.0 - room,
    ];
    let cam = Cam::new(&cam_view, [0.0, thick / 2.0, 0.0], &pts, area);
    let eye = cam.eye();
    for (arc, off, c) in walls {
        // The parts of the wall that are seen, each in one piece whose colour runs.
        let seen = |a: &f64| {
            let p = at(*a, 1.0, thick, off);
            dot([a.sin(), 0.0, a.cos()], [0, 1, 2].map(|k| p[k] - eye[k])) < 0.0
        };
        for part in arc.chunk_by(|a, z| seen(a) == seen(z)) {
            if part.len() < 2 || !seen(&part[0]) {
                continue;
            }
            let edge = |y: f64| part.iter().map(move |a| at(*a, 1.0, y, off));
            let mut lower: Vec<P3> = edge(0.0).collect();
            lower.reverse();
            sides.push(single(Face {
                lit: Lit::Lamp,
                bend: edge(thick)
                    .zip(part)
                    .map(|(p, a)| (p, [a.sin(), 0.0, a.cos()]))
                    .collect(),
                ..Face::open(edge(thick).chain(lower).collect(), c)
            }));
        }
    }
    draw_solids(&cam, sides, [2, 0, 1], None, out);
    draw_solids(&cam, tops, [2, 0, 1], look.outline, out);
    // §21.2.2.49 data labels: on the top of the slices, outside beside its edge at the back and beside
    // the foot at the front (measured at 9 pt).
    let wide = {
        let ((x0, _), (x1, _)) = (cam.at([-1.0, thick, 0.0]), cam.at([1.0, thick, 0.0]));
        ((x1 - x0) / 2.0).max(1.0)
    };
    let mut a = f64::from(view.rot_y).to_radians();
    let ex = f64::from(s.explosion) / 100.0;
    for (i, v) in vals.iter().enumerate() {
        let sweep = v / total * std::f64::consts::TAU;
        let mid = a + sweep / 2.0;
        a += sweep;
        let cat = s.cats.get(i).map_or("", String::as_str);
        let labels = elements::labels_at(look.labels.as_ref(), s, i).filter(|_| sweep > 0.0);
        let Some((d, text)) = labels.and_then(|d| {
            elements::label_text(d, &s.name, cat, *v, Some(v / total), locale).map(|t| (d, t))
        }) else {
            continue;
        };
        let (half_w, half_h) = (
            0.5 * text_width(label, &text, font),
            0.5 * auto_layout::line(font),
        );
        let (sin, cos) = mid.sin_cos();
        // The room between label and edge is on the page, where the disc is flattened.
        let flat = sin.hypot(0.46 * cos).max(0.1);
        let inset = (6.0 + half_w * sin.abs() + half_h * cos.abs()) / flat;
        let end = (wide - inset) / wide;
        let fits = sweep >= std::f64::consts::PI || end * wide * (sweep / 2.0).sin() >= half_w;
        let pos = d.pos.as_deref();
        let off = (mid.sin() * ex, mid.cos() * ex);
        let (x, y) = if pos == Some("outEnd") || (matches!(pos, None | Some("bestFit")) && !fits) {
            let level = if cos < 0.0 { 0.0 } else { thick };
            let (x, y) = cam.at(at(mid, 1.0, level, off));
            let side = |v: f64, k: f64, half: f64| (k * v).clamp(-1.0, 1.0) * half;
            // The disc is seen from the side: half as far up and down.
            (
                x + 10.0 * sin + side(sin, 2.9, half_w + 3.9),
                y - 0.46 * (4.0 * cos + side(cos, 1.5, half_h + 0.4)).max(0.0),
            )
        } else {
            let part = if pos == Some("ctr") { 0.5 } else { end };
            cam.at(at(mid, part.max(0.0), thick, off))
        };
        super::look::put_label(&text, x, y, font, elements::ink(d), label, out);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn ser(vals: &[f64]) -> Ser {
        Ser {
            marks: Vec::new(),
            own: std::collections::HashMap::new(),
            name: "S".into(),
            cats: (1..=vals.len()).map(|i| format!("C{i}")).collect(),
            vals: vals.iter().map(|v| Some(*v)).collect(),
            color: Rgba(0x44, 0x72, 0xC4, 255),
            pts: vec![Rgba(0x44, 0x72, 0xC4, 255); vals.len()],
            raw: vec![],
            tops: vec![],
            sizes: vec![],
            explosion: 0,
            levels: vec![],
            subtotals: vec![],
            trendlines: vec![],
            err_bars: vec![],
            xs: vec![],
            hidden: vec![],
            opts: crate::chart::elements::SerOpts::default(),
        }
    }

    fn view(rot_y: u32, rot_x: i32, perspective: u32) -> View3D {
        View3D {
            rot_x,
            rot_y,
            r_ang_ax: false,
            perspective,
            ..View3D::default()
        }
    }

    fn corners(w: f64, h: f64, d: f64) -> Vec<P3> {
        (0..8)
            .map(|k| {
                let on = |bit: usize, v: f64| if k & bit == 0 { 0.0 } else { v };
                [on(1, w), on(2, h), on(4, d)]
            })
            .collect()
    }

    // source: projection geometry — rotY turns the depth to the right, rotX raises it; right-angle axes
    // shift the depth by (sin rotY, sin rotX) per unit.
    #[test]
    fn camera_turns_and_tilts() {
        let area = [0.0, 0.0, 100.0, 100.0];
        let cube = [[-1.0; 3], [1.0; 3]];
        let near = |a: P3, b: P3| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-12);
        let c = Cam::new(&view(90, 0, 0), [0.0; 3], &cube, area);
        assert!(near(c.view([0.0, 0.0, 1.0]), [1.0, 0.0, 0.0]), "{c:?}");
        let c = Cam::new(&view(0, 90, 0), [0.0; 3], &cube, area);
        assert!(near(c.view([0.0, 0.0, 1.0]), [0.0, 1.0, 0.0]), "{c:?}");
        let v = View3D {
            r_ang_ax: true,
            ..view(30, 30, 30)
        };
        let c = Cam::new(&v, [0.0; 3], &cube, area);
        assert!(near(c.view([1.0, 2.0, 2.0]), [2.0, 3.0, 2.0]), "{c:?}");
        // Perspective: nearer points are drawn further from the centre.
        let c = Cam::new(&view(0, 0, 60), [0.0; 3], &cube, area);
        assert!(c.at([1.0, 0.0, -1.0]).0 > c.at([1.0, 0.0, 1.0]).0);
        // The eye turned back lies on the axis of the view.
        let c = Cam::new(&view(20, 15, 30), [0.0; 3], &cube, area);
        let e = c.view(c.eye());
        let Lens::Eye { d, .. } = c.lens else {
            panic!("{c:?}")
        };
        assert!((e[2] + d).abs() < 1e-9, "{e:?} {d}");
    }

    /// Four categories by three series of a 3-D line chart: the eye's distance in widths of the scene
    /// fitted to the corners on exports of the reference (rotation, elevation, perspective).
    #[test]
    fn the_eye_is_as_far_as_the_reference_puts_it() {
        // Plot areas of 440 × 205 less the free space around the scene.
        let (w, h) = (430.0, 197.1);
        for (rot, el, p, want) in [
            (20, 0, 30, 2.20),
            (20, 15, 30, 2.40),
            (45, 15, 30, 2.58),
            (120, 15, 30, 2.60),
            (20, 30, 30, 3.28),
            (45, 30, 30, 3.64),
            (20, 60, 30, 4.31),
            (120, 60, 30, 4.95),
            (20, -30, 30, 3.29),
            (20, 15, 5, 14.52),
        ] {
            let c = Cam::new(
                &view(rot, el, p),
                [0.5, 0.1745, 0.375],
                &corners(1.0, 0.349, 0.75),
                [0.0, 0.0, w, h],
            );
            let Lens::Eye { d, .. } = c.lens else {
                panic!("{c:?}")
            };
            assert!(
                (d / want - 1.0).abs() < 0.06,
                "{rot} {el} {p}: {d} not {want}"
            );
        }
    }

    /// Sides, tops and fronts of columns: 42, 72, 126 / 52, 86, 149 of 68, 114, 197.
    #[test]
    fn faces_are_shaded_as_measured() {
        let blue = Rgba(68, 114, 197, 255);
        let cam = Cam::new(
            &view(20, 15, 30),
            [0.0; 3],
            &corners(1.0, 1.0, 1.0),
            [0.0, 0.0, 9.0, 9.0],
        );
        let near = |a: Rgba, b: Rgba| {
            [(a.0, b.0), (a.1, b.1), (a.2, b.2)]
                .iter()
                .all(|(a, b)| a.abs_diff(*b) <= 3)
        };
        let axes = |n: P3| shade(blue, n, Lit::Axes, &cam);
        assert_eq!(axes([0.0, 0.0, -1.0]), blue);
        assert!(near(axes([1.0, 0.0, 0.0]), Rgba(42, 72, 126, 255)));
        assert!(near(axes([0.0, 1.0, 0.0]), Rgba(52, 86, 149, 255)));
        // Tapes that fall, fall steeply and rise, as measured from the side.
        let k = |n: P3, lit: Lit, cam: &Cam| {
            f64::from(shade(Rgba(200, 200, 200, 255), norm(n), lit, cam).0) / 200.0
        };
        for (n, want) in [
            ([0.33, 0.94, 0.0], 0.819),
            ([0.45, 0.89, 0.0], 0.828),
            ([-0.19, 0.98, 0.0], 0.707),
        ] {
            assert!((k(n, Lit::Tape, &cam) - want).abs() < 0.02, "{n:?}");
        }
        // Parts of a surface seen from the side.
        let side = Cam::new(
            &view(20, 15, 30),
            [0.0; 3],
            &corners(1.0, 1.0, 1.0),
            [0.0, 0.0, 9.0, 9.0],
        );
        for (n, want) in [
            ([0.25, 0.94, -0.23], 1.056),
            ([-0.14, 0.96, -0.24], 0.859),
            ([-0.28, 0.95, -0.15], 0.776),
            ([0.35, 0.91, 0.2], 1.03),
        ] {
            assert!((k(n, Lit::Sheet, &side) - want).abs() < 0.02, "{n:?}");
        }
        // The same from straight above, and a part seen from below.
        let top = Cam::new(
            &view(0, 90, 30),
            [0.0; 3],
            &corners(1.0, 1.0, 1.0),
            [0.0, 0.0, 9.0, 9.0],
        );
        for (n, want) in [
            ([0.25, 0.94, -0.23], 0.808),
            ([-0.14, 0.95, -0.28], 0.626),
            ([-0.28, 0.93, 0.23], 0.776),
            ([-0.14, 0.94, 0.3], 0.881),
        ] {
            assert!((k(n, Lit::Sheet, &top) - want).abs() < 0.03, "{n:?}");
        }
        assert!((k([0.14, -0.97, -0.22], Lit::Sheet, &side) - 0.398).abs() < 0.02);
        // The rim of a pie seen from 30° above, by the angle from its front: grey 165 is 91 at 0°,
        // 126 at −40°, and .394 of the colour from 30° on.
        let cam = Cam::new(
            &view(0, 30, 30),
            [0.0; 3],
            &corners(1.0, 1.0, 1.0),
            [0.0, 0.0, 9.0, 9.0],
        );
        let grey = |a: f64| {
            let a = a.to_radians();
            shade(
                Rgba(165, 165, 165, 255),
                [a.sin(), 0.0, -a.cos()],
                Lit::Lamp,
                &cam,
            )
            .0
        };
        for (a, want) in [
            (0.0, 91),
            (-40.0, 126),
            (-20.0, 110),
            (30.0, 65),
            (60.0, 65),
        ] {
            assert!(grey(a).abs_diff(want) <= 5, "{a}: {} not {want}", grey(a));
        }
    }

    fn paths(out: &[Command]) -> usize {
        out.iter()
            .filter(|c| matches!(c, Command::Path { fill: Some(_), .. }))
            .count()
    }

    #[test]
    fn a_box_shows_three_faces() {
        let solid = || {
            let mut faces = Vec::new();
            prism(
                (0.5, 0.5),
                (0.2, 0.2),
                (0.0, 1.0),
                4,
                1.0,
                Rgba(200, 0, 0, 255),
                &|p| p,
                &mut faces,
            );
            assert_eq!(faces.len(), 6);
            vec![Solid {
                place: [0.5; 3],
                faces,
            }]
        };
        let box_ = corners(1.0, 1.0, 1.0);
        let area = [0.0, 0.0, 100.0, 100.0];
        // Seen from the front, above and the left: front, top and left side (rotY turns the right
        // side away).
        let mut out = Vec::new();
        let cam = Cam::new(&view(20, 15, 0), [0.5; 3], &box_, area);
        draw_solids(&cam, solid(), [2, 0, 1], None, &mut out);
        assert_eq!(paths(&out), 3);
        // Right-angle axes seen from the front only: one face.
        let mut out = Vec::new();
        let cam = Cam::new(&View3D::default(), [0.5; 3], &box_, area);
        draw_solids(&cam, solid(), [2, 0, 1], None, &mut out);
        assert_eq!(paths(&out), 1);
    }

    fn look() -> Look {
        Look::new(&bo_model::chart_style::ChartFormat::default(), &|c, i| {
            super::super::default_color(c, i)
        })
    }

    #[test]
    fn charts_draw_solids_and_labels() {
        let ss = vec![ser(&[3.0, 5.0, 2.0]), ser(&[1.0, 4.0, 6.0])];
        let mut labels = Vec::new();
        let mut lab = |t: &str, _: [f64; 4], _: Align, _: f64, _: Rgba, _: &mut Vec<Command>| {
            labels.push(t.to_owned());
        };
        let color =
            |c: Option<&bo_model::sheet::ChartColor>, i: usize| super::super::default_color(c, i);
        let view = View3D::new_chart(false);
        for (kind, grouping, style) in [
            (ChartKind::Bar, "clustered", None),
            (ChartKind::Bar, "standard", Some("cylinder")),
            (ChartKind::Bar, "stacked", Some("pyramid")),
            (ChartKind::Line, "standard", None),
            (ChartKind::Area, "stacked", None),
            (ChartKind::Surface, "standard", None),
        ] {
            let plot = ChartPlot {
                kind: kind.clone(),
                grouping: Some(grouping.into()),
                style: style.map(str::to_owned),
                three_d: true,
                ..ChartPlot::default()
            };
            let mut out = Vec::new();
            draw(
                &plot,
                &ss,
                &view,
                (&ChartAxes::default(), None),
                [0.0, 0.0, 300.0, 200.0],
                (9.0, &look()),
                &Locale::EN_US,
                &color,
                &mut lab,
                &mut out,
            );
            // A surface of 3 categories × 2 series has 2 cells, each cut into bands.
            let min = 4;
            assert!(paths(&out) >= min, "{kind:?} {grouping}: {}", paths(&out));
        }
        let mut out = Vec::new();
        let pie = ChartPlot {
            kind: ChartKind::Pie,
            three_d: true,
            ..ChartPlot::default()
        };
        let mut s = ser(&[1.0, 1.0, 2.0]);
        s.explosion = 10;
        draw(
            &pie,
            &[s],
            &View3D::new_chart(true),
            (&ChartAxes::default(), None),
            [0.0, 0.0, 200.0, 200.0],
            (9.0, &look()),
            &Locale::EN_US,
            &color,
            &mut lab,
            &mut out,
        );
        // Three tops and some of the sides.
        assert!(paths(&out) >= 6, "{}", paths(&out));
        drop(lab);
        // Value axis 0..8 (stacked 3 + 1 … 2 + 6 = 8) and the categories.
        assert!(
            labels.contains(&"8".to_owned()) && labels.contains(&"C2".to_owned()),
            "{labels:?}"
        );
    }

    // source: PDF export of writer-charts-3dbar-3.xlsx from the reference spreadsheet: categories
    // from the bottom up, the values under them.
    #[test]
    fn bars_list_their_categories_from_the_bottom() {
        let mut at: Vec<(String, f64)> = Vec::new();
        let plot = ChartPlot {
            kind: ChartKind::Bar,
            bar_dir: Some("bar".into()),
            grouping: Some("stacked".into()),
            three_d: true,
            ..ChartPlot::default()
        };
        draw(
            &plot,
            &[ser(&[3.0, 5.0, 2.0])],
            &View3D::new_chart(false),
            (&ChartAxes::default(), None),
            [0.0, 0.0, 300.0, 200.0],
            (9.0, &look()),
            &Locale::EN_US,
            &|c, i| super::super::default_color(c, i),
            &mut |t: &str, r: [f64; 4], _: Align, _: f64, _: Rgba, _: &mut Vec<Command>| {
                at.push((t.to_owned(), f64::midpoint(r[1], r[3])));
            },
            &mut Vec::new(),
        );
        let y = |t: &str| at.iter().rfind(|(l, _)| l == t).unwrap().1;
        assert!(y("C1") > y("C2") && y("C2") > y("C3"), "{at:?}");
        assert!(y("0") > y("C1"), "{at:?}");
    }
}
