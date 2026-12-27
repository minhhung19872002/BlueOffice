//! What lies over a shape: the editing layer draws spelling marks and the prompts of empty
//! placeholders on top of the slide, and leaves out the parts another object hides. Objects later
//! in the shape tree are in front (ECMA-376 Part 1, §19.3.1.45 spTree).
//!
//! `{"cmd":"slideCovers","slide":0,"ids":[2,3]}` (a query) answers
//! `{ slideCovers: [{ id, d }] }`: for each shape with something over it the opaque areas in
//! front, as SVG path data in slide points.

use bo_render::{Command, Paint, PathSeg};
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;

use super::geom::Placed;
use crate::Engine;

#[derive(Deserialize)]
struct Query {
    cmd: String,
    slide: usize,
    ids: Vec<u32>,
}

/// `[a, b, c, d, e, f]` of [`Command::PushTransform`].
type Matrix = [f32; 6];
const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// First `inner`, then `outer`.
fn concat(inner: &Matrix, outer: &Matrix) -> Matrix {
    let [a, b, c, d, e, f] = *inner;
    let (x, y) = apply(outer, e, f);
    let [oa, ob, oc, od, ..] = *outer;
    [
        a * oa + b * oc,
        a * ob + b * od,
        c * oa + d * oc,
        c * ob + d * od,
        x,
        y,
    ]
}

fn apply(m: &Matrix, x: f32, y: f32) -> (f32, f32) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

fn moved(segs: &[PathSeg], m: &Matrix) -> Vec<PathSeg> {
    let at = |x: f32, y: f32| apply(m, x, y);
    segs.iter()
        .map(|s| match *s {
            PathSeg::M(x, y) => {
                let (x, y) = at(x, y);
                PathSeg::M(x, y)
            }
            PathSeg::L(x, y) => {
                let (x, y) = at(x, y);
                PathSeg::L(x, y)
            }
            PathSeg::Q(a, b, x, y) => {
                let ((a, b), (x, y)) = (at(a, b), at(x, y));
                PathSeg::Q(a, b, x, y)
            }
            PathSeg::C(a, b, c, d, x, y) => {
                let ((a, b), (c, d), (x, y)) = (at(a, b), at(c, d), at(x, y));
                PathSeg::C(a, b, c, d, x, y)
            }
            PathSeg::Z => PathSeg::Z,
        })
        .collect()
}

/// Left, top, right and bottom of the points of a path.
fn bounds(segs: &[PathSeg]) -> [f32; 4] {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for s in segs {
        let (x, y) = match *s {
            PathSeg::M(x, y) | PathSeg::L(x, y) | PathSeg::Q(.., x, y) | PathSeg::C(.., x, y) => {
                (x, y)
            }
            PathSeg::Z => continue,
        };
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    }
    b
}

/// The areas `commands` paint without letting anything through: opaque fills and pictures, those
/// of tables and charts as well. Content with a reduced opacity is left out.
fn opaque_areas(commands: &[Command]) -> Vec<Vec<PathSeg>> {
    let mut out: Vec<Vec<PathSeg>> = Vec::new();
    // Clip areas around the current command, on the slide.
    let mut clips: Vec<Vec<PathSeg>> = Vec::new();
    let mut outer: Vec<Matrix> = Vec::new();
    let mut m = IDENTITY;
    let mut faint = 0usize;
    for c in commands {
        let area = match c {
            Command::PushTransform { m: own } => {
                outer.push(m);
                m = concat(own, &m);
                None
            }
            Command::PopTransform => {
                m = outer.pop().unwrap_or(IDENTITY);
                None
            }
            Command::PushOpacity { .. } | Command::PushGroup { .. } => {
                faint += 1;
                None
            }
            Command::PopOpacity | Command::PopGroup => {
                faint = faint.saturating_sub(1);
                None
            }
            Command::PushClipPath { segs } => {
                clips.push(moved(segs, &m));
                None
            }
            Command::PushClip { x, y, w, h } => {
                clips.push(moved(&rect(*x, *y, *w, *h), &m));
                None
            }
            Command::PopClip => {
                clips.pop();
                None
            }
            Command::Path {
                segs,
                fill: Some(p),
                ..
            } if is_opaque(p) => Some(segs.clone()),
            Command::FillRect { x, y, w, h, color } if color.3 == 255 => Some(rect(*x, *y, *w, *h)),
            Command::Image {
                x,
                y,
                w,
                h,
                rotation,
                ..
            } if *rotation == 0.0 => Some(rect(*x, *y, *w, *h)),
            _ => None,
        };
        let (Some(a), 0) = (area, faint) else {
            continue;
        };
        let a = moved(&a, &m);
        // What fills a clip area shows inside it only.
        let shown = match clips.last() {
            Some(clip) => {
                let (inner, all) = (bounds(clip), bounds(&a));
                let fills = all[0] <= inner[0] + 0.5
                    && all[1] <= inner[1] + 0.5
                    && all[2] >= inner[2] - 0.5
                    && all[3] >= inner[3] - 0.5;
                if fills {
                    clip.clone()
                } else {
                    a
                }
            }
            None => a,
        };
        if out.last() != Some(&shown) {
            out.push(shown);
        }
    }
    out
}

