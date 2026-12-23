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

/// The areas `commands` paint without letting anything through: opaque fills and pictures.
/// Content under a transform (tables, charts) or a reduced opacity is left out.
fn opaque_areas(commands: &[Command]) -> Vec<Vec<PathSeg>> {
    let mut out: Vec<Vec<PathSeg>> = Vec::new();
    // Clip areas around the current command; what fills one shows inside it only.
    let mut clips: Vec<Vec<PathSeg>> = Vec::new();
    let mut skip = 0usize;
    for c in commands {
        let area = match c {
            Command::PushTransform { .. }
            | Command::PushOpacity { .. }
            | Command::PushGroup { .. } => {
                skip += 1;
                None
            }
            Command::PopTransform | Command::PopOpacity | Command::PopGroup => {
                skip = skip.saturating_sub(1);
                None
            }
            Command::PushClipPath { segs } => {
                clips.push(segs.clone());
                None
            }
            Command::PushClip { x, y, w, h } => {
                clips.push(rect(*x, *y, *w, *h));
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
        if let (Some(a), 0) = (area, skip) {
            let shown = clips.last().cloned().unwrap_or(a);
            if out.last() != Some(&shown) {
                out.push(shown);
            }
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
