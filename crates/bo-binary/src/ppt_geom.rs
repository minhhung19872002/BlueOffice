//! Shape types of `.ppt` drawings ([MS-ODRAW] §2.4.24 MSOSPT) as DrawingML preset geometries
//! (ECMA-376 Part 1, §20.1.10.56) with their adjust values, and outlines given by points
//! (§2.3.6 Geometry properties).

use crate::bytes::{i32_at, u16_at};
use crate::ppt_draw::Props;

/// MSOSPT → preset geometry ([MS-ODRAW] §2.4.24; unknown types are drawn as
/// rectangles).
pub fn preset_for(spt: u16) -> &'static str {
    const NAMES: &[(u16, &str)] = &[
        (2, "roundRect"),
        (3, "ellipse"),
        (4, "diamond"),
        (5, "triangle"),
        (6, "rtTriangle"),
        (7, "parallelogram"),
        (8, "trapezoid"),
        (9, "hexagon"),
        (10, "octagon"),
        (11, "plus"),
        (12, "star5"),
        (13, "rightArrow"),
        (15, "homePlate"),
        (16, "cube"),
        (19, "arc"),
        (20, "line"),
        (21, "plaque"),
        (22, "can"),
        (23, "donut"),
        (32, "line"),
        (33, "bentConnector2"),
        (34, "bentConnector3"),
        (35, "bentConnector4"),
        (36, "bentConnector5"),
        (37, "curvedConnector2"),
        (38, "curvedConnector3"),
        (39, "curvedConnector4"),
        (40, "curvedConnector5"),
        (41, "callout1"),
        (42, "callout2"),
        (43, "callout3"),
        (44, "accentCallout1"),
        (45, "accentCallout2"),
        (46, "accentCallout3"),
        (47, "borderCallout1"),
        (48, "borderCallout2"),
        (49, "borderCallout3"),
        (50, "accentBorderCallout1"),
        (51, "accentBorderCallout2"),
        (52, "accentBorderCallout3"),
        (53, "ribbon"),
        (54, "ribbon2"),
        (55, "chevron"),
        (56, "pentagon"),
        (57, "noSmoking"),
        (58, "star8"),
        (59, "star16"),
        (60, "star32"),
        (61, "wedgeRectCallout"),
        (62, "wedgeRoundRectCallout"),
        (63, "wedgeEllipseCallout"),
        (64, "wave"),
        (65, "foldedCorner"),
        (66, "leftArrow"),
        (67, "downArrow"),
        (68, "upArrow"),
        (69, "leftRightArrow"),
        (70, "upDownArrow"),
        (71, "irregularSeal1"),
        (72, "irregularSeal2"),
        (73, "lightningBolt"),
        (74, "heart"),
        (76, "quadArrow"),
        (77, "leftArrowCallout"),
        (78, "rightArrowCallout"),
        (79, "upArrowCallout"),
        (80, "downArrowCallout"),
        (81, "leftRightArrowCallout"),
        (82, "upDownArrowCallout"),
        (83, "quadArrowCallout"),
        (84, "bevel"),
        (85, "leftBracket"),
        (86, "rightBracket"),
        (87, "leftBrace"),
        (88, "rightBrace"),
        (89, "leftUpArrow"),
        (90, "bentUpArrow"),
        (91, "bentArrow"),
        (92, "star24"),
        (93, "stripedRightArrow"),
        (94, "notchedRightArrow"),
        (95, "blockArc"),
        (96, "smileyFace"),
        (97, "verticalScroll"),
        (98, "horizontalScroll"),
        (99, "circularArrow"),
        (101, "uturnArrow"),
        (102, "curvedRightArrow"),
        (103, "curvedLeftArrow"),
        (104, "curvedUpArrow"),
        (105, "curvedDownArrow"),
        (106, "cloudCallout"),
        (107, "ellipseRibbon"),
        (108, "ellipseRibbon2"),
        (109, "flowChartProcess"),
        (110, "flowChartDecision"),
        (111, "flowChartInputOutput"),
        (112, "flowChartPredefinedProcess"),
        (113, "flowChartInternalStorage"),
        (114, "flowChartDocument"),
        (115, "flowChartMultidocument"),
        (116, "flowChartTerminator"),
        (117, "flowChartPreparation"),
        (118, "flowChartManualInput"),
        (119, "flowChartManualOperation"),
        (120, "flowChartConnector"),
        (121, "flowChartPunchedCard"),
        (122, "flowChartPunchedTape"),
        (123, "flowChartSummingJunction"),
        (124, "flowChartOr"),
        (125, "flowChartCollate"),
        (126, "flowChartSort"),
        (127, "flowChartExtract"),
        (128, "flowChartMerge"),
        (130, "flowChartOnlineStorage"),
        (131, "flowChartMagneticTape"),
        (132, "flowChartMagneticDisk"),
        (133, "flowChartMagneticDrum"),
        (134, "flowChartDisplay"),
        (135, "flowChartDelay"),
        (176, "flowChartAlternateProcess"),
        (177, "flowChartOffpageConnector"),
        (178, "callout1"),
        (179, "accentCallout1"),
        (180, "borderCallout1"),
        (181, "accentBorderCallout1"),
        (182, "leftRightUpArrow"),
        (183, "sun"),
        (184, "moon"),
        (185, "bracketPair"),
        (186, "bracePair"),
        (187, "star4"),
        (188, "doubleWave"),
        (189, "actionButtonBlank"),
        (190, "actionButtonHome"),
        (191, "actionButtonHelp"),
        (192, "actionButtonInformation"),
        (193, "actionButtonForwardNext"),
        (194, "actionButtonBackPrevious"),
        (195, "actionButtonEnd"),
        (196, "actionButtonBeginning"),
        (197, "actionButtonReturn"),
        (198, "actionButtonDocument"),
        (199, "actionButtonSound"),
        (200, "actionButtonMovie"),
    ];
    NAMES
        .iter()
        .find(|(t, _)| *t == spt)
        .map_or("rect", |(_, n)| n)
}

