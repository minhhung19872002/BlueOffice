//! Character effects carried by fragments to the renderer: the ECMA-376 legacy
//! effects (§17.3.2.23 outline, §17.3.2.31 shadow, §17.3.2.13 emboss, §17.3.2.18
//! imprint), the horizontal scale (§17.3.2.43 w) and the [MS-DOCX] w14 text effects
//! (glow, soft shadow, reflection, text outline, text fill).

use bo_model::run_fx::{FxColor, FxFill, TextEffects};
use bo_model::{Color, RunProps};
use serde::Serialize;

/// One EMU in points (ECMA-376 Part 1, §20.1.2.1: 12 700 EMU per point).
const EMU_PER_PT: f32 = 12_700.0;

/// A paint resolved for drawing: colour + opacity (0..=1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FxRgba {
    /// Colour.
    pub color: Color,
    /// Opacity in 0..=1.
    pub alpha: f32,
}

impl From<&FxColor> for FxRgba {
    fn from(c: &FxColor) -> Self {
        FxRgba {
            color: c.rgb,
            alpha: c.opacity(),
        }
    }
}

/// Paint of glyph interiors or outlines.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum FxPaint {
    /// Nothing drawn.
    None,
    /// Uniform colour.
    Solid(FxRgba),
    /// Linear gradient across the fragment box; `angle` in degrees clockwise from
    /// left→right; stops (offset 0..=1, paint).
    Linear {
        /// Direction in degrees.
        angle: f32,
        /// Stops in increasing offset.
        stops: Vec<(f32, FxRgba)>,
    },
    /// Radial gradient from the fragment box centre.
    Radial {
        /// Stops from the centre outwards.
        stops: Vec<(f32, FxRgba)>,
    },
}

impl FxPaint {
    fn from_fill(f: &FxFill) -> FxPaint {
        match f {
            FxFill::None => FxPaint::None,
            FxFill::Solid { color } => FxPaint::Solid(color.into()),
            FxFill::Gradient { stops, angle, path } => {
                let stops: Vec<(f32, FxRgba)> = stops
                    .iter()
                    .map(|s| (s.pos as f32 / 100_000.0, (&s.color).into()))
                    .collect();
                if *path {
                    FxPaint::Radial { stops }
                } else {
                    FxPaint::Linear {
                        angle: *angle as f32 / 60_000.0,
                        stops,
                    }
                }
            }
        }
    }

    /// A single representative colour (first stop of a gradient).
    #[must_use]
    pub fn first(&self) -> Option<FxRgba> {
        match self {
            FxPaint::None => None,
            FxPaint::Solid(c) => Some(*c),
            FxPaint::Linear { stops, .. } | FxPaint::Radial { stops } => stops.first().map(|s| s.1),
        }
    }
}

/// Soft shadow ([MS-DOCX] w14:shadow), points.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FxShadow {
    /// Offset x.
    pub dx: f32,
    /// Offset y (down).
    pub dy: f32,
    /// Blur radius.
    pub blur: f32,
    /// Shadow paint.
    pub paint: FxRgba,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde passes a reference.
fn is_zero(v: &f32) -> bool {
    *v <= 0.0
}

/// Reflection ([MS-DOCX] w14:reflection).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FxReflection {
    /// Blur radius (`w14:blurRad`), points.
    #[serde(skip_serializing_if = "is_zero")]
    pub blur: f32,
    /// Gap below the text, points.
    pub dist: f32,
    /// Opacity at the start (0..=1).
    pub start_alpha: f32,
    /// Opacity at the end (0..=1).
    pub end_alpha: f32,
    /// Fade length as a share of the text height (0..=1).
    pub end_pos: f32,
}

/// Flat drawing of a run's 3-D effect ([MS-DOCX] w14:scene3d / w14:props3d). The
/// reference word processor does not turn body text in 3-D (camera rotation, perspective
/// and depth leave the glyph shapes flat — measured on its PDF export); it shades the
/// glyphs by the lighting and draws bevels and contours. See [`Fx3d::of`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Fx3d {
    /// Factor applied to the text colour of the glyph face (1 = unchanged).
    pub face: f32,
    /// Width of the bevel edge bands inside the glyphs, points (0 = no bevel).
    pub bevel: f32,
    /// Contour: width (points, centred on the outline) and paint.
    pub contour: Option<(f32, FxRgba)>,
}

