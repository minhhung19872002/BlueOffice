//! Picture Format › Picture Styles of slide pictures: Picture Border, Picture Effects, Quick
//! Styles and Artistic Effects. The commands and the presets are those of BlueDoc
//! ([`crate::doc_picstyle`]); here they become the picture's own shape properties (ECMA-376
//! Part 1, §20.1.2.2.24 ln, §20.1.8.26 effectLst, §20.1.5.9 scene3d, §20.1.5.12 sp3d).
//!
//! An artistic effect keeps the original in `a14:imgLayer` and shows a copy drawn with it
//! ([MS-ODRAWXML] 2.3.1), as a removed background does: a picture can have both.
//!
//! One undo step per command, for every selected picture.

use super::effects::{scene3d, set_extra};
use super::ops::Tx;
use super::picture::{
    add_part, add_rel, image_of, picture_at, picture_paths, put, rel_part, unlink_if_unused,
};
use super::shape_paint::{put_effect, style_effects, PaintColor, PaintEffect};
use super::{EditError, Outcome, SlideEditResult, SlideSel, R};
use crate::doc_picstyle::{apply_effect, PicStyleCommand, QUICK_STYLES};
use crate::picture_bg::{self as bg, RemovalSpec};
use crate::picture_tools::PictureCommand;
use crate::{EngineError, Result};
use bo_drawingml::picture::{
    layer_embed, read_artistic, read_background_removal, write_artistic, write_background_removal,
};
use bo_model::picture::FX_MARK;
use bo_model::picture_style::{PicArtistic, PicBevel, PicEffects, PicShadow};
use bo_model::slide::{
    Color, Fill, Geometry, Line, Picture, Presentation, ShapeProps, XmlElement, XmlNode,
};
use bo_pptx::inherit::{theme_of, Level};

const EMU_PT: f64 = 12_700.0;

fn pt(emu: i64) -> f64 {
    emu as f64 / EMU_PT
}

/// `c` with an opacity of `alpha` 1/1000 %.
fn paint_color(c: u32, alpha: i32) -> PaintColor {
    PaintColor {
        rgb: format!("{:06X}", c & 0xFF_FFFF),
        transparency: 100.0 - f64::from(alpha) / 1000.0,
        ..PaintColor::default()
    }
}

fn shadow(s: &PicShadow) -> PaintEffect {
    PaintEffect::Shadow {
        inner: s.inner,
        color: paint_color(s.color, s.alpha),
        size: if s.sx == 0 {
            100.0
        } else {
            f64::from(s.sx) / 1000.0
        },
        blur: pt(s.blur),
        angle: f64::from(s.dir) / 60_000.0,
        distance: pt(s.dist),
        perspective: None,
    }
}

/// The effects of the effect list among `e`.
fn list_effects(e: &PicEffects) -> Vec<PaintEffect> {
    let mut out = Vec::new();
    out.extend(e.glow.as_ref().map(|g| PaintEffect::Glow {
        color: paint_color(g.color, g.alpha),
        size: pt(g.rad),
    }));
    out.extend(e.shadow.as_ref().map(shadow));
    out.extend(e.reflection.as_ref().map(|r| PaintEffect::Reflection {
        transparency: 100.0 - f64::from(r.st_a) / 1000.0,
        size: f64::from(r.end_pos) / 1000.0,
        blur: pt(r.blur),
        distance: pt(r.dist),
    }));
    out.extend(e.soft_edge.map(|r| PaintEffect::SoftEdge { size: pt(r) }));
    out
}

fn is_front(scene: &XmlElement) -> bool {
    scene
        .child("a:camera")
        .is_none_or(|c| c.attr("prst") == Some("orthographicFront") && c.child("a:rot").is_none())
}

