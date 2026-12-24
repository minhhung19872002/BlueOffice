//! 3-D properties of a shape (ECMA-376 Part 1, §20.1.5 "3-D properties"), read into the camera, solid
//! and look that [`crate::mesh3d`] draws as a real extruded and bevelled solid:
//!
//! * the camera (§20.1.5.5 `camera`, preset names of §20.1.10.47 `ST_PresetCameraType`, explicit
//!   §20.1.5.11 `rot`, `fov` for the perspective presets) becomes a view rotation (orthographic,
//!   oblique / cabinet, or perspective);
//! * the extrusion (§20.1.5.9 `sp3d@extrusionH`, `extrusionClr`), the top bevel (§20.1.5.2 `bevelT` with
//!   `w`, `h`, `prst`) and the contour (`contourW`, `contourClr`) become the solid;
//! * the light rig direction (§20.1.5.10 `lightRig@dir`) and the material (§20.1.10.51
//!   `ST_PresetMaterialType`) become a light vector and a specular term.
//!
//! The specification only names the camera presets and materials: the angles and fields of view are
//! those measured on the reference app, the specular strengths are chosen so that the family reads right.
//! The XML stays untouched in `extra` (lossless round trip).

use bo_model::slide::{Color, Extra, XmlElement};

use crate::mesh3d::{View, V3};

/// How a 3-D shape is drawn (local shape coordinates, points).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Solid {
    /// Camera rotation (view space: x right, y down, z towards the viewer).
    pub view: View,
    /// Field of view of a perspective camera (degrees).
    pub fov: Option<f64>,
    /// `extrusionH` (points).
    pub depth: f64,
    /// `contourW` (points).
    pub contour: f64,
    /// `bevelT` width, height (points) and preset.
    pub bevel: Option<(f64, f64, String)>,
    /// `bevelB` width, height (points) and preset.
    pub bevel_bottom: Option<(f64, f64, String)>,
    /// `extrusionClr`.
    pub extrusion_color: Option<Color>,
    /// `contourClr`.
    pub contour_color: Option<Color>,
    /// Direction towards the light (view space, unit).
    pub light: V3,
    /// Specular strength and exponent of the material (0: matte).
    pub specular: (f64, f64),
    /// What the light rig does to the front face.
    pub lit: Lit,
    /// Powder on a plain colour shines a quarter of white more than on a picture (measured).
    pub powder: bool,
}

/// A face seen from the front under a light rig: each channel times `gain`, plus `shine` (0..=1
/// of white); `alpha` is the opacity of the material.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Lit {
    pub gain: [f64; 3],
    pub shine: f64,
    pub alpha: f64,
}

impl Lit {
    /// Nothing changes.
    pub const NONE: Lit = Lit {
        gain: [1.0; 3],
        shine: 0.0,
        alpha: 1.0,
    };

