//! How a slide's effects started before it was recorded (SLIDE-REC-001).
//!
//! A recording turns the clicks into times (`withEffect` + delay, [`super::record::retime`]).
//! The original start of every effect (ECMA-376 Part 1, §19.5.29 cTn@nodeType, §19.5.25
//! cond@delay) is kept in an extension of the slide (`p:sld/p:extLst`, §19.3.1.38), which other
//! producers ignore: clearing the timings puts the effects back, and a slide recorded again
//! plays with its clicks.

use super::media_playback::parse_el;
use super::ops::{OpError, SlideOp, Tx};
use super::record::{recorded, retime, NS_REC};
use super::R;
use bo_model::slide::{
    AnimClass, AnimTrigger, Animation, Extra, Presentation, Slide, Timing, XmlElement, XmlNode,
};

/// Extension URI of the kept effect starts (BlueOffice's own GUID).
pub const TIMING_EXT_URI: &str = "{6C1D9B52-3E0A-4F7C-8D41-B10E5A1DEC02}";

/// The start of one effect before the recording.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Start {
    shape: u32,
    class: String,
    preset: Option<u32>,
    trigger: AnimTrigger,
    delay_ms: u32,
}

fn class_attr(c: &AnimClass) -> &str {
    match c {
        AnimClass::Entrance => "entr",
        AnimClass::Exit => "exit",
        AnimClass::Emphasis => "emph",
        AnimClass::Path => "path",
        AnimClass::Other(s) => s,
    }
}

impl Start {
    fn of(a: &Animation) -> Start {
        Start {
            shape: a.shape_id,
            class: class_attr(&a.class).to_owned(),
            preset: a.preset_id,
            trigger: a.trigger,
            delay_ms: a.delay_ms,
        }
    }

    fn is_of(&self, a: &Animation) -> bool {
        self.shape == a.shape_id
            && self.class == class_attr(&a.class)
            && self.preset == a.preset_id
            && main_sequence(a)
    }
}

/// Effects of the main sequence are the ones a recording re-times.
fn main_sequence(a: &Animation) -> bool {
    a.trigger_shape.is_none() && a.trigger_bookmark.is_none()
}

fn is_timing_ext(n: &XmlNode) -> bool {
    matches!(n, XmlNode::Element(e) if e.local() == "ext" && e.attr("uri") == Some(TIMING_EXT_URI))
}

fn read(s: &Slide) -> Option<Vec<Start>> {
    let list = s
        .extra
        .iter()
        .filter(|x| x.xml.local() == "extLst")
        .flat_map(|x| x.xml.elements())
        .find(|e| e.local() == "ext" && e.attr("uri") == Some(TIMING_EXT_URI))?
        .elements()
        .find(|e| e.local() == "effects")?;
    Some(
        list.elements()
            .filter_map(|e| {
                Some(Start {
                    shape: e.attr("spid")?.parse().ok()?,
                    class: e.attr("class")?.to_owned(),
                    preset: e.attr("preset").and_then(|v| v.parse().ok()),
                    trigger: match e.attr("start")? {
                        "click" => AnimTrigger::OnClick,
                        "after" => AnimTrigger::AfterPrevious,
                        _ => AnimTrigger::WithPrevious,
                    },
                    delay_ms: e.attr("delay").and_then(|v| v.parse().ok()).unwrap_or(0),
                })
            })
            .collect(),
    )
}

/// The slide's extension list with these starts (`None` takes them out).
fn with_starts(extra: &[Extra], starts: Option<&[Start]>) -> R<Vec<Extra>> {
    let mut out = extra.to_vec();
    for x in out.iter_mut().filter(|x| x.xml.local() == "extLst") {
        x.xml.children.retain(|n| !is_timing_ext(n));
    }
    out.retain(|x| x.xml.local() != "extLst" || !x.xml.children.is_empty());
    let Some(starts) = starts else {
        return Ok(out);
    };
    let mut ext = parse_el(&format!(
        r#"<p:ext uri="{TIMING_EXT_URI}"><bor:effects xmlns:bor="{NS_REC}"/></p:ext>"#
    ))?;
    if let Some(XmlNode::Element(list)) = ext.children.first_mut() {
        for s in starts {
            let mut e = XmlElement::new("bor:effect");
            e.attrs.push(("spid".into(), s.shape.to_string()));
            e.attrs.push(("class".into(), s.class.clone()));
            if let Some(p) = s.preset {
                e.attrs.push(("preset".into(), p.to_string()));
            }
            let start = match s.trigger {
                AnimTrigger::OnClick => "click",
                AnimTrigger::WithPrevious => "with",
                AnimTrigger::AfterPrevious => "after",
            };
            e.attrs.push(("start".into(), start.into()));
            e.attrs.push(("delay".into(), s.delay_ms.to_string()));
            list.children.push(XmlNode::Element(e));
        }
    }
    if let Some(x) = out.iter_mut().find(|x| x.xml.local() == "extLst") {
        x.xml.children.push(XmlNode::Element(ext));
    } else {
        let mut lst = XmlElement::new("p:extLst");
        lst.children.push(XmlNode::Element(ext));
        out.push(bo_pptx::slide_extra(lst));
    }
    Ok(out)
}