/// §20.1.5.2 bevelT of the picture's sp3d; the rest of the element stays.
fn set_bevel(props: &mut ShapeProps, bevel: Option<&PicBevel>) {
    let schema = bo_drawingml::props::SP_PR;
    let mut sp3d = props
        .extra
        .iter()
        .find(|e| e.xml.name == "a:sp3d")
        .map_or_else(|| XmlElement::new("a:sp3d"), |e| e.xml.clone());
    sp3d.children
        .retain(|n| !matches!(n, XmlNode::Element(e) if e.name == "a:bevelT"));
    if let Some(b) = bevel {
        let mut x = XmlElement::new("a:bevelT");
        x.attrs = vec![
            ("w".into(), b.w.to_string()),
            ("h".into(), b.h.to_string()),
            ("prst".into(), b.prst.clone()),
        ];
        // First of CT_Shape3D.
        sp3d.children.insert(0, XmlNode::Element(x));
    }
    let empty = sp3d.attrs.is_empty() && sp3d.elements().next().is_none();
    set_extra(&mut props.extra, schema, "a:sp3d", (!empty).then_some(sp3d));
    let scene = props.extra.iter().find(|e| e.xml.name == "a:scene3d");
    match scene {
        // The bevel is lit by the scene's light.
        None if !empty => set_extra(
            &mut props.extra,
            schema,
            "a:scene3d",
            Some(scene3d("orthographicFront")),
        ),
        Some(s) if empty && is_front(&s.xml) => {
            set_extra(&mut props.extra, schema, "a:scene3d", None);
        }
        _ => {}
    }
}

/// §20.1.5.5 camera of the picture; `None`: seen from the front.
fn set_camera(props: &mut ShapeProps, camera: Option<&str>) {
    let schema = bo_drawingml::props::SP_PR;
    let solid = props.extra.iter().any(|e| e.xml.name == "a:sp3d");
    let scene = match camera {
        Some(c) => Some(scene3d(c)),
        None => solid.then(|| scene3d("orthographicFront")),
    };
    set_extra(&mut props.extra, schema, "a:scene3d", scene);
}

