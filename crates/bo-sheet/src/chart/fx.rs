//! Dashes, effects and bevels of the parts of a chart ([`ChartPartLook`]) put on what the
//! renderers have drawn: the outlines of a part are taken from its drawing, the shadow and the glow
//! go behind it, soft edges and the bevel change it (ECMA-376 Part 1, §20.1.8.26 effectLst,
//! §20.1.5.2 bevelT). They are drawn as those of shapes on slides are.

use super::ColorFn;
use bo_drawingml::color::apply_mods;
use bo_drawingml::effects::{align_point, soft_edge_blur_steps, soft_edge_radius};
use bo_model::chart_fx::ChartPartLook;
use bo_model::sheet::ChartColor;
use bo_model::slide::{Color, ColorKind, Effect, XmlElement};
use bo_render::{Command, Paint, PathSeg, Rgba, Stroke};

const EMU_PT: f64 = 12_700.0;
/// Pieces a curve is cut into.
const PIECES: usize = 12;

/// §20.1.10.48 ST_PresetLineDashVal, lengths in multiples of the line width.
const DASHES: [(&str, &[f32]); 10] = [
    ("dot", &[1.0, 3.0]),
    ("dash", &[4.0, 3.0]),
    ("lgDash", &[8.0, 3.0]),
    ("dashDot", &[4.0, 3.0, 1.0, 3.0]),
    ("lgDashDot", &[8.0, 3.0, 1.0, 3.0]),
    ("lgDashDotDot", &[8.0, 3.0, 1.0, 3.0, 1.0, 3.0]),
    ("sysDash", &[3.0, 1.0]),
    ("sysDot", &[1.0, 1.0]),
    ("sysDashDot", &[3.0, 1.0, 1.0, 1.0]),
    ("sysDashDotDot", &[3.0, 1.0, 1.0, 1.0, 1.0, 1.0]),
];

/// A polygon, turning the same way as every other one here.
type Polygon = Vec<(f64, f64)>;

/// §20.1.8.49 outerShdw or §20.1.8.40 innerShdw.
#[derive(Debug, Clone, PartialEq)]
struct Shadow {
    color: Rgba,
    blur: f64,
    /// How far it falls, right and down.
    by: (f64, f64),
    /// Its size against the part, and its lean (tangent).
    scale: (f64, f64, f64),
    /// §20.1.10.53 ST_RectAlignment: the point that stays put.
    align: String,
    inner: bool,
}

/// What a part wears.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Fx {
    dash: Vec<f32>,
    shadow: Option<Shadow>,
    /// Colour and radius of the glow (§20.1.8.32).
    glow: Option<(Rgba, f64)>,
    /// Radius of the soft edges (§20.1.8.53).
    soft: f64,
    /// Width of the bevel.
    bevel: f64,
}

fn number(x: &XmlElement, name: &str, usual: f64) -> f64 {
    x.attr(name).and_then(|v| v.parse().ok()).unwrap_or(usual)
}

/// `c` in the colours of the chart.
fn ink(c: Option<&Color>, color: &ColorFn<'_>) -> Rgba {
    let Some(c) = c else {
        return Rgba(0, 0, 0, 255);
    };
    let base = match &c.kind {
        ColorKind::Srgb(v) => Some(ChartColor::Rgb(*v)),
        ColorKind::Scheme(n) => Some(ChartColor::Scheme(n.clone())),
        ColorKind::System { last, .. } => last.map(ChartColor::Rgb),
        ColorKind::Preset(n) => bo_drawingml::color::preset_color(n).map(ChartColor::Rgb),
        ColorKind::ScRgb(..) | ColorKind::Hsl(..) => None,
    };
    let base = base.map_or(Rgba(0, 0, 0, 255), |b| color(Some(&b), 0));
    let part = |v: u8| f64::from(v) / 255.0;
    let out = apply_mods(
        bo_drawingml::Rgba {
            r: part(base.0),
            g: part(base.1),
            b: part(base.2),
            a: 1.0,
        },
        &c.mods,
    );
    let [r, g, b, a] = out.to_u8();
    Rgba(r, g, b, a)
}

/// Where a shadow falls that is `dist` EMU away in direction `dir` (60 000ths of a degree).
fn fall(dist: f64, dir: f64) -> (f64, f64) {
    let (sin, cos) = (dir / 60_000.0).to_radians().sin_cos();
    (dist / EMU_PT * cos, dist / EMU_PT * sin)
}

