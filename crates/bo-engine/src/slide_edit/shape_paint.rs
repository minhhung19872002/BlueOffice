//! What the Format Shape pane sets besides size and position: fill (§20.1.8), outline
//! (§20.1.2.2.24 ln), effects (§20.1.8.26 effectLst), text paint (§21.1.2.3.9 rPr) and the
//! text box (§21.1.2.1.1 bodyPr) of the selected shapes. The same types answer
//! `shapeFormat`. A group passes a change on to its members; one command is one undo step.

use super::effects::{each_rpr, set_effect};
use super::geom::{place_slide, EMU_PT};
use super::master::{drop_rel_if_unused, picture_blip, BackgroundTile, PictureOpts};
use super::ops::{self, Tx};
use super::picture::{add_part, add_rel, rel_part};
use super::{node_clone, refuse, selected, text, EditError, SlideSel, R};
use bo_drawingml::color::{resolve, ColorContext, Rgba};
use bo_model::slide::{
    Autofit, BlipFill, BodyProps, Color, ColorKind, ColorMod, Effect, Fill, Glow, GradientFill,
    GradientShade, GradientStop, Line, LineEnd, OuterShadow, Paragraph, PatternFill, Presentation,
    ShapeNode, ShapeProps, ShapeStyle, TextBody, Theme, XmlElement, XmlNode,
};
use bo_pptx::inherit::{clr_map_of, theme_of, Level};
use serde::{Deserialize, Serialize};

/// The colours of the picker, in the order of its columns: slide names (§20.1.2.3.29
/// schemeClr through the master's §19.3.1.6 clrMap).
pub const THEME_COLORS: [&str; 10] = [
    "bg1", "tx1", "bg2", "tx2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6",
];

/// A colour: `RRGGBB`, or a theme colour made lighter or darker.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PaintColor {
    /// `RRGGBB`; in an answer always the colour as drawn.
    pub rgb: String,
    /// Theme colour name (§20.1.10.54 ST_SchemeColorVal); it wins over `rgb`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scheme: Option<String>,
    /// §20.1.2.3.20 lumMod, %.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lum_mod: Option<f64>,
    /// §20.1.2.3.21 lumOff, %.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lum_off: Option<f64>,
    /// Transparency, % (§20.1.2.3.1 alpha is the opacity).
    pub transparency: f64,
}

/// A stop of a gradient (§20.1.8.36 gs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaintStop {
    /// Position, %.
    pub pos: f64,
    /// Its colour.
    pub color: PaintColor,
}

/// A fill (EG_FillProperties, §20.1.8).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PaintFill {
    /// §20.1.8.44 noFill.
    None,
    /// §20.1.8.54 solidFill.
    Solid {
        /// Colour.
        color: PaintColor,
    },
    /// §20.1.8.33 gradFill.
    Gradient {
        /// 2 to 10 stops.
        stops: Vec<PaintStop>,
        /// `circle`, `rect` or `shape` (§20.1.8.46 path); linear when left out.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        /// Degrees of a linear gradient (90: top to bottom).
        #[serde(default)]
        angle: f64,
        /// It turns with the shape.
        #[serde(default)]
        rotate: bool,
    },
    /// §20.1.8.47 pattFill.
    Pattern {
        /// §20.1.10.51 ST_PresetPatternVal.
        preset: String,
        /// Foreground.
        fg: PaintColor,
        /// Background.
        bg: PaintColor,
    },
    /// §20.1.8.14 blipFill.
    Picture {
        /// Base64 picture bytes; left out in an answer, and to keep the shape's picture.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        data: Option<String>,
        /// Tiled (else stretched).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tile: Option<BackgroundTile>,
        /// Stretch offsets: left, top, right, bottom, %.
        #[serde(default)]
        offsets: [f64; 4],
        /// Transparency, %.
        #[serde(default)]
        transparency: f64,
        /// It turns with the shape.
        #[serde(default)]
        rotate: bool,
    },
    /// The group's fill (§20.1.8.35 grpFill); answers only.
    Group,
}

/// An arrow end (§20.1.8.38 headEnd / §20.1.8.57 tailEnd).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaintArrow {
    /// §20.1.10.33 ST_LineEndType: `none`, `triangle`, `arrow`, `stealth`, `diamond`, `oval`.
    pub kind: String,
    /// Width: `sm`, `med` or `lg`.
    pub w: String,
    /// Length: `sm`, `med` or `lg`.
    pub len: String,
}

/// An outline; in a command, fields left out stay as they are.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PaintLine {
    /// None, a solid colour or a gradient.
    pub fill: Option<PaintFill>,
    /// Points.
    pub width: Option<f64>,
    /// §20.1.10.48 ST_PresetLineDashVal.
    pub dash: Option<String>,
    /// §20.1.10.15 ST_CompoundLine: `sng`, `dbl`, `thickThin`, `thinThick` or `tri`.
    pub compound: Option<String>,
    /// §20.1.10.31 ST_LineCap: `flat`, `sq` or `rnd`.
    pub cap: Option<String>,
    /// `round`, `bevel` or `miter`.
    pub join: Option<String>,
    /// Where the line begins.
    pub head: Option<PaintArrow>,
    /// Where it ends.
    pub tail: Option<PaintArrow>,
}

