//! Shapes and text boxes in a copy as word processors draw them themselves, with their text: the
//! outline, the fill and the line of a shape in the terms of VML (ECMA-376 Part 4, §19.1), which
//! the drawing objects of RTF share. Those that have more than these can say go as pictures.

use bo_drawingml::geom::{eval_custom_pt, eval_preset, rect_geometry, Evaluated, FillMode, Seg};
use bo_model::shape_style::{LineArrow, LineFormat, ShapeGradient};
use bo_model::slide::Guide;
use bo_model::{Emu, Image, Shape, ShapeLine, TextAnchor};
use std::fmt::Write as _;

/// The outline of a shape.
pub(crate) enum Outline {
    Rect,
    /// Rounded corners, as a part of the shorter side.
    Round(f64),
    Oval,
    /// Paths, in points.
    Paths(Evaluated),
}

/// The shape of `i`, when it can go as such: no text along a path, no picture or pattern in it.
pub(crate) fn shape_of(i: &Image) -> Option<&Shape> {
    let s = i.shape.as_deref()?;
    let style = s.style.as_deref();
    let plain = s.art.is_none()
        && i.ole.is_none()
        && style.is_none_or(|t| t.picture.is_none() && t.pattern.is_none() && t.warp.is_none());
    plain.then_some(s)
}

pub(crate) fn outline(i: &Image, s: &Shape) -> Outline {
    let (w, h) = (pt(i.width).max(0.0), pt(i.height).max(0.0));
    let own = (s.style.as_deref()).and_then(|t| t.cust_geom.as_deref());
    if let Some(e) = own.and_then(|xml| freeform(xml, w, h)) {
        return Outline::Paths(e);
    }
    match s.preset.as_str() {
        "rect" | "" => return Outline::Rect,
        "ellipse" => return Outline::Oval,
        // §20.1.10.56: a sixth of the shorter side when it says nothing.
        "roundRect" => {
            let adj = s
                .adjust
                .iter()
                .find(|a| a.0 == "adj")
                .map_or(16_667, |a| a.1);
            return Outline::Round(adj.clamp(0, 50_000) as f64 / 100_000.0);
        }
        _ => {}
    }
    let av: Vec<Guide> = (s.adjust.iter())
        .map(|(n, v)| Guide {
            name: n.clone(),
            fmla: format!("val {v}"),
        })
        .collect();
    let e = eval_preset(&s.preset, &av, w, h).and_then(Result::ok);
    Outline::Paths(e.unwrap_or_else(|| rect_geometry(w, h)))
}

