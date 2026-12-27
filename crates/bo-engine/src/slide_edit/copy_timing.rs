//! What a copied shape does in the show goes with it: its effects, their builds and sounds, and
//! how a clip plays (ECMA-376 Part 1, §19.5 timing). Used by Duplicate and by copy and paste.
//!
//! Black-box measurement of the reference presentation app (2026-12-27): the effects of the copies
//! follow all others, in their order and with their starts. A copy that a click on another shape
//! starts keeps that when the other shape was copied along; else it waits for a click like any
//! effect.

use super::ops::Tx;
use super::{all_ids, EditError, R};
use bo_model::slide::{Build, Presentation, ShapeNode, Timing, XmlElement, XmlNode};

/// The part of a slide's timing that belongs to the shapes `ids`.
fn of_shapes(t: &Timing, ids: &[u32]) -> Timing {
    let has = |id: u32| ids.contains(&id);
    Timing {
        animations: (t.animations.iter())
            .filter(|a| has(a.shape_id))
            .cloned()
            .collect(),
        // §19.5 video / audio: the media nodes. Other nodes belong to no shape we know.
        others: (t.others.iter())
            .filter(|o| matches!(o.local(), "video" | "audio"))
            .filter(|o| ids.iter().any(|id| super::media_playback::targets(o, *id)))
            .cloned()
            .collect(),
        builds: (t.builds.iter())
            .filter(|b| b.key().is_some_and(|(id, _)| has(id)))
            .cloned()
            .collect(),
        source: None,
    }
}

/// The ids of nodes and of what they hold, in document order.
pub(super) fn ids_of(nodes: &[ShapeNode]) -> Vec<u32> {
    let mut ids = Vec::new();
    for n in nodes {
        all_ids(n, &mut ids);
    }
    ids
}

/// The timing of the shapes `nodes` of a slide.
pub(super) fn take(pres: &Presentation, slide: usize, nodes: &[ShapeNode]) -> Timing {
    let t = pres.slides.get(slide).and_then(|s| s.timing.as_ref());
    t.map_or_else(Timing::default, |t| of_shapes(t, &ids_of(nodes)))
}

/// Calls `f` for every attribute of `el` and below.
fn each_attr(el: &mut XmlElement, f: &mut impl FnMut(&str, &mut String)) {
    for (k, v) in &mut el.attrs {
        f(k, v);
    }
    for c in &mut el.children {
        if let XmlNode::Element(e) = c {
            each_attr(e, f);
        }
    }
}

/// Relationships the timing of the shapes `nodes` refers to: the sounds of effects (§19.5 sndTgt).
pub(super) fn rel_ids(pres: &Presentation, slide: usize, nodes: &[ShapeNode]) -> Vec<String> {
    let t = take(pres, slide, nodes);
    let mut out: Vec<String> = Vec::new();
    for a in &t.animations {
        out.extend(a.opts.sound.iter().map(|s| s.embed.clone()));
    }
    let sources = t.animations.iter().filter_map(|a| a.source.as_ref());
    for x in sources.chain(&t.others) {
        each_attr(&mut x.clone(), &mut |k, v| {
            if k.starts_with("r:") {
                out.push(v.clone());
            }
        });
    }
    out.sort();
    out.dedup();
    out
}

/// Gives the copies of shapes what the shapes do: `ids` and `rels` are what the shapes and the
/// relationships of `t` are called now (old, new).
pub(super) fn give(
    tx: &mut Tx<'_>,
    slide: usize,
    t: &Timing,
    ids: &[(u32, u32)],
    rels: &[(String, String)],
) -> R<()> {
    if t.animations.is_empty() && t.others.is_empty() {
        return Ok(());
    }
    let id = |old: u32| ids.iter().find(|(o, _)| *o == old).map(|(_, n)| *n);
    let rel = |old: &str| rels.iter().find(|(o, _)| o == old).map(|(_, n)| n.clone());
    let rename = |x: &mut XmlElement| {
        each_attr(x, &mut |k, v| {
            // §19.5.72 spTgt, [MS-PPTX] §2.3.1.1 bmkTgt.
            if k == "spid" {
                if let Some(n) = v.parse().ok().and_then(id) {
                    *v = n.to_string();
                }
            } else if k.starts_with("r:") {
                if let Some(n) = rel(v) {
                    *v = n;
                }
            }
        });
    };
    let s = tx.pres.slides.get(slide);
    let s = s.ok_or(EditError::Refused("noSlide"))?;
    let mut to = s.timing.clone().unwrap_or_default();
    for a in &t.animations {
        let Some(shape) = id(a.shape_id) else {
            continue;
        };
        let mut a = a.clone();
        a.shape_id = shape;
        a.trigger_shape = a.trigger_shape.and_then(id);
        if a.trigger_shape.is_none() {
            a.trigger_bookmark = None;
        }
        if let Some(s) = a.opts.sound.as_mut() {
            if let Some(n) = rel(&s.embed) {
                s.embed = n;
            }
        }
        if let Some(x) = a.source.as_mut() {
            rename(x);
        }
        to.animations.push(a);
    }
    for o in &t.others {
        let mut o = o.clone();
        rename(&mut o);
        to.others.push(o);
    }
    for b in &t.builds {
        let mut b = b.clone();
        match &mut b {
            Build::Paragraph(p) => p.shape_id = id(p.shape_id).unwrap_or(p.shape_id),
            Build::Graphic(g) => g.shape_id = id(g.shape_id).unwrap_or(g.shape_id),
            Build::Other(x) => rename(x),
        }
        to.builds.push(b);
    }
    tx.fields(slide, |f| f.timing = Some(to))?;
    Ok(())
}
