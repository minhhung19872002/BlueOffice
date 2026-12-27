//! A slide picture (ECMA-376 Part 1, §19.3.1.37 pic) with its picture style: crop shape,
//! border, shadow, glow, reflection, soft edges, bevel and 3-D rotation.
//!
//! Shadow, glow, reflection and soft edges are drawn as those of shapes. The bevel
//! (§20.1.5.2 bevelT) and the turned picture (§20.1.5.5 camera) change its pixels: they are
//! tokens of the derived image id (`bo_model::picture_style`), so every backend that resolves
//! those ids shows them. The corners of a turned picture come from the camera of
//! [`crate::three_d`], as for shapes, and its outline follows them.

use super::{
    draw_geometry, draw_glow, draw_image, draw_inner_shadow, draw_shadow, effective_line,
    effects_of, glow_of, shadow_of, soft_edged, to_segs, Ctx, Frame,
};
use crate::mesh3d::{polygons, View};
use crate::three_d::Lit;
use bo_drawingml::geom::{evaluate_pt, Evaluated, Seg, ShapePath};
use bo_model::picture_style::frac;
use bo_model::slide::{Geometry, Picture};
use bo_render::Command;
use std::collections::BTreeMap;

/// One, in the numbers of the tokens.
const FULL: i32 = 100_000;

/// What a picture style does to the pixels of a picture.
#[derive(Debug, Clone, Default)]
pub(super) struct ImageLook {
    /// §20.1.9.18 prstGeom the picture is cut to before its edge is lit.
    pub shape: Option<String>,
    /// `lit=` token.
    pub lit: Option<String>,
    /// Second `lit=` token, after the bevel: the opacity of the material.
    pub clear: Option<String>,
    /// `bevel=` token.
    pub bevel: Option<String>,
    /// The turned picture.
    pub warp: Option<Warp>,
}

/// A picture turned by a camera: its box (`x`, `y`, `w`, `h`, shape coordinates) and corners.
#[derive(Debug, Clone, Copy)]
pub(super) struct Warp {
    pub bounds: [f64; 4],
    pub quad: [(f64, f64); 4],
}

impl ImageLook {
    pub fn is_plain(&self) -> bool {
        self.lit.is_none() && self.bevel.is_none() && self.warp.is_none()
    }

    /// Derived image id of `image`, cropped to `crop`, for a `w` × `h` box.
    pub fn image_id(&self, image: &str, crop: Option<[f32; 4]>, (w, h): (f64, f64)) -> String {
        let mut id = image.to_owned();
        let mut push = |t: String| {
            id.push_str(if id.contains(bo_model::picture::FX_MARK) {
                ";"
            } else {
                bo_model::picture::FX_MARK
            });
            id.push_str(&t);
        };
        let [l, t, r, b] = crop.unwrap_or_default().map(|v| frac(f64::from(v)));
        if let Some(s) = &self.shape {
            push(format!("shape={s}@{l},{t},{r},{b}"));
        }
        if crop.is_some() {
            push(format!("crop={l},{t},{r},{b}"));
        }
        for t in [&self.lit, &self.bevel, &self.clear].into_iter().flatten() {
            push(t.clone());
        }
        if let Some(q) = &self.warp {
            let [x, y, bw, bh] = q.bounds;
            let mut v = vec![frac(bw / w), frac(bh / h)];
            for (px, py) in q.quad {
                v.push(frac((px - x) / bw));
                v.push(frac((py - y) / bh));
            }
            let v: Vec<String> = v.iter().map(ToString::to_string).collect();
            push(format!("warp={}", v.join(",")));
        }
        id
    }
}

/// The outline as the camera sees it.
fn turned(geom: &Evaluated, view: &View, size: (f64, f64)) -> Evaluated {
    Evaluated {
        paths: geom
            .paths
            .iter()
            .map(|p| {
                let mut segs = Vec::new();
                for poly in polygons(&p.segs) {
                    for (i, pt) in poly.iter().enumerate() {
                        let (x, y) = view.point(*pt, size);
                        segs.push(if i == 0 {
                            Seg::Move(x, y)
                        } else {
                            Seg::Line(x, y)
                        });
                    }
                    segs.push(Seg::Close);
                }
                ShapePath {
                    segs,
                    fill: p.fill,
                    stroke: p.stroke,
                }
            })
            .collect(),
        text_rect: geom.text_rect,
    }
}

/// The outline `by` further out on every side of a `w` × `h` box.
fn outset(geom: &Evaluated, by: f64, (w, h): (f64, f64)) -> Evaluated {
    let (kx, ky) = ((w + 2.0 * by) / w.max(1e-9), (h + 2.0 * by) / h.max(1e-9));
    let mut out = geom.clone();
    let at = |x: f64, y: f64| (x * kx - by, y * ky - by);
    for s in out.paths.iter_mut().flat_map(|p| &mut p.segs) {
        *s = match *s {
            Seg::Move(x, y) => {
                let (x, y) = at(x, y);
                Seg::Move(x, y)
            }
            Seg::Line(x, y) => {
                let (x, y) = at(x, y);
                Seg::Line(x, y)
            }
            Seg::Quad(a, b, x, y) => {
                let ((a, b), (x, y)) = (at(a, b), at(x, y));
                Seg::Quad(a, b, x, y)
            }
            Seg::Cubic(a, b, c, d, x, y) => {
                let ((a, b), (c, d), (x, y)) = (at(a, b), at(c, d), at(x, y));
                Seg::Cubic(a, b, c, d, x, y)
            }
            Seg::Close => Seg::Close,
        };
    }
    out
}

