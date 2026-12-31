//! Text effects of warped text (ECMA-376 Part 1, §20.1.9.19 prstTxWarp): the text of a shape
//! with a Transform is drawn as outlines, so its fill, outline, shadow, glow and reflection
//! ([MS-DOCX] w14 text effects, `charfx::TextFx`) become shape paths too, and the whole turns
//! with the shape (§20.1.7.6 xfrm rot).

use crate::charfx::{FxPaint, FxRgba, TextFx};
use crate::shapestyle::map_segs;
use crate::types::{LineRotation, PathCmd, PathPaint, PathStyle, ShapePath};
use bo_model::Color;

/// Left, top, right, bottom of the points of `segs`.
fn ink(segs: &[PathCmd]) -> Option<[f32; 4]> {
    let mut b: Option<[f32; 4]> = None;
    for s in segs {
        if let PathCmd::M(x, y)
        | PathCmd::L(x, y)
        | PathCmd::Q(_, _, x, y)
        | PathCmd::C(_, _, _, _, x, y) = *s
        {
            let e = b.get_or_insert([x, y, x, y]);
            *e = [e[0].min(x), e[1].min(y), e[2].max(x), e[3].max(y)];
        }
    }
    b
}

fn stops(v: &[(f32, FxRgba)]) -> Vec<(f32, Color, f32)> {
    v.iter().map(|(o, c)| (*o, c.color, c.alpha)).collect()
}

/// `segs` filled with `paint` (`None`: nothing to fill).
fn filled(segs: &[PathCmd], paint: &FxPaint, [l, t, r, b]: [f32; 4]) -> Option<ShapePath> {
    let (cx, cy) = (l.midpoint(r), t.midpoint(b));
    let (first, style) = match paint {
        FxPaint::None => return None,
        FxPaint::Solid(c) => (
            *c,
            PathStyle {
                fill_alpha: c.alpha,
                ..PathStyle::default()
            },
        ),
        FxPaint::Linear { angle, stops: s } => {
            // The gradient line through the centre, long enough to reach the corners.
            let (sin, cos) = angle.to_radians().sin_cos();
            let half = f32::midpoint((r - l) * cos.abs(), (b - t) * sin.abs());
            let line = PathPaint::Linear {
                x1: cx - half * cos,
                y1: cy - half * sin,
                x2: cx + half * cos,
                y2: cy + half * sin,
                stops: stops(s),
            };
            (
                s.first()?.1,
                PathStyle {
                    paint: Some(line),
                    ..PathStyle::default()
                },
            )
        }
        FxPaint::Radial { stops: s } => (
            s.first()?.1,
            PathStyle {
                paint: Some(PathPaint::Radial {
                    cx,
                    cy,
                    r: (r - l).hypot(b - t) / 2.0,
                    stops: stops(s),
                    rect: None,
                }),
                ..PathStyle::default()
            },
        ),
    };
    Some(ShapePath {
        segs: segs.to_vec(),
        fill: Some(first.color),
        stroke: None,
        style: Some(Box::new(style)),
    })
}

fn stroked(segs: &[PathCmd], width: f32, c: FxRgba) -> ShapePath {
    ShapePath {
        segs: segs.to_vec(),
        fill: None,
        stroke: Some((width, c.color, None)),
        style: (c.alpha < 0.999).then(|| {
            Box::new(PathStyle {
                line_alpha: c.alpha,
                ..PathStyle::default()
            })
        }),
    }
}

/// A silhouette moved by (`dx`, `dy`), grown by `grow` and blurred by `blur` points.
fn silhouette(segs: &[PathCmd], (dx, dy): (f32, f32), c: FxRgba, blur: (f32, f32)) -> ShapePath {
    ShapePath {
        segs: map_segs(segs, &|x, y| (x + dx, y + dy)),
        fill: Some(c.color),
        stroke: None,
        style: Some(Box::new(PathStyle {
            fill_alpha: c.alpha,
            blur: (blur.0 > 0.05 || blur.1 > 0.05).then_some(blur),
            ..PathStyle::default()
        })),
    }
}