    /// §20.1.10.30 ST_LightRigType on a §20.1.10.50 ST_PresetMaterialType, measured on the
    /// reference app with grey faces of 64, 128 and 192 seen from the front: the same for shapes and
    /// pictures and for every `dir` and rotation of the rig. A turned face catches single lamps:
    /// [`matte_shine`] has that for the default material and rig, the others are not modelled.
    pub fn of(rig: &str, material: &str) -> Lit {
        let gain = match rig {
            "threePt" => [1.039; 3],
            "twoPt" => [0.984; 3],
            "soft" => [0.969; 3],
            "harsh" => [0.834; 3],
            "balanced" => [0.953; 3],
            "flood" => [0.859; 3],
            "morning" => [0.875, 0.85, 0.766],
            "sunrise" => [0.844, 0.787, 0.662],
            "sunset" => [0.859, 0.694, 0.537],
            "chilly" => [1.0, 0.991, 1.047],
            "freezing" => [0.672, 0.75, 0.875],
            _ => [1.0; 3],
        };
        // Highlight in 1/255: warm matte, plastic, metal, soft metal, powder.
        let shine = match rig {
            "threePt" => [5.0, 2.0, 3.0, 14.0, 47.0],
            "twoPt" => [6.0, 3.0, 4.0, 16.0, 35.0],
            "soft" => [2.0, 1.0, 1.0, 6.0, 25.0],
            "harsh" => [0.0, 0.0, 0.0, 0.0, 16.0],
            "balanced" => [7.0, 4.0, 5.0, 17.0, 43.0],
            "flood" => [0.0, 0.0, 0.0, 0.0, 22.0],
            "contrasting" | "morning" | "glow" => [0.0, 0.0, 0.0, 0.0, 4.0],
            "sunrise" | "sunset" | "freezing" => [0.0, 0.0, 0.0, 0.0, 3.0],
            "chilly" => [0.0, 0.0, 0.0, 0.0, 2.0],
            "flat" => [0.0, 0.0, 0.0, 0.0, 27.0],
            "brightRoom" => [0.0, 0.0, 0.0, 0.0, 20.0],
            _ => [0.0; 5],
        };
        let (shine, alpha) = match material {
            // Not lit at all.
            "flat" => return Lit::NONE,
            "warmMatte" => (shine[0], 1.0),
            "plastic" => (shine[1], 1.0),
            "metal" => (shine[2], 1.0),
            "softmetal" => (shine[3], 1.0),
            "powder" => (shine[4], 1.0),
            "translucentPowder" => (shine[4], 0.7),
            "clear" => (0.0, 0.1),
            _ => (0.0, 1.0),
        };
        Lit {
            gain,
            shine: shine / 255.0,
            alpha,
        }
    }
}

impl Solid {
    /// Linear map `[a, b, c, d]` of the front face, (x, y) → (a·x + c·y, b·x + d·y) about the centre
    /// (the orthographic projection of the plane z = 0).
    pub fn face(&self) -> [f64; 4] {
        let m = &self.view.m;
        [m[0][0], m[1][0], m[0][1], m[1][1]]
    }

    /// The view of the shape. A perspective camera stands where its field of view spans
    /// [`SPAN`], however large the shape or the slide.
    pub fn view(&self) -> View {
        let mut v = self.view;
        if let Some(fov) = self.fov.filter(|f| *f > 1.0 && *f < 179.0) {
            v.eye = Some(SPAN / 2.0 / libm::tan((fov / 2.0).to_radians()));
        }
        v
    }
}

/// Width (points) a perspective camera sees at the front face, measured on the reference app: the
/// same on slides of every size, for fields of view of 45° and 80°.
const SPAN: f64 = 914.4;

/// Screen direction (y down) of a §20.1.10.29 ST_LightRigDirection.
fn light_dir(dir: &str) -> (f64, f64) {
    let (x, y): (f64, f64) = match dir {
        "tl" => (-1.0, -1.0),
        "tr" => (1.0, -1.0),
        "l" => (-1.0, 0.0),
        "r" => (1.0, 0.0),
        "bl" => (-1.0, 1.0),
        "b" => (0.0, 1.0),
        "br" => (1.0, 1.0),
        _ => (0.0, -1.0),
    };
    let n = (x * x + y * y).sqrt();
    (x / n, y / n)
}

const EMU_PT: f64 = 12_700.0;

fn find<'a>(extra: &'a [Extra], name: &str) -> Option<&'a XmlElement> {
    extra.iter().map(|e| &e.xml).find(|x| x.name == name)
}

fn emu(el: &XmlElement, attr: &str, default: f64) -> f64 {
    el.attr(attr)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .map_or(default, |v| v / EMU_PT)
}

fn color_in(el: Option<&XmlElement>) -> Option<Color> {
    el?.elements()
        .find(|c| bo_drawingml::color::is_color_element(&c.name))
        .and_then(bo_drawingml::color::parse_color)
}

/// Camera of a §20.1.10.47 preset: `Oblique(dx, dy)` (front face unturned; how far the back is
/// drawn per point of depth) or `Turned` by §20.1.5.11 rot (`lat`, `lon`, `rev` in degrees).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Camera {
    Front,
    Oblique(f64, f64),
    Turned([f64; 3]),
}

