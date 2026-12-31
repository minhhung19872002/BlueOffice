//! Connectors of an `.odp` page (ODF 1.3 Part 3, §10.3.10 `draw:connector`): a line between two
//! points that can hold on to shapes by their glue points (§19.215 `draw:start-glue-point`).

use crate::dom::{escape, Element};
use crate::ns::{BO, DRAW};
use crate::odp_shapes::OdpShape;
use std::fmt::Write as _;

/// What makes a shape a connector.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OdpConnector {
    /// The shapes its start and end hold on to, by where they are on the page.
    pub ends: [Option<usize>; 2],
    /// The glue points it holds them by, 0 to 3 (§19.215): what counts when the line was not
    /// drawn again after a shape moved.
    pub glue: [Option<usize>; 2],
    /// Those by the ids of the file, while it is read.
    pub(crate) names: [Option<String>; 2],
}

impl OdpConnector {
    /// A connector between these shapes.
    pub fn between(ends: [Option<usize>; 2]) -> Self {
        Self {
            ends,
            ..Self::default()
        }
    }

    /// The same, held by these glue points where the line itself does not say it.
    #[must_use]
    pub fn by(self, glue: [Option<usize>; 2]) -> Self {
        Self { glue, ..self }
    }

    /// The connector `e`.
    pub(crate) fn read(e: &Element) -> Self {
        let id = |a: &str| e.attr(DRAW, a).map(str::to_owned);
        let glue = |a: &str| (e.attr(DRAW, a)?.trim().parse::<usize>().ok()).filter(|n| *n < 4);
        Self {
            ends: [None; 2],
            glue: [glue("start-glue-point"), glue("end-glue-point")],
            names: [id("start-shape"), id("end-shape")],
        }
    }
}

/// A point of `s` given from its centre, on the page.
#[allow(clippy::cast_precision_loss)]
fn on_page(s: &OdpShape, (x, y): (f64, f64)) -> (f64, f64) {
    let (x, y) = (if s.flip_h { -x } else { x }, if s.flip_v { -y } else { y });
    let (sin, cos) = (f64::from(s.rotation) / 60_000.0).to_radians().sin_cos();
    (
        s.x as f64 + s.cx as f64 / 2.0 + x * cos - y * sin,
        s.y as f64 + s.cy as f64 / 2.0 + x * sin + y * cos,
    )
}

/// Where a line or connector starts and ends: the top left and bottom right of its box, which
/// may be mirrored and turned.
#[allow(clippy::cast_precision_loss)]
pub fn line_ends(s: &OdpShape) -> [(f64, f64); 2] {
    let half = (s.cx as f64 / 2.0, s.cy as f64 / 2.0);
    [on_page(s, (-half.0, -half.1)), on_page(s, half)]
}

/// Where the glue points 0 to 3 of `s` are: the middles of its top, right, bottom and left side
/// (§19.215).
#[allow(clippy::cast_precision_loss)]
pub fn glue_points(s: &OdpShape) -> [(f64, f64); 4] {
    let (w, h) = (s.cx as f64 / 2.0, s.cy as f64 / 2.0);
    [(0.0, -h), (w, 0.0), (0.0, h), (-w, 0.0)].map(|p| on_page(s, p))
}

/// The glue point of `target` at `at`.
#[allow(clippy::cast_precision_loss)]
fn glue_point(target: &OdpShape, at: (f64, f64)) -> Option<usize> {
    let near = 12_700.0 + 0.01 * target.cx.max(target.cy) as f64;
    glue_points(target)
        .iter()
        .position(|(x, y)| (x - at.0).hypot(y - at.1) <= near)
}

/// The shapes `s` holds on to and by which glue points, start and end.
pub(crate) fn glued(s: &OdpShape, shapes: &[OdpShape]) -> [Option<(usize, usize)>; 2] {
    let Some(c) = &s.connector else {
        return [None; 2];
    };
    let at = line_ends(s);
    [0, 1].map(|i| {
        let to = c.ends[i]?;
        Some((to, glue_point(shapes.get(to)?, at[i]).or(c.glue[i])?))
    })
}