/// The text warp (ECMA-376 Part 1, §20.1.10.76 ST_TextShapeType) of a shape whose outline is
/// its text (msosptTextPlainText …).
pub(crate) fn text_warp(spt: u16) -> Option<&'static str> {
    const WARPS: [&str; 40] = [
        "textPlain",
        "textStop",
        "textTriangle",
        "textTriangleInverted",
        "textChevron",
        "textChevronInverted",
        "textRingInside",
        "textRingOutside",
        "textArchUp",
        "textArchDown",
        "textCircle",
        "textButton",
        "textArchUpPour",
        "textArchDownPour",
        "textCirclePour",
        "textButtonPour",
        "textCurveUp",
        "textCurveDown",
        "textCascadeUp",
        "textCascadeDown",
        "textWave1",
        "textWave2",
        "textDoubleWave1",
        "textWave4",
        "textInflate",
        "textDeflate",
        "textInflateBottom",
        "textDeflateBottom",
        "textInflateTop",
        "textDeflateTop",
        "textDeflateInflate",
        "textDeflateInflateDeflate",
        "textFadeRight",
        "textFadeLeft",
        "textFadeUp",
        "textFadeDown",
        "textSlantUp",
        "textSlantDown",
        "textCanUp",
        "textCanDown",
    ];
    match spt {
        136..=175 => WARPS.get(usize::from(spt - 136)).copied(),
        24..=31 => Some("textPlain"),
        _ => None,
    }
}