/// `lat`, `lon` and `rev` (degrees) of the turned camera presets, measured on the reference app;
/// a preset that mirrors another (`…Right…` / `…Left…`) has `lon` and `rev` the other way round.
const TURNED: &[(&str, [f64; 3])] = &[
    ("isometrictopup", [-35.396, -45.281, 60.162]),
    ("isometrictopdown", [-35.396, 45.281, -60.162]),
    ("isometricbottomup", [35.396, 45.281, 60.162]),
    ("isometricbottomdown", [35.396, -45.281, -60.162]),
    ("isometricleftup", [-35.0, 45.0, 0.0]),
    ("isometricleftdown", [35.0, 45.0, 0.0]),
    ("isometricrightup", [35.0, -45.0, 0.0]),
    ("isometricrightdown", [-35.0, -45.0, 0.0]),
    ("isometricoffaxis1left", [18.0, 64.0, 0.0]),
    ("isometricoffaxis1right", [18.0, -26.0, 0.0]),
    ("isometricoffaxis1top", [-58.738, -53.454, 57.643]),
    ("isometricoffaxis2left", [18.0, 26.0, 0.0]),
    ("isometricoffaxis2right", [18.0, -64.0, 0.0]),
    ("isometricoffaxis2top", [-58.738, 53.454, -57.643]),
    ("isometricoffaxis3left", [-18.0, 64.0, 0.0]),
    ("isometricoffaxis3right", [-18.0, -26.0, 0.0]),
    ("isometricoffaxis3bottom", [58.738, -53.454, -57.643]),
    ("isometricoffaxis4left", [-18.0, 26.0, 0.0]),
    ("isometricoffaxis4right", [-18.0, -64.0, 0.0]),
    ("isometricoffaxis4bottom", [58.738, 53.454, 57.643]),
    ("perspectiveleft", [0.0, 20.0, 0.0]),
    ("perspectiveright", [0.0, -20.0, 0.0]),
    ("perspectiveabove", [-20.0, 0.0, 0.0]),
    ("perspectivebelow", [20.0, 0.0, 0.0]),
    ("perspectiveaboveleftfacing", [39.306, 14.338, -18.876]),
    ("perspectiveaboverightfacing", [39.306, -14.338, 18.876]),
    ("perspectivecontrastingleftfacing", [10.396, 43.939, -3.554]),
    (
        "perspectivecontrastingrightfacing",
        [10.396, -43.939, 3.554],
    ),
    ("perspectiveheroicleftfacing", [-11.016, 14.293, 2.627]),
    ("perspectiveheroicrightfacing", [-11.016, -14.293, -2.627]),
    (
        "perspectiveheroicextremeleftfacing",
        [8.122, 34.461, -2.909],
    ),
    (
        "perspectiveheroicextremerightfacing",
        [8.122, -34.461, 2.909],
    ),
    ("perspectiverelaxed", [-50.44, 0.0, 0.0]),
    ("perspectiverelaxedmoderately", [-35.156, 0.0, 0.0]),
];

/// Highlight in 1/255 of a warm matte face under the three-point rig, by camera: it depends on
/// where the face looks, not on the way it is turned there (measured on every preset).
const MATTE_SHINE: &[(&str, f64)] = &[
    ("obliquetopleft", 1.0),
    ("obliquetop", 2.0),
    ("obliquetopright", 1.0),
    ("obliqueleft", 1.0),
    ("obliqueright", 9.0),
    ("obliquebottomleft", 9.0),
    ("obliquebottom", 27.0),
    ("obliquebottomright", 27.0),
    ("orthographicfront", 5.0),
    ("isometrictopup", 2.0),
    ("isometrictopdown", 53.0),
    ("isometricbottomup", 0.0),
    ("isometricbottomdown", 16.0),
    ("isometricleftup", 53.0),
    ("isometricleftdown", 0.0),
    ("isometricrightup", 16.0),
    ("isometricrightdown", 2.0),
    ("isometricoffaxis1left", 0.0),
    ("isometricoffaxis1right", 4.0),
    ("isometricoffaxis1top", 3.0),
    ("isometricoffaxis2left", 0.0),
    ("isometricoffaxis2right", 1.0),
    ("isometricoffaxis2top", 33.0),
    ("isometricoffaxis3left", 6.0),
    ("isometricoffaxis3right", 4.0),
    ("isometricoffaxis3bottom", 30.0),
    ("isometricoffaxis4left", 44.0),
    ("isometricoffaxis4right", 0.0),
    ("isometricoffaxis4bottom", 4.0),
    ("perspectivefront", 6.0),
    ("perspectiveleft", 9.0),
    ("perspectiveright", 1.0),
    ("perspectiveabove", 34.0),
    ("perspectivebelow", 3.0),
    ("perspectiveaboveleftfacing", 9.0),
    ("perspectiveaboverightfacing", 22.0),
    ("perspectivecontrastingleftfacing", 1.0),
    ("perspectivecontrastingrightfacing", 1.0),
    ("perspectiveheroicleftfacing", 27.0),
    ("perspectiveheroicrightfacing", 7.0),
    ("perspectiveheroicextremeleftfacing", 2.0),
    ("perspectiveheroicextremerightfacing", 1.0),
    ("perspectiverelaxed", 60.0),
    ("perspectiverelaxedmoderately", 60.0),
];