pub(super) fn draw_picture(
    cx: &Ctx<'_>,
    p: &Picture,
    frame: Frame,
    images: &mut BTreeMap<String, Vec<u8>>,
    page: &mut Vec<Command>,
) {
    let mut warnings = Vec::new();
    let Some((x, r)) = p
        .props
        .xfrm
        .as_ref()
        .and_then(|x| Some((x, frame.rect(x)?)))
    else {
        return;
    };
    let aff = frame.shape_aff(x, r);
    let size = (r.2, r.3);
    let (w, h) = size;
    let flat = evaluate_pt(p.props.geometry.as_ref(), w, h, &mut warnings);
    let preset = match &p.props.geometry {
        None => Some("rect"),
        Some(Geometry::Preset { name, .. }) => Some(name.as_str()),
        Some(_) => None,
    };
    let solid = crate::three_d::solid_of(&p.props.extra).filter(|_| w > 0.0 && h > 0.0);
    let mut look = ImageLook::default();
    let mut geom = flat;
    // The border lies around the picture, not over its edge (measured on the reference app),
    // and shadow and glow are those of picture and border together.
    let (line, lph) = effective_line(cx, p.props.line.as_ref(), p.style.as_ref());
    let border = line
        .as_ref()
        .and_then(|l| super::make_stroke(cx, l, lph, 1.0))
        .map_or(0.0, |s| f64::from(s.width));
    let mut frame_geom = outset(&geom, border / 2.0, size);
    let mut outer = outset(&geom, border, size);
    let lit = crate::three_d::light_of(&p.props.extra);
    if lit != Lit::NONE {
        let [r, g, b] = lit.gain.map(frac);
        // The highlight does not fade with a translucent material.
        let shine = frac(lit.shine / lit.alpha.max(0.01));
        look.lit = Some(format!("lit={r},{g},{b},{shine},{FULL}"));
        if lit.alpha < 1.0 {
            let alpha = frac(lit.alpha);
            look.clear = Some(format!("lit={FULL},{FULL},{FULL},0,{alpha}"));
        }
    }
    if let Some(s) = &solid {
        // The bevel starts at the outer edge of the border (measured): the picture has the rest.
        let rest = s.bevel.as_ref().map_or(0.0, |b| b.0 - border);
        if rest > 0.0 {
            let bw = rest;
            look.bevel = Some(format!("bevel={},{}", frac(bw / w), frac(bw / h)));
            look.shape = preset.filter(|n| *n != "rect").map(str::to_owned);
        }
        let view = s.view();
        let quad = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|c| view.point(c, size));
        let still = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]
            .iter()
            .zip(&quad)
            .all(|(a, b)| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6);
        if let Some([x0, y0, x1, y1]) = crate::shape_fx::box_of(quad).filter(|_| !still) {
            // A picture seen from its edge has no area left to draw.
            if x1 - x0 < 0.01 || y1 - y0 < 0.01 {
                return;
            }
            look.warp = Some(Warp {
                bounds: [x0, y0, x1 - x0, y1 - y0],
                quad,
            });
            for g in [&mut geom, &mut frame_geom, &mut outer] {
                *g = turned(g, &view, size);
            }
        }
    }
    let effects = p.props.effects.as_ref();
    let fx = effects_of(cx, effects, p.style.as_ref());
    let mut out = Vec::new();
    let glow = glow_of(cx, effects, p.style.as_ref());
    draw_glow(cx, glow.as_ref(), &outer, aff, page);
    if let Some(s) = shadow_of(cx, effects, p.style.as_ref()) {
        draw_shadow(cx, &s, &outer, aff, (None, None), page);
    }
    let mut face = Vec::new();
    let clip = geom.paths.first().filter(|_| preset != Some("rect"));
    if let Some(path) = clip {
        face.push(Command::PushClipPath {
            segs: to_segs(&path.segs, aff),
        });
    }
    if preset == Some("rect") || clip.is_some() {
        draw_image(cx, &p.blip, aff, size, Some(&look), images, &mut face);
    }
    if clip.is_some() {
        face.push(Command::PopClip);
    }
    for path in &geom.paths {
        draw_inner_shadow(cx, &fx, &path.segs, aff, &mut face);
    }
    draw_geometry(
        cx,
        &frame_geom,
        aff,
        size,
        None,
        line.as_ref().map(|l| (l, lph)),
        (None, &[]),
        images,
        &mut face,
    );
    // A bevelled picture keeps its hard edge (measured).
    let bevelled = solid
        .as_ref()
        .is_some_and(|s| s.bevel.as_ref().is_some_and(|b| b.0 > 0.0));
    match crate::shape_fx::soft_edge_in(&fx).filter(|_| !bevelled) {
        Some(rad) => soft_edged(rad, &outer, aff, size, face, &mut out),
        None => out.extend(face),
    }
    if let Some(rf) = crate::shape_fx::reflection_in(&fx) {
        // Picture and border are mirrored, their shadow is not (measured).
        let [x, y, bw, bh] = look.warp.map_or([0.0, 0.0, w, h], |q| q.bounds);
        let (x0, y0, x1, y1) = (x - border, y - border, x + bw + border, y + bh + border);
        let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
        if let Some(bx) = crate::shape_fx::box_of(corners.iter().map(|&(x, y)| aff.apply(x, y))) {
            crate::shape_fx::draw_reflection(&rf, bx, &out, page);
        }
    }
    page.extend(out);
}
