//! Round 27 (BlueDoc Format Shape › Line): the line format of a shape's outline
//! (`bo_model::shape_style::LineFormat` — ECMA-376 Part 1, §20.1.2.2.24 ln `cap` / `cmpd`,
//! §20.1.8.52 round / §20.1.8.9 bevel / §20.1.8.43 miter, §20.1.8.38 headEnd /
//! §20.1.8.57 tailEnd, §20.1.8.33 gradFill of the line) resolved to points for the
//! renderers ([`LineDeco`] on the stroked paths' [`PathStyle`]).

use crate::types::{PathPaint, PathStyle, ShapePath};
use bo_model::shape_style::{LineArrow, LineFormat};
use serde::Serialize;

/// An arrow resolved for drawing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ArrowDeco {
    /// §20.1.10.33 ST_LineEndType (`triangle`, `stealth`, `diamond`, `oval`, `arrow`).
    pub kind: String,
    /// Width across the line (points).
    pub width: f32,
    /// Length along the line (points).
    pub length: f32,
}

/// How a stroked [`ShapePath`] is drawn beyond its width, colour and dash.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LineDeco {
    /// Stroke cap: `butt`, `round` or `square`.
    pub cap: String,
    /// Stroke join: `miter`, `round` or `bevel`.
    pub join: String,
    /// §20.1.10.15 ST_CompoundLine (`sng`, `dbl`, `thickThin`, `thinThick`, `tri`).
    pub compound: String,
    /// Arrow at the start of the path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<ArrowDeco>,
    /// Arrow at the end of the path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tail: Option<ArrowDeco>,
    /// The mitred tip of an open arrow (`arrow`) stands at the end of the line, not half a line
    /// beyond it (measured on slides and in the word processor).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tip_at_end: bool,
    /// Gradient paint of the line (shape-box coordinates).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paint: Option<PathPaint>,
}

/// Factor of the line width for an ST_LineEndWidth / ST_LineEndLength value.
fn size_factor(v: &str) -> f32 {
    match v {
        "sm" => 2.0,
        "lg" => 5.0,
        _ => 3.0,
    }
}

/// Width and length of a line end in line widths (§20.1.10.32 ST_LineEndWidth, §20.1.10.31
/// ST_LineEndLength). The open `arrow` is measured along the middle of its arms, in the presentation
/// and the word processing app: width 2.5 / 3.5 / 5, length 2 / 3 / 4.5.
pub fn end_size(kind: &str, w: &str, len: &str) -> (f32, f32) {
    if kind != "arrow" {
        return (size_factor(w), size_factor(len));
    }
    let width = match w {
        "sm" => 2.5,
        "lg" => 5.0,
        _ => 3.5,
    };
    let length = match len {
        "sm" => 2.0,
        "lg" => 4.5,
        _ => 3.0,
    };
    (width, length)
}

/// The arrow `a` on a line `w` points wide: [`end_size`] times the line width, taken from at least
/// a 2 pt line (measured on the reference: a medium arrow is 9 × 9 pt on a 3 pt line, 6 × 5.4 pt on
/// a 0.75 pt line; docs/ui/REPORT.md "Vòng 27").
fn arrow(a: Option<&LineArrow>, w: f32) -> Option<ArrowDeco> {
    let a = a?;
    if !matches!(
        a.kind.as_str(),
        "triangle" | "stealth" | "diamond" | "oval" | "arrow"
    ) {
        return None;
    }
    let base = w.max(ARROW_MIN_LINE);
    let (width, length) = end_size(&a.kind, &a.w, &a.len);
    Some(ArrowDeco {
        kind: a.kind.clone(),
        width: base * width,
        length: base * length,
    })
}

/// The smallest line width (points) the arrow sizes are taken from.
pub const ARROW_MIN_LINE: f32 = 2.0;

/// The drawing of `f` for a line `width` points wide on a `w` × `h` shape box.
pub fn deco(f: &LineFormat, width: f32, w: f32, h: f32) -> LineDeco {
    LineDeco {
        cap: match f.cap.as_str() {
            "rnd" => "round",
            "sq" => "square",
            _ => "butt",
        }
        .to_owned(),
        join: match f.join.as_str() {
            "round" => "round",
            "bevel" => "bevel",
            _ => "miter",
        }
        .to_owned(),
        compound: if f.compound.is_empty() {
            "sng".to_owned()
        } else {
            f.compound.clone()
        },
        head: arrow(f.head.as_ref(), width),
        tail: arrow(f.tail.as_ref(), width),
        tip_at_end: true,
        paint: f
            .gradient
            .as_ref()
            .map(|g| crate::shapestyle::gradient_paint(g, w, h)),
    }
}

