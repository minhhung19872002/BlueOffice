//! Effects of the letters of a run (ECMA-376 Part 1, §21.1.2.3.9 rPr with §20.1.8.26 effectLst):
//! outer and inner shadow, glow and reflection, drawn as outlines behind or over the letters.
//! Outlines, not glyphs: none of it is text to read, select or animate.
//!
//! Measured on the reference app (30 pt letters, distances of 0, 2.4 and 4.7 pt): each line has a
//! reflection of its own under its baseline. The mirrored letters stand twice the distance below
//! the baseline, while the fade starts at once the distance and is as long as `endPos` of the
//! ascent and the distance together; nothing shows above the start of the fade.
//!
//! A glow reaches less far around small letters (the letter I of 28, 60 and 120 pt with glows of
//! 3 to 30 pt, 2026-12-27): its edge is half covered 0.231, 0.407 and 0.648 of the radius away,
//! and a third of that wide (sigma). All glows of a text body lie under all of its letters.

use super::{glyph_path, metrics, TextEnv, TextFx, EMU_PT};
use bo_drawingml::color::resolve;
use bo_drawingml::effects::{Reflection, REFLECTION_BANDS};
use bo_model::slide::{Effect, OuterShadow, RunProps, XmlElement};
use bo_render::{Command, Glyph, Paint, PathSeg, Rgba};
use bo_text::{FaceId, FontManager};

/// Shadow of the letters of a run, in points.
#[derive(Debug, Clone, PartialEq)]
struct Shadow {
    dx: f64,
    dy: f64,
    blur: f64,
    color: Rgba,
    /// §20.1.8.49 `sx`, `sy`, tangent of `kx`, and whether it leans on the baseline (`algn`
    /// at the bottom) or on the middle of the letters.
    lean: Option<(f64, f64, f64, bool)>,
}

/// What surrounds the letters of a run.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct RunEffects {
    outer: Option<Shadow>,
    inner: Option<Shadow>,
    /// Radius (points) and colour.
    glow: Option<(f64, Rgba)>,
    reflection: Option<Reflection>,
}

/// The letters of a run on their line.
pub(super) struct Letters<'a> {
    pub face: FaceId,
    pub glyphs: &'a [Glyph],
    /// Start of the baseline and advance width.
    pub x: f64,
    pub y: f64,
    pub width: f64,
    /// Font size, points.
    pub size: f64,
    pub color: Rgba,
    /// Width of their outline, points.
    pub outline: f64,
    pub fx: Option<&'a std::sync::Arc<super::RunFx>>,
    pub ascent: f64,
}

/// The effects of run properties, `None` without any that is drawn.
pub(super) fn of(rp: &RunProps, scale: f64, env: &TextEnv<'_>) -> Option<RunEffects> {
    let list = rp.extra.iter().find(|e| e.xml.local() == "effectLst")?;
    let color = |c: Option<&bo_model::slide::Color>, or: Rgba| {
        c.map_or(or, |c| super::to_rgba(resolve(c, &env.colors)))
    };
    let mut out = RunEffects::default();
    for e in bo_drawingml::props::parse_effects(&list.xml) {
        match e {
            Effect::OuterShadow(s) => {
                let c = color(s.color.as_ref(), Rgba(0, 0, 0, 96));
                out.outer = Some(outer(&s, c, scale));
            }
            #[allow(clippy::cast_precision_loss)]
            Effect::Glow(g) => {
                let rad = g.rad.unwrap_or(0) as f64 / EMU_PT * scale;
                if rad > 0.0 {
                    out.glow = Some((rad, color(g.color.as_ref(), Rgba(255, 192, 0, 160))));
                }
            }
            Effect::Other(x) => match x.local() {
                "innerShdw" => {
                    let own = x
                        .elements()
                        .next()
                        .and_then(bo_drawingml::color::parse_color);
                    let c = color(own.as_ref(), Rgba(0, 0, 0, 128));
                    out.inner = Some(inner(&x, c, scale));
                }
                "prstShdw" => {
                    if let Some(s) = crate::preset_shadow::outer(&x) {
                        let c = color(s.color.as_ref(), Rgba(0, 0, 0, 96));
                        out.outer = Some(outer(&s, c, scale));
                    }
                }
                "reflection" if !env.whole => {
                    let mut r = Reflection::parse(&x);
                    r.dist *= scale;
                    out.reflection = Some(r);
                }
                _ => {}
            },
        }
    }
    (out != RunEffects::default()).then_some(out)
}

fn offset(dist: f64, dir: f64) -> (f64, f64) {
    let a = (dir / 60_000.0).to_radians();
    (dist * libm::cos(a), dist * libm::sin(a))
}

#[allow(clippy::cast_precision_loss)]
fn outer(s: &OuterShadow, color: Rgba, scale: f64) -> Shadow {
    let points = |v: Option<i64>| v.unwrap_or(0) as f64 / EMU_PT * scale;
    let (dx, dy) = offset(points(s.dist), f64::from(s.dir.unwrap_or(0)));
    let attr = |k: &str| {
        s.attrs
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.as_str())
    };
    let num = |k: &str, or: f64| attr(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(or);
    let (sx, sy) = (num("sx", 1e5) / 1e5, num("sy", 1e5) / 1e5);
    let kx = libm::tan((num("kx", 0.0) / 60_000.0).to_radians());
    let base = attr("algn").is_none_or(|a| a.starts_with('b'));
    let moved = (sx - 1.0).abs() + (sy - 1.0).abs() + kx.abs() > 1e-6;
    Shadow {
        dx,
        dy,
        blur: points(s.blur_rad),
        color,
        lean: moved.then_some((sx, sy, kx, base)),
    }
}