impl Fx {
    /// `look`, with the shadow of the chart's style (`usual`) where it names no effects.
    pub(crate) fn of(look: &ChartPartLook, usual: &[Effect], color: &ColorFn<'_>) -> Fx {
        let mut out = Fx {
            dash: (DASHES.iter())
                .find(|(n, _)| Some(*n) == look.dash.as_deref())
                .map_or_else(Vec::new, |(_, d)| d.to_vec()),
            ..Fx::default()
        };
        for e in look.effects.as_deref().unwrap_or(usual) {
            match e {
                Effect::OuterShadow(s) => {
                    let of = |k: &str, usual: f64| {
                        let own = s.attrs.iter().find(|(n, _)| n == k);
                        own.and_then(|(_, v)| v.parse::<f64>().ok())
                            .unwrap_or(usual)
                    };
                    let align = s.attrs.iter().find(|(n, _)| n == "algn");
                    out.shadow = Some(Shadow {
                        color: ink(s.color.as_ref(), color),
                        blur: s.blur_rad.unwrap_or(0) as f64 / EMU_PT,
                        by: fall(s.dist.unwrap_or(0) as f64, f64::from(s.dir.unwrap_or(0))),
                        scale: (
                            of("sx", 100_000.0) / 100_000.0,
                            of("sy", 100_000.0) / 100_000.0,
                            (of("kx", 0.0) / 60_000.0).to_radians().tan(),
                        ),
                        align: align.map_or_else(|| "b".into(), |(_, v)| v.clone()),
                        inner: false,
                    });
                }
                Effect::Glow(g) => {
                    let rad = g.rad.unwrap_or(0) as f64 / EMU_PT;
                    out.glow = (rad > 0.0).then(|| (ink(g.color.as_ref(), color), rad));
                }
                Effect::Other(x) if x.local() == "innerShdw" => {
                    let own = x.elements().next();
                    let own = own.and_then(bo_drawingml::color::parse_color);
                    out.shadow = Some(Shadow {
                        color: ink(own.as_ref(), color),
                        blur: number(x, "blurRad", 0.0) / EMU_PT,
                        by: fall(number(x, "dist", 0.0), number(x, "dir", 0.0)),
                        scale: (1.0, 1.0, 0.0),
                        align: "ctr".into(),
                        inner: true,
                    });
                }
                Effect::Other(x) if x.local() == "softEdge" => out.soft = soft_edge_radius(x),
                Effect::Other(_) => {}
            }
        }
        if let Some(b) = look.bevel().filter(|b| b.attr("prst") != Some("none")) {
            // §20.1.5.2 bevelT: 6 pt wide unless it says otherwise.
            out.bevel = number(b, "w", 76_200.0) / EMU_PT;
        }
        out
    }

    /// The dash of its line, in points for a line `width` wide; `round`: the ends stand inside it.
    pub(crate) fn dashes(&self, width: f32, round: bool) -> Vec<f32> {
        let ends = if round { 1.0 } else { 0.0 };
        let of = |(i, v): (usize, &f32)| {
            let v = if i % 2 == 0 {
                (v - ends).max(0.01)
            } else {
                v + ends
            };
            v * width
        };
        self.dash.iter().enumerate().map(of).collect()
    }

    /// The strokes drawn from `from` on are dashed.
    pub(crate) fn dash(&self, from: usize, out: &mut [Command]) {
        if self.dash.is_empty() {
            return;
        }
        for c in out.iter_mut().skip(from) {
            match c {
                Command::Path {
                    stroke: Some(s), ..
                } => s.dash = self.dashes(s.width, s.cap == "round"),
                Command::Line {
                    x1,
                    y1,
                    x2,
                    y2,
                    width,
                    color,
                    ..
                } => {
                    *c = Command::Path {
                        segs: vec![PathSeg::M(*x1, *y1), PathSeg::L(*x2, *y2)],
                        fill: None,
                        stroke: Some(Stroke {
                            width: *width,
                            color: *color,
                            dash: self.dashes(*width, false),
                            cap: "butt".into(),
                            join: "miter".into(),
                        }),
                    };
                }
                _ => {}
            }
        }
    }

    /// It changes nothing but the dash.
    fn plain(&self) -> bool {
        self.shadow.is_none() && self.glow.is_none() && self.soft <= 0.0 && self.bevel <= 0.0
    }

    /// Puts the effects on the part drawn from `from` on.
    pub(crate) fn dress(&self, from: usize, out: &mut Vec<Command>) {
        if self.plain() || from >= out.len() {
            return;
        }
        let drawn = out.split_off(from);
        let shapes: Vec<(Vec<Polygon>, Option<f64>)> = drawn.iter().map(outlines).collect();
        let all: Vec<&Polygon> = shapes.iter().flat_map(|(p, _)| p).collect();
        let Some(bounds) = bounds(all.iter().copied()) else {
            out.extend(drawn);
            return;
        };
        self.behind(&all, bounds, out);
        for (c, (polygons, line)) in drawn.into_iter().zip(&shapes) {
            self.wear(c, polygons, *line, out);
        }
        if let Some(s) = self.shadow.as_ref().filter(|s| s.inner) {
            for p in &all {
                inside(s, p, out);
            }
        }
    }

