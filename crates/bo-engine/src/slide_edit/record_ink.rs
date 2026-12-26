//! Recorded ink played back as it was drawn (SLIDE-REC-001): the InkML time channel `T`
//! ([MS-ODRAWXML] §2.1.4 ink content parts, InkML §3.1.1 trace formats) says when each point
//! was made; the slide show and the video export draw the points made so far.

use super::ink::{self, InkStrokeOut};
use super::record::{recorded, RecKind};
use super::show::{AnimOut, LayerOut};
use bo_drawingml::geom::Seg;
use bo_drawingml::ink::{stroke_outline, Tip, TipAt};
use bo_model::slide::{Presentation, ShapeNode};
use bo_render::{Command, PageList, Paint, PathSeg, Rgba};
use serde::Serialize;

/// Longest replay of one ink object (ms).
const MAX_MS: f64 = 3_600_000.0;

/// The strokes of a layer that is recorded ink.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerInk {
    /// From the first point to the last (ms).
    pub duration_ms: u32,
    /// Strokes; their `times` count from the first point of the ink.
    pub strokes: Vec<InkStrokeOut>,
    /// Tips of every stroke, for frames drawn here.
    #[serde(skip)]
    tips: Vec<(Vec<TipAt>, Tip)>,
}

fn layer_ink(o: &ink::Obj) -> Option<LayerInk> {
    let mut strokes = Vec::with_capacity(o.traces.len());
    let mut tips = Vec::with_capacity(o.traces.len());
    let mut first = f64::INFINITY;
    let mut last = 0.0f64;
    for t in &o.traces {
        let times: Vec<f64> = t.samples.iter().map(|s| s.t).collect::<Option<_>>()?;
        if times.is_empty() || times.iter().any(|t| !t.is_finite()) {
            return None;
        }
        for &t in &times {
            first = first.min(t);
            last = last.max(t);
        }
        let mut s = ink::stroke_out(o, t);
        s.times = Some(times);
        strokes.push(s);
        tips.push((o.slide_tips(t), t.brush.tip));
    }
    if strokes.is_empty() {
        return None;
    }
    for s in &mut strokes {
        for t in s.times.iter_mut().flatten() {
            *t -= first;
        }
    }
    Some(LayerInk {
        duration_ms: (last - first).clamp(0.0, MAX_MS).ceil() as u32,
        strokes,
        tips,
    })
}

/// The frame of an ink object is turned or mirrored (its strokes are then not where the
/// points say).
fn turned(n: &ShapeNode) -> bool {
    bo_pptx::ink::node_content_part(n)
        .and_then(bo_pptx::ink::content_part_xfrm)
        .is_some_and(|x| {
            x.rot.unwrap_or(0) != 0 || x.flip_h == Some(true) || x.flip_v == Some(true)
        })
}

/// Give the layers holding one recorded ink object their strokes, and its "appear" effect
/// the time the drawing takes.
pub(super) fn replay(
    pres: &Presentation,
    slide: usize,
    layers: &mut [LayerOut],
    animations: &mut [AnimOut],
) {
    let Some(s) = pres.slides.get(slide) else {
        return;
    };
    let ids: Vec<u32> = s
        .data
        .shapes
        .iter()
        .filter_map(recorded)
        .filter(|(k, _)| *k == RecKind::Ink)
        .map(|(_, id)| id)
        .collect();
    if ids.is_empty() {
        return;
    }
    for o in ink::objects(pres, slide) {
        if !ids.contains(&o.id) || s.data.shapes.get(o.index).is_none_or(turned) {
            continue;
        }
        let mut effects = animations.iter_mut().filter(|a| a.shape_id == o.id);
        // One effect only, the recording's own.
        let (Some(a), None) = (effects.next(), effects.next()) else {
            continue;
        };
        if a.effect != "appear" || a.class != "entr" || a.trigger_shape.is_some() {
            continue;
        }
        let Some(l) = a.layer.and_then(|l| layers.get_mut(l)) else {
            continue;
        };
        if l.backdrop || l.ids != [o.id] {
            continue;
        }
        if let Some(ink) = layer_ink(&o) {
            a.end_ms = a.end_ms.max(a.start_ms.saturating_add(ink.duration_ms));
            l.ink = Some(ink);
        }
    }
}

fn path(segs: &[Seg]) -> Vec<PathSeg> {
    let f = |v: f64| v as f32;
    segs.iter()
        .map(|s| match *s {
            Seg::Move(x, y) => PathSeg::M(f(x), f(y)),
            Seg::Line(x, y) => PathSeg::L(f(x), f(y)),
            Seg::Quad(a, b, x, y) => PathSeg::Q(f(a), f(b), f(x), f(y)),
            Seg::Cubic(a, b, c, d, x, y) => PathSeg::C(f(a), f(b), f(c), f(d), f(x), f(y)),
            Seg::Close => PathSeg::Z,
        })
        .collect()
}

impl LayerInk {
    /// The ink as drawn `ms` after its first point, on a page the size of `page`.
    pub(super) fn page_at(&self, page: &PageList, ms: f64) -> PageList {
        let mut commands = Vec::new();
        for (s, (tips, tip)) in self.strokes.iter().zip(&self.tips) {
            let n = s
                .times
                .iter()
                .flatten()
                .take_while(|t| **t <= ms)
                .count()
                .min(tips.len());
            if n == 0 {
                continue;
            }
            let [_, r, g, b] = u32::from_str_radix(&s.color, 16).unwrap_or(0).to_be_bytes();
            commands.push(Command::Path {
                segs: path(&stroke_outline(&tips[..n], *tip)),
                fill: Some(Paint::Solid {
                    color: Rgba(r, g, b, (s.opacity.clamp(0.0, 1.0) * 255.0).round() as u8),
                }),
                stroke: None,
            });
        }
        PageList {
            width: page.width,
            height: page.height,
            commands,
        }
    }
}