impl Fx3d {
    /// Flat approximation measured on the reference's PDF export (Calibri bold 40 pt,
    /// text #2070C0, docs/ui/REPORT.md "Dàn trang vòng 12"): a scene with no rotation
    /// brightens the face ×1.04; rotation about y (`lon`) darkens it like cos^0.5, about
    /// x (`lat`) like cos^2.2 (40° → ×0.875, 30° → ×0.73), `rev` / perspective do not;
    /// a top bevel darkens the face ×0.76 (median lightness of the reference rows 68…75
    /// against 96 for plain text) between a light band on the upper-left inner edges
    /// (×1.08: the reference's 90th-percentile lightness 98…105) and a dark one on the
    /// lower-right edges (×0.55 → ×0.4: 10th percentile 38…49), `w/2` wide but at most
    /// 1/28 of the font size, scaled by the preset (`angle` 0.85, `softRound` 0.8,
    /// `relaxedInset` 1.1 — the reference's bands differ in width); the contour is a stroke `contourW` wide centred on
    /// the outline, under the glyphs. Depth (extrusion) shows nothing without rotation.
    #[must_use]
    pub fn of(fx: &TextEffects, size: f32) -> Option<Fx3d> {
        let scene = fx.scene3d.as_ref();
        let props = fx.props3d.as_ref();
        if scene.is_none() && props.is_none() {
            return None;
        }
        let mut face = 1.0f32;
        if let Some(sc) = scene {
            let rad = |a: i32| (a as f32 / 60_000.0).to_radians();
            face *= 1.04 * rad(sc.lon).cos().abs().powf(0.5) * rad(sc.lat).cos().abs().powf(2.2);
        }
        let bevel = props
            .and_then(|p| p.bevel_top.as_ref())
            .filter(|b| b.width > 0 && b.height > 0)
            .map_or(0.0, |b| {
                let k = match b.preset.as_str() {
                    "angle" => 0.85,
                    "softRound" => 0.8,
                    "relaxedInset" => 1.1,
                    _ => 1.0,
                };
                (b.width as f32 / EMU_PER_PT / 2.0).min(size / 28.0) * k
            });
        if bevel > 0.0 {
            face *= 0.76;
        }
        let contour = props.filter(|p| p.contour_w > 0).map(|p| {
            let paint = p.contour_color.as_ref().map_or(
                FxRgba {
                    color: Color::BLACK,
                    alpha: 1.0,
                },
                FxRgba::from,
            );
            (p.contour_w as f32 / EMU_PER_PT, paint)
        });
        Some(Fx3d {
            face,
            bevel,
            contour,
        })
    }
}

/// Effects of a fragment's glyphs (all off by default).
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct TextFx {
    /// §17.3.2.23 outline: hollow glyphs (stroked in the text colour).
    pub hollow: bool,
    /// §17.3.2.31 shadow.
    pub shadow: bool,
    /// §17.3.2.13 emboss.
    pub emboss: bool,
    /// §17.3.2.18 imprint.
    pub imprint: bool,
    /// Glow: radius (points) and paint.
    pub glow: Option<(f32, FxRgba)>,
    /// Soft shadow.
    pub soft_shadow: Option<FxShadow>,
    /// Reflection.
    pub reflection: Option<FxReflection>,
    /// Glyph outline stroke: width (points) and paint.
    pub stroke: Option<(f32, FxPaint)>,
    /// Glyph interior paint replacing the text colour.
    pub fill: Option<FxPaint>,
    /// §17.3.2.43 w: horizontal glyph scale (1 = 100 %).
    pub scale_x: f32,
    /// §17.3.2.40 u `@w:color`: the underline's own colour (`None`: the text colour).
    pub underline_color: Option<bo_model::Color>,
    /// [MS-DOCX] w14:scene3d / w14:props3d, drawn flat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shade3d: Option<Fx3d>,
}