    /// The glow and the shadow behind `all`.
    fn behind(&self, all: &[&Polygon], bounds: [f64; 4], out: &mut Vec<Command>) {
        if let Some(s) = self.shadow.as_ref().filter(|s| !s.inner) {
            let (ax, ay) = align_point(&s.align, bounds);
            let (sx, sy, lean) = s.scale;
            let to = |(x, y): (f64, f64)| {
                let (dx, dy) = (x - ax, y - ay);
                (
                    ax + dx * sx + dy * lean * sy.signum() + s.by.0,
                    ay + dy * sy + s.by.1,
                )
            };
            for p in all {
                let moved: Polygon = p.iter().copied().map(to).collect();
                out.push(blur(&[turned(moved)], s.color, s.blur, 0.0));
            }
        }
        if let Some((c, rad)) = self.glow {
            for p in all {
                // As the glow of shapes: half covered 0.47 of the radius away.
                out.push(blur(&[(*p).clone()], c, rad * 0.34, rad * 0.47));
            }
        }
    }

    /// `c` with soft edges and the bevel. `line`: it is a line of that width.
    fn wear(&self, c: Command, polygons: &[Polygon], line: Option<f64>, out: &mut Vec<Command>) {
        let fill = match &c {
            Command::FillRect { color, .. } => Some(*color),
            Command::Path {
                fill: Some(Paint::Solid { color }),
                ..
            } => Some(*color),
            Command::Path {
                fill: Some(Paint::Linear { stops, .. }),
                ..
            } => stops.last().map(|s| s.color),
            Command::Path {
                stroke: Some(s), ..
            } => Some(s.color),
            _ => None,
        };
        let bevel = |out: &mut Vec<Command>| {
            if let (true, Some(c)) = (self.bevel > 0.0, fill) {
                for p in polygons {
                    bevelled(p, self.bevel, c, out);
                }
            }
        };
        if self.soft <= 0.0 || polygons.is_empty() {
            out.push(c);
            bevel(out);
            return;
        }
        if let (Some(w), Some(color)) = (line, fill) {
            // A line fades over half its width.
            let rad = self.soft.min(w / 2.0);
            out.extend(
                polygons
                    .iter()
                    .map(|p| blur(&[p.clone()], color, rad / 2.0, 0.0)),
            );
            return;
        }
        for p in polygons {
            let Some([x0, y0, x1, y1]) = bounds(std::iter::once(p)) else {
                continue;
            };
            for (_, m, alpha) in soft_edge_blur_steps(self.soft, x1 - x0, y1 - y0) {
                let clip: Polygon = (p.iter())
                    .map(|(x, y)| (x0 + (x - x0) * m[0] + m[4], y0 + (y - y0) * m[3] + m[5]))
                    .collect();
                out.push(Command::PushClipPath { segs: path(&clip) });
                out.push(Command::PushOpacity {
                    alpha: alpha as f32,
                });
                out.push(c.clone());
                bevel(out);
                out.push(Command::PopOpacity);
                out.push(Command::PopClip);
            }
        }
    }

    /// The shadow and the glow of the chart area `segs`: around it only, also when it has no fill.
    pub(crate) fn around(&self, segs: &[PathSeg], out: &mut Vec<Command>) {
        let glow = self.glow.map_or(0.0, |g| g.1 * 2.0);
        let shade = self.shadow.as_ref().filter(|s| !s.inner);
        if glow <= 0.0 && shade.is_none() {
            return;
        }
        let shapes = flat(segs);
        let all: Vec<&Polygon> = shapes.iter().collect();
        let Some(b) = bounds(shapes.iter()) else {
            return;
        };
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        let room = shade.map_or(0.0, |s| {
            let lean = s.scale.2.abs() * h + (s.scale.0.max(1.0) - 1.0) * w;
            let tall = (s.scale.1.abs().max(1.0) - 1.0) * h + if s.scale.1 < 0.0 { h } else { 0.0 };
            2.0 * s.blur + s.by.0.abs().max(s.by.1.abs()) + lean.max(tall)
        });
        out.push(Command::PushClipPath {
            segs: framed(&shapes, b, room.max(glow) + 1.0),
        });
        self.behind(&all, b, out);
        out.push(Command::PopClip);
    }