/// §20.1.2.2.24 ln with what `cmd` changes.
fn border(line: &mut Option<Line>, cmd: &PicStyleCommand) -> R<()> {
    match cmd {
        PicStyleCommand::Border(Some(None), _, _) => {
            *line = Some(Line {
                fill: Some(Fill::None),
                ..Line::default()
            });
        }
        PicStyleCommand::Border(color, weight, dash) => {
            let l = drawn(line);
            if let Some(Some(c)) = color {
                l.fill = Some(Fill::Solid(Color::srgb(*c & 0xFF_FFFF)));
            }
            if let Some(w) = weight {
                l.w = Some((w.clamp(0.25, 1584.0) * EMU_PT).round() as i64);
            }
            if let Some(d) = dash {
                l.dash = (d != "solid").then(|| d.clone());
                l.extra.retain(|e| e.xml.name != "a:custDash");
            }
        }
        PicStyleCommand::LineFormat(compound, cap, join) => {
            let ok = |v: &Option<String>, allowed: &[&str]| {
                v.as_ref().is_none_or(|v| allowed.contains(&v.as_str()))
            };
            if !ok(compound, &["sng", "dbl", "thickThin", "thinThick", "tri"])
                || !ok(cap, &["rnd", "sq", "flat"])
                || !ok(join, &["round", "bevel", "miter"])
            {
                return Err(EditError::Refused("badLineFormat"));
            }
            let l = drawn(line);
            for (dst, src) in [
                (&mut l.cmpd, compound),
                (&mut l.cap, cap),
                (&mut l.join, join),
            ] {
                if src.is_some() {
                    dst.clone_from(src);
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// The border, a thin black one when there is none yet.
fn drawn(line: &mut Option<Line>) -> &mut Line {
    let l = line.get_or_insert_with(Line::default);
    if matches!(l.fill, None | Some(Fill::None)) {
        l.fill = Some(Fill::Solid(Color::srgb(0)));
        l.w.get_or_insert(9_525);
    }
    l
}

/// Picture Effects › one `kind` set to `preset`, or `none`.
fn effect(pic: &mut Picture, kind: &str, preset: &str) -> R<()> {
    let fx = apply_effect(kind, preset, None)
        .map_err(|e| {
            EditError::Refused(if e == "badKind" {
                "badKind"
            } else {
                "badPreset"
            })
        })?
        .unwrap_or_default();
    let all = kind == "preset";
    let local: &[&str] = match kind {
        "shadow" => &["outerShdw", "innerShdw", "prstShdw"],
        "reflection" => &["reflection"],
        "glow" => &["glow"],
        "softEdge" => &["softEdge"],
        _ => &[],
    };
    if all || !local.is_empty() {
        let list = pic.props.effects.get_or_insert_with(Vec::new);
        if all {
            list.clear();
        } else {
            list.retain(|e| !local.contains(&effect_name(e)));
        }
        for e in list_effects(&fx) {
            put_effect(list, &e)?;
        }
    }
    if all || kind == "bevel" {
        set_bevel(&mut pic.props, fx.bevel.as_ref());
    }
    if all || kind == "rotation" {
        set_camera(&mut pic.props, fx.camera.as_deref());
    }
    Ok(())
}

fn effect_name(e: &bo_model::slide::Effect) -> &str {
    use bo_model::slide::Effect;
    match e {
        Effect::OuterShadow(_) => "outerShdw",
        Effect::Glow(_) => "glow",
        Effect::Other(x) => x.local(),
    }
}

/// Quick Styles entry `i`: border, effects and crop shape at once.
fn quick(pic: &mut Picture, i: usize) -> R<()> {
    let (color, width, sh, rf, soft, bevel, camera, shape) =
        *QUICK_STYLES.get(i).ok_or(EditError::Refused("badPreset"))?;
    effect(pic, "preset", "none")?;
    let soft = soft.map(|v| v.to_string());
    for (kind, preset) in [
        ("shadow", sh),
        ("reflection", rf),
        ("softEdge", soft.as_deref()),
        ("bevel", bevel),
        ("rotation", camera),
    ] {
        if let Some(p) = preset {
            effect(pic, kind, p)?;
        }
    }
    border(
        &mut pic.props.line,
        &PicStyleCommand::Border(Some(color), Some(width), Some("solid".into())),
    )?;
    // §20.1.9.18 prstGeom.
    pic.props.geometry = Some(Geometry::Preset {
        name: shape.unwrap_or("rect").to_owned(),
        av: vec![],
    });
    Ok(())
}

/// Relationship id and bytes of the original of a picture shown as a copy drawn with an
/// artistic effect or without its background; `None` when the picture is its own original,
/// or the original is of a kind BlueOffice does not decode.
pub(super) fn original_of(
    pres: &Presentation,
    slide: usize,
    pic: &Picture,
) -> Option<(String, Vec<u8>)> {
    let rid = layer_embed(&pic.blip.blip_children)?;
    let data = pres.part_data(&rel_part(pres, slide, &rid)?)?.to_vec();
    bg::removable(&data).then_some((rid, data))
}

/// The copy of `original` a picture shows: without its background, then with its effect.
pub(super) fn draw_layer(
    original: &[u8],
    removal: Option<&RemovalSpec>,
    art: Option<&PicArtistic>,
) -> Option<Vec<u8>> {
    let cut = match removal {
        Some(s) => Some(bg::remove(original, s)?),
        None => None,
    };
    let Some(a) = art else { return cut };
    let id = format!("{FX_MARK}art={}@{}", a.name, a.amount());
    bo_raster::picfx::derive_id_png(cut.as_deref().unwrap_or(original), &id)
}

/// The picture its artistic effect is drawn on: the original, without its background when that
/// was removed.
pub(super) fn before_effect(pres: &Presentation, slide: usize, pic: &Picture) -> Option<Vec<u8>> {
    let Some((_, original)) = original_of(pres, slide, pic) else {
        return image_of(pres, slide, pic).map(|(_, d)| d);
    };
    let removal = read_background_removal(&pic.blip.blip_children)
        .map(|(_, s)| RemovalSpec::from_settings(&s));
    draw_layer(&original, removal.as_ref(), None).or(Some(original))
}

/// Artistic Effects › `name` or `none`; the new picture part goes to `fresh`.
fn artistic(
    tx: &mut Tx<'_>,
    slide: usize,
    pic: &mut Picture,
    name: &str,
    fresh: &mut Vec<String>,
) -> R<()> {
    let art = match name {
        "none" => None,
        n => Some(PicArtistic::preset(n).ok_or(EditError::Refused("badEffect"))?),
    };
    let children = &pic.blip.blip_children;
    if art.is_none() && read_artistic(children).is_none() {
        return Ok(());
    }
    let shown = pic
        .blip
        .embed
        .clone()
        .ok_or(EditError::Refused("noPicture"))?;
    let removal = read_background_removal(children).map(|(_, s)| RemovalSpec::from_settings(&s));
    let kept = original_of(tx.pres, slide, pic);
    let (layer, original) = match kept {
        Some(k) => k,
        // An original that cannot be drawn is not given up for an effect.
        None if layer_embed(children).is_some() => return Err(EditError::Refused("badImage")),
        None => {
            let (_, d) = image_of(tx.pres, slide, pic).ok_or(EditError::Refused("noPicture"))?;
            (shown.clone(), d)
        }
    };
    if art.is_none() && removal.is_none() {
        pic.blip.embed = Some(layer.clone());
    } else {
        let png = draw_layer(&original, removal.as_ref(), art.as_ref())
            .ok_or(EditError::Refused("badImage"))?;
        let part = add_part(tx, png, "png", "image/png")?;
        fresh.push(part.clone());
        pic.blip.embed = Some(add_rel(tx, slide, &part)?);
    }
    write_artistic(
        &mut pic.blip.blip_children,
        art.as_ref().map(|a| (layer.as_str(), a)),
    );
    Ok(())
}

/// The original again, without effect and with its background (Reset Picture): the
/// relationship of the copy that was shown, when there was one.
pub(super) fn restore_original(
    pres: &Presentation,
    slide: usize,
    pic: &mut Picture,
) -> Option<String> {
    let (rid, _) = original_of(pres, slide, pic)?;
    let copy = pic.blip.embed.replace(rid);
    write_artistic(&mut pic.blip.blip_children, None);
    write_background_removal(&mut pic.blip.blip_children, None);
    copy
}

/// The picture without a style (Reset Picture).
pub(super) fn clear_style(props: &mut ShapeProps) {
    props.line = None;
    props.effects = None;
    props
        .extra
        .retain(|e| !matches!(e.xml.name.as_str(), "a:scene3d" | "a:sp3d"));
}

fn run(tx: &mut Tx<'_>, sel: &SlideSel, cmd: &PicStyleCommand, fresh: &mut Vec<String>) -> R<()> {
    let paths = picture_paths(tx.pres, sel);
    if paths.is_empty() {
        return Err(EditError::Refused("noPicture"));
    }
    let theme = theme_of(tx.pres, Level::Slide(sel.slide)).cloned();
    for p in paths {
        let mut pic = picture_at(tx.pres, sel.slide, &p)?;
        let shown = pic.blip.embed.clone();
        // An effect list of its own replaces the style's (§20.1.4.2.8 effectRef).
        if matches!(cmd, PicStyleCommand::Effect(..)) && pic.props.effects.is_none() {
            pic.props.effects = Some(style_effects(pic.style.as_ref(), theme.as_ref()));
        }
        match cmd {
            PicStyleCommand::Border(..) | PicStyleCommand::LineFormat(..) => {
                border(&mut pic.props.line, cmd)?;
            }
            PicStyleCommand::Effect(kind, preset) => effect(&mut pic, kind, preset)?,
            PicStyleCommand::Quick(i) => quick(&mut pic, *i)?,
            PicStyleCommand::Artistic(name) => artistic(tx, sel.slide, &mut pic, name, fresh)?,
        }
        let now = pic.blip.embed.clone();
        put(tx, sel.slide, &p, pic)?;
        // The copy shown before, when nothing uses it any more.
        if let Some(old) = shown.filter(|o| Some(o) != now.as_ref()) {
            unlink_if_unused(tx, sel.slide, &old)?;
        }
    }
    Ok(())
}

impl crate::Engine {
    /// Run a picture style command on the selected pictures of the current slide.
    pub fn slide_picture_style(&mut self, cmd: &PicStyleCommand) -> Result<SlideEditResult> {
        let mut out = Outcome::default();
        let mut fresh = Vec::new();
        {
            let pres = self.pres.as_mut().ok_or(EngineError::NoDocument)?;
            let ed = &mut self.slides;
            ed.clamp(pres);
            ed.text = None;
            ed.table = None;
            ed.mutate(pres, &mut out, |tx, sel| run(tx, sel, cmd, &mut fresh));
        }
        // New picture parts may reuse a name dropped by an undo: draw them afresh.
        for f in &fresh {
            self.images.remove(f);
        }
        let r = self.finish_slide_command(out)?;
        let info = self.slide_picture_command(PictureCommand::PictureInfo)?;
        Ok(SlideEditResult {
            picture: info.picture,
            ..r
        })
    }
}