impl TextFx {
    /// Effects of effective run properties; `None` when the glyphs are drawn plainly.
    #[must_use]
    pub fn of(rp: &RunProps) -> Option<TextFx> {
        let fx = rp.effects.as_deref();
        let t = TextFx {
            hollow: rp.outline.unwrap_or(false),
            shadow: rp.shadow.unwrap_or(false),
            emboss: rp.emboss.unwrap_or(false),
            imprint: rp.imprint.unwrap_or(false),
            glow: fx
                .and_then(|f| f.glow.as_ref())
                .filter(|g| g.radius > 0)
                .map(|g| (g.radius as f32 / EMU_PER_PT, (&g.color).into())),
            soft_shadow: fx.and_then(|f| f.shadow.as_ref()).map(|s| {
                // w14:dir: 60 000ths of a degree clockwise from +x (y down).
                let a = (s.dir as f32 / 60_000.0).to_radians();
                let d = s.dist as f32 / EMU_PER_PT;
                FxShadow {
                    dx: d * a.cos(),
                    dy: d * a.sin(),
                    blur: s.blur as f32 / EMU_PER_PT,
                    paint: (&s.color).into(),
                }
            }),
            reflection: fx
                .and_then(|f| f.reflection.as_ref())
                .map(|r| FxReflection {
                    blur: (r.blur as f32 / EMU_PER_PT).max(0.0),
                    dist: r.dist as f32 / EMU_PER_PT,
                    start_alpha: r.start_alpha as f32 / 100_000.0,
                    end_alpha: r.end_alpha as f32 / 100_000.0,
                    end_pos: r.end_pos as f32 / 100_000.0,
                }),
            stroke: fx
                .and_then(|f| f.outline.as_ref())
                .filter(|o| o.fill != FxFill::None)
                .map(|o| {
                    // A zero width is the thinnest visible line.
                    let w = (o.width as f32 / EMU_PER_PT).max(0.25);
                    (w, FxPaint::from_fill(&o.fill))
                }),
            fill: fx
                .and_then(|f| f.fill.as_ref())
                .map(|f| FxPaint::from_fill(&f.fill)),
            scale_x: rp.scale.map_or(1.0, |w| w.clamp(1, 600) as f32 / 100.0),
            underline_color: rp
                .underline_color
                .filter(|_| rp.underline.is_some_and(|u| u != bo_model::Underline::None)),
            shade3d: fx
                .and_then(|f| Fx3d::of(f, rp.size.map_or(11.0, bo_model::HalfPoints::to_pt))),
        };
        (t != TextFx {
            scale_x: 1.0,
            ..TextFx::default()
        })
        .then_some(t)
    }

    /// True when the glyphs themselves are not painted with the plain text colour
    /// (the renderer then keeps them only as invisible text and paints outlines).
    #[must_use]
    pub fn replaces_fill(&self) -> bool {
        self.hollow
            || self
                .fill
                .as_ref()
                .is_some_and(|f| !matches!(f, FxPaint::Solid(_)))
    }
}

/// OpenType features of effective run properties (see
/// [`TextEffects::opentype_features`]).
#[must_use]
pub fn features_of(rp: &RunProps) -> Vec<([u8; 4], u32)> {
    rp.effects
        .as_deref()
        .map(TextEffects::opentype_features)
        .unwrap_or_default()
}

/// Effective character shading colour (§17.3.2.32 shd): the fill (auto = white)
/// mixed with the pattern colour (auto = black) by the pattern's coverage.
#[must_use]
pub fn shading_color(rp: &RunProps) -> Option<Color> {
    mixed_shading(rp.shading, rp.shading_pattern.as_ref())
}

/// Shading colour of a fill and a §17.18.78 pattern (runs §17.3.2.32, paragraphs
/// §17.3.1.31, cells §17.4.32): the fill (auto = white) mixed with the pattern colour
/// (auto = black) by the pattern's coverage — the reference word processor's tiles are
/// 1/600" pixels, which read as that mix at any normal zoom.
#[must_use]
pub fn mixed_shading(
    fill: Option<Color>,
    pat: Option<&bo_model::run_fx::ShadingPattern>,
) -> Option<Color> {
    let Some(pat) = pat.filter(|p| p.coverage() > 0.0) else {
        return fill;
    };
    let base = fill.unwrap_or(Color::WHITE);
    let fg = pat.color.unwrap_or(Color::BLACK);
    let k = pat.coverage();
    let mix = |a: u8, b: u8| (f32::from(a) * (1.0 - k) + f32::from(b) * k).round() as u8;
    Some(Color {
        r: mix(base.r, fg.r),
        g: mix(base.g, fg.g),
        b: mix(base.b, fg.b),
    })
}