/// [`MATTE_SHINE`] of a camera; one with angles of its own takes the preset that looks nearest.
fn matte_shine(prst: &str, angles: [f64; 3], turned: bool) -> f64 {
    let n = prst.to_ascii_lowercase();
    let of = |name: &str| {
        MATTE_SHINE
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| *v)
    };
    let own = match preset(prst) {
        Camera::Turned(a) => a,
        _ => [0.0; 3],
    };
    let same = |a: [f64; 3], b: [f64; 3]| {
        (0..3).all(|i| ((a[i] - b[i] + 180.0).rem_euclid(360.0) - 180.0).abs() < 0.1)
    };
    if !turned || same(own, angles) {
        if let Some(v) = of(&n) {
            return v;
        }
    }
    // The normal of the face for `lat` and `lon`.
    let normal = |a: [f64; 3]| {
        let (lat, lon) = (a[0].to_radians(), a[1].to_radians());
        [lat.cos() * lon.sin(), lat.sin(), lat.cos() * lon.cos()]
    };
    let to = normal(angles);
    let front = ("orthographicfront", [0.0; 3]);
    TURNED
        .iter()
        .chain(std::iter::once(&front))
        .map(|(k, a)| {
            (
                *k,
                normal(*a).iter().zip(to).map(|(x, y)| x * y).sum::<f64>(),
            )
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .and_then(|(k, _)| of(k))
        .unwrap_or(0.0)
}

fn preset(name: &str) -> Camera {
    let n = name.to_ascii_lowercase();
    if let Some((_, a)) = TURNED.iter().find(|(k, _)| *k == n) {
        return Camera::Turned(*a);
    }
    let side = |up: &str, down: &str| -> f64 {
        if n.contains(up) {
            -1.0
        } else if n.contains(down) {
            1.0
        } else {
            0.0
        }
    };
    let (dx, dy) = (side("left", "right"), side("top", "bottom"));
    // Measured: the back moves by this much per point of depth, on each axis.
    let share = match (n.starts_with("legacy"), n.contains("perspective")) {
        (true, true) => 0.15,
        // The old oblique cameras draw the depth half length in every direction.
        (true, false) if dx == 0.0 || dy == 0.0 => 0.5,
        _ => 0.5 * std::f64::consts::FRAC_1_SQRT_2,
    };
    if (n.contains("oblique") || n.starts_with("legacy")) && (dx != 0.0 || dy != 0.0) {
        return Camera::Oblique(dx * share, dy * share);
    }
    Camera::Front
}

/// `lat`, `lon` and `rev` in degrees (0 to 360) and the field of view of a perspective camera:
/// the element's own (§20.1.5.11 rot, `fov`), else its preset's.
pub fn camera_of(camera: Option<&XmlElement>) -> ([f64; 3], Option<f64>) {
    let prst = camera
        .and_then(|c| c.attr("prst"))
        .unwrap_or("orthographicFront");
    let deg = |e: &XmlElement, a: &str| {
        e.attr(a)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .map(|v| v / 60_000.0)
    };
    let angles = match (camera.and_then(|c| c.child("a:rot")), preset(prst)) {
        (Some(r), _) => ["lat", "lon", "rev"].map(|a| deg(r, a).unwrap_or(0.0)),
        (None, Camera::Turned(a)) => a,
        (None, _) => [0.0; 3],
    };
    let n = prst.to_ascii_lowercase();
    // §20.1.5.5 camera@fov; the presets' own is 45 degrees, 80 of the extreme ones.
    let fov = (n.contains("perspective") && !n.starts_with("legacy")).then(|| {
        camera
            .and_then(|c| deg(c, "fov"))
            .unwrap_or(if n.contains("extreme") { 80.0 } else { 45.0 })
    });
    (angles.map(|v| v.rem_euclid(360.0)), fov)
}

/// Towards the light for a §20.1.10.29 ST_LightRigDirection: from that side, 30° off the front.
fn light_vector(dir: &str) -> V3 {
    let (x, y) = light_dir(dir);
    let (x, y, z) = (x * 0.5, y * 0.5, 0.866);
    let n = (x * x + y * y + z * z).sqrt();
    [x / n, y / n, z / n]
}

/// Specular strength and exponent of a §20.1.10.51 ST_PresetMaterialType.
fn specular(material: &str) -> (f64, f64) {
    match material {
        "matte" | "warmMatte" | "flat" | "powder" | "translucentPowder" | "legacyMatte"
        | "legacyWireframe" => (0.0, 1.0),
        "metal" | "legacyMetal" => (0.55, 12.0),
        "softmetal" => (0.35, 8.0),
        "plastic" | "legacyPlastic" => (0.4, 24.0),
        _ => (0.25, 16.0),
    }
}

/// What the light rig does to a front face, from the `spPr` children `extra`: also where the shape
/// stays flat ([`solid_of`] is `None`) — a scene of a front camera and a rig alone lights fill and
/// line, not the text (measured).
pub(crate) fn light_of(extra: &[Extra]) -> Lit {
    let scene = find(extra, "a:scene3d");
    let Some(rig) = scene
        .and_then(|s| s.child("a:lightRig"))
        .and_then(|r| r.attr("rig"))
    else {
        return Lit::NONE;
    };
    let sp3d = find(extra, "a:sp3d");
    let material = sp3d
        .and_then(|s| s.attr("prstMaterial"))
        .unwrap_or("warmMatte");
    let mut lit = Lit::of(rig, material);
    if rig == "threePt" && material == "warmMatte" {
        let camera = scene.and_then(|s| s.child("a:camera"));
        let prst = camera
            .and_then(|c| c.attr("prst"))
            .unwrap_or("orthographicFront");
        let (angles, _) = camera_of(camera);
        let turned = angles.iter().any(|a| *a != 0.0);
        lit.shine = matte_shine(prst, angles, turned) / 255.0;
    }
    lit
}

impl Lit {
    /// `c` on the lit face.
    pub fn color(&self, c: bo_render::Rgba) -> bo_render::Rgba {
        let ch = |v: u8, gain: f64| {
            (f64::from(v) * gain + self.shine * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        bo_render::Rgba(
            ch(c.0, self.gain[0]),
            ch(c.1, self.gain[1]),
            ch(c.2, self.gain[2]),
            (f64::from(c.3) * self.alpha).round() as u8,
        )
    }

    /// The colours of what was drawn of a flat shape, lit.
    pub fn apply(&self, drawn: &mut [bo_render::Command]) {
        use bo_render::{Command, Paint};
        if *self == Lit::NONE {
            return;
        }
        for c in drawn {
            match c {
                Command::Path { fill, stroke, .. } => {
                    match fill {
                        Some(Paint::Solid { color }) => *color = self.color(*color),
                        Some(Paint::Linear { stops, .. } | Paint::Radial { stops, .. }) => {
                            for s in stops {
                                s.color = self.color(s.color);
                            }
                        }
                        _ => {}
                    }
                    if let Some(s) = stroke {
                        s.color = self.color(s.color);
                    }
                }
                Command::FillRect { color, .. } => *color = self.color(*color),
                _ => {}
            }
        }
    }
}

/// The 3-D drawing of a shape whose `spPr` children are `extra`, or `None` when it would look flat
/// (no turned or oblique camera, no extrusion, bevel or contour).
pub(crate) fn solid_of(extra: &[Extra]) -> Option<Solid> {
    let scene = find(extra, "a:scene3d");
    let sp3d = find(extra, "a:sp3d");
    let camera = scene.and_then(|s| s.child("a:camera"));
    let prst = camera
        .and_then(|c| c.attr("prst"))
        .unwrap_or("orthographicFront");
    let (angles, fov) = camera_of(camera);
    let cam = match preset(prst) {
        c if angles.iter().all(|a| *a == 0.0) => match c {
            Camera::Turned(_) => Camera::Front,
            c => c,
        },
        _ => Camera::Turned(angles),
    };
    let depth = sp3d.map_or(0.0, |s| emu(s, "extrusionH", 0.0));
    let contour = sp3d.map_or(0.0, |s| emu(s, "contourW", 0.0));
    // §20.1.5.2 bevelT: default 76200 EMU (6 pt) wide and high, circle profile, when present.
    let bevel_of = |name: &str| {
        sp3d.and_then(|s| s.child(name)).map(|b| {
            (
                emu(b, "w", 6.0),
                emu(b, "h", 6.0),
                b.attr("prst").unwrap_or("circle").to_owned(),
            )
        })
    };
    let bevel = bevel_of("a:bevelT");
    // §20.1.5.1 bevelB: the same on the back.
    let bevel_bottom = bevel_of("a:bevelB");
    if cam == Camera::Front && depth == 0.0 && contour == 0.0 && bevel.is_none() {
        return None;
    }
    let view = match cam {
        Camera::Front => View::turned(0.0, 0.0, 0.0),
        Camera::Oblique(dx, dy) => View::oblique(dx, dy),
        // A positive `lon` shows the right side, a positive `rev` turns anticlockwise.
        Camera::Turned([lat, lon, rev]) => View::turned(lat, -lon, -rev),
    };
    let rig = scene.and_then(|s| s.child("a:lightRig"));
    let material = sp3d
        .and_then(|s| s.attr("prstMaterial"))
        .unwrap_or("warmMatte");
    Some(Solid {
        view,
        fov,
        depth,
        contour,
        bevel,
        bevel_bottom,
        extrusion_color: color_in(sp3d.and_then(|s| s.child("a:extrusionClr"))),
        contour_color: color_in(sp3d.and_then(|s| s.child("a:contourClr"))),
        light: light_vector(rig.and_then(|r| r.attr("dir")).unwrap_or("t")),
        specular: specular(material),
        lit: light_of(extra),
        powder: material == "powder",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extra(xml: &str) -> Vec<Extra> {
        let el = bo_drawingml::dom::parse(xml.as_bytes(), "/t.xml").unwrap();
        el.elements()
            .map(|e| Extra {
                key: 0,
                xml: e.clone(),
            })
            .collect()
    }

    const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;

    #[test]
    fn the_highlight_follows_the_direction_of_the_face() {
        let shine = |camera: &str, rig: &str| {
            let xml = format!(
                "<p:spPr {NS} xmlns:p=\"p\"><a:scene3d>{camera}<a:lightRig rig=\"{rig}\" dir=\"t\"/></a:scene3d><a:sp3d extrusionH=\"100000\"/></p:spPr>"
            );
            (solid_of(&extra(&xml)).unwrap().lit.shine * 255.0).round()
        };
        let of = |prst: &str| shine(&format!("<a:camera prst=\"{prst}\"/>"), "threePt");
        assert_eq!(of("orthographicFront"), 5.0);
        assert_eq!(of("isometricLeftDown"), 0.0);
        // Looking the same way, turned differently.
        assert_eq!(of("isometricLeftUp"), 53.0);
        assert_eq!(of("isometricTopDown"), 53.0);
        // Angles of its own: near isometricLeftUp.
        let own = "<a:camera prst=\"orthographicFront\"><a:rot lat=\"19440000\" lon=\"2760000\" rev=\"0\"/></a:camera>";
        assert_eq!(shine(own, "threePt"), 53.0);
        assert_eq!(
            shine("<a:camera prst=\"isometricLeftDown\"/>", "twoPt"),
            6.0
        );
    }

    #[test]
    fn a_flat_front_camera_is_not_3d() {
        let e = extra(&format!(
            r#"<p:spPr {NS} xmlns:p="p"><a:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="threePt" dir="t"/></a:scene3d></p:spPr>"#
        ));
        assert_eq!(solid_of(&e), None);
        // Yet its fill and line are lit: greys of 64, 128 and 192 are 71, 138 and 204 on the
        // reference app, 53, 107 and 160 under the harsh rig; a flat material is not lit.
        let grey = |e: &[Extra], v: u8| light_of(e).color(bo_render::Rgba(v, v, v, 255)).0;
        assert_eq!([64, 128, 192].map(|v| grey(&e, v)), [71, 138, 204]);
        let of = |rest: &str| {
            extra(&format!(
                r#"<p:spPr {NS} xmlns:p="p"><a:scene3d><a:camera prst="orthographicFront"/>{rest}</p:spPr>"#
            ))
        };
        let harsh = of(r#"<a:lightRig rig="harsh" dir="t"/></a:scene3d>"#);
        assert_eq!([64, 128, 192].map(|v| grey(&harsh, v)), [53, 107, 160]);
        let flat =
            of(r#"<a:lightRig rig="threePt" dir="t"/></a:scene3d><a:sp3d prstMaterial="flat"/>"#);
        assert_eq!(light_of(&flat), Lit::NONE);
    }

    #[test]
    fn oblique_extrusion_goes_back_at_45_degrees() {
        let e = extra(&format!(
            r#"<p:spPr {NS} xmlns:p="p"><a:scene3d><a:camera prst="obliqueTopLeft"/></a:scene3d><a:sp3d extrusionH="254000"><a:extrusionClr><a:srgbClr val="203040"/></a:extrusionClr></a:sp3d></p:spPr>"#
        ));
        let s = solid_of(&e).unwrap();
        assert_eq!(s.face(), [1.0, 0.0, 0.0, 1.0]);
        assert!((s.depth - 20.0).abs() < 1e-9);
        // A point 20 pt back is drawn half length towards the upper left (the camera sees the top and
        // left sides): 20 · 0.5 · (√½, √½).
        let m = s.view.m;
        let back = (m[0][2] * -20.0, m[1][2] * -20.0);
        assert!(
            (back.0 + 7.071).abs() < 0.01 && (back.1 + 7.071).abs() < 0.01,
            "{back:?}"
        );
        assert!(s.extrusion_color.is_some());
    }

    #[test]
    fn isometric_turns_the_face_and_sends_the_back_up() {
        let e = extra(&format!(
            r#"<p:spPr {NS} xmlns:p="p"><a:scene3d><a:camera prst="isometricLeftDown"/></a:scene3d><a:sp3d extrusionH="127000"><a:bevelT w="38100" h="25400" prst="angle"/></a:sp3d></p:spPr>"#
        ));
        let s = solid_of(&e).unwrap();
        let f = s.face();
        // cos 45° wide, the vertical squeezed by cos 35°.
        assert!(
            (f[0] - 0.5f64.sqrt()).abs() < 1e-9 && (f[3] - 35f64.to_radians().cos()).abs() < 1e-9,
            "{f:?}"
        );
        // The top and the right side show: a point behind the face is drawn higher and to the right.
        let m = s.view.m;
        assert!(-m[0][2] > 0.0 && -m[1][2] < 0.0, "{m:?}");
        assert_eq!(s.bevel, Some((3.0, 2.0, "angle".to_owned())));
        assert_eq!(s.fov, None);
    }

    /// §20.1.5.11 rot lat = 0, lon = 30° with an orthographic camera: a turn about the vertical
    /// axis. Projected orthographically, a point (x, y, 0) of the face lands at (x·cos 30°, y):
    /// the corners of a 100 × 50 rectangle about its centre, (±50, ±25), go to (±43.301, ±25).
    #[test]
    fn rotation_about_the_vertical_axis_projects_a_rectangle() {
        let e = extra(&format!(
            r#"<p:spPr {NS} xmlns:p="p"><a:scene3d><a:camera prst="orthographicFront"><a:rot lat="0" lon="1800000" rev="0"/></a:camera><a:lightRig rig="threePt" dir="t"/></a:scene3d></p:spPr>"#
        ));
        let s = solid_of(&e).unwrap();
        let [a, b, c, d] = s.face();
        let proj = |x: f64, y: f64| (a * x + c * y, b * x + d * y);
        let k = 30f64.to_radians().cos() * 50.0;
        for (x, y) in [(-50.0, -25.0), (50.0, -25.0), (50.0, 25.0), (-50.0, 25.0)] {
            let (px, py) = proj(x, y);
            assert!(
                (px.abs() - k).abs() < 1e-9 && (px.signum() - f64::signum(x)).abs() < 1e-9,
                "{x} {y} → {px}"
            );
            assert!((py - y).abs() < 1e-9, "{x} {y} → {py}");
        }
        assert_eq!(s.fov, None);
    }

    /// Measured on the reference app: `rev` turns anticlockwise, and a preset is the same as its
    /// angles written out.
    #[test]
    fn camera_angles() {
        let of = |cam: &str| {
            solid_of(&extra(&format!(
                r#"<p:spPr {NS} xmlns:p="p"><a:scene3d>{cam}</a:scene3d></p:spPr>"#
            )))
            .unwrap()
            .face()
        };
        let [_, b, _, _] = of(
            r#"<a:camera prst="orthographicFront"><a:rot lat="0" lon="0" rev="1800000"/></a:camera>"#,
        );
        assert!((b + 0.5).abs() < 1e-9, "{b}");
        let a = of(r#"<a:camera prst="isometricLeftDown"/>"#);
        let b = of(
            r#"<a:camera prst="orthographicFront"><a:rot lat="2100000" lon="2700000" rev="0"/></a:camera>"#,
        );
        assert!(
            a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9),
            "{a:?} {b:?}"
        );
    }

    /// Measured on the reference app: a 450 × 300 pt picture with `perspectiveLeft` (lon 20°, field
    /// of view 45°) is 281 pt high at its far left edge and 323 pt at the near right one.
    #[test]
    fn perspective_is_as_strong_as_measured() {
        let s = solid_of(&extra(&format!(
            r#"<p:spPr {NS} xmlns:p="p"><a:scene3d><a:camera prst="perspectiveLeft"/></a:scene3d></p:spPr>"#
        )))
        .unwrap();
        let at = |x, y| s.view().point((x, y), (450.0, 300.0));
        let (l, r) = (at(0.0, 300.0), at(450.0, 300.0));
        let high = |p: (f64, f64), x| p.1 - at(x, 0.0).1;
        assert!((high(l, 0.0) - 281.0).abs() < 1.5, "{l:?}");
        assert!((high(r, 450.0) - 323.0).abs() < 1.5, "{r:?}");
        assert!(
            (l.0 - 27.5).abs() < 1.0 && (r.0 - 452.5).abs() < 1.0,
            "{l:?} {r:?}"
        );
    }

    #[test]
    fn light_material_and_perspective() {
        let flat = extra(&format!(
            r#"<p:spPr {NS} xmlns:p="p"><a:scene3d><a:camera prst="obliqueTop"/><a:lightRig rig="threePt" dir="t"/></a:scene3d><a:sp3d extrusionH="12700"/></p:spPr>"#
        ));
        let s = solid_of(&flat).unwrap();
        // Light from the top and the front; the default material is matte.
        assert!(s.specular.0.abs() < f64::EPSILON);
        assert!(s.light[1] < 0.0 && s.light[2] > 0.0 && s.light[0].abs() < 1e-12);
        let p = extra(&format!(
            r#"<p:spPr {NS} xmlns:p="p"><a:scene3d><a:camera prst="perspectiveLeft" fov="3600000"/><a:lightRig rig="threePt" dir="b"/></a:scene3d><a:sp3d prstMaterial="metal"/></p:spPr>"#
        ));
        let s = solid_of(&p).unwrap();
        assert!(s.specular.0 > 0.0 && s.light[1] > 0.0, "{s:?}");
        assert_eq!(s.fov, Some(60.0));
        // Eye distance where a 60° field of view spans 914.4 pt: 457.2 / tan 30°.
        let eye = s.view().eye.unwrap();
        assert!(
            (eye - 457.2 / 30f64.to_radians().tan()).abs() < 1e-9,
            "{eye}"
        );
    }
}