fn inner(x: &XmlElement, color: Rgba, scale: f64) -> Shadow {
    let n = |k: &str| {
        x.attr(k)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    let (dx, dy) = offset(n("dist") / EMU_PT * scale, n("dir"));
    Shadow {
        dx,
        dy,
        blur: n("blurRad") / EMU_PT * scale,
        color,
        lean: None,
    }
}

fn mapped(segs: &[PathSeg], f: impl Fn(f64, f64) -> (f64, f64)) -> Vec<PathSeg> {
    let mut out = segs.to_vec();
    crate::wordart::map_points(&mut out, f);
    out
}

#[allow(clippy::cast_possible_truncation)]
fn soft(segs: Vec<PathSeg>, color: Rgba, blur: f64, spread: f64) -> Command {
    if blur > 0.0 {
        Command::BlurPath {
            segs,
            color,
            radius: blur as f32,
            spread: spread as f32,
        }
    } else {
        Command::Path {
            segs,
            fill: Some(Paint::Solid { color }),
            stroke: None,
        }
    }
}

impl RunEffects {
    /// The glow alone, which is drawn before any letter.
    pub fn only_glow(&self) -> Option<Self> {
        self.glow?;
        Some(Self {
            glow: self.glow,
            ..Self::default()
        })
    }

    /// The others, drawn with the letters.
    pub fn without_glow(&self) -> Option<Self> {
        let left = Self {
            glow: None,
            ..self.clone()
        };
        (left != Self::default()).then_some(left)
    }

    /// What lies behind the letters: reflection, glow, shadow.
    pub fn behind(
        &self,
        fonts: &FontManager,
        l: &Letters<'_>,
        out: &mut Vec<Command>,
        fx: &mut Vec<TextFx>,
    ) {
        let segs = glyph_path(fonts, l.face, l.size, (l.x, l.y), l.glyphs);
        if let Some(r) = &self.reflection {
            reflect(r, l, &segs, out, fx);
        }
        if let Some((rad, color)) = self.glow {
            let spread = rad * l.size / (0.65 * l.size + 104.0);
            out.push(soft(
                segs.clone(),
                color,
                spread * 0.72,
                spread + l.outline / 2.0,
            ));
        }
        if let Some(s) = &self.outer {
            let at = match s.lean {
                None => mapped(&segs, |x, y| (x + s.dx, y + s.dy)),
                Some((sx, sy, kx, base)) => {
                    let cx = l.x + l.width / 2.0;
                    let cy = if base { l.y } else { l.y - l.size * 0.32 };
                    mapped(&segs, |x, y| {
                        let (u, v) = (x - cx, y - cy);
                        (cx + sx * u + kx * v + s.dx, cy + sy * v + s.dy)
                    })
                }
            };
            // The outline throws a shadow, too (measured on the reference app).
            out.push(soft(at, s.color, s.blur, l.outline / 2.0));
        }
    }

    /// What lies on the letters: the inner shadow, their colour again where the light falls.
    pub fn over(&self, fonts: &FontManager, l: &Letters<'_>, out: &mut Vec<Command>) {
        let Some(s) = &self.inner else { return };
        let segs = glyph_path(fonts, l.face, l.size, (l.x, l.y), l.glyphs);
        out.push(Command::PushClipPath { segs: segs.clone() });
        out.push(soft(segs.clone(), s.color, 0.0, 0.0));
        let lit = mapped(&segs, |x, y| (x + s.dx, y + s.dy));
        out.push(soft(lit, l.color, s.blur, 0.0));
        out.push(Command::PopClip);
    }
}

#[allow(clippy::cast_possible_truncation)]
fn reflect(
    r: &Reflection,
    l: &Letters<'_>,
    segs: &[PathSeg],
    out: &mut Vec<Command>,
    fx: &mut Vec<TextFx>,
) {
    let a = r.dir.to_radians();
    let (dx, dy) = (r.dist * libm::cos(a), r.dist * libm::sin(a));
    let kx = libm::tan(r.kx.to_radians());
    let copy = mapped(segs, |x, y| {
        let v = r.sy * (y - l.y);
        (x + kx * v + 2.0 * dx, l.y + v + 2.0 * dy)
    });
    let start = l.y + dy;
    // Room beside the letters: slanted ones lean out of their advance width.
    let fade = [
        l.x - l.size,
        start,
        l.x + l.width + l.size,
        start + l.ascent + dy.abs(),
    ];
    for (poly, alpha) in r.bands(fade, REFLECTION_BANDS, 0.0) {
        let mut clip: Vec<PathSeg> = poly
            .iter()
            .map(|&(x, y)| PathSeg::L(x as f32, y as f32))
            .collect();
        if let Some(PathSeg::L(x, y)) = clip.first().copied() {
            clip[0] = PathSeg::M(x, y);
        }
        clip.push(PathSeg::Z);
        out.push(Command::PushClipPath { segs: clip });
        out.push(Command::PushOpacity {
            alpha: alpha as f32,
        });
        if let Some(f) = l.fx {
            fx.push(TextFx {
                index: out.len(),
                fx: f.clone(),
                copy: true,
            });
        }
        out.push(Command::Path {
            segs: copy.clone(),
            fill: (l.color.3 > 0).then_some(Paint::Solid { color: l.color }),
            stroke: None,
        });
        out.push(Command::PopOpacity);
        out.push(Command::PopClip);
    }
}

/// Ascent of the letters of `st`, points.
pub(super) fn ascent(fonts: &FontManager, st: &super::Style) -> f64 {
    metrics(fonts, st).0
}