/// Adjust values of the preset geometry from the adjust properties of a shape of `w` × `h`
/// (§2.3.6.10 adjustValue …: places in a box of 21 600 × 21 600), or from the defaults of the
/// shape type where these depend on its proportions in only one of the two formats.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn adjust(spt: u16, props: &Props, w: f64, h: f64) -> Vec<(&'static str, i64)> {
    const BOX: f64 = 21_600.0;
    let given = |i: u16| props.get(0x0147 + i).map(|v| f64::from(v.cast_signed()));
    let a = |i: u16, or: f64| given(i).unwrap_or(or);
    let ss = w.min(h).max(1.0);
    // A distance along the width or height as a share of the shorter side.
    let (dx, dy) = (|v: f64| v / BOX * w / ss, |v: f64| v / BOX * h / ss);
    let one = |v: f64| vec![("adj", v)];
    let two = |x: f64, y: f64| vec![("adj1", x), ("adj2", y)];
    let out = match spt {
        2 | 21 | 185 => one(a(0, 3600.0) / BOX),
        5 | 183 | 184 => one(a(0, if spt == 183 { 5400.0 } else { 10_800.0 }) / BOX),
        7 | 9 => one(dx(a(0, 5400.0))),
        10 => one(a(0, 6326.0) / BOX),
        11 | 23 => one(a(0, 5400.0) / BOX),
        84 => one(a(0, 2700.0) / BOX),
        16 | 22 => one(dy(a(0, 5400.0))),
        15 | 55 => one(dx(BOX - a(0, 16_200.0))),
        65 => one(dy(BOX - a(0, 18_900.0))),
        // Shaft, then head.
        13 => two(1.0 - a(1, 5400.0) / 10_800.0, dx(BOX - a(0, 16_200.0))),
        66 => two(1.0 - a(1, 5400.0) / 10_800.0, dx(a(0, 5400.0))),
        67 => two(1.0 - a(1, 5400.0) / 10_800.0, dy(BOX - a(0, 16_200.0))),
        68 => two(1.0 - a(1, 5400.0) / 10_800.0, dy(a(0, 5400.0))),
        69 => two(1.0 - a(1, 5400.0) / 10_800.0, dx(a(0, 4320.0))),
        70 => two(1.0 - a(0, 5400.0) / 10_800.0, dy(a(1, 4320.0))),
        // The tip, from the middle.
        61..=63 | 106 => two(a(0, 1350.0) / BOX - 0.5, a(1, 25_920.0) / BOX - 0.5),
        85 | 86 => one(dy(a(0, 1800.0))),
        87 | 88 => two(dy(a(0, 1800.0)), a(1, 10_800.0) / BOX),
        186 => one(a(0, 1800.0) / BOX),
        // The inner points, from the middle.
        187 => one(0.5 - a(0, 8100.0) / BOX),
        58 => one(0.5 - a(0, 2538.0) / BOX),
        59 | 60 | 92 => one(0.5 - a(0, 2700.0) / BOX),
        34 | 38 => vec![("adj1", a(0, 10_800.0) / BOX)],
        35 | 36 | 39 | 40 => (0..3u16)
            .zip(["adj1", "adj2", "adj3"])
            .filter(|(i, _)| *i < 2 || matches!(spt, 36 | 40))
            .map(|(i, n)| (n, a(i, 10_800.0) / BOX))
            .collect(),
        _ => Vec::new(),
    };
    out.into_iter()
        .map(|(n, v)| (n, (v * 100_000.0).round() as i64))
        .collect()
}

/// A segment of an outline, in EMU from the corner of the shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PptSeg {
    /// Start of a figure.
    Move(i64, i64),
    /// Straight line to.
    Line(i64, i64),
    /// Cubic curve: two control points and the end.
    Curve([i64; 6]),
    /// Back to the start of the figure.
    Close,
}

/// An outline of points.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PptPath {
    /// The inside is not filled.
    pub no_fill: bool,
    /// The outline is not drawn.
    pub no_line: bool,
    /// Its segments.
    pub segs: Vec<PptSeg>,
}

/// Points kept of an outline.
const MAX_POINTS: usize = 1 << 16;

/// Bytes of the IMsoArray (§2.2.49) that begins at `b`, its head of six bytes included.
pub(crate) fn array_len(b: &[u8]) -> Option<usize> {
    let size = match u16_at(b, 4).ok()? {
        0xFFF0 => 4,
        n => usize::from(n),
    };
    Some(usize::from(u16_at(b, 0).ok()?) * size + 6)
}