fn is_opaque(p: &Paint) -> bool {
    match p {
        Paint::Solid { color } => color.3 == 255,
        Paint::Linear { stops, .. } | Paint::Radial { stops, .. } => {
            stops.iter().all(|s| s.color.3 == 255)
        }
    }
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Vec<PathSeg> {
    vec![
        PathSeg::M(x, y),
        PathSeg::L(x + w, y),
        PathSeg::L(x + w, y + h),
        PathSeg::L(x, y + h),
        PathSeg::Z,
    ]
}

/// Index in the shape tree of the top-level object that is or holds shape `id`.
fn top_index(placed: &[Placed], id: u32) -> Option<usize> {
    placed.iter().find_map(|p| {
        if p.id == id || top_index(&p.children, id).is_some() {
            p.path.first().copied()
        } else {
            None
        }
    })
}

impl Engine {
    /// Answers the `slideCovers` query; `None` for any other command.
    pub(crate) fn slide_covers_json(&mut self, json: &str) -> Option<crate::Result<String>> {
        if !json.contains("\"slideCovers\"") {
            return None;
        }
        let q: Query = serde_json::from_str(json).ok()?;
        if q.cmd != "slideCovers" {
            return None;
        }
        Some(Ok(
            json!({ "slideCovers": self.covers(q.slide, &q.ids) }).to_string()
        ))
    }

    fn covers(&mut self, slide: usize, ids: &[u32]) -> Vec<serde_json::Value> {
        let Some(pres) = self.pres.as_ref() else {
            return Vec::new();
        };
        let Some(count) = pres.slides.get(slide).map(|s| s.data.shapes.len()) else {
            return Vec::new();
        };
        let placed = super::geom::place_slide(pres, slide);
        let at: Vec<(u32, usize)> = ids
            .iter()
            .filter_map(|&id| top_index(&placed, id).map(|i| (id, i)))
            .collect();
        let Some(first) = at.iter().map(|&(_, i)| i + 1).min() else {
            return Vec::new();
        };
        let mut above: BTreeMap<usize, String> = BTreeMap::new();
        for i in first..count {
            let opts = bo_pptx::RenderOptions {
                layer: Some(bo_pptx::ShapeRange {
                    start: i,
                    end: i + 1,
                    backdrop: false,
                }),
                ..bo_pptx::RenderOptions::default()
            };
            let Ok(page) =
                bo_pptx::render_with(pres, slide, &mut self.fonts, &mut self.images, &opts)
            else {
                continue;
            };
            let d: String = opaque_areas(&page.commands)
                .iter()
                .map(|a| crate::slide_export::svg::path_data(a))
                .collect();
            if !d.is_empty() {
                above.insert(i, d);
            }
        }
        at.into_iter()
            .filter_map(|(id, i)| {
                let d: String = above.range(i + 1..).map(|(_, d)| d.as_str()).collect();
                (!d.is_empty()).then(|| json!({ "id": id, "d": d }))
            })
            .collect()
    }
}
