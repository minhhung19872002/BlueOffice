//! Round 27 (Format Shape › Line): arrows, cap, join, compound type and gradient of a
//! shape's outline (`bo_model::shape_style::LineFormat`), read from and written to the
//! `a:ln` of `wps:spPr` — ECMA-376 Part 1, §20.1.2.2.24 ln (`cap` §20.1.10.31, `cmpd`
//! §20.1.10.15), §20.1.8.33 gradFill, §20.1.8.52 round / §20.1.8.9 bevel / §20.1.8.43
//! miter, §20.1.8.38 headEnd / §20.1.8.57 tailEnd (§20.1.10.33–35).

use bo_drawingml::color::ColorContext;
use bo_model::shape_style::{LineArrow, LineFormat, ShapeStyle};
use bo_model::slide::{Fill, Line, LineEnd};

/// The line format of `ln` (`None` = a plain line).
pub(crate) fn read(ln: &Line, ctx: &ColorContext<'_>) -> Option<LineFormat> {
    let arrow = |e: Option<&LineEnd>| {
        let e = e?;
        let kind = e.kind.clone().filter(|k| k != "none")?;
        Some(LineArrow {
            kind,
            w: e.w.clone().unwrap_or_default(),
            len: e.len.clone().unwrap_or_default(),
        })
    };
    let gradient = match &ln.fill {
        Some(g @ Fill::Gradient(_)) => {
            crate::shapestyle::read(None, Some(g), None, ctx).and_then(|s| s.gradient)
        }
        _ => None,
    };
    let f = LineFormat {
        head: arrow(ln.head.as_ref()),
        tail: arrow(ln.tail.as_ref()),
        cap: ln.cap.clone().unwrap_or_default(),
        join: ln.join.clone().unwrap_or_default(),
        compound: ln.cmpd.clone().unwrap_or_default(),
        gradient,
    };
    (!f.is_plain()).then_some(f)
}

/// The parts of `a:ln` for the line format of `s`: attributes (` cap="…" cmpd="…"`), the
/// gradient fill replacing the solid fill, and the elements after the dash (join, headEnd,
/// tailEnd — CT_LineProperties order).
pub(crate) fn xml(s: Option<&ShapeStyle>) -> (String, Option<String>, String) {
    let Some(f) = s.and_then(|s| s.line_format.as_ref()) else {
        return (String::new(), None, String::new());
    };
    let mut attrs = String::new();
    if matches!(f.cap.as_str(), "rnd" | "sq" | "flat") {
        attrs.push_str(&format!(" cap=\"{}\"", f.cap));
    }
    if matches!(
        f.compound.as_str(),
        "sng" | "dbl" | "thickThin" | "thinThick" | "tri"
    ) {
        attrs.push_str(&format!(" cmpd=\"{}\"", f.compound));
    }
    let grad = f.gradient.as_ref().and_then(|g| {
        let st = ShapeStyle {
            gradient: Some(g.clone()),
            ..ShapeStyle::default()
        };
        crate::shapestyle::fill_xml(&st, None, None)
    });
    let mut tail = String::new();
    match f.join.as_str() {
        "round" => tail.push_str("<a:round/>"),
        "bevel" => tail.push_str("<a:bevel/>"),
        "miter" => tail.push_str("<a:miter lim=\"800000\"/>"),
        _ => {}
    }
    for (name, a) in [("headEnd", &f.head), ("tailEnd", &f.tail)] {
        let Some(a) = a else { continue };
        let kind = match a.kind.as_str() {
            k @ ("triangle" | "stealth" | "diamond" | "oval" | "arrow") => k,
            _ => continue,
        };
        let mut e = format!("<a:{name} type=\"{kind}\"");
        for (attr, v) in [("w", &a.w), ("len", &a.len)] {
            if matches!(v.as_str(), "sm" | "med" | "lg") {
                e.push_str(&format!(" {attr}=\"{v}\""));
            }
        }
        e.push_str("/>");
        tail.push_str(&e);
    }
    (attrs, grad, tail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::shape_style::{ShapeGradient, ShapeStop};

    #[test]
    fn line_format_xml_follows_the_schema_order() {
        let st = ShapeStyle {
            line_format: Some(LineFormat {
                head: Some(LineArrow {
                    kind: "oval".into(),
                    w: "sm".into(),
                    len: "lg".into(),
                }),
                tail: Some(LineArrow {
                    kind: "triangle".into(),
                    ..LineArrow::default()
                }),
                cap: "rnd".into(),
                join: "bevel".into(),
                compound: "dbl".into(),
                gradient: Some(ShapeGradient {
                    kind: "linear".into(),
                    angle: 0,
                    focus: [0; 4],
                    stops: vec![
                        ShapeStop {
                            pos: 0,
                            color: 0xFF_0000,
                            alpha: 100_000,
                        },
                        ShapeStop {
                            pos: 100_000,
                            color: 0x00_00FF,
                            alpha: 100_000,
                        },
                    ],
                }),
            }),
            ..ShapeStyle::default()
        };
        let (attrs, grad, tail) = xml(Some(&st));
        assert_eq!(attrs, " cap=\"rnd\" cmpd=\"dbl\"");
        assert!(grad.unwrap_or_default().starts_with("<a:gradFill"));
        assert_eq!(
            tail,
            "<a:bevel/><a:headEnd type=\"oval\" w=\"sm\" len=\"lg\"/><a:tailEnd type=\"triangle\"/>"
        );
    }
}