/// The evaluated `a:custGeom` (§20.1.9.8) `xml`.
fn freeform(xml: &str, w: f64, h: f64) -> Option<Evaluated> {
    let all =
        format!("<w xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">{xml}</w>");
    let root = bo_drawingml::dom::parse(all.as_bytes(), "custGeom").ok()?;
    let geometry = bo_drawingml::props::parse_cust_geom(root.elements().next()?);
    eval_custom_pt(&geometry, &[], w, h).ok()
}

pub(crate) fn pt(v: Emu) -> f64 {
    v.0 as f64 / 12_700.0
}

/// A length in the units of the paths, a twentieth of a point.
pub(crate) fn unit(v: f64) -> i64 {
    (v * 20.0).round() as i64
}

/// §20.1.10.37 ST_PathFillMode and `stroke` as the places say it: not filled, not drawn.
pub(crate) fn bare(p: &bo_drawingml::geom::ShapePath) -> (bool, bool) {
    (p.fill == FillMode::None, !p.stroke)
}

/// `seg` with its curve as a cubic one; `at` is where it starts, and then where it ends.
pub(crate) fn cubic(seg: Seg, at: &mut (f64, f64)) -> Seg {
    let from = *at;
    let out = match seg {
        Seg::Quad(cx, cy, x, y) => {
            let near = |a: f64, c: f64| a + (c - a) * 2.0 / 3.0;
            Seg::Cubic(
                near(from.0, cx),
                near(from.1, cy),
                near(x, cx),
                near(y, cy),
                x,
                y,
            )
        }
        s => s,
    };
    match out {
        Seg::Move(x, y) | Seg::Line(x, y) | Seg::Cubic(_, _, _, _, x, y) => *at = (x, y),
        Seg::Quad(..) | Seg::Close => {}
    }
    out
}

/// §19.1.2.19 `path`.
fn path_text(e: &Evaluated) -> String {
    let mut out = String::new();
    for p in &e.paths {
        let mut at = (0.0, 0.0);
        for s in &p.segs {
            let _ = match cubic(*s, &mut at) {
                Seg::Move(x, y) => write!(out, "m{},{}", unit(x), unit(y)),
                Seg::Line(x, y) => write!(out, "l{},{}", unit(x), unit(y)),
                Seg::Cubic(a, b, c, d, x, y) => write!(
                    out,
                    "c{},{},{},{},{},{}",
                    unit(a),
                    unit(b),
                    unit(c),
                    unit(d),
                    unit(x),
                    unit(y)
                ),
                Seg::Quad(..) => Ok(()),
                Seg::Close => write!(out, "x"),
            };
        }
        let (unfilled, undrawn) = bare(p);
        if unfilled {
            out.push_str("nf");
        }
        if undrawn {
            out.push_str("ns");
        }
        out.push('e');
    }
    out
}

fn hex(rgb: u32) -> String {
    format!("#{:06x}", rgb & 0xFF_FFFF)
}

fn part(alpha: i32) -> f64 {
    f64::from(alpha.clamp(0, 100_000)) / 100_000.0
}

/// The angle of a gradient: there from the lower end up and against the clock, here from the left
/// and with it.
pub(crate) fn fill_angle(g: &ShapeGradient) -> i32 {
    let a = (90 - g.angle / 60_000).rem_euclid(360);
    if a > 180 {
        a - 360
    } else {
        a
    }
}

/// §19.1.2.5 fill of a gradient.
fn gradient(g: &ShapeGradient) -> Option<String> {
    let (first, last) = (g.stops.first()?, g.stops.last()?);
    let mut out = format!(
        "<v:fill color=\"{}\" color2=\"{}\" opacity=\"{}\" o:opacity2=\"{}\" rotate=\"t\"",
        hex(first.color),
        hex(last.color),
        part(first.alpha),
        part(last.alpha)
    );
    if g.stops.len() > 2 {
        let stops: Vec<String> = (g.stops.iter())
            .map(|s| format!("{}f {}", i64::from(s.pos) * 65_536 / 100_000, hex(s.color)))
            .collect();
        let _ = write!(out, " colors=\"{}\"", stops.join(";"));
    }
    if g.kind == "linear" || g.kind.is_empty() {
        let _ = write!(
            out,
            " angle=\"{}\" focus=\"100%\" type=\"gradient\"/>",
            fill_angle(g)
        );
    } else {
        let [l, t, ..] = g.focus.map(part);
        let _ = write!(
            out,
            " focusposition=\"{l},{t}\" focussize=\"\" focus=\"100%\" type=\"gradientRadial\"/>"
        );
    }
    Some(out)
}

/// §20.1.10.48 ST_PresetLineDashVal as §19.1.2.21 `dashstyle`.
fn dash(d: &str) -> Option<&'static str> {
    Some(match d {
        "dash" => "dash",
        "dashDot" => "dashdot",
        "lgDash" => "longdash",
        "lgDashDot" => "longdashdot",
        "lgDashDotDot" => "longdashdotdot",
        "dot" => "1 3",
        "sysDash" => "3 1",
        "sysDot" => "1 1",
        "sysDashDot" => "3 1 1 1",
        "sysDashDotDot" => "3 1 1 1 1 1",
        _ => return None,
    })
}