/// Screen tile of a §17.18.78 shading pattern (see [`crate::ShadePattern`]): rows of
/// the 8 × 8 device-pixel brush the reference word processor paints on screen, read
/// from its window at 100 % and 200 % zoom (125 % display scale; the tile does not scale
/// with zoom and is anchored to the page). Several percentages share one dither
/// (pct10 / 12 / 15, pct35 / 37, pct40 / 45, pct50 / 55, pct60 / 62 / 65, pct85 / 87,
/// pct90 / 95). Measured black-box, docs/ui/REPORT.md "Dàn trang vòng 7".
fn pattern_tile(val: &str) -> Option<[u8; 8]> {
    Some(match val {
        "pct5" => [0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x40, 0x00],
        "pct10" | "pct12" | "pct15" => [0x40, 0x00, 0x04, 0x00, 0x40, 0x00, 0x04, 0x00],
        "pct20" => [0x11, 0x00, 0x44, 0x00, 0x11, 0x00, 0x44, 0x00],
        "pct25" => [0x44, 0x11, 0x44, 0x11, 0x44, 0x11, 0x44, 0x11],
        "pct30" => [0x55, 0x88, 0x55, 0x22, 0x55, 0x88, 0x55, 0x22],
        "pct35" | "pct37" => [0x55, 0x88, 0x55, 0xAA, 0x55, 0x88, 0x55, 0xAA],
        "pct40" | "pct45" => [0x55, 0xA8, 0x55, 0xAA, 0x55, 0x8A, 0x55, 0xAA],
        "pct50" | "pct55" => [0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA],
        "pct60" | "pct62" | "pct65" => [0xDD, 0xAA, 0x77, 0xAA, 0xDD, 0xAA, 0x77, 0xAA],
        "pct70" => [0xBB, 0xEE, 0xBB, 0xEE, 0xBB, 0xEE, 0xBB, 0xEE],
        "pct75" => [0xEE, 0xFF, 0xBB, 0xFF, 0xEE, 0xFF, 0xBB, 0xFF],
        "pct80" => [0xF7, 0xFF, 0x7F, 0xFF, 0xF7, 0xFF, 0x7F, 0xFF],
        "pct85" | "pct87" => [0xEF, 0xFF, 0xFB, 0xFF, 0xFE, 0xFF, 0xBF, 0xFF],
        "pct90" | "pct95" => [0xFF, 0xFB, 0xFF, 0xFF, 0xFF, 0xBF, 0xFF, 0xFF],
        "horzStripe" => [0x00, 0x00, 0xFF, 0xFF, 0x00, 0x00, 0xFF, 0xFF],
        "vertStripe" => [0x66; 8],
        "reverseDiagStripe" => [0x99, 0xCC, 0x66, 0x33, 0x99, 0xCC, 0x66, 0x33],
        "diagStripe" => [0x66, 0xCC, 0x99, 0x33, 0x66, 0xCC, 0x99, 0x33],
        "horzCross" => [0x33, 0xCC, 0xCC, 0x33, 0x33, 0xCC, 0xCC, 0x33],
        "diagCross" => [0xFF, 0xCC, 0xFF, 0x33, 0xFF, 0xCC, 0xFF, 0x33],
        "thinHorzStripe" => [0x00, 0x00, 0xFF, 0x00, 0x00, 0x00, 0xFF, 0x00],
        "thinVertStripe" => [0x44; 8],
        "thinReverseDiagStripe" => [0x11, 0x88, 0x44, 0x22, 0x11, 0x88, 0x44, 0x22],
        "thinDiagStripe" => [0x22, 0x44, 0x88, 0x11, 0x22, 0x44, 0x88, 0x11],
        "thinHorzCross" => [0x44, 0x44, 0xFF, 0x44, 0x44, 0x44, 0xFF, 0x44],
        "thinDiagCross" => [0x11, 0xAA, 0x44, 0xAA, 0x11, 0xAA, 0x44, 0xAA],
        _ => return None,
    })
}