/// The elements of an IMsoArray (§2.2.49) and the bytes of each.
fn array(b: &[u8]) -> Option<(std::slice::ChunksExact<'_, u8>, usize)> {
    let count = usize::from(u16_at(b, 0).ok()?);
    let size = match u16_at(b, 4).ok()? {
        // Elements of eight bytes stored in four.
        0xFFF0 => 4,
        n => usize::from(n),
    };
    let data = b.get(6..)?;
    let len = count.checked_mul(size)?.min(data.len());
    (size > 0).then(|| (data[..len].chunks_exact(size), size))
}

/// The points of pWrapPolygonVertices (§2.3.4.6), in a box of 21 600 × 21 600.
pub(crate) fn wrap_points(b: &[u8]) -> Vec<(i64, i64)> {
    let Some((points, 8)) = array(b) else {
        return Vec::new();
    };
    let point = |p: &[u8]| Some((i32_at(p, 0).ok()?.into(), i32_at(p, 4).ok()?.into()));
    points.take(MAX_POINTS).map_while(point).collect()
}

/// The outline a shape of `cx` × `cy` EMU has by its points (pVertices §2.3.6.7,
/// pSegmentInfo §2.3.6.8), `None` when it has none or one with formulas.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn outline(props: &Props, cx: i64, cy: i64) -> Option<Vec<PptPath>> {
    let edge = |id: u16, or: i32| props.get(id).map_or(or, u32::cast_signed);
    let (l, t) = (edge(0x0140, 0), edge(0x0141, 0));
    let (r, b) = (edge(0x0142, 21_600), edge(0x0143, 21_600));
    #[allow(clippy::cast_precision_loss)]
    let scale = |v: i32, from: i32, to: i32, size: i64| -> i64 {
        let len = f64::from(to) - f64::from(from);
        if len.abs() < 1.0 {
            return 0;
        }
        ((f64::from(v) - f64::from(from)) / len * size as f64).round() as i64
    };
    let (vertices, size) = array(props.complex(0x0145)?)?;
    let mut points = Vec::new();
    for v in vertices.take(MAX_POINTS) {
        let (x, y) = if size == 4 {
            let s = |o| u16_at(v, o).map(|n| i32::from(n.cast_signed()));
            (s(0).ok()?, s(2).ok()?)
        } else {
            let (x, y) = (i32_at(v, 0).ok()?, i32_at(v, 4).ok()?);
            // 0x80000000 and a number: the result of a formula.
            if [x, y].iter().any(|v| v.cast_unsigned() >> 16 == 0x8000) {
                return None;
            }
            (x, y)
        };
        points.push((scale(x, l, r, cx), scale(y, t, b, cy)));
    }
    let mut points = points.into_iter();
    let first = points.next()?;
    let mut path = PptPath::default();
    let mut out = Vec::new();
    let Some((info, 2)) = props.complex(0x0146).and_then(array) else {
        // shapePath (§2.3.6.5): lines or curves through the points, closed or not.
        let kind = props.get(0x0144).unwrap_or(1);
        path.segs.push(PptSeg::Move(first.0, first.1));
        if kind == 2 || kind == 3 {
            while let (Some(a), Some(b), Some(c)) = (points.next(), points.next(), points.next()) {
                path.segs
                    .push(PptSeg::Curve([a.0, a.1, b.0, b.1, c.0, c.1]));
            }
        } else {
            path.segs.extend(points.map(|p| PptSeg::Line(p.0, p.1)));
        }
        if kind == 1 || kind == 3 {
            path.segs.push(PptSeg::Close);
        }
        return Some(vec![path]);
    };
    let mut points = std::iter::once(first).chain(points);
    let mut at = first;
    let mut start = first;
    // The control point of a quadratic curve whose end is still to come.
    let mut bend = None;
    for i in info {
        // MSOPATHINFO (§2.2.57): type and number of segments.
        let v = u16_at(i, 0).ok()?;
        let count = usize::from(v & 0x1FFF);
        // The end of a quadratic curve is the point of the line written after it; when no line
        // follows it is a point of its own (measured in files of the reference application).
        if let (Some(c), true) = (bend, v >> 13 != 0 && v >> 8 != 0xA9) {
            let Some(p) = points.next() else { break };
            path.segs.push(quadratic(at, c, p));
            (at, bend) = (p, None);
        }
        match v >> 13 {
            0 => {
                for _ in 0..count.max(1) {
                    let Some(p) = points.next() else { break };
                    path.segs.push(match bend.take() {
                        Some(c) => quadratic(at, c, p),
                        None => PptSeg::Line(p.0, p.1),
                    });
                    at = p;
                }
            }
            1 => {
                for _ in 0..count.max(1) {
                    let (Some(a), Some(b), Some(c)) = (points.next(), points.next(), points.next())
                    else {
                        break;
                    };
                    path.segs
                        .push(PptSeg::Curve([a.0, a.1, b.0, b.1, c.0, c.1]));
                    at = c;
                }
            }
            2 => {
                let Some(p) = points.next() else { break };
                path.segs.push(PptSeg::Move(p.0, p.1));
                (at, start) = (p, p);
            }
            3 => {
                path.segs.push(PptSeg::Close);
                at = start;
            }
            4 => {
                if !path.segs.is_empty() {
                    out.push(std::mem::take(&mut path));
                }
            }
            // MSOPATHESCAPEINFO (§2.2.58): the number of points in the low byte.
            5 => match (v >> 8) & 0x1F {
                k @ (7 | 8) => {
                    // Quarters of ellipses that start along the x axis or the y axis.
                    for q in 0..(v & 0xFF) {
                        let Some(p) = points.next() else { break };
                        path.segs.push(quarter(at, p, (k == 7) == (q % 2 == 0)));
                        at = p;
                    }
                }
                k @ 3..=6 => {
                    // Arcs: the box of the ellipse and two points on the rays where the arc begins
                    // and ends; 3 and 4 against the clock, 5 and 6 with it; 4 and 6 do not join it.
                    for _ in 0..(v & 0xFF).div_ceil(4) {
                        let mut p = [(0, 0); 4];
                        if p.iter_mut()
                            .any(|p| points.next().map(|n| *p = n).is_none())
                        {
                            break;
                        }
                        let join = k % 2 == 1 && !path.segs.is_empty();
                        at = arc(p, k > 4, join, &mut path.segs);
                        if !join {
                            start = (p[2].0, p[2].1);
                        }
                    }
                }
                9 => {
                    // Control points of quadratic curves, which meet half-way between two.
                    for _ in 0..(v & 0xFF) {
                        let Some(c) = points.next() else { break };
                        if let Some(b) = bend.replace(c) {
                            let p = (i64::midpoint(b.0, c.0), i64::midpoint(b.1, c.1));
                            path.segs.push(quadratic(at, b, p));
                            at = p;
                        }
                    }
                }
                10 => path.no_fill = true,
                11 => path.no_line = true,
                0 | 12..=16 => {}
                _ => return None,
            },
            _ => {}
        }
        if path.segs.len() > MAX_POINTS {
            break;
        }
    }
    if !path.segs.is_empty() {
        out.push(path);
    }
    (!out.is_empty()).then_some(out)
}