/// An effect (§20.1.8.26 CT_EffectList). Lengths are points, angles degrees, the rest %.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PaintEffect {
    /// §20.1.8.49 outerShdw, or §20.1.8.40 innerShdw. A shape has one of them.
    Shadow {
        /// Inside the shape; `size` means nothing then.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        inner: bool,
        /// Colour and transparency.
        color: PaintColor,
        /// Size against the shape.
        size: f64,
        /// Blur radius.
        blur: f64,
        /// Direction it falls to (90: down).
        angle: f64,
        /// How far.
        distance: f64,
        /// A shadow on the ground or behind, `None`: straight below the shape.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        perspective: Option<Perspective>,
    },
    /// §20.1.8.50 reflection.
    Reflection {
        /// Transparency where it starts.
        transparency: f64,
        /// How much of the shape it shows.
        size: f64,
        /// Blur radius.
        blur: f64,
        /// Gap to the shape.
        distance: f64,
    },
    /// §20.1.8.32 glow.
    Glow {
        /// Colour and transparency.
        color: PaintColor,
        /// Radius.
        size: f64,
    },
    /// §20.1.8.53 softEdge.
    SoftEdge {
        /// Radius.
        size: f64,
    },
}

/// A leaning shadow (§20.1.8.49 outerShdw `sy`, `kx`, `algn`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Perspective {
    /// Height against the shape, %; below 0 it falls to the front.
    pub height: f64,
    /// Lean, degrees.
    pub skew: f64,
    /// §20.1.10.53 ST_RectAlignment: the point of the shape it stands on.
    pub align: String,
}

/// Which effect to remove.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EffectKind {
    /// Shadow, outer or inner.
    Shadow,
    /// Reflection.
    Reflection,
    /// Glow.
    Glow,
    /// Soft edges.
    SoftEdge,
}

/// The text box (§21.1.2.1.1 bodyPr); in a command, fields left out stay as they are.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PaintTextBox {
    /// §20.1.10.59 ST_TextAnchoringType: `t`, `ctr` or `b`.
    pub anchor: Option<String>,
    /// §20.1.10.82 ST_TextVerticalType.
    pub vert: Option<String>,
    /// `none`, `shrink` (§21.1.2.1.3 normAutofit) or `resize` (§21.1.2.1.4 spAutoFit).
    pub autofit: Option<String>,
    /// Left, top, right, bottom inset, points.
    pub insets: Option<[f64; 4]>,
    /// Lines wrap in the shape.
    pub wrap: Option<bool>,
    /// 1 to 16 columns (`numCol`).
    pub columns: Option<i32>,
    /// Space between them, points (`spcCol`).
    pub column_gap: Option<f64>,
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

const PCT: f64 = 1000.0;

fn degrees(v: i32) -> f64 {
    f64::from(v) / 60_000.0
}

fn angle(v: f64) -> i32 {
    (v.rem_euclid(360.0) * 60_000.0).round() as i32
}

fn emu(v: f64) -> i64 {
    (v.clamp(0.0, 4000.0) * EMU_PT).round() as i64
}

/// `c` for the pane.
pub(super) fn read_color(c: &Color, cx: &ColorContext<'_>) -> PaintColor {
    let r = resolve(c, cx);
    let value = |n: &str| {
        c.mods
            .iter()
            .find(|m| m.name == n)
            .and_then(|m| m.val)
            .map(|v| f64::from(v) / PCT)
    };
    // Other transforms (a style's shade or tint) have no place in the picker.
    let plain = c
        .mods
        .iter()
        .all(|m| matches!(m.name.as_str(), "lumMod" | "lumOff" | "alpha"));
    let scheme = match &c.kind {
        ColorKind::Scheme(s) if plain && s != "phClr" => Some(s.clone()),
        _ => None,
    };
    PaintColor {
        rgb: format!("{:06X}", r.to_hex() & 0x00FF_FFFF),
        lum_mod: scheme.as_ref().and_then(|_| value("lumMod")),
        lum_off: scheme.as_ref().and_then(|_| value("lumOff")),
        scheme,
        transparency: ((1.0 - r.a) * 1000.0).round() / 10.0,
    }
}

fn int_attr(e: &XmlElement, k: &str) -> Option<f64> {
    e.attr(k).and_then(|v| v.parse().ok())
}

pub(super) fn read_fill(f: Option<&Fill>, cx: &ColorContext<'_>) -> PaintFill {
    match f {
        None | Some(Fill::None) => PaintFill::None,
        Some(Fill::Solid(c)) => PaintFill::Solid {
            color: read_color(c, cx),
        },
        Some(Fill::Gradient(g)) => {
            let (path, angle) = match &g.shade {
                Some(GradientShade::Path { path, .. }) => (Some(path.clone()), 0.0),
                Some(GradientShade::Linear { ang, .. }) => (None, degrees(*ang)),
                None => (None, 0.0),
            };
            PaintFill::Gradient {
                stops: g
                    .stops
                    .iter()
                    .map(|s| PaintStop {
                        pos: f64::from(s.pos) / PCT,
                        color: read_color(&s.color, cx),
                    })
                    .collect(),
                path,
                angle,
                rotate: g.rot_with_shape.unwrap_or(false),
            }
        }
        Some(Fill::Pattern(p)) => {
            let or = |c: &Option<Color>, d: u32| {
                read_color(&c.clone().unwrap_or_else(|| Color::srgb(d)), cx)
            };
            PaintFill::Pattern {
                preset: p.preset.clone().unwrap_or_else(|| "pct5".into()),
                fg: or(&p.fg, 0),
                bg: or(&p.bg, 0x00FF_FFFF),
            }
        }
        Some(Fill::Picture(b)) => read_picture(b),
        Some(Fill::Group) => PaintFill::Group,
    }
}