fn arrow(end: &str, a: Option<&LineArrow>) -> String {
    let Some(a) = a else { return String::new() };
    let kind = match a.kind.as_str() {
        "triangle" => "block",
        "stealth" => "classic",
        "diamond" => "diamond",
        "oval" => "oval",
        "arrow" => "open",
        _ => return String::new(),
    };
    let mut out = format!(" {end}arrow=\"{kind}\"");
    match a.w.as_str() {
        "sm" => out.push_str(&format!(" {end}arrowwidth=\"narrow\"")),
        "lg" => out.push_str(&format!(" {end}arrowwidth=\"wide\"")),
        _ => {}
    }
    match a.len.as_str() {
        "sm" => out.push_str(&format!(" {end}arrowlength=\"short\"")),
        "lg" => out.push_str(&format!(" {end}arrowlength=\"long\"")),
        _ => {}
    }
    out
}

/// §19.1.2.21 stroke, when the line is more than a colour and a width.
fn stroke(l: &ShapeLine, alpha: Option<i32>, f: Option<&LineFormat>) -> String {
    let mut out = String::new();
    if let Some(d) = l.dash.as_deref().and_then(dash) {
        let _ = write!(out, " dashstyle=\"{d}\"");
    }
    if let Some(a) = alpha.filter(|a| *a < 100_000) {
        let _ = write!(out, " opacity=\"{}\"", part(a));
    }
    if let Some(f) = f {
        out.push_str(&arrow("start", f.head.as_ref()));
        out.push_str(&arrow("end", f.tail.as_ref()));
        out.push_str(match f.cap.as_str() {
            "rnd" => " endcap=\"round\"",
            "sq" => " endcap=\"square\"",
            _ => "",
        });
        out.push_str(match f.join.as_str() {
            "miter" => " joinstyle=\"miter\"",
            "bevel" => " joinstyle=\"bevel\"",
            "round" => " joinstyle=\"round\"",
            _ => "",
        });
        out.push_str(match f.compound.as_str() {
            "dbl" => " linestyle=\"thinThin\"",
            "thickThin" => " linestyle=\"thickThin\"",
            "thinThick" => " linestyle=\"thinThick\"",
            "tri" => " linestyle=\"thickBetweenThin\"",
            _ => "",
        });
    }
    if out.is_empty() {
        return out;
    }
    format!("<v:stroke{out}/>")
}