/// A quadratic curve from `a` to `b` with the control point `c`, with two control points.
fn quadratic(a: (i64, i64), c: (i64, i64), b: (i64, i64)) -> PptSeg {
    let near = |e: i64, c: i64| (e + 2 * c).div_euclid(3);
    PptSeg::Curve([
        near(a.0, c.0),
        near(a.1, c.1),
        near(b.0, c.0),
        near(b.1, c.1),
        b.0,
        b.1,
    ])
}

/// The arc of the ellipse in the box of the first two points from the ray through the third to the
/// ray through the last, in curves of at most a quarter; returns where it ends.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn arc(p: [(i64, i64); 4], clockwise: bool, join: bool, out: &mut Vec<PptSeg>) -> (i64, i64) {
    use std::f64::consts::{FRAC_PI_2, TAU};
    let mid = |a: i64, b: i64| f64::midpoint(a as f64, b as f64);
    let half = |a: i64, b: i64| ((b as f64 - a as f64) / 2.0).abs().max(1.0);
    let (cx, cy) = (mid(p[0].0, p[1].0), mid(p[0].1, p[1].1));
    let (rx, ry) = (half(p[0].0, p[1].0), half(p[0].1, p[1].1));
    let angle = |q: (i64, i64)| ((q.1 as f64 - cy) / ry).atan2((q.0 as f64 - cx) / rx);
    let (from, to) = (angle(p[2]), angle(p[3]));
    // y goes down: with the clock is towards larger angles.
    let mut sweep = if clockwise { to - from } else { from - to }.rem_euclid(TAU);
    if sweep < 1e-9 {
        sweep = TAU;
    }
    let n = (sweep / FRAC_PI_2 - 1e-9).ceil().max(1.0);
    let step = if clockwise { sweep / n } else { -sweep / n };
    let place = |x: f64, y: f64| ((cx + rx * x).round() as i64, (cy + ry * y).round() as i64);
    let first = place(from.cos(), from.sin());
    out.push(if join {
        PptSeg::Line(first.0, first.1)
    } else {
        PptSeg::Move(first.0, first.1)
    });
    let k = 4.0 / 3.0 * (step / 4.0).tan();
    let (mut a, mut end) = (from, first);
    for _ in 0..n as usize {
        let b = a + step;
        let c1 = place(a.cos() - k * a.sin(), a.sin() + k * a.cos());
        let c2 = place(b.cos() + k * b.sin(), b.sin() - k * b.cos());
        end = place(b.cos(), b.sin());
        out.push(PptSeg::Curve([c1.0, c1.1, c2.0, c2.1, end.0, end.1]));
        a = b;
    }
    end
}