    /// Only what changes the chart area itself: soft edges, bevel and inner shadow.
    pub(crate) fn within(&self) -> Fx {
        Fx {
            glow: None,
            shadow: self.shadow.clone().filter(|s| s.inner),
            ..self.clone()
        }
    }
}

/// A light band inside the upper left edges of `p` and dark ones inside the lower right ones, as
/// the bevel of letters is drawn.
fn bevelled(p: &Polygon, width: f64, c: Rgba, out: &mut Vec<Command>) {
    let Some([x0, y0, x1, y1]) = bounds(std::iter::once(p)) else {
        return;
    };
    let b = width.min((x1 - x0).min(y1 - y0) / 3.0);
    if b < 0.2 {
        return;
    }
    let shade = |k: f64| {
        let of = |v: u8| (f64::from(v) * k).round().min(255.0) as u8;
        Rgba(of(c.0), of(c.1), of(c.2), c.3)
    };
    let light = |v: u8| v + ((255 - v) / 3);
    let light = Rgba(light(c.0), light(c.1), light(c.2), c.3);
    let band = |by: f64, w: f64, color: Rgba| {
        let moved: Polygon = p.iter().map(|(x, y)| (x + by, y + by)).collect();
        Command::Path {
            segs: path(&moved),
            fill: None,
            stroke: Some(Stroke {
                width: w as f32,
                color,
                dash: vec![],
                cap: "butt".into(),
                join: "miter".into(),
            }),
        }
    };
    out.extend([
        Command::PushClipPath { segs: path(p) },
        band(b / 3.0, b * 2.0 / 3.0, light),
        band(-b / 2.0, b, shade(0.75)),
        band(-b / 4.0, b / 2.0, shade(0.6)),
        Command::PopClip,
    ]);
}

/// The shadow `s` inside `p`.
fn inside(s: &Shadow, p: &Polygon, out: &mut Vec<Command>) {
    let Some(b) = bounds(std::iter::once(p)) else {
        return;
    };
    let moved: Polygon = p.iter().map(|(x, y)| (x + s.by.0, y + s.by.1)).collect();
    let room = 2.0 * s.blur + s.by.0.abs().max(s.by.1.abs()) + 1.0;
    out.push(Command::PushClipPath { segs: path(p) });
    out.push(Command::BlurPath {
        segs: framed(&[moved], b, room),
        color: s.color,
        radius: s.blur as f32,
        spread: 0.0,
    });
    out.push(Command::PopClip);
}

/// The surroundings of `shapes`, `room` wider than their box `b`: they are holes.
fn framed(shapes: &[Polygon], b: [f64; 4], room: f64) -> Vec<PathSeg> {
    let frame = turned(vec![
        (b[0] - room, b[1] - room),
        (b[2] + room, b[1] - room),
        (b[2] + room, b[3] + room),
        (b[0] - room, b[3] + room),
    ]);
    let mut segs = path(&frame);
    for p in shapes {
        let back: Polygon = p.iter().rev().copied().collect();
        segs.extend(path(&back));
    }
    segs
}

fn blur(shapes: &[Polygon], color: Rgba, radius: f64, spread: f64) -> Command {
    Command::BlurPath {
        segs: shapes.iter().flat_map(|p| path(p)).collect(),
        color,
        radius: radius as f32,
        spread: spread as f32,
    }
}

fn path(p: &Polygon) -> Vec<PathSeg> {
    let mut out: Vec<PathSeg> = (p.iter().enumerate())
        .map(|(i, (x, y))| {
            let (x, y) = (*x as f32, *y as f32);
            if i == 0 {
                PathSeg::M(x, y)
            } else {
                PathSeg::L(x, y)
            }
        })
        .collect();
    out.push(PathSeg::Z);
    out
}

fn bounds<'a>(shapes: impl Iterator<Item = &'a Polygon>) -> Option<[f64; 4]> {
    shapes.flatten().fold(None, |b: Option<[f64; 4]>, (x, y)| {
        let b = b.unwrap_or([*x, *y, *x, *y]);
        Some([b[0].min(*x), b[1].min(*y), b[2].max(*x), b[3].max(*y)])
    })
}

/// `p` turning clockwise on the page.
fn turned(mut p: Polygon) -> Polygon {
    let next = p.iter().skip(1).chain(p.first());
    let area: f64 = (p.iter().zip(next))
        .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
        .sum();
    if area < 0.0 {
        p.reverse();
    }
    p
}