/// A shape in a page: the start of its element, what goes before its end, and its name.
pub(crate) struct Vml {
    pub open: String,
    /// Around the text: the start and the end of the box.
    pub text: (String, &'static str),
    pub name: &'static str,
}

/// `s`, the shape of `i`, as the element with the identity and place `about`
/// (`id="…" alt="…"`) and `place` (the start of its `style`).
pub(crate) fn vml(i: &Image, s: &Shape, about: &str, place: &str) -> Vml {
    let style = s.style.as_deref();
    let mut css = place.to_owned();
    if i.rotation != 0 {
        let _ = write!(css, ";rotation:{}", f64::from(i.rotation) / 60_000.0);
    }
    match (s.flip_h, s.flip_v) {
        (true, true) => css.push_str(";flip:x y"),
        (true, false) => css.push_str(";flip:x"),
        (false, true) => css.push_str(";flip:y"),
        _ => {}
    }
    css.push_str(";visibility:visible;mso-wrap-style:");
    css.push_str(if style.is_some_and(|t| t.no_wrap) {
        "none"
    } else {
        "square"
    });
    css.push_str(match s.anchor {
        TextAnchor::Top => ";v-text-anchor:top",
        TextAnchor::Center => ";v-text-anchor:middle",
        TextAnchor::Bottom => ";v-text-anchor:bottom",
    });
    let mut inside = String::new();
    let (name, shape) = match outline(i, s) {
        Outline::Rect => ("v:rect", String::new()),
        Outline::Round(r) => ("v:roundrect", format!(" arcsize=\"{r}\"")),
        Outline::Oval => ("v:oval", String::new()),
        Outline::Paths(e) => {
            if s.text.is_some() {
                let r = e.text_rect.map(unit);
                let _ = write!(
                    inside,
                    "<v:path textboxrect=\"{},{},{},{}\"/>",
                    r[0], r[1], r[2], r[3]
                );
            }
            let (w, h) = (unit(pt(i.width)).max(1), unit(pt(i.height)).max(1));
            (
                "v:shape",
                format!(" coordsize=\"{w},{h}\" path=\"{}\"", path_text(&e)),
            )
        }
    };
    let gradient = style.and_then(|t| t.gradient.as_ref()).and_then(gradient);
    let mut paint = String::new();
    match (gradient, s.fill) {
        (Some(g), c) => {
            if let Some(c) = c {
                let _ = write!(paint, " fillcolor=\"#{}\"", c.to_hex());
            }
            inside.insert_str(0, &g);
        }
        (None, Some(c)) => {
            let _ = write!(paint, " fillcolor=\"#{}\"", c.to_hex());
            if let Some(a) = style.and_then(|t| t.fill_alpha).filter(|a| *a < 100_000) {
                inside.insert_str(0, &format!("<v:fill opacity=\"{}\"/>", part(a)));
            }
        }
        (None, None) => paint.push_str(" filled=\"f\""),
    }
    match &s.line {
        Some(l) => {
            let _ = write!(
                paint,
                " strokecolor=\"#{}\" strokeweight=\"{}pt\"",
                l.color.to_hex(),
                pt(l.width)
            );
            inside.push_str(&stroke(
                l,
                style.and_then(|t| t.line_alpha),
                style.and_then(|t| t.line_format.as_ref()),
            ));
        }
        None => paint.push_str(" stroked=\"f\""),
    }
    let mut box_css = String::new();
    if style.is_some_and(|t| t.auto_fit) {
        box_css.push_str("mso-fit-shape-to-text:t;");
    }
    box_css.push_str(match style.and_then(|t| t.vert.as_deref()) {
        Some("vert") => "layout-flow:vertical;",
        Some("vert270") => "layout-flow:vertical;mso-layout-flow-alt:bottom-to-top;",
        _ => "",
    });
    let [l, t, r, b] = s.insets.map(pt);
    Vml {
        open: format!("<{name} {about} style=\"{css}\"{shape}{paint}>{inside}"),
        text: (
            format!("<v:textbox style=\"{box_css}\" inset=\"{l}pt,{t}pt,{r}pt,{b}pt\"><div>"),
            "</div></v:textbox>",
        ),
        name,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use bo_model::shape_style::ShapeStop;

    #[test]
    fn curves_and_paths_are_written() {
        let mut at = (0.0, 0.0);
        let c = cubic(Seg::Quad(3.0, 0.0, 3.0, 3.0), &mut at);
        assert_eq!(c, Seg::Cubic(2.0, 0.0, 3.0, 1.0, 3.0, 3.0));
        assert_eq!(at, (3.0, 3.0));
        assert_eq!(
            path_text(&rect_geometry(1.0, 2.0)),
            "m0,0l20,0l20,40l0,40xe"
        );
        assert!(freeform("<a:custGeom/", 1.0, 1.0).is_none());
    }

    #[test]
    fn gradients_turn_the_other_way() {
        let stop = |pos, color| ShapeStop {
            pos,
            color,
            alpha: 100_000,
        };
        let mut g = ShapeGradient {
            kind: "linear".into(),
            angle: 5_400_000,
            stops: vec![
                stop(0, 0xFF_0000),
                stop(50_000, 0xFF00),
                stop(100_000, 0xFF),
            ],
            ..ShapeGradient::default()
        };
        let x = gradient(&g).unwrap();
        assert!(x.contains("angle=\"0\""), "{x}");
        assert!(
            x.contains("colors=\"0f #ff0000;32768f #00ff00;65536f #0000ff\""),
            "{x}"
        );
        for (here, there) in [(0, 90), (45, 45), (180, -90), (270, 180)] {
            g.angle = here * 60_000;
            assert_eq!(fill_angle(&g), there);
        }
        g.stops.clear();
        assert!(gradient(&g).is_none());
    }
}