/// The start tag of a connector, with its preset and how it is turned for this reader.
pub(crate) fn start_tag(s: &OdpShape, style: &str, z: usize) -> String {
    #[allow(clippy::cast_possible_truncation)]
    let at = line_ends(s).map(|(x, y)| [x, y].map(|v| crate::odp_write::pt(v.round() as i64)));
    // §19.229 draw:type.
    let kind = match s.geometry.as_str() {
        g if g.starts_with("bent") => "standard",
        g if g.starts_with("curved") => "curve",
        _ => "line",
    };
    let mut out = format!(
        r#"<draw:connector draw:style-name="{style}" draw:z-index="{z}" draw:type="{kind}" svg:x1="{}" svg:y1="{}" svg:x2="{}" svg:y2="{}""#,
        at[0][0], at[0][1], at[1][0], at[1][1]
    );
    if kind != "line" {
        let _ = write!(out, r#" bo:preset="{}""#, escape(&s.geometry));
        if !s.adjust.is_empty() {
            let list: Vec<String> = s.adjust.iter().map(|(n, v)| format!("{n}={v}")).collect();
            let _ = write!(out, r#" bo:adjust="{}""#, escape(&list.join(" ")));
        }
        if s.rotation != 0 {
            let _ = write!(out, r#" bo:turn="{}""#, s.rotation);
        }
    }
    out.push('>');
    out
}

/// Take the box of a preset turned as `bo:turn` of `e` says from where it starts and ends.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub(crate) fn place(s: &mut OdpShape, e: &Element, from: (i64, i64), to: (i64, i64)) {
    s.rotation = e
        .attr(BO, "turn")
        .and_then(|t| t.trim().parse().ok())
        .unwrap_or(0)
        % 21_600_000;
    let (dx, dy) = ((to.0 - from.0) as f64, (to.1 - from.1) as f64);
    let (sin, cos) = (f64::from(s.rotation) / 60_000.0).to_radians().sin_cos();
    let (w, h) = (dx * cos + dy * sin, dy * cos - dx * sin);
    (s.flip_h, s.flip_v) = (w.round() < 0.0, h.round() < 0.0);
    (s.cx, s.cy) = (w.abs().round() as i64, h.abs().round() as i64);
    let centre = (
        f64::midpoint(from.0 as f64, to.0 as f64),
        f64::midpoint(from.1 as f64, to.1 as f64),
    );
    s.x = (centre.0 - w.abs() / 2.0).round() as i64;
    s.y = (centre.1 - h.abs() / 2.0).round() as i64;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{read_odp_deck, write_odp_deck, OdpDeck, OdpSlide, Paint};

    fn shape(geometry: &str, at: [i64; 4]) -> OdpShape {
        OdpShape {
            name: geometry.into(),
            geometry: geometry.into(),
            x: at[0] * 12_700,
            y: at[1] * 12_700,
            cx: at[2] * 12_700,
            cy: at[3] * 12_700,
            stroke: Paint::Solid("000000".into()),
            stroke_width: Some(12_700),
            ..OdpShape::default()
        }
    }

    // source: the .odp of the reference application of slide-edit-connectors-rotated.pptx: a
    // connector from the right of one shape to the left of another has the glue points 1 and 3,
    // whichever way its preset is turned.
    #[test]
    fn connectors_hold_on_to_shapes_and_come_back_turned() {
        let glue = |ends| Some(OdpConnector::between(ends));
        let bent = OdpShape {
            rotation: 5_400_000,
            flip_h: true,
            flip_v: true,
            adjust: vec![("adj1".into(), 31_250)],
            connector: glue([Some(0), Some(1)]),
            // From (160, 150) to (320, 80), turned by a quarter.
            ..shape("bentConnector3", [205, 35, 70, 160])
        };
        let straight = OdpShape {
            connector: glue([Some(1), None]),
            ..shape("line", [410, 80, 100, 30])
        };
        let deck = OdpDeck {
            width: 9_144_000,
            height: 6_858_000,
            slides: vec![OdpSlide {
                shapes: vec![
                    shape("rect", [60, 130, 100, 40]),
                    shape("ellipse", [320, 60, 90, 40]),
                    bent.clone(),
                    straight.clone(),
                ],
                ..OdpSlide::default()
            }],
            ..OdpDeck::default()
        };
        assert_eq!(line_ends(&bent)[0].0.round() as i64, 160 * 12_700);
        assert_eq!(
            glued(&bent, &deck.slides[0].shapes),
            [Some((0, 1)), Some((1, 3))]
        );
        let back = read_odp_deck(&write_odp_deck(&deck).unwrap()).unwrap();
        for (s, old) in back.slides[0].shapes[2..].iter().zip([&bent, &straight]) {
            assert_eq!(s.geometry, old.geometry);
            assert_eq!(s.adjust, old.adjust);
            assert_eq!(
                (s.rotation, s.flip_h, s.flip_v),
                (old.rotation, old.flip_h, old.flip_v)
            );
            for (a, b) in [(s.x, old.x), (s.y, old.y), (s.cx, old.cx), (s.cy, old.cy)] {
                assert!((a - b).abs() <= 2, "{a} {b}");
            }
            let ends = |s: &OdpShape| s.connector.as_ref().map(|c| c.ends);
            assert_eq!(ends(s), ends(old));
        }
        // One that is not where its shape is keeps the glue point it has.
        let away = OdpShape {
            connector: Some(OdpConnector::between([Some(1), None]).by([Some(3), None])),
            ..shape("line", [10, 10, 20, 20])
        };
        assert_eq!(glued(&away, &deck.slides[0].shapes), [Some((1, 3)), None]);
    }
}
