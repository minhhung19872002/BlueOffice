//! Format Shape › 3-D Format and 3-D Rotation (ECMA-376 Part 1, §20.1.5): bevels, depth,
//! contour and material of §20.1.5.12 `sp3d`, light, angles and perspective of §20.1.5.9
//! `scene3d`. Rotation presets are [`super::effects`]'s.

use super::effects::{push_child, scene3d, set_extra};
use super::geom::EMU_PT;
use super::ops::Tx;
use super::shape_paint::{color_of, each, props_of, read_color, PaintColor};
use super::{refuse, SlideSel, R};
use bo_drawingml::color::{is_color_element, parse_color, write_color, ColorContext};
use bo_drawingml::props::SP_PR;
use bo_model::slide::{ShapeProps, XmlElement, XmlNode};
use serde::{Deserialize, Serialize};

/// §20.1.10.9 ST_BevelPresetType.
const BEVELS: [&str; 12] = [
    "relaxedInset",
    "circle",
    "slope",
    "cross",
    "angle",
    "softRound",
    "convex",
    "coolSlant",
    "divot",
    "riblet",
    "hardEdge",
    "artDeco",
];

/// A name of §20.1.10.9 `ST_BevelPresetType`.
pub(super) fn is_bevel(name: &str) -> bool {
    BEVELS.contains(&name)
}
/// Materials offered of §20.1.10.50 ST_PresetMaterialType.
const MATERIALS: [&str; 11] = [
    "matte",
    "warmMatte",
    "plastic",
    "metal",
    "dkEdge",
    "softEdge",
    "flat",
    "clear",
    "powder",
    "translucentPowder",
    "softmetal",
];
/// Light rigs offered of §20.1.10.30 ST_LightRigType.
const LIGHTS: [&str; 15] = [
    "threePt",
    "balanced",
    "soft",
    "harsh",
    "flood",
    "contrasting",
    "morning",
    "sunrise",
    "sunset",
    "chilly",
    "freezing",
    "flat",
    "twoPt",
    "glow",
    "brightRoom",
];

/// A bevel; `none`: there is none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bevel {
    /// §20.1.10.9 ST_BevelPresetType or `none`.
    pub preset: String,
    /// Points.
    pub width: f64,
    /// Points.
    pub height: f64,
}

/// Depth or contour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    /// `None`: automatic.
    #[serde(default)]
    pub color: Option<PaintColor>,
    /// Points.
    pub size: f64,
}

/// The 3-D look of a shape; in a command, fields left out stay as they are.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ThreeD {
    /// Bevel of the front.
    pub top: Option<Bevel>,
    /// Bevel of the back.
    pub bottom: Option<Bevel>,
    /// Extrusion.
    pub depth: Option<Edge>,
    /// Contour.
    pub contour: Option<Edge>,
    /// §20.1.10.50 ST_PresetMaterialType.
    pub material: Option<String>,
    /// §20.1.10.30 ST_LightRigType.
    pub light: Option<String>,
    /// Turn of the light, degrees.
    pub light_angle: Option<f64>,
    /// About the vertical axis, degrees (`rot@lon`).
    pub x: Option<f64>,
    /// About the horizontal axis (`rot@lat`).
    pub y: Option<f64>,
    /// In the plane of the slide (`rot@rev`).
    pub z: Option<f64>,
    /// Field of view of a perspective camera, degrees (0 in a command: parallel).
    pub perspective: Option<f64>,
}

fn find<'a>(p: &'a ShapeProps, name: &str) -> Option<&'a XmlElement> {
    p.extra.iter().map(|e| &e.xml).find(|x| x.name == name)
}

fn num(e: &XmlElement, k: &str) -> Option<f64> {
    e.attr(k).and_then(|v| v.trim().parse().ok())
}

fn pt(e: &XmlElement, k: &str, or: f64) -> f64 {
    num(e, k).map_or(or, |v| v / EMU_PT)
}