/// A quarter of an ellipse from `a` to `b` that leaves `a` along the x axis or the y axis.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn quarter(a: (i64, i64), b: (i64, i64), along_x: bool) -> PptSeg {
    // How far the control points of a quarter circle are.
    const K: f64 = 0.552_284_8;
    let part = |from: i64, to: i64| from + ((to - from) as f64 * K).round() as i64;
    if along_x {
        PptSeg::Curve([part(a.0, b.0), a.1, b.0, part(b.1, a.1), b.0, b.1])
    } else {
        PptSeg::Curve([a.0, part(a.1, b.1), part(b.0, a.0), b.1, b.0, b.1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_known_once() {
        assert_eq!(preset_for(92), "star24");
        assert_eq!(preset_for(1), "rect");
        assert_eq!(preset_for(9999), "rect");
        assert_eq!(text_warp(136), Some("textPlain"));
        assert_eq!(text_warp(175), Some("textCanDown"));
        assert_eq!(text_warp(202), None);
    }

    #[test]
    fn adjust_values_follow_the_box() {
        let p = Props::default();
        // The head of an arrow is a quarter of its width.
        assert_eq!(
            adjust(13, &p, 200.0, 100.0),
            [("adj1", 50_000), ("adj2", 50_000)]
        );
        assert_eq!(adjust(2, &p, 200.0, 100.0), [("adj", 16_667)]);
        assert_eq!(adjust(1, &p, 200.0, 100.0), []);
    }

    fn arr(size: u16, items: &[Vec<u8>]) -> Vec<u8> {
        let n = u16::try_from(items.len()).unwrap();
        let mut b = [n, n, size].map(u16::to_le_bytes).concat();
        b.extend(items.concat());
        b
    }

    #[test]
    fn outlines_of_points() {
        let pt = |x: i16, y: i16| [x.to_le_bytes(), y.to_le_bytes()].concat();
        let info = |v: u16| v.to_le_bytes().to_vec();
        let mut p = Props::default();
        p.set(0x0142, 100);
        p.set(0x0143, 100);
        p.set_complex(
            0x0145,
            arr(
                0xFFF0,
                &[pt(0, 0), pt(100, 0), pt(100, 50), pt(50, 100), pt(0, 100)],
            ),
        );
        // Without segments: a closed polygon.
        let o = outline(&p, 1000, 2000).unwrap();
        assert_eq!(o[0].segs[2], PptSeg::Line(1000, 1000));
        assert_eq!(o[0].segs.last(), Some(&PptSeg::Close));
        // Move, line, curve, close, end.
        p.set_complex(
            0x0146,
            arr(
                2,
                &[
                    info(0x4000),
                    info(1),
                    info(0x2001),
                    info(0x6001),
                    info(0x8000),
                ],
            ),
        );
        let o = outline(&p, 1000, 2000).unwrap();
        assert_eq!(
            o[0].segs,
            [
                PptSeg::Move(0, 0),
                PptSeg::Line(1000, 0),
                PptSeg::Curve([1000, 1000, 500, 2000, 0, 2000]),
                PptSeg::Close
            ]
        );
    }

    /// The vertices and segments the reference application writes for a figure of a cubic and a
    /// quadratic curve and one of half an ellipse, in a box of 200 × 200.
    #[test]
    fn quadratic_curves_and_arcs() {
        let pt = |(x, y): &(i32, i32)| [x.to_le_bytes(), y.to_le_bytes()].concat();
        let points = [
            (0, 200),
            (50, 0),
            (150, 0),
            (200, 200),
            (100, 120),
            (0, 200),
            (0, 0),
            (0, -50),
            (200, 50),
            (0, 0),
            (200, 0),
        ];
        let mut p = Props::default();
        p.set(0x0142, 200);
        p.set(0x0143, 200);
        p.set_complex(0x0145, arr(8, &points.iter().map(pt).collect::<Vec<_>>()));
        let segs = [
            0x4000_u16, 0x2001, 0xA901, 0x6001, 0x8000, 0x4000, 0xAA00, 0xA504, 0x8000,
        ];
        p.set_complex(
            0x0146,
            arr(2, &segs.map(|v| v.to_le_bytes().to_vec()).to_vec()),
        );
        let o = outline(&p, 2000, 2000).unwrap();
        assert_eq!(
            o[0].segs,
            [
                PptSeg::Move(0, 2000),
                PptSeg::Curve([500, 0, 1500, 0, 2000, 2000]),
                PptSeg::Curve([1333, 1466, 666, 1466, 0, 2000]),
                PptSeg::Close
            ]
        );
        assert!(o[1].no_fill && !o[0].no_fill);
        // Over the top, as the clock goes.
        assert_eq!(o[1].segs[..2], [PptSeg::Move(0, 0), PptSeg::Line(0, 0)]);
        let ends: Vec<_> = (o[1].segs[2..].iter())
            .map(|s| match s {
                PptSeg::Curve(c) => (c[4], c[5]),
                _ => panic!("{s:?}"),
            })
            .collect();
        assert_eq!(ends, [(1000, -500), (2000, 0)]);

        // Curves with something behind them, and arcs that join: with the clock, then against it.
        let points = [
            (0, 200),
            (50, 0),
            (75, 50),
            (100, 100),
            (125, 50),
            (65, 30),
            (125, 70),
            (125, 50),
            (95, 70),
            (35, 50),
            (95, 90),
            (95, 70),
            (65, 50),
            (0, 200),
        ];
        p.set_complex(0x0145, arr(8, &points.iter().map(pt).collect::<Vec<_>>()));
        let segs = [
            0x4000_u16, 0xA901, 0x0001, 0xA901, 0x0001, 0xA504, 0xA304, 0x0001, 0x6001, 0x8000,
        ];
        p.set_complex(
            0x0146,
            arr(2, &segs.map(|v| v.to_le_bytes().to_vec()).to_vec()),
        );
        let o = outline(&p, 2000, 2000).unwrap();
        let ends: Vec<_> = (o[0].segs.iter())
            .map(|s| match s {
                PptSeg::Curve(c) => ('c', c[4], c[5]),
                PptSeg::Line(x, y) => ('l', *x, *y),
                PptSeg::Move(x, y) => ('m', *x, *y),
                PptSeg::Close => ('z', 0, 0),
            })
            .collect();
        assert_eq!(
            ends,
            [
                ('m', 0, 2000),
                ('c', 750, 500),
                ('c', 1250, 500),
                ('l', 1250, 500),
                ('c', 950, 700),
                ('l', 950, 700),
                ('c', 650, 500),
                ('l', 0, 2000),
                ('z', 0, 0)
            ]
        );
    }
}