/// Screen pattern of a fill and a §17.18.78 pattern (runs §17.3.2.32, paragraphs
/// §17.3.1.31, cells §17.4.32). `None` when the screen shows a flat colour: no pattern,
/// `clear` / `solid`, or a percentage pattern whose colour and fill are both auto — the
/// reference word processor draws those as the grey of the mix ([`mixed_shading`]).
#[must_use]
pub fn shade_pattern(
    fill: Option<Color>,
    pat: Option<&bo_model::run_fx::ShadingPattern>,
) -> Option<crate::ShadePattern> {
    let pat = pat?;
    let tile = pattern_tile(&pat.val)?;
    if pat.val.starts_with("pct") && fill.is_none() && pat.color.is_none() {
        return None;
    }
    Some(crate::ShadePattern {
        tile,
        fg: pat.color.unwrap_or(Color::BLACK),
        bg: fill.unwrap_or(Color::WHITE),
    })
}

/// Screen pattern of a run's character shading (see [`shade_pattern`]).
#[must_use]
pub fn run_shade_pattern(rp: &RunProps) -> Option<crate::ShadePattern> {
    if rp.highlight.is_some() {
        return None;
    }
    shade_pattern(rp.shading, rp.shading_pattern.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::run_fx::{ShadingPattern, TextGlow, TextShadow};

    #[test]
    fn screen_patterns_follow_the_reference() {
        let pat = |val: &str, color: Option<Color>| ShadingPattern {
            val: val.into(),
            color,
            theme: None,
        };
        // Auto colour on an auto fill: percentages are a flat grey, stripes stay.
        assert_eq!(shade_pattern(None, Some(&pat("pct25", None))), None);
        let s = shade_pattern(None, Some(&pat("horzStripe", None))).expect("stripe");
        assert_eq!((s.fg, s.bg), (Color::BLACK, Color::WHITE));
        assert_eq!(s.tile[2], 0xFF);
        // A coloured percentage pattern is a dither; 50 % is a checkerboard.
        let red = Color { r: 255, g: 0, b: 0 };
        let s = shade_pattern(None, Some(&pat("pct50", Some(red)))).expect("pct50");
        assert_eq!((s.fg, s.tile[0], s.tile[1]), (red, 0x55, 0xAA));
        assert_eq!(shade_pattern(Some(red), Some(&pat("solid", None))), None);
        assert_eq!(shade_pattern(Some(red), Some(&pat("clear", None))), None);
        assert_eq!(shade_pattern(Some(red), None), None);
    }

    #[test]
    fn plain_runs_have_no_effects() {
        assert_eq!(TextFx::of(&RunProps::default()), None);
        let rp = RunProps {
            scale: Some(150),
            ..RunProps::default()
        };
        assert!((TextFx::of(&rp).unwrap().scale_x - 1.5).abs() < 1e-6);
    }

    /// §17.3.2.40 u @w:color: the underline's own colour, only with an underline.
    #[test]
    fn underline_color_only_with_an_underline() {
        let red = bo_model::Color::from_hex("FF0000");
        let rp = RunProps {
            underline_color: red,
            ..RunProps::default()
        };
        assert_eq!(TextFx::of(&rp), None);
        let rp = RunProps {
            underline: Some(bo_model::Underline::Single),
            underline_color: red,
            ..RunProps::default()
        };
        let fx = TextFx::of(&rp).unwrap();
        assert_eq!(fx.underline_color, red);
        assert!(!fx.replaces_fill());
    }

    #[test]
    fn w14_effects_in_points() {
        let red = FxColor::rgb(Color { r: 255, g: 0, b: 0 });
        let rp = RunProps {
            effects: Some(Box::new(TextEffects {
                glow: Some(TextGlow {
                    radius: 127_000, // 10 pt
                    color: red.clone(),
                    xml: None,
                }),
                shadow: Some(TextShadow {
                    blur: 25_400,
                    dist: 38_100,   // 3 pt
                    dir: 5_400_000, // 90°: straight down
                    color: red,
                    xml: None,
                }),
                ..TextEffects::default()
            })),
            ..RunProps::default()
        };
        let fx = TextFx::of(&rp).unwrap();
        assert!((fx.glow.unwrap().0 - 10.0).abs() < 1e-4);
        let s = fx.soft_shadow.unwrap();
        assert!(s.dx.abs() < 1e-4 && (s.dy - 3.0).abs() < 1e-4 && (s.blur - 2.0).abs() < 1e-4);
    }

    /// w14:scene3d / w14:props3d drawn flat, factors measured on the reference's PDF
    /// export (docs/ui/REPORT.md "Dàn trang vòng 12").
    #[test]
    fn text_3d_is_drawn_flat_with_shading() {
        use bo_model::run_fx::{TextBevel, TextProps3d, TextScene3d};
        let scene = |lat: i32, lon: i32, rev: i32| TextScene3d {
            camera: "orthographicFront".into(),
            lat,
            lon,
            rev,
            light_rig: "threePt".into(),
            light_dir: "t".into(),
            xml: None,
        };
        let fx = |sc: Option<TextScene3d>, p: Option<TextProps3d>| TextEffects {
            scene3d: sc,
            props3d: p,
            ..TextEffects::default()
        };
        assert_eq!(Fx3d::of(&TextEffects::default(), 40.0), None);
        let face = |sc| Fx3d::of(&fx(Some(sc), None), 40.0).unwrap().face;
        // Scene alone ×1.04; rev (z rotation) changes nothing; lon 40° ×0.875; lat 30° ×0.73.
        assert!((face(scene(0, 0, 0)) - 1.04).abs() < 1e-3);
        assert!((face(scene(0, 0, 1_200_000)) - 1.04).abs() < 1e-3);
        assert!((face(scene(0, 2_400_000, 0)) / 1.04 - 0.875).abs() < 0.01);
        assert!((face(scene(1_800_000, 0, 0)) / 1.04 - 0.73).abs() < 0.01);
        // Bevel 6 pt: band 3 pt, capped at 1/28 of the size (40 pt → 1.43 pt), face ×0.76;
        // the contour is its width and colour (black by default).
        let p = TextProps3d {
            extrusion_h: 0,
            contour_w: 25_400,
            material: "none".into(),
            bevel_top: Some(TextBevel {
                width: 76_200,
                height: 76_200,
                preset: "circle".into(),
            }),
            bevel_bottom: None,
            extrusion_color: None,
            contour_color: None,
            xml: None,
        };
        let s = Fx3d::of(&fx(None, Some(p.clone())), 40.0).unwrap();
        assert!((s.bevel - 40.0 / 28.0).abs() < 1e-4 && (s.face - 0.76).abs() < 1e-4);
        assert!((Fx3d::of(&fx(None, Some(p.clone())), 96.0).unwrap().bevel - 3.0).abs() < 1e-4);
        let (w, c) = s.contour.unwrap();
        assert!((w - 2.0).abs() < 1e-4 && c.color == Color::BLACK);
        // Through the run properties.
        let rp = RunProps {
            size: Some(bo_model::HalfPoints(80)),
            effects: Some(Box::new(fx(Some(scene(0, 0, 0)), Some(p)))),
            ..RunProps::default()
        };
        let t = TextFx::of(&rp).unwrap().shade3d.unwrap();
        assert!((t.face - 1.04 * 0.76).abs() < 1e-3 && (t.bevel - 40.0 / 28.0).abs() < 1e-4);
    }

    #[test]
    fn pattern_shading_mix() {
        // pct25 black on white: 75 % of 255 = 191.25 → 191.
        let rp = RunProps {
            shading: Some(Color::WHITE),
            shading_pattern: Some(ShadingPattern {
                val: "pct25".into(),
                color: None,
                theme: None,
            }),
            ..RunProps::default()
        };
        assert_eq!(
            shading_color(&rp),
            Some(Color {
                r: 191,
                g: 191,
                b: 191
            })
        );
    }
}
