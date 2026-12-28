//! The outline of a shape that is known by its name (ODF 1.3 Part 3, §10.6.2
//! `draw:enhanced-geometry`), for the writers.
//!
//! A `draw:type` alone is not enough: measured, a program that has no shapes of these names
//! leaves out every shape of a slide, titles too, when one of them comes without its
//! `draw:enhanced-path`.

use crate::odp_shapes::{OdpPath, OdpSeg};
use bo_drawingml::geom::{FillMode, Seg};
use std::fmt::Write as _;

/// The outline of a preset (ECMA-376 Part 1, §20.1.10.56 `ST_ShapeType`) with its adjust
/// values, for a box of `cx × cy` EMU, and where its text stands in it (left, top, right,
/// bottom). `None` when there is no such preset or it draws nothing.
pub(crate) fn of_preset(
    name: &str,
    adjust: &[(String, i64)],
    cx: i64,
    cy: i64,
) -> Option<(Vec<OdpPath>, [i64; 4])> {
    let def = bo_drawingml::presets::preset(name)?;
    let av: Vec<bo_model::slide::Guide> = adjust
        .iter()
        .map(|(name, v)| bo_model::slide::Guide {
            name: name.clone(),
            fmla: format!("val {v}"),
        })
        .collect();
    #[allow(clippy::cast_precision_loss)]
    let (w, h) = (cx.max(1) as f64, cy.max(1) as f64);
    let shape = bo_drawingml::geom::eval_custom(&def, &av, w, h).ok()?;
    #[allow(clippy::cast_possible_truncation)]
    let r = |v: f64| v.round() as i64;
    let paths: Vec<OdpPath> = shape
        .paths
        .iter()
        .filter(|p| !p.segs.is_empty())
        .map(|p| OdpPath {
            fill: p.fill != FillMode::None,
            stroke: p.stroke,
            segs: p
                .segs
                .iter()
                .map(|s| match *s {
                    Seg::Move(x, y) => OdpSeg::Move(r(x), r(y)),
                    Seg::Line(x, y) => OdpSeg::Line(r(x), r(y)),
                    Seg::Quad(a, b, x, y) => OdpSeg::Quad(r(a), r(b), r(x), r(y)),
                    Seg::Cubic(a, b, c, d, x, y) => {
                        OdpSeg::Cubic(r(a), r(b), r(c), r(d), r(x), r(y))
                    }
                    Seg::Close => OdpSeg::Close,
                })
                .collect(),
        })
        .collect();
    (!paths.is_empty()).then(|| (paths, shape.text_rect.map(r)))
}

/// The attributes that draw `paths` in a box of `cx × cy` EMU: §19.570 `svg:viewBox`, §19.227
/// `draw:text-areas` and §19.145 `draw:enhanced-path`, with a space in front.
pub(crate) fn attributes(paths: &[OdpPath], text: Option<[i64; 4]>, cx: i64, cy: i64) -> String {
    let mut a = format!(r#" svg:viewBox="0 0 {} {}""#, cx.max(1), cy.max(1));
    if let Some([l, t, r, b]) = text {
        let _ = write!(a, r#" draw:text-areas="{l} {t} {r} {b}""#);
    }
    let _ = write!(a, r#" draw:enhanced-path="{}""#, enhanced_path(paths));
    a
}

/// [`attributes`] of a preset; those of a box when there is no such preset, so that a shape
/// never goes without an outline.
pub(crate) fn preset_attributes(name: &str, adjust: &[(String, i64)], cx: i64, cy: i64) -> String {
    let own = Some(name).filter(|n| !matches!(*n, "" | "rect"));
    if let Some((paths, text)) = own.and_then(|n| of_preset(n, adjust, cx, cy)) {
        return attributes(&paths, Some(text), cx, cy);
    }
    r#" svg:viewBox="0 0 21600 21600" draw:enhanced-path="M 0 0 L 21600 0 21600 21600 0 21600 Z N""#
        .to_owned()
}

/// The preset a `draw:type` stands for: one of the names of ODF, or `ooxml-` and the preset.
pub(crate) fn preset_of(kind: &str) -> Option<&str> {
    let known = crate::odt_write::PRESETS.iter().find(|(_, o)| *o == kind);
    known.map(|(p, _)| *p).or_else(|| {
        let own = kind.strip_prefix("ooxml-").unwrap_or(kind);
        bo_drawingml::presets::preset(own).map(|_| own)
    })
}

/// The `draw:enhanced-path` of free outlines (§19.145: `M L Q C Z`, `F` nofill and `S`
/// nostroke for the sub-path set, `N` ending it).
pub(crate) fn enhanced_path(paths: &[OdpPath]) -> String {
    let mut d = String::new();
    for p in paths {
        for seg in &p.segs {
            if !d.is_empty() {
                d.push(' ');
            }
            let _ = match *seg {
                OdpSeg::Move(x, y) => write!(d, "M {x} {y}"),
                OdpSeg::Line(x, y) => write!(d, "L {x} {y}"),
                OdpSeg::Quad(a, b, x, y) => write!(d, "Q {a} {b} {x} {y}"),
                OdpSeg::Cubic(a, b, c, e, x, y) => write!(d, "C {a} {b} {c} {e} {x} {y}"),
                OdpSeg::Close => write!(d, "Z"),
            };
        }
        if !p.fill {
            d.push_str(" F");
        }
        if !p.stroke {
            d.push_str(" S");
        }
        d.push_str(" N");
    }
    d
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn every_named_shape_has_an_outline() {
        for (preset, kind) in crate::odt_write::PRESETS {
            let a = preset_attributes(preset, &[], 914_400, 457_200);
            assert!(a.contains(r#" draw:enhanced-path="M "#), "{kind}: {a}");
            assert!(a.ends_with(r#" N""#), "{kind}: {a}");
            if *preset != "rect" {
                assert!(of_preset(preset, &[], 914_400, 457_200).is_some(), "{kind}");
            }
        }
        assert!(preset_attributes("nothing", &[], 1, 1).contains("21600"));
    }

    #[test]
    fn adjust_values_shape_the_outline() {
        let of = |v: i64| of_preset("roundRect", &[("adj".into(), v)], 1_000, 1_000).unwrap();
        assert_ne!(of(10_000).0, of(40_000).0);
        assert_eq!(of(0).1, [0, 0, 1_000, 1_000]);
    }
}