/// What the pane shows of `p`.
pub(super) fn read(p: Option<&ShapeProps>, cx: &ColorContext<'_>) -> ThreeD {
    let sp = p.and_then(|p| find(p, "a:sp3d"));
    let scene = p.and_then(|p| find(p, "a:scene3d"));
    let bevel = |name: &str| {
        // §20.1.5.3 bevelT: 6 points wide and high, a quarter circle, when it says nothing.
        Some(sp.and_then(|s| s.child(name)).map_or_else(
            || Bevel {
                preset: "none".into(),
                width: 0.0,
                height: 0.0,
            },
            |b| Bevel {
                preset: b.attr("prst").unwrap_or("circle").to_owned(),
                width: pt(b, "w", 6.0),
                height: pt(b, "h", 6.0),
            },
        ))
    };
    let edge = |color: &str, size: &str| {
        Some(Edge {
            color: sp
                .and_then(|s| s.child(color))
                .and_then(|c| c.elements().find(|c| is_color_element(&c.name)))
                .and_then(parse_color)
                .map(|c| read_color(&c, cx)),
            size: sp.map_or(0.0, |s| pt(s, size, 0.0)),
        })
    };
    let camera = scene.and_then(|s| s.child("a:camera"));
    let (angles, fov) = bo_pptx::three_d::camera_of(camera);
    let rig = scene.and_then(|s| s.child("a:lightRig"));
    let two = |v: f64| Some((v * 10.0).round() / 10.0);
    ThreeD {
        top: bevel("a:bevelT"),
        bottom: bevel("a:bevelB"),
        depth: edge("a:extrusionClr", "extrusionH"),
        contour: edge("a:contourClr", "contourW"),
        material: Some(
            sp.and_then(|s| s.attr("prstMaterial"))
                .unwrap_or("warmMatte")
                .to_owned(),
        ),
        light: Some(
            rig.and_then(|r| r.attr("rig"))
                .unwrap_or("threePt")
                .to_owned(),
        ),
        light_angle: two(rig
            .and_then(|r| r.child("a:rot"))
            .and_then(|r| num(r, "rev"))
            .unwrap_or(0.0)
            / 60_000.0),
        x: two(angles[1]),
        y: two(angles[0]),
        z: two(angles[2]),
        perspective: fov.and_then(two),
    }
}

fn set_attr(e: &mut XmlElement, k: &str, v: Option<String>) {
    e.attrs.retain(|(n, _)| n != k);
    if let Some(v) = v {
        e.attrs.push((k.to_owned(), v));
    }
}

/// `child` in place of the child of that name, in the order `names` of the schema.
fn set_child(e: &mut XmlElement, name: &str, child: Option<XmlElement>, names: &[&str]) {
    let of = |n: &XmlNode| match n {
        XmlNode::Element(x) => Some(x.name.clone()),
        XmlNode::Text(_) => None,
    };
    e.children.retain(|n| of(n).as_deref() != Some(name));
    let Some(child) = child else { return };
    let rank = |n: &str| names.iter().position(|x| *x == n).unwrap_or(names.len());
    let at = e
        .children
        .iter()
        .position(|n| of(n).is_some_and(|n| rank(&n) > rank(name)))
        .unwrap_or(e.children.len());
    e.children.insert(at, XmlNode::Element(child));
}

fn emu(v: f64) -> String {
    format!("{}", (v.clamp(0.0, 1584.0) * EMU_PT).round() as i64)
}

fn angle(v: f64) -> String {
    format!(
        "{}",
        (v.rem_euclid(360.0) * 60_000.0).round() as i64 % 21_600_000
    )
}

/// §20.1.5.12 CT_Shape3D.
const SP3D: [&str; 5] = [
    "a:bevelT",
    "a:bevelB",
    "a:extrusionClr",
    "a:contourClr",
    "a:extLst",
];

/// `to` applied to the properties of one shape.
pub(super) fn apply(p: &mut ShapeProps, to: &ThreeD) -> R<()> {
    let mut sp = find(p, "a:sp3d")
        .cloned()
        .unwrap_or_else(|| XmlElement::new("a:sp3d"));
    for (name, bevel) in [("a:bevelT", &to.top), ("a:bevelB", &to.bottom)] {
        let Some(b) = bevel else { continue };
        let on = b.preset != "none";
        if on && !is_bevel(&b.preset) {
            return refuse("badPreset");
        }
        let child = on.then(|| {
            let mut x = XmlElement::new(name);
            set_attr(&mut x, "w", Some(emu(b.width)));
            set_attr(&mut x, "h", Some(emu(b.height)));
            set_attr(&mut x, "prst", Some(b.preset.clone()));
            x
        });
        set_child(&mut sp, name, child, &SP3D);
    }
    for (color, size, edge) in [
        ("a:extrusionClr", "extrusionH", &to.depth),
        ("a:contourClr", "contourW", &to.contour),
    ] {
        let Some(e) = edge else { continue };
        set_attr(&mut sp, size, (e.size > 0.0).then(|| emu(e.size)));
        let child = match &e.color {
            Some(c) => {
                let mut x = XmlElement::new(color);
                push_child(&mut x, write_color(&color_of(c)?));
                Some(x)
            }
            None => None,
        };
        set_child(&mut sp, color, child, &SP3D);
    }
    if let Some(m) = &to.material {
        if !MATERIALS.contains(&m.as_str()) {
            return refuse("badPreset");
        }
        set_attr(
            &mut sp,
            "prstMaterial",
            (m != "warmMatte").then(|| m.clone()),
        );
    }
    let had = find(p, "a:scene3d").cloned();
    let solid = !sp.attrs.is_empty() || !sp.children.is_empty();
    // A solid needs a camera and a light to be seen (§20.1.5.9: both are required).
    let mut scene = had.clone().unwrap_or_else(|| scene3d("orthographicFront"));
    let mut turned = false;
    let current = bo_pptx::three_d::camera_of(scene.child("a:camera"));
    for n in &mut scene.children {
        let XmlNode::Element(e) = n else { continue };
        if e.name == "a:camera" {
            if let Some(f) = to.perspective {
                turned = true;
                let was = e.attr("prst").unwrap_or_default().to_ascii_lowercase();
                if f > 0.0 {
                    if !was.contains("perspective") {
                        set_attr(e, "prst", Some("perspectiveFront".into()));
                    }
                    set_attr(e, "fov", Some(angle(f.clamp(0.1, 120.0))));
                } else {
                    set_attr(e, "prst", Some("orthographicFront".into()));
                    set_attr(e, "fov", None);
                }
            }
            if to.x.is_some() || to.y.is_some() || to.z.is_some() || to.perspective.is_some() {
                turned = true;
                let [lat, lon, rev] = current.0;
                // §20.1.5.11 rot.
                let mut rot = XmlElement::new("a:rot");
                set_attr(&mut rot, "lat", Some(angle(to.y.unwrap_or(lat))));
                set_attr(&mut rot, "lon", Some(angle(to.x.unwrap_or(lon))));
                set_attr(&mut rot, "rev", Some(angle(to.z.unwrap_or(rev))));
                set_child(e, "a:rot", Some(rot), &["a:rot"]);
            }
        } else if e.name == "a:lightRig" {
            if let Some(l) = &to.light {
                if !LIGHTS.contains(&l.as_str()) {
                    return refuse("badPreset");
                }
                turned = true;
                set_attr(e, "rig", Some(l.clone()));
            }
            if let Some(a) = to.light_angle {
                turned = true;
                let mut rot = XmlElement::new("a:rot");
                set_attr(&mut rot, "lat", Some("0".into()));
                set_attr(&mut rot, "lon", Some("0".into()));
                set_attr(&mut rot, "rev", Some(angle(a)));
                set_child(e, "a:rot", (a != 0.0).then_some(rot), &["a:rot"]);
            }
        }
    }
    set_extra(&mut p.extra, SP_PR, "a:sp3d", solid.then_some(sp));
    set_extra(
        &mut p.extra,
        SP_PR,
        "a:scene3d",
        (solid || turned || had.is_some()).then_some(scene),
    );
    Ok(())
}