fn put(tx: &mut Tx<'_>, slide: usize, starts: Option<&[Start]>) -> R<()> {
    let s = tx.pres.slides.get(slide).ok_or(OpError::NoSlide(slide))?;
    let extra = with_starts(&s.extra, starts)?;
    if extra == s.extra {
        return Ok(());
    }
    let old = s.clone();
    let mut new = old.clone();
    new.extra = extra;
    tx.op(SlideOp::Slides {
        index: slide,
        remove: vec![old],
        insert: vec![new],
    })?;
    Ok(())
}

/// Keep how the effects of `slide` start now, before a recording re-times them.
pub(super) fn keep(tx: &mut Tx<'_>, slide: usize) -> R<()> {
    let s = tx.pres.slides.get(slide).ok_or(OpError::NoSlide(slide))?;
    let ids = recorded_ids(tx.pres, slide);
    let starts: Vec<Start> = s
        .timing
        .iter()
        .flat_map(|t| &t.animations)
        .filter(|a| main_sequence(a) && !ids.contains(&a.shape_id))
        .map(Start::of)
        .collect();
    put(tx, slide, (!starts.is_empty()).then_some(&starts))
}

fn recorded_ids(pres: &Presentation, slide: usize) -> Vec<u32> {
    pres.slides
        .get(slide)
        .map(|s| {
            s.data
                .shapes
                .iter()
                .filter_map(|n| recorded(n).map(|(_, id)| id))
                .collect()
        })
        .unwrap_or_default()
}

/// Effects with their absolute start (ms from the slide's start) while they run on the
/// slide's own step.
fn timed(t: &Timing) -> Vec<Option<u32>> {
    let tl = t.timeline();
    (0..t.animations.len())
        .map(|i| {
            tl.iter()
                .find(|e| e.animation == i && e.click == 0 && e.trigger_shape.is_none())
                .map(|e| e.start_ms)
        })
        .collect()
}

/// Take the effects of shapes `ids` out of the timing; what follows them keeps its time.
pub(super) fn remove_effects(t: &mut Timing, ids: &[u32]) {
    let at = timed(t);
    let mut prev = 0u32;
    let mut out = Vec::with_capacity(t.animations.len());
    let mut shifted = false;
    for (mut a, at) in std::mem::take(&mut t.animations).into_iter().zip(at) {
        let gone = ids.contains(&a.shape_id);
        shifted |= gone;
        if let Some(at) = at {
            if gone {
                continue;
            }
            if shifted && a.trigger == AnimTrigger::WithPrevious && at >= prev {
                a.delay_ms = at - prev;
            }
            prev = at;
        } else if gone {
            continue;
        }
        out.push(a);
    }
    t.animations = out;
}

/// Put the effects of `slide` back to how they started before the recording. What is still
/// recorded on the slide (clips, ink) keeps its times. True when the slide changed; the kept
/// starts stay while something recorded does (`forget`: they go in any case).
pub(super) fn restore(tx: &mut Tx<'_>, slide: usize, forget: bool) -> R<bool> {
    let s = tx.pres.slides.get(slide).ok_or(OpError::NoSlide(slide))?;
    let Some(starts) = read(s) else {
        return Ok(false);
    };
    let ids = recorded_ids(tx.pres, slide);
    let mut t = s.timing.clone().unwrap_or_default();
    let at = timed(&t);
    let mut rec: Vec<(u32, Animation)> = Vec::new();
    let mut own: Vec<Option<Animation>> = Vec::new();
    for (a, at) in std::mem::take(&mut t.animations).into_iter().zip(at) {
        if ids.contains(&a.shape_id) && main_sequence(&a) {
            rec.push((at.unwrap_or(0), a));
        } else {
            own.push(Some(a));
        }
    }
    // The effects known from before come first, in their order; one deleted since is skipped.
    let mut back = Vec::with_capacity(own.len());
    for s in &starts {
        let found = own
            .iter_mut()
            .find(|a| a.as_ref().is_some_and(|a| s.is_of(a)))
            .and_then(Option::take);
        if let Some(mut a) = found {
            a.trigger = s.trigger;
            a.delay_ms = s.delay_ms;
            back.push(a);
        }
    }
    back.extend(own.into_iter().flatten());
    t.animations = back;
    let done = rec.is_empty();
    if !done {
        retime(&mut t, &[], Vec::new(), rec);
    }
    let before = tx.ops.len();
    tx.fields(slide, |f| {
        if f.timing.is_some() {
            f.timing = Some(t);
        }
    })?;
    if done || forget {
        put(tx, slide, None)?;
    }
    Ok(tx.ops.len() != before)
}