fn read_picture(b: &BlipFill) -> PaintFill {
    let tile = b.tile.as_ref().map(|t| {
        let n = |k: &str, d: f64| int_attr(t, k).unwrap_or(d);
        let s = |k: &str, d: &str| t.attr(k).unwrap_or(d).to_owned();
        BackgroundTile {
            tx: n("tx", 0.0) / EMU_PT,
            ty: n("ty", 0.0) / EMU_PT,
            sx: n("sx", 100_000.0) / PCT,
            sy: n("sy", 100_000.0) / PCT,
            algn: s("algn", "tl"),
            flip: s("flip", "none"),
        }
    });
    let opacity = b
        .blip_children
        .iter()
        .find(|e| e.local() == "alphaModFix")
        .and_then(|e| int_attr(e, "amt"))
        .unwrap_or(100_000.0);
    PaintFill::Picture {
        data: None,
        tile,
        offsets: b
            .fill_rect
            .as_deref()
            .map_or([0.0; 4], |r| r.map(|v| f64::from(v) / PCT)),
        transparency: 100.0 - opacity / PCT,
        rotate: b.rot_with_shape.unwrap_or(false),
    }
}

/// The outline a shape draws: its own `own` over the style's `base`.
pub(super) fn read_line(own: Option<&Line>, base: Option<&Line>, fill: PaintFill) -> PaintLine {
    let any = |f: fn(&Line) -> Option<&String>| {
        own.and_then(f)
            .or_else(|| base.and_then(f))
            .map(String::to_owned)
    };
    let end = |f: fn(&Line) -> Option<&LineEnd>| {
        let e = own.and_then(f).or_else(|| base.and_then(f));
        let part = |p: Option<&String>, d: &str| p.map_or_else(|| d.to_owned(), Clone::clone);
        Some(PaintArrow {
            kind: part(e.and_then(|e| e.kind.as_ref()), "none"),
            w: part(e.and_then(|e| e.w.as_ref()), "med"),
            len: part(e.and_then(|e| e.len.as_ref()), "med"),
        })
    };
    // §20.1.2.2.24 ln@w: 9525 EMU by default.
    let w = own
        .and_then(|l| l.w)
        .or_else(|| base.and_then(|l| l.w))
        .unwrap_or(9525);
    PaintLine {
        fill: Some(fill),
        width: Some(w as f64 / EMU_PT),
        compound: any(|l| l.cmpd.as_ref()).or_else(|| Some("sng".into())),
        dash: any(|l| l.dash.as_ref()).or_else(|| Some("solid".into())),
        cap: any(|l| l.cap.as_ref()).or_else(|| Some("flat".into())),
        join: any(|l| l.join.as_ref()).or_else(|| Some("round".into())),
        head: end(|l| l.head.as_ref()),
        tail: end(|l| l.tail.as_ref()),
    }
}

/// The effects of the shape's style (§20.1.4.2.8 effectRef), its colour filled in.
pub(super) fn style_effects(style: Option<&ShapeStyle>, theme: Option<&Theme>) -> Vec<Effect> {
    let Some(r) = style.map(|s| &s.effect_ref).filter(|r| r.idx > 0) else {
        return Vec::new();
    };
    let mut list = theme
        .and_then(|t| t.formats.effect_styles.get(r.idx as usize - 1))
        .and_then(|e| e.child("a:effectLst"))
        .map(bo_drawingml::props::parse_effects)
        .unwrap_or_default();
    let own = |c: &mut Option<Color>| {
        let ph = |c: &Color| matches!(&c.kind, ColorKind::Scheme(s) if s == "phClr");
        if let (Some(c), Some(with)) = (c.as_mut().filter(|c| ph(c)), &r.color) {
            let mods = std::mem::take(&mut c.mods);
            *c = with.clone();
            c.mods.extend(mods);
        }
    };
    for e in &mut list {
        match e {
            Effect::OuterShadow(s) => own(&mut s.color),
            Effect::Glow(g) => own(&mut g.color),
            Effect::Other(_) => {}
        }
    }
    list
}