/// The evaluated §20.1.9.8 custGeom of `shape` (a freeform) on a `w` × `h` box.
pub(crate) fn custom_geometry(
    shape: &bo_model::Shape,
    w: f64,
    h: f64,
) -> Option<bo_drawingml::geom::Evaluated> {
    let xml = shape.style.as_deref()?.cust_geom.as_deref()?;
    let doc =
        format!("<w xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">{xml}</w>");
    let root = bo_drawingml::dom::parse(doc.as_bytes(), "custGeom").ok()?;
    let el = root.elements().next()?;
    let c = bo_drawingml::props::parse_cust_geom(el);
    bo_drawingml::geom::eval_custom_pt(&c, &[], w, h).ok()
}

/// Put the line format `f` on the stroked paths of a shape (not on the effect copies:
/// shadows, glows and reflections are blurred or clipped).
pub(crate) fn apply(f: &LineFormat, paths: &mut [ShapePath], w: f32, h: f32) {
    if f.is_plain() {
        return;
    }
    for p in paths.iter_mut() {
        let Some((width, _, _)) = &p.stroke else {
            continue;
        };
        let copy = p
            .style
            .as_deref()
            .is_some_and(|s| s.clip.is_some() || s.blur.is_some());
        if copy {
            continue;
        }
        let d = deco(f, *width, w, h);
        p.style
            .get_or_insert_with(|| Box::new(PathStyle::default()))
            .line = Some(Box::new(d));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::PathCmd;
    use bo_model::Color;

    #[test]
    fn freeform_custom_geometry_is_evaluated() {
        let shape = bo_model::Shape {
            preset: "rect".into(),
            style: Some(Box::new(bo_model::shape_style::ShapeStyle {
                cust_geom: Some(
                    "<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"0\" t=\"0\" r=\"r\" b=\"b\"/><a:pathLst><a:path w=\"200\" h=\"100\"><a:moveTo><a:pt x=\"0\" y=\"100\"/></a:moveTo><a:lnTo><a:pt x=\"100\" y=\"0\"/></a:lnTo><a:lnTo><a:pt x=\"200\" y=\"100\"/></a:lnTo></a:path></a:pathLst></a:custGeom>"
                        .into(),
                ),
                ..Default::default()
            })),
            ..bo_model::Shape::default()
        };
        let g = custom_geometry(&shape, 200.0, 100.0).expect("geometry");
        let segs: usize = g.paths.iter().map(|p| p.segs.len()).sum();
        assert_eq!(segs, 3);
    }

    #[test]
    fn open_arrows_have_their_own_sizes_and_end_with_the_line() {
        let open = |w: &str, len: &str| LineFormat {
            tail: Some(LineArrow {
                kind: "arrow".into(),
                w: w.into(),
                len: len.into(),
            }),
            ..LineFormat::default()
        };
        // Measured in the word processor's PDF export; lines under 2 pt have the arrows of 2 pt.
        for (w, len, line, size) in [
            ("sm", "lg", 4.0, (10.0, 18.0)),
            ("med", "med", 4.0, (14.0, 12.0)),
            ("lg", "sm", 1.0, (10.0, 4.0)),
        ] {
            let d = deco(&open(w, len), line, 100.0, 10.0);
            assert!(d.tip_at_end);
            assert_eq!(d.tail.map(|t| (t.width, t.length)), Some(size));
        }
    }

    #[test]
    fn line_format_goes_on_the_stroked_paths() {
        let f = LineFormat {
            tail: Some(LineArrow {
                kind: "triangle".into(),
                w: "lg".into(),
                len: "sm".into(),
            }),
            cap: "rnd".into(),
            join: "bevel".into(),
            ..LineFormat::default()
        };
        let mut paths = vec![
            ShapePath {
                segs: vec![PathCmd::M(0.0, 0.0), PathCmd::L(100.0, 0.0)],
                fill: None,
                stroke: Some((3.0, Color::BLACK, None)),
                style: None,
            },
            ShapePath {
                segs: vec![PathCmd::M(0.0, 0.0), PathCmd::L(100.0, 0.0)],
                fill: Some(Color::BLACK),
                stroke: None,
                style: None,
            },
        ];
        apply(&f, &mut paths, 100.0, 10.0);
        let d = paths[0]
            .style
            .as_ref()
            .and_then(|s| s.line.as_deref())
            .cloned();
        let d = d.unwrap_or_else(|| deco(&LineFormat::default(), 0.0, 0.0, 0.0));
        assert_eq!((d.cap.as_str(), d.join.as_str()), ("round", "bevel"));
        let t = d.tail.unwrap_or(ArrowDeco {
            kind: String::new(),
            width: 0.0,
            length: 0.0,
        });
        assert_eq!((t.width, t.length), (15.0, 6.0));
        assert!(paths[1].style.is_none());
    }
}
