//! Drawings of the preset shapes for the Shapes galleries, evaluated from the definitions of
//! ECMA-376 Part 1, Annex D (§20.1.9.18 prstGeom) in a square of 24 units.
//! `BO_WRITE_ICONS=1 cargo test -p bo-drawingml --test shape_icons` writes them again.
#![allow(clippy::unwrap_used)]

use bo_drawingml::geom::{eval_preset, Seg};
use bo_drawingml::preset_names;
use std::fmt::Write as _;

/// Width and height a shape is drawn at.
fn size(name: &str) -> (f64, f64) {
    let has = |list: &[&str]| list.iter().any(|p| name.contains(p));
    if name.starts_with("callout") || name.starts_with("borderC") || name.contains("Callout1") {
        (15.0, 10.0)
    } else if has(&["leftBrac", "rightBrac"]) {
        (6.0, 18.0)
    } else if matches!(name, "upArrow" | "downArrow" | "upDownArrow" | "can") {
        (12.0, 18.0)
    } else if has(&[
        "star",
        "gear",
        "irregularSeal",
        "mathM",
        "mathP",
        "mathD",
        "quad",
    ]) || matches!(
        name,
        "sun"
            | "donut"
            | "noSmoking"
            | "smileyFace"
            | "blockArc"
            | "circularArrow"
            | "plus"
            | "pie"
            | "chord"
            | "arc"
            | "teardrop"
            | "heart"
            | "diamond"
            | "octagon"
            | "decagon"
            | "dodecagon"
            | "heptagon"
            | "pentagon"
            | "cube"
            | "lightningBolt"
            | "foldedCorner"
            | "diagStripe"
            | "corner"
            | "halfFrame"
            | "flowChartConnector"
            | "flowChartOr"
            | "flowChartSummingJunction"
            | "flowChartOffpageConnector"
            | "verticalScroll"
            | "flowChartCollate"
            | "flowChartSort"
            | "flowChartMagneticDisk"
    ) {
        (17.0, 17.0)
    } else {
        (19.0, 14.0)
    }
}

fn icon(name: &str) -> String {
    // Drawn large: fixed parts of some definitions are in whole EMU.
    const K: f64 = 10_000.0;
    let (w, h) = size(name);
    let e = eval_preset(name, &[], w * K, h * K).unwrap().unwrap();
    let outlined = e.paths.iter().any(|p| p.stroke);
    let segs: Vec<Seg> = e
        .paths
        .iter()
        .filter(|p| p.stroke || !outlined)
        .flat_map(|p| p.segs.iter().copied())
        .collect();
    let ends = |s: &Seg| match *s {
        Seg::Move(x, y)
        | Seg::Line(x, y)
        | Seg::Quad(_, _, x, y)
        | Seg::Cubic(_, _, _, _, x, y) => Some((x / K, y / K)),
        Seg::Close => None,
    };
    // What sticks out (the line of a callout) is brought in, everything is put in the middle.
    let fold = |f: fn(f64, f64) -> f64, of: fn((f64, f64)) -> f64, from: f64| {
        segs.iter().filter_map(ends).map(of).fold(from, f)
    };
    let (x0, x1) = (
        fold(f64::min, |p| p.0, f64::MAX),
        fold(f64::max, |p| p.0, f64::MIN),
    );
    let (y0, y1) = (
        fold(f64::min, |p| p.1, f64::MAX),
        fold(f64::max, |p| p.1, f64::MIN),
    );
    let k = (20.0 / (x1 - x0).max(y1 - y0)).min(1.0);
    let at = |x: f64, y: f64| {
        let n = |v: f64| {
            let v = (v * 10.0).round() / 10.0;
            if v == 0.0 {
                0.0
            } else {
                v
            }
        };
        format!(
            "{} {}",
            n(12.0 + (x / K - f64::midpoint(x0, x1)) * k),
            n(12.0 + (y / K - f64::midpoint(y0, y1)) * k)
        )
    };
    let mut d = String::new();
    for s in &segs {
        match *s {
            Seg::Move(x, y) => write!(d, "M{}", at(x, y)),
            Seg::Line(x, y) => write!(d, "L{}", at(x, y)),
            Seg::Quad(a, b, x, y) => write!(d, "Q{} {}", at(a, b), at(x, y)),
            Seg::Cubic(a, b, p, q, x, y) => write!(d, "C{} {} {}", at(a, b), at(p, q), at(x, y)),
            Seg::Close => write!(d, "Z"),
        }
        .unwrap();
    }
    d
}

/// The same text with numbers at most one rounding step (0.1) apart: the
/// sines and cosines of the platforms differ in their last digit, which can
/// round a coordinate the other way.
fn same_drawing(a: &str, b: &str) -> bool {
    let parts = |s: &str| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut number = false;
        for c in s.chars() {
            let n = c.is_ascii_digit() || c == '.' || c == '-';
            match out.last_mut() {
                Some(last) if n == number => last.push(c),
                _ => out.push(c.into()),
            }
            number = n;
        }
        out
    };
    let (a, b) = (parts(a), parts(b));
    a.len() == b.len()
        && a.iter().zip(&b).all(|(x, y)| {
            x == y
                || matches!((x.parse::<f64>(), y.parse::<f64>()), (Ok(x), Ok(y)) if (x - y).abs() < 0.11)
        })
}

#[test]
fn the_galleries_draw_the_shapes_as_they_are_defined() {
    let mut json = String::from("{\n");
    let names = preset_names();
    for (i, name) in names.iter().enumerate() {
        let end = if i + 1 < names.len() { "," } else { "" };
        writeln!(json, "  \"{name}\": \"{}\"{end}", icon(name)).unwrap();
    }
    json.push_str("}\n");
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packages/ui/src/shapeIcons.json"
    );
    if std::env::var_os("BO_WRITE_ICONS").is_some() {
        std::fs::write(file, &json).unwrap();
    }
    let kept = std::fs::read_to_string(file).unwrap().replace("\r\n", "\n");
    assert!(
        same_drawing(&kept, &json),
        "write shapeIcons.json again (BO_WRITE_ICONS=1)"
    );
}