/// The effects the pane shows, of the shape itself or of its style.
pub(super) fn read_effects(
    own: Option<&Vec<Effect>>,
    style: Option<&ShapeStyle>,
    cx: &ColorContext<'_>,
) -> Vec<PaintEffect> {
    let list = own
        .cloned()
        .unwrap_or_else(|| style_effects(style, cx.theme));
    let pt = |v: Option<i64>| v.unwrap_or(0) as f64 / EMU_PT;
    let color = |c: &Option<Color>| read_color(&c.clone().unwrap_or_else(|| Color::srgb(0)), cx);
    let outer = |s: &OuterShadow| PaintEffect::Shadow {
        inner: false,
        color: color(&s.color),
        size: s
            .attrs
            .iter()
            .find(|(k, _)| k == "sx")
            .and_then(|(_, v)| v.parse::<f64>().ok())
            .map_or(100.0, |v| v / PCT),
        blur: pt(s.blur_rad),
        angle: degrees(s.dir.unwrap_or(0)),
        distance: pt(s.dist),
        perspective: read_perspective(&s.attrs),
    };
    list.iter()
        .filter_map(|e| match e {
            Effect::OuterShadow(s) => Some(outer(s)),
            // §20.1.8.49 prstShdw: shown as the outer shadow it stands for.
            Effect::Other(x) if x.local() == "prstShdw" => {
                bo_pptx::preset_shadow::outer(x).map(|s| outer(&s))
            }
            Effect::Glow(g) => Some(PaintEffect::Glow {
                color: color(&g.color),
                size: pt(g.rad),
            }),
            Effect::Other(x) if x.local() == "innerShdw" => {
                let n = |k: &str| int_attr(x, k).unwrap_or(0.0);
                let own = x
                    .elements()
                    .next()
                    .and_then(bo_drawingml::color::parse_color);
                Some(PaintEffect::Shadow {
                    inner: true,
                    color: color(&own),
                    size: 100.0,
                    blur: n("blurRad") / EMU_PT,
                    angle: n("dir") / 60_000.0,
                    distance: n("dist") / EMU_PT,
                    perspective: None,
                })
            }
            Effect::Other(x) if x.local() == "reflection" => {
                let n = |k: &str, d: f64| int_attr(x, k).unwrap_or(d);
                Some(PaintEffect::Reflection {
                    transparency: 100.0 - n("stA", 100_000.0) / PCT,
                    size: n("endPos", 100_000.0) / PCT,
                    blur: n("blurRad", 0.0) / EMU_PT,
                    distance: n("dist", 0.0) / EMU_PT,
                })
            }
            Effect::Other(x) if x.local() == "softEdge" => Some(PaintEffect::SoftEdge {
                size: int_attr(x, "rad").unwrap_or(0.0) / EMU_PT,
            }),
            Effect::Other(_) => None,
        })
        .collect()
}

/// The text box of a shape whose inherited properties are `b`.
pub(super) fn read_text_box(b: &BodyProps) -> PaintTextBox {
    let pt = |v: Option<i64>, d: i64| v.unwrap_or(d) as f64 / EMU_PT;
    PaintTextBox {
        anchor: b.anchor.clone().or_else(|| Some("t".into())),
        vert: b.vert.clone().or_else(|| Some("horz".into())),
        autofit: Some(
            match &b.autofit {
                Some(Autofit::Normal { .. }) => "shrink",
                Some(Autofit::Shape) => "resize",
                Some(Autofit::None) | None => "none",
            }
            .into(),
        ),
        // §21.1.2.1.1: 0.1 inch at the sides and 0.05 inch above and below by default.
        insets: Some([
            pt(b.l_ins, 91_440),
            pt(b.t_ins, 45_720),
            pt(b.r_ins, 91_440),
            pt(b.b_ins, 45_720),
        ]),
        wrap: Some(b.wrap.as_deref() != Some("none")),
        columns: Some(b.num_col.unwrap_or(1).max(1)),
        column_gap: Some(pt(b.spc_col, 0)),
    }
}

/// A theme colour of the picker with its lighter and darker variants.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ThemeColumn {
    /// The colour, then five variants.
    pub colors: Vec<PaintColor>,
}

/// Answer of `paintPalette`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PaintPalette {
    /// The theme's colours.
    pub theme: Vec<ThemeColumn>,
    /// The preset patterns.
    pub patterns: Vec<PatternTile>,
}

/// A preset pattern of the gallery.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PatternTile {
    /// §20.1.10.51 ST_PresetPatternVal.
    pub preset: &'static str,
    /// 8 × 8 pixels ([`bo_pptx::pattern::tile`]).
    pub tile: [u8; 8],
}

/// What the colour and pattern pickers of slide `slide` offer.
pub fn palette(pres: &Presentation, slide: usize) -> PaintPalette {
    let level = Level::Slide(slide);
    let map = clr_map_of(pres, level);
    PaintPalette {
        theme: theme_colors(&ColorContext {
            theme: theme_of(pres, level),
            clr_map: &map,
            ph_clr: None,
        }),
        patterns: bo_pptx::pattern::PRESETS
            .into_iter()
            .filter_map(|preset| {
                let tile = bo_pptx::pattern::tile(preset)?;
                Some(PatternTile { preset, tile })
            })
            .collect(),
    }
}