/// `setThreeD`: the 3-D look of the selected shapes.
pub(super) fn cmd_set(tx: &mut Tx<'_>, sel: &SlideSel, to: &ThreeD) -> R<()> {
    // Checked once: the change does not depend on the shape.
    apply(&mut ShapeProps::default(), to)?;
    each(tx, sel, &mut |n| {
        let Some((props, _)) = props_of(n) else {
            return false;
        };
        apply(props, to).is_ok()
    })
}

/// `resetThreeD`: no angles and no perspective (`rotation`), or a flat shape.
pub(super) fn cmd_reset(tx: &mut Tx<'_>, sel: &SlideSel, rotation: bool) -> R<()> {
    each(tx, sel, &mut |n| {
        let Some((props, _)) = props_of(n) else {
            return false;
        };
        if rotation {
            let solid = find(props, "a:sp3d").is_some();
            let front = solid.then(|| scene3d("orthographicFront"));
            set_extra(&mut props.extra, SP_PR, "a:scene3d", front);
        } else {
            set_extra(&mut props.extra, SP_PR, "a:sp3d", None);
        }
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cx_read(p: &ShapeProps) -> ThreeD {
        read(
            Some(p),
            &ColorContext {
                theme: None,
                clr_map: &[],
                ph_clr: None,
            },
        )
    }

    #[test]
    fn a_solid_is_written_in_schema_order_and_read_back() {
        let mut p = ShapeProps::default();
        let to = ThreeD {
            contour: Some(Edge {
                color: Some(PaintColor {
                    rgb: "FFC000".into(),
                    ..PaintColor::default()
                }),
                size: 2.0,
            }),
            top: Some(Bevel {
                preset: "circle".into(),
                width: 13.0,
                height: 10.0,
            }),
            material: Some("metal".into()),
            ..ThreeD::default()
        };
        apply(&mut p, &to).unwrap();
        apply(
            &mut p,
            &ThreeD {
                x: Some(45.0),
                ..ThreeD::default()
            },
        )
        .unwrap();
        let names: Vec<&str> = p.extra.iter().map(|e| e.xml.name.as_str()).collect();
        assert_eq!(names, ["a:scene3d", "a:sp3d"]);
        let got = cx_read(&p);
        assert_eq!(got.top, to.top);
        assert_eq!(got.contour.unwrap().size, 2.0);
        assert_eq!(got.material.as_deref(), Some("metal"));
        assert_eq!((got.x, got.y, got.z), (Some(45.0), Some(0.0), Some(0.0)));
        assert_eq!(got.perspective, None);
        // Perspective keeps the angles, none takes it away again.
        for (f, want) in [(80.0, Some(80.0)), (0.0, None)] {
            let to = ThreeD {
                perspective: Some(f),
                ..ThreeD::default()
            };
            apply(&mut p, &to).unwrap();
            let got = cx_read(&p);
            assert_eq!((got.x, got.perspective), (Some(45.0), want));
        }
    }
}