/// The pieces of `segs` as points, curves cut up.
fn runs(segs: &[PathSeg]) -> Vec<Polygon> {
    let mut out: Vec<Polygon> = Vec::new();
    let at = |x: f32, y: f32| (f64::from(x), f64::from(y));
    for s in segs {
        if let PathSeg::M(x, y) = *s {
            out.push(vec![at(x, y)]);
            continue;
        }
        let Some(run) = out.last_mut() else { continue };
        let Some(&from) = run.last() else { continue };
        match *s {
            PathSeg::L(x, y) => run.push(at(x, y)),
            PathSeg::Q(a, b, x, y) => {
                let (c, to) = (at(a, b), at(x, y));
                run.extend((1..=PIECES).map(|i| {
                    let t = i as f64 / PIECES as f64;
                    let k = [(1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t];
                    let of = |f: f64, c: f64, to: f64| k[0] * f + k[1] * c + k[2] * to;
                    (of(from.0, c.0, to.0), of(from.1, c.1, to.1))
                }));
            }
            PathSeg::C(a, b, c, d, x, y) => {
                let (p, q, to) = (at(a, b), at(c, d), at(x, y));
                run.extend((1..=PIECES).map(|i| {
                    let t = i as f64 / PIECES as f64;
                    let u = 1.0 - t;
                    let k = [u * u * u, 3.0 * t * u * u, 3.0 * t * t * u, t * t * t];
                    let of = |f: f64, p: f64, q: f64, to: f64| {
                        k[0] * f + k[1] * p + k[2] * q + k[3] * to
                    };
                    (of(from.0, p.0, q.0, to.0), of(from.1, p.1, q.1, to.1))
                }));
            }
            PathSeg::Z => {
                if let Some(&first) = run.first() {
                    run.push(first);
                }
            }
            PathSeg::M(..) => {}
        }
    }
    out
}

/// The filled shapes of `segs`.
fn flat(segs: &[PathSeg]) -> Vec<Polygon> {
    let shapes = runs(segs).into_iter().filter(|p| p.len() > 2);
    shapes.map(turned).collect()
}

/// The strip a line `w` wide covers between its points.
fn strip(run: &[(f64, f64)], w: f64) -> Polygon {
    let half = w / 2.0;
    let n = run.len();
    let side = |i: usize| {
        // Across the middle of the directions before and after the point.
        let dir = |a: (f64, f64), b: (f64, f64)| {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = dx.hypot(dy).max(1e-9);
            (dx / len, dy / len)
        };
        let before = (i > 0).then(|| dir(run[i - 1], run[i]));
        let after = (i + 1 < n).then(|| dir(run[i], run[i + 1]));
        let (a, b) = (
            before.or(after).unwrap_or((1.0, 0.0)),
            after.or(before).unwrap_or((1.0, 0.0)),
        );
        let (nx, ny) = (-(a.1 + b.1), a.0 + b.0);
        let len = nx.hypot(ny).max(1e-9);
        let (nx, ny) = (nx / len, ny / len);
        // As far out as the edges meet, at most twice the half width.
        let k = half / (ny * a.0 - nx * a.1).abs().max(0.5);
        (nx * k, ny * k)
    };
    let sides: Vec<(f64, f64)> = (0..n).map(side).collect();
    let left = run.iter().zip(&sides).map(|(p, s)| (p.0 + s.0, p.1 + s.1));
    let right = run.iter().zip(&sides).map(|(p, s)| (p.0 - s.0, p.1 - s.1));
    left.chain(right.rev()).collect()
}

/// What `c` covers, and the width of a line.
fn outlines(c: &Command) -> (Vec<Polygon>, Option<f64>) {
    match c {
        Command::FillRect { x, y, w, h, .. } => {
            let (x, y, w, h) = (f64::from(*x), f64::from(*y), f64::from(*w), f64::from(*h));
            if w <= 0.0 || h <= 0.0 {
                return (Vec::new(), None);
            }
            let p = vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
            (vec![p], None)
        }
        Command::Path { segs, fill, stroke } => match (fill, stroke) {
            (Some(_), _) => (flat(segs), None),
            (None, Some(s)) => {
                let w = f64::from(s.width);
                let runs = runs(segs).into_iter().filter(|r| r.len() > 1);
                (runs.map(|r| strip(&r, w)).collect(), Some(w))
            }
            (None, None) => (Vec::new(), None),
        },
        Command::Line {
            x1,
            y1,
            x2,
            y2,
            width,
            ..
        } => {
            let w = f64::from(*width);
            let run = [
                (f64::from(*x1), f64::from(*y1)),
                (f64::from(*x2), f64::from(*y2)),
            ];
            (vec![strip(&run, w)], Some(w))
        }
        _ => (Vec::new(), None),
    }
}