/// The paths of warped runs (outline, text colour, effects), effects under the text of every
/// run, all turned by `turn`.
pub(crate) fn warped_paths(
    runs: Vec<(Vec<PathCmd>, Color, Option<std::sync::Arc<TextFx>>)>,
    turn: Option<&LineRotation>,
) -> Vec<ShapePath> {
    let mut under = Vec::new();
    let mut over = Vec::new();
    for (segs, color, fx) in runs {
        let plain = || ShapePath {
            segs: segs.clone(),
            fill: Some(color),
            stroke: None,
            style: None,
        };
        let (Some(fx), Some(bx)) = (fx.as_deref(), ink(&segs)) else {
            over.push(plain());
            continue;
        };
        if let Some((radius, c)) = fx.glow {
            under.push(silhouette(
                &segs,
                (0.0, 0.0),
                c,
                (radius / 2.0, radius / 2.0),
            ));
        }
        if let Some(s) = fx.soft_shadow {
            under.push(silhouette(
                &segs,
                (s.dx, s.dy),
                s.paint,
                (s.blur / 2.0, 0.0),
            ));
        } else if fx.shadow {
            let grey = FxRgba { color, alpha: 0.4 };
            under.push(silhouette(&segs, (1.0, 1.0), grey, (0.0, 0.0)));
        }
        if let Some(r) = fx.reflection {
            // Mirrored below the text, fading out over a share of its height.
            let (line, span) = (bx[3] + r.dist / 2.0, (bx[3] - bx[1]) * r.end_pos);
            let c = fx
                .fill
                .as_ref()
                .and_then(FxPaint::first)
                .map_or(color, |c| c.color);
            under.push(ShapePath {
                segs: map_segs(&segs, &|x, y| (x, 2.0 * line - y)),
                fill: Some(c),
                stroke: None,
                style: Some(Box::new(PathStyle {
                    paint: Some(PathPaint::Linear {
                        x1: bx[0],
                        y1: bx[3] + r.dist,
                        x2: bx[0],
                        y2: bx[3] + r.dist + span.max(1.0),
                        stops: vec![(0.0, c, r.start_alpha), (1.0, c, r.end_alpha)],
                    }),
                    ..PathStyle::default()
                })),
            });
        }
        match &fx.fill {
            _ if fx.hollow => {}
            Some(p) => over.extend(filled(&segs, p, bx)),
            None => over.push(plain()),
        }
        if let Some((width, c)) = fx.stroke.as_ref().and_then(|(w, p)| Some((*w, p.first()?))) {
            over.push(stroked(&segs, width, c));
        } else if fx.hollow {
            over.push(stroked(&segs, 0.5, FxRgba { color, alpha: 1.0 }));
        }
    }
    under.append(&mut over);
    if let Some(r) = turn {
        for p in &mut under {
            p.segs = map_segs(&p.segs, &|x, y| r.apply(x, y));
            match p.style.as_mut().and_then(|s| s.paint.as_mut()) {
                Some(PathPaint::Linear { x1, y1, x2, y2, .. }) => {
                    (*x1, *y1) = r.apply(*x1, *y1);
                    (*x2, *y2) = r.apply(*x2, *y2);
                }
                Some(PathPaint::Radial { cx, cy, .. }) => (*cx, *cy) = r.apply(*cx, *cy),
                _ => {}
            }
        }
    }
    under
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn square() -> Vec<PathCmd> {
        vec![
            PathCmd::M(0.0, 0.0),
            PathCmd::L(10.0, 0.0),
            PathCmd::L(10.0, 4.0),
            PathCmd::L(0.0, 4.0),
            PathCmd::Z,
        ]
    }

    #[test]
    fn effects_of_warped_text_become_paths_under_and_over_it() {
        let red = FxRgba {
            color: Color { r: 255, g: 0, b: 0 },
            alpha: 0.5,
        };
        let fx = TextFx {
            scale_x: 1.0,
            glow: Some((6.0, red)),
            stroke: Some((1.5, FxPaint::Solid(red))),
            ..TextFx::default()
        };
        let runs = vec![
            (square(), Color::BLACK, None),
            (square(), Color::BLACK, Some(Arc::new(fx))),
        ];
        let p = warped_paths(runs, None);
        assert_eq!(p.len(), 4);
        // The glow of the second run is under the text of the first.
        assert!(p[0].style.as_ref().is_some_and(|s| s.blur.is_some()));
        assert_eq!(p[1].fill, Some(Color::BLACK));
        assert_eq!(p[3].stroke.as_ref().map(|s| s.0), Some(1.5));
    }

    #[test]
    fn warped_text_turns_with_its_shape() {
        let turn = LineRotation {
            degrees: 90.0,
            cx: 5.0,
            cy: 5.0,
        };
        let p = warped_paths(vec![(square(), Color::BLACK, None)], Some(&turn));
        let b = ink(&p[0].segs).expect("ink");
        for (v, want) in b.iter().zip([6.0, 0.0, 10.0, 10.0]) {
            assert!((v - want).abs() < 0.01, "{b:?}");
        }
    }
}