/// The picker's columns for `cx`.
fn theme_colors(cx: &ColorContext<'_>) -> Vec<ThemeColumn> {
    THEME_COLORS
        .iter()
        .map(|name| {
            let base = Color::scheme(name);
            let Rgba { r, g, b, .. } = resolve(&base, cx);
            let (_, _, l) = bo_drawingml::color::rgb_to_hsl(r, g, b);
            // + % lighter, − % darker, as measured on the reference app: how far the steps go
            // depends on how light the colour is.
            let steps: [i32; 5] = if l <= 0.0 {
                [50, 35, 25, 15, 5]
            } else if l < 0.2 {
                [90, 75, 50, 25, 10]
            } else if l >= 1.0 {
                [-5, -15, -25, -35, -50]
            } else if l > 0.8 {
                [-10, -25, -50, -75, -90]
            } else {
                [80, 60, 40, -25, -50]
            };
            let mut colors = vec![read_color(&base, cx)];
            colors.extend(steps.map(|s| {
                let mut c = base.clone();
                let mut push = |name: &str, v: i32| {
                    c.mods.push(ColorMod {
                        name: name.into(),
                        val: Some(v * 1000),
                    });
                };
                push("lumMod", 100 - s.abs());
                if s > 0 {
                    push("lumOff", s);
                }
                read_color(&c, cx)
            }));
            ThemeColumn { colors }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

pub(super) fn color_of(p: &PaintColor) -> R<Color> {
    let mut c = match &p.scheme {
        Some(s)
            if THEME_COLORS.contains(&s.as_str())
                || matches!(
                    s.as_str(),
                    "dk1" | "lt1" | "dk2" | "lt2" | "hlink" | "folHlink"
                ) =>
        {
            Color::scheme(s)
        }
        Some(_) => return refuse("badColor"),
        None => Color::srgb(text::parse_hex(&p.rgb).ok_or(EditError::Refused("badColor"))?),
    };
    let mut push = |name: &str, pct: f64| {
        c.mods.push(ColorMod {
            name: name.into(),
            val: Some((pct.clamp(0.0, 100.0) * PCT).round() as i32),
        });
    };
    if p.scheme.is_some() {
        if let Some(v) = p.lum_mod {
            push("lumMod", v);
        }
        if let Some(v) = p.lum_off {
            push("lumOff", v);
        }
    }
    if p.transparency > 0.0 {
        // §20.1.2.3.1 alpha: opacity.
        push("alpha", 100.0 - p.transparency);
    }
    Ok(c)
}

/// A fill that needs no picture.
pub(super) fn fill_of(p: &PaintFill) -> R<Fill> {
    Ok(match p {
        PaintFill::None => Fill::None,
        PaintFill::Solid { color } => Fill::Solid(color_of(color)?),
        PaintFill::Gradient {
            stops,
            path,
            angle: a,
            rotate,
        } => {
            if !(2..=10).contains(&stops.len()) {
                return refuse("badStops");
            }
            let mut out = stops
                .iter()
                .map(|s| {
                    Ok(GradientStop {
                        pos: (s.pos.clamp(0.0, 100.0) * PCT).round() as i32,
                        color: color_of(&s.color)?,
                    })
                })
                .collect::<R<Vec<_>>>()?;
            out.sort_by_key(|s| s.pos);
            let shade = match path.as_deref() {
                None => GradientShade::Linear {
                    ang: angle(*a),
                    scaled: Some(false),
                },
                Some(p @ ("circle" | "rect" | "shape")) => GradientShade::Path {
                    path: p.into(),
                    fill_to: Some([50_000; 4]),
                },
                Some(_) => return refuse("badPath"),
            };
            Fill::Gradient(GradientFill {
                stops: out,
                shade: Some(shade),
                rot_with_shape: Some(*rotate),
                ..GradientFill::default()
            })
        }
        PaintFill::Pattern { preset, fg, bg } => {
            if preset.is_empty() || !preset.chars().all(|c| c.is_ascii_alphanumeric()) {
                return refuse("badPreset");
            }
            Fill::Pattern(PatternFill {
                preset: Some(preset.clone()),
                fg: Some(color_of(fg)?),
                bg: Some(color_of(bg)?),
            })
        }
        PaintFill::Picture { .. } | PaintFill::Group => return refuse("badFill"),
    })
}

/// Change the selected shapes through `f`, members of groups too; refused when it applies to none.
pub(super) fn each(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    f: &mut impl FnMut(&mut ShapeNode) -> bool,
) -> R<()> {
    fn walk(n: &mut ShapeNode, f: &mut impl FnMut(&mut ShapeNode) -> bool) -> bool {
        let ShapeNode::Group(g) = n else { return f(n) };
        let mut any = false;
        for c in &mut g.children {
            any |= walk(c, f);
        }
        any
    }
    let placed = place_slide(tx.pres, sel.slide);
    let paths: Vec<Vec<usize>> = selected(&placed, &sel.ids)
        .iter()
        .map(|p| p.path.clone())
        .collect();
    let mut any = false;
    for p in paths {
        let mut n = node_clone(tx.pres, sel.slide, &p)?;
        if walk(&mut n, f) {
            tx.replace_node(sel.slide, &p, n)?;
            any = true;
        }
    }
    if any {
        Ok(())
    } else {
        refuse("noSelection")
    }
}

/// Outline and effects apply to these.
pub(super) fn props_of(n: &mut ShapeNode) -> Option<(&mut ShapeProps, Option<&ShapeStyle>)> {
    match n {
        ShapeNode::Shape(s) => Some((&mut s.props, s.style.as_ref())),
        ShapeNode::Picture(p) => Some((&mut p.props, p.style.as_ref())),
        ShapeNode::Connector(c) => Some((&mut c.props, c.style.as_ref())),
        _ => None,
    }
}

pub(super) fn picture_rid(f: Option<&Fill>) -> Option<String> {
    match f {
        Some(Fill::Picture(b)) => b.embed.clone(),
        _ => None,
    }
}

/// The fill `p`; the bytes of a picture become a part related to slide `slide`.
pub(super) fn new_fill(tx: &mut Tx<'_>, slide: usize, p: &PaintFill) -> R<Fill> {
    Ok(match p {
        PaintFill::Picture {
            data,
            tile,
            offsets,
            transparency,
            rotate,
        } => {
            let mut b = picture_blip(&PictureOpts {
                tile: tile.clone(),
                offsets: Some(*offsets),
                transparency: *transparency,
                rotate: Some(*rotate),
            })?;
            if let Some(d) = data {
                b.embed = Some(add_picture(tx, slide, d)?);
            }
            Fill::Picture(b)
        }
        _ => fill_of(p)?,
    })
}

/// Base64 picture bytes as a part of the deck: the id of its relationship from slide `slide`.
pub(super) fn add_picture(tx: &mut Tx<'_>, slide: usize, data: &str) -> R<String> {
    let bytes = crate::picture_tools::decode_data(data).ok_or(EditError::Refused("badImage"))?;
    let (img, ext, mime) =
        crate::picture_tools::drawable(bytes).ok_or(EditError::Refused("badImage"))?;
    let part = add_part(tx, img, ext, mime)?;
    add_rel(tx, slide, &part)
}

/// `setShapeFill`.
pub(super) fn cmd_fill(tx: &mut Tx<'_>, sel: &SlideSel, p: &PaintFill) -> R<()> {
    // Pictures the shapes were filled with: dropped at the end when nothing uses them.
    let mut old: Vec<String> = Vec::new();
    let mut fill = new_fill(tx, sel.slide, p)?;
    let keep = matches!(&fill, Fill::Picture(b) if b.embed.is_none());
    each(tx, sel, &mut |n| {
        let ShapeNode::Shape(s) = n else { return false };
        let was = picture_rid(s.props.fill.as_ref());
        if let Fill::Picture(b) = &mut fill {
            if keep {
                // Only the options of the shape's own picture change.
                if was.is_none() {
                    return false;
                }
                b.embed.clone_from(&was);
            }
        }
        old.extend(was);
        s.props.fill = Some(fill.clone());
        true
    })?;
    for rid in old {
        if rel_part(tx.pres, sel.slide, &rid).is_some() {
            drop_rel_if_unused(tx, sel.slide, &rid)?;
        }
    }
    Ok(())
}

fn one_of(v: Option<&String>, list: &[&str]) -> R<Option<String>> {
    match v {
        Some(s) if !list.contains(&s.as_str()) => refuse("badPreset"),
        v => Ok(v.cloned()),
    }
}

pub(super) const DASHES: [&str; 11] = [
    "solid",
    "dot",
    "dash",
    "lgDash",
    "dashDot",
    "lgDashDot",
    "lgDashDotDot",
    "sysDash",
    "sysDot",
    "sysDashDot",
    "sysDashDotDot",
];
const ENDS: [&str; 6] = ["none", "triangle", "stealth", "diamond", "oval", "arrow"];
const END_SIZES: [&str; 3] = ["sm", "med", "lg"];

/// `p` over line `l`.
pub(super) fn line_patch(p: &PaintLine) -> R<impl Fn(&mut Line)> {
    let fill = match &p.fill {
        Some(f @ (PaintFill::None | PaintFill::Solid { .. } | PaintFill::Gradient { .. })) => {
            Some(fill_of(f)?)
        }
        Some(_) => return refuse("badFill"),
        None => None,
    };
    let w = p
        .width
        .map(|w| (w.clamp(0.0, 1584.0) * EMU_PT).round() as i64);
    let dash = one_of(p.dash.as_ref(), &DASHES)?;
    let compound = one_of(
        p.compound.as_ref(),
        &["sng", "dbl", "thickThin", "thinThick", "tri"],
    )?;
    let cap = one_of(p.cap.as_ref(), &["flat", "sq", "rnd"])?;
    let join = one_of(p.join.as_ref(), &["round", "bevel", "miter"])?;
    let end = |a: &Option<PaintArrow>| -> R<Option<LineEnd>> {
        let Some(a) = a else { return Ok(None) };
        Ok(Some(LineEnd {
            kind: one_of(Some(&a.kind), &ENDS)?,
            w: one_of(Some(&a.w), &END_SIZES)?,
            len: one_of(Some(&a.len), &END_SIZES)?,
        }))
    };
    let (head, tail) = (end(&p.head)?, end(&p.tail)?);
    Ok(move |l: &mut Line| {
        fn put<T: Clone>(to: &mut Option<T>, v: Option<&T>) {
            if v.is_some() {
                *to = v.cloned();
            }
        }
        put(&mut l.fill, fill.as_ref());
        put(&mut l.w, w.as_ref());
        if dash.is_some() {
            // §20.1.8.21 custDash and §20.1.8.48 prstDash are one choice.
            l.extra.retain(|e| e.xml.local() != "custDash");
        }
        put(&mut l.dash, dash.as_ref());
        put(&mut l.cmpd, compound.as_ref());
        put(&mut l.cap, cap.as_ref());
        put(&mut l.join, join.as_ref());
        put(&mut l.head, head.as_ref());
        put(&mut l.tail, tail.as_ref());
    })
}

/// `setShapeLine`.
pub(super) fn cmd_line(tx: &mut Tx<'_>, sel: &SlideSel, p: &PaintLine) -> R<()> {
    let patch = line_patch(p)?;
    each(tx, sel, &mut |n| {
        let Some((props, _)) = props_of(n) else {
            return false;
        };
        patch(props.line.get_or_insert_with(Line::default));
        true
    })
}

/// §20.1.10.53 ST_RectAlignment.
const ALIGNMENTS: [&str; 9] = ["tl", "t", "tr", "l", "ctr", "r", "bl", "b", "br"];

/// The lean of a shadow with the attributes `attrs`: its height differs from its width, or it
/// is skewed.
fn read_perspective(attrs: &[(String, String)]) -> Option<Perspective> {
    let text = |k: &str| attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let num = |k: &str, or: f64| text(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(or);
    let (sx, sy, kx) = (num("sx", 1e5), num("sy", 1e5), num("kx", 0.0));
    ((sx - sy).abs() > 1.0 || kx != 0.0).then(|| Perspective {
        height: sy / PCT,
        skew: kx / 60_000.0,
        align: text("algn").unwrap_or("b").to_owned(),
    })
}

pub(crate) fn put_effect(list: &mut Vec<Effect>, e: &PaintEffect) -> R<()> {
    match e {
        PaintEffect::Shadow {
            inner: true,
            color,
            blur,
            angle: a,
            distance,
            ..
        } => {
            let mut x = XmlElement::new("a:innerShdw");
            x.attrs = [
                ("blurRad", emu(*blur).to_string()),
                ("dist", emu(*distance).to_string()),
                ("dir", angle(*a).to_string()),
            ]
            .map(|(k, v)| (k.to_owned(), v))
            .to_vec();
            x.children
                .push(XmlNode::Element(bo_drawingml::color::write_color(
                    &color_of(color)?,
                )));
            set_effect(list, "a:outerShdw", None);
            set_effect(list, "a:prstShdw", None);
            set_effect(list, "a:innerShdw", Some(x));
        }
        PaintEffect::Shadow {
            inner: false,
            color,
            size,
            blur,
            angle: a,
            distance,
            perspective,
        } => {
            let color = Some(color_of(color)?);
            let mut attrs = Vec::new();
            let mut put = |k: &str, v: f64| attrs.push((k.to_owned(), format!("{}", v.round())));
            let sy = perspective
                .as_ref()
                .map_or(*size, |p| p.height.clamp(-200.0, 200.0));
            if (size - 100.0).abs() > 1e-6 {
                put("sx", size.clamp(1.0, 200.0) * PCT);
            }
            if (sy - 100.0).abs() > 1e-6 {
                put(
                    "sy",
                    if perspective.is_some() {
                        sy
                    } else {
                        sy.clamp(1.0, 200.0)
                    } * PCT,
                );
            }
            let mut align = "ctr";
            if let Some(p) = perspective {
                if !ALIGNMENTS.contains(&p.align.as_str()) {
                    return refuse("badPreset");
                }
                align = &p.align;
                if p.skew != 0.0 {
                    put("kx", p.skew.clamp(-89.0, 89.0) * 60_000.0);
                }
            }
            attrs.push(("algn".into(), align.into()));
            attrs.push(("rotWithShape".into(), "0".into()));
            for old in ["a:innerShdw", "a:outerShdw", "a:prstShdw"] {
                set_effect(list, old, None);
            }
            // §20.1.8.26: after blur, fill overlay, glow and inner shadow.
            let at = list
                .iter()
                .position(|e| match e {
                    Effect::Glow(_) => false,
                    Effect::OuterShadow(_) => true,
                    Effect::Other(x) => !matches!(x.local(), "blur" | "fillOverlay" | "innerShdw"),
                })
                .unwrap_or(list.len());
            list.insert(
                at,
                Effect::OuterShadow(OuterShadow {
                    blur_rad: Some(emu(*blur)),
                    dist: Some(emu(*distance)),
                    dir: Some(angle(*a)),
                    color,
                    attrs,
                }),
            );
        }
        PaintEffect::Glow { color, size } => {
            let color = Some(color_of(color)?);
            set_effect(list, "a:glow", None);
            let at = list
                .iter()
                .position(|e| {
                    !matches!(e, Effect::Other(x) if matches!(x.local(), "blur" | "fillOverlay"))
                })
                .unwrap_or(list.len());
            list.insert(
                at,
                Effect::Glow(Glow {
                    rad: Some(emu(*size)),
                    color,
                    attrs: Vec::new(),
                }),
            );
        }
        PaintEffect::Reflection {
            transparency,
            size,
            blur,
            distance,
        } => {
            let pct = |v: f64| ((v.clamp(0.0, 100.0) * PCT).round() as i64).to_string();
            let mut x = XmlElement::new("a:reflection");
            x.attrs = [
                ("blurRad", emu(*blur).to_string()),
                ("stA", pct(100.0 - transparency)),
                ("endA", "300".into()),
                ("endPos", pct(*size)),
                ("dist", emu(*distance).to_string()),
                ("dir", "5400000".into()),
                ("sy", "-100000".into()),
                ("algn", "bl".into()),
                ("rotWithShape", "0".into()),
            ]
            .map(|(k, v)| (k.to_owned(), v))
            .to_vec();
            set_effect(list, "a:reflection", Some(x));
        }
        PaintEffect::SoftEdge { size } => {
            let mut x = XmlElement::new("a:softEdge");
            x.attrs.push(("rad".into(), emu(*size).to_string()));
            set_effect(list, "a:softEdge", Some(x));
        }
    }
    Ok(())
}

fn effects_cmd(tx: &mut Tx<'_>, sel: &SlideSel, f: impl Fn(&mut Vec<Effect>) -> R<()>) -> R<()> {
    // Checked once: the change itself does not depend on the shape.
    f(&mut Vec::new())?;
    let theme = theme_of(tx.pres, Level::Slide(sel.slide)).cloned();
    each(tx, sel, &mut |n| {
        let Some((props, style)) = props_of(n) else {
            return false;
        };
        // A list of its own replaces the style's: start from that one.
        let list = props
            .effects
            .get_or_insert_with(|| style_effects(style, theme.as_ref()));
        f(list).is_ok()
    })
}

/// `setShapeEffect`.
pub(super) fn cmd_effect(tx: &mut Tx<'_>, sel: &SlideSel, e: &PaintEffect) -> R<()> {
    effects_cmd(tx, sel, |l| put_effect(l, e))
}

/// `clearShapeEffect`.
pub(super) fn cmd_clear_effect(tx: &mut Tx<'_>, sel: &SlideSel, kind: EffectKind) -> R<()> {
    effects_cmd(tx, sel, |l| {
        clear_effect(l, kind);
        Ok(())
    })
}

/// `l` without effects of this kind.
pub(crate) fn clear_effect(l: &mut Vec<Effect>, kind: EffectKind) {
    let names: &[&str] = match kind {
        EffectKind::Shadow => &["a:outerShdw", "a:innerShdw", "a:prstShdw"],
        EffectKind::Reflection => &["a:reflection"],
        EffectKind::Glow => &["a:glow"],
        EffectKind::SoftEdge => &["a:softEdge"],
    };
    for name in names {
        set_effect(l, name, None);
    }
}

pub(super) fn text_of(n: &mut ShapeNode) -> Option<&mut TextBody> {
    match n {
        ShapeNode::Shape(s) => s.text.as_mut(),
        _ => None,
    }
}

/// `setTextPaint`: fill and outline of the text of the selected shapes.
pub(super) fn cmd_text_paint(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    fill: Option<&PaintFill>,
    line: Option<&PaintLine>,
) -> R<()> {
    let fill = fill.map(fill_of).transpose()?;
    let patch = line.map(line_patch).transpose()?;
    each(tx, sel, &mut |n| {
        let Some(tb) = text_of(n) else { return false };
        each_rpr(tb, &mut |rp| {
            if fill.is_some() {
                rp.fill.clone_from(&fill);
            }
            if let Some(p) = &patch {
                p(rp.line.get_or_insert_with(Line::default));
            }
        });
        true
    })
}

/// `setTextBox`.
pub(super) fn cmd_text_box(tx: &mut Tx<'_>, sel: &SlideSel, p: &PaintTextBox) -> R<()> {
    let anchor = one_of(p.anchor.as_ref(), &["t", "ctr", "b"])?;
    let vert = one_of(
        p.vert.as_ref(),
        &["horz", "vert", "vert270", "wordArtVert", "eaVert"],
    )?;
    let autofit = match p.autofit.as_deref() {
        None => None,
        Some("none") => Some(Autofit::None),
        Some("shrink") => Some(Autofit::Normal {
            font_scale: None,
            ln_spc_reduction: None,
        }),
        Some("resize") => Some(Autofit::Shape),
        Some(_) => return refuse("badPreset"),
    };
    each(tx, sel, &mut |n| {
        let ShapeNode::Shape(s) = n else { return false };
        // §19.3.1.51 txBody holds at least one paragraph.
        let tb = s.text.get_or_insert_with(|| TextBody {
            paragraphs: vec![Paragraph::default()],
            ..TextBody::default()
        });
        let b = &mut tb.body_pr;
        if anchor.is_some() {
            b.anchor.clone_from(&anchor);
        }
        if vert.is_some() {
            b.vert.clone_from(&vert);
        }
        if autofit.is_some() {
            b.autofit.clone_from(&autofit);
        }
        if let Some([l, t, r, bottom]) = p.insets {
            b.l_ins = Some(emu(l));
            b.t_ins = Some(emu(t));
            b.r_ins = Some(emu(r));
            b.b_ins = Some(emu(bottom));
        }
        if let Some(n) = p.columns {
            b.num_col = (n > 1).then_some(n.min(16));
        }
        if let Some(g) = p.column_gap {
            b.spc_col = Some(emu(g.clamp(0.0, 1584.0)));
        }
        if let Some(w) = p.wrap {
            b.wrap = Some(if w { "square" } else { "none" }.into());
        }
        true
    })
}

/// The node whose values the pane shows: the first selected shape, or the first member of a group.
pub(super) fn shown<'a>(
    pres: &'a Presentation,
    slide: usize,
    path: &[usize],
) -> Option<&'a ShapeNode> {
    let mut n = ops::node_at(pres, slide, path)?;
    while let ShapeNode::Group(g) = n {
        n = g.children.first()?;
    }
    Some(n)
}
