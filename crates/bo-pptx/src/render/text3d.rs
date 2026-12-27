//! The text of a shape as one solid (ECMA-376 Part 1, §21.1.2.1.1 bodyPr with §20.1.5.9 scene3d
//! and §20.1.5.12 sp3d), and the reflection of text that is bent or turned as a whole
//! (§20.1.8.50 reflection of §21.1.2.3.9 rPr).
//!
//! The outlines of the letters are seen through the camera of the scene; their depth is a stack
//! of copies behind them, and a bevel the shade of its edges: light from the upper left, as
//! measured on the reference app.

use crate::shape_fx::{box_of, draw_reflection, reflection_in};
use crate::three_d::{solid_of, Solid};
use bo_drawingml::effects::Reflection;
use bo_drawingml::props::parse_effects;
use bo_model::slide::{Extra, Shape, TextBody, TextRun};
use bo_render::{Command, Paint, PathSeg, Rgba};
use bo_text::FontManager;

/// Copies that make up the depth of letters.
const LAYERS: usize = 12;

/// The solid of the text of a shape: the nearest level with a scene or a solid.
pub(super) fn solid(chain: &[&Shape]) -> Option<Solid> {
    let of = |s: &&Shape| -> Vec<Extra> {
        let extra = s.text.as_ref().map(|t| t.body_pr.extra.as_slice());
        extra
            .unwrap_or_default()
            .iter()
            .filter(|e| matches!(e.xml.local(), "scene3d" | "sp3d"))
            .cloned()
            .collect()
    };
    let extra = chain.iter().map(of).find(|v| !v.is_empty())?;
    solid_of(&extra)
}

/// Reflection of the letters `tb` starts with.
pub(super) fn reflection(tb: &TextBody) -> Option<Reflection> {
    let runs = tb.paragraphs.iter().flat_map(|p| &p.runs);
    let props = runs.filter_map(|r| match r {
        TextRun::Run { props, .. } | TextRun::Field { props, .. } => Some(props),
        _ => None,
    });
    let mut lists = props.map(|p| p.extra.iter().find(|e| e.xml.local() == "effectLst"));
    reflection_in(&parse_effects(&lists.next()??.xml))
}

/// The mirrored copy of the finished text below it.
pub(super) fn reflect(r: &Reflection, cmds: Vec<Command>) -> Vec<Command> {
    let points = cmds.iter().flat_map(|c| match c {
        Command::Path { segs, .. } => segs.iter().filter_map(ends).collect::<Vec<_>>(),
        _ => Vec::new(),
    });
    let Some(b) = box_of(points) else { return cmds };
    let mut out = Vec::with_capacity(cmds.len() * 2);
    draw_reflection(r, b, &cmds, &mut out);
    out.extend(cmds);
    out
}

fn ends(s: &PathSeg) -> Option<(f64, f64)> {
    match *s {
        PathSeg::M(x, y)
        | PathSeg::L(x, y)
        | PathSeg::Q(_, _, x, y)
        | PathSeg::C(_, _, _, _, x, y) => Some((f64::from(x), f64::from(y))),
        PathSeg::Z => None,
    }
}

#[allow(clippy::cast_possible_truncation)]
fn moved(segs: &[PathSeg], dx: f64, dy: f64) -> Vec<PathSeg> {
    let mut out = segs.to_vec();
    crate::wordart::map_points(&mut out, |x, y| (x + dx, y + dy));
    out
}

fn darker(c: Rgba, k: f64) -> Rgba {
    let ch = |v: u8| (f64::from(v) * k).round().clamp(0.0, 255.0) as u8;
    Rgba(ch(c.0), ch(c.1), ch(c.2), c.3)
}

/// The commands of a text (letters in a reading frame, `frame` its
/// matrix to the box) as the solid `s`, seen by a
/// camera in front of `middle`.
pub(super) fn draw(
    s: &Solid,
    frame: [f64; 6],
    middle: (f64, f64),
    side: Option<Rgba>,
    fonts: &FontManager,
    mut cmds: Vec<Command>,
) -> Vec<Command> {
    // Letters with a transform of their own stay as they are.
    if cmds
        .iter()
        .any(|c| matches!(c, Command::PushTransform { .. }))
    {
        return cmds;
    }
    crate::wordart::outline_text(&mut cmds, fonts);
    s.lit.apply(&mut cmds);
    let view = s.view();
    let [a, b, c, d, dx, dy] = frame;
    // The frame is turned and moved only: the inverse of the turn is its transpose.
    let turned = |x: f64, y: f64| (a * x + c * y + dx, b * x + d * y + dy);
    let back = |x: f64, y: f64| (a * x + b * y, c * x + d * y);
    let see = |x: f64, y: f64| {
        let (px, py) = turned(x, y);
        let size = (middle.0 * 2.0, middle.1 * 2.0);
        let (vx, vy) = view.point((px, py), size);
        back(vx - dx, vy - dy)
    };
    for c in &mut cmds {
        if let Command::Path { segs, .. }
        | Command::BlurPath { segs, .. }
        | Command::PushClipPath { segs } = c
        {
            crate::wordart::map_points(segs, see);
        }
    }
    // How far the back of the letters lies from their front.
    let deep = back(-view.m[0][2] * s.depth, -view.m[1][2] * s.depth);
    let mut out = Vec::with_capacity(cmds.len() * 2);
    for cmd in cmds {
        let Command::Path {
            segs,
            fill: Some(Paint::Solid { color }),
            ..
        } = &cmd
        else {
            out.push(cmd);
            continue;
        };
        if deep.0.hypot(deep.1) > 0.25 {
            let color = side.unwrap_or_else(|| darker(*color, 0.6));
            for k in (1..=LAYERS).rev() {
                let t = k as f64 / LAYERS as f64;
                out.push(Command::Path {
                    segs: moved(segs, deep.0 * t, deep.1 * t),
                    fill: Some(Paint::Solid { color }),
                    stroke: None,
                });
            }
        }
        let Some((w, _, _)) = &s.bevel else {
            out.push(cmd);
            continue;
        };
        let edge = (w / 5.0).clamp(0.3, 2.0);
        let light = back(-edge, -edge);
        out.push(Command::Path {
            segs: segs.clone(),
            fill: Some(Paint::Solid {
                color: darker(*color, 0.3),
            }),
            stroke: None,
        });
        out.push(Command::PushClipPath { segs: segs.clone() });
        #[allow(clippy::cast_possible_truncation)]
        out.push(Command::BlurPath {
            segs: moved(segs, light.0, light.1),
            color: darker(*color, 0.85),
            radius: edge as f32,
            spread: 0.0,
        });
        out.push(Command::PopClip);
    }
    out
}
