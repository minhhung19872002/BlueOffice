//! Slide transitions (ECMA-376 Part 1, §19.3.1.50 transition) and the main
//! animation sequence (§19.5 Animation, §19.3.1.48 timing).
//!
//! Both are read into the model and written back verbatim while unchanged;
//! edited (or new) ones are regenerated in the structure §19.5 describes
//! (tmRoot → mainSeq → click group → start group → effect node).

use bo_drawingml::dom::{attr_int, parse_bool, El};
use bo_model::slide::{
    AnimAfter, AnimClass, AnimEffect, AnimIterate, AnimOptions, AnimSound, AnimTarget, AnimTrigger,
    Animation, Build, Extra, GraphicBuild, GraphicSub, ParaBuild, Timing, Transition,
    TransitionKind, TransitionSound, XmlElement, XmlNode,
};

const NS_MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const NS_P14: &str = "http://schemas.microsoft.com/office/powerpoint/2010/main";
const NS_P15: &str = "http://schemas.microsoft.com/office/powerpoint/2012/main";
const NS_P159: &str = "http://schemas.microsoft.com/office/powerpoint/2015/09/main";

/// Position key of `p:transition` / `p:timing` in CT_Slide (§19.3.1.38).
pub(crate) const KEY_TRANSITION: u16 = 6;
pub(crate) const KEY_TIMING: u16 = 8;

// ---------------------------------------------------------------------------
// Transitions
// ---------------------------------------------------------------------------

/// The `p:transition` element to model: itself, or inside `mc:AlternateContent`
/// (Choice first, it carries the p14 duration; then Fallback).
fn transition_el(el: &XmlElement) -> Option<&XmlElement> {
    match el.local() {
        "transition" => Some(el),
        "AlternateContent" => el
            .elements()
            .filter(|c| matches!(c.local(), "Choice" | "Fallback"))
            .find_map(|c| c.elements().find(|t| t.local() == "transition")),
        _ => None,
    }
}

/// Is this a transition (possibly wrapped in AlternateContent)?
pub(crate) fn is_transition(el: &XmlElement) -> bool {
    transition_el(el).is_some()
}

/// Parse §19.3.1.50 transition (or its AlternateContent wrapper).
pub fn parse_transition(el: &XmlElement, key: u16) -> Option<Transition> {
    let t = transition_el(el)?;
    let mut out = Transition {
        speed: t.attr("spd").map(str::to_owned),
        dur_ms: t
            .attrs
            .iter()
            .find(|(k, _)| k.ends_with(":dur"))
            .and_then(|(_, v)| v.parse().ok()),
        advance_on_click: t.attr("advClick").and_then(parse_bool),
        advance_after_ms: attr_int(t, "advTm"),
        ..Transition::default()
    };
    if let Some(fx) = t
        .elements()
        .find(|c| !matches!(c.local(), "sndAc" | "extLst"))
    {
        out.kind = Some(kind_named(&fx.name));
        out.attrs = fx
            .attrs
            .iter()
            .filter(|(k, _)| !k.starts_with("xmlns"))
            .cloned()
            .collect();
        // A catalog effect reads as its variant (`horzIn`, `black`, `8`, …), others as their `dir`.
        let variant = crate::transitions::recognise(&fx.name, &out.attrs)
            .and_then(|d| crate::transitions::variant_of(d, &out.attrs));
        out.dir = variant.map(str::to_owned).or_else(|| {
            fx.attr("dir")
                .or_else(|| fx.attr("orient"))
                .map(str::to_owned)
        });
    }
    // §19.3.1.42 sndAc: §19.3.1.45 stSnd (§19.3.1.44 snd) or §19.3.1.19 endSnd.
    if let Some(snd) = t.elements().find(|c| c.local() == "sndAc") {
        if snd.elements().any(|c| c.local() == "endSnd") {
            out.sound = Some(TransitionSound::Stop);
        } else if let Some(st) = snd.elements().find(|c| c.local() == "stSnd") {
            if let Some(w) = st.elements().find(|c| c.local() == "snd") {
                out.sound = Some(TransitionSound::Start {
                    embed: w.attr("r:embed").unwrap_or_default().to_owned(),
                    name: w.attr("name").unwrap_or_default().to_owned(),
                    looped: st.attr("loop").and_then(parse_bool).unwrap_or(false),
                });
            }
        }
    }
    out.source = Some(Extra {
        key,
        xml: el.clone(),
    });
    Some(out)
}

fn same_transition(a: &Transition, b: &Transition) -> bool {
    a.kind == b.kind
        && a.dir == b.dir
        && a.speed == b.speed
        && a.dur_ms == b.dur_ms
        && a.advance_on_click == b.advance_on_click
        && a.advance_after_ms == b.advance_after_ms
        && a.attrs == b.attrs
        && a.sound == b.sound
}

/// The namespace an effect element needs (`p14`, `p15`), if not PresentationML's own.
fn effect_ns(t: &Transition) -> Option<&'static str> {
    match &t.kind {
        Some(TransitionKind::Other(n)) if n.starts_with("p159:") => Some("p159"),
        Some(TransitionKind::Other(n)) if n.starts_with("p15:") => Some("p15"),
        Some(TransitionKind::Other(n)) if n.starts_with("p14:") => Some("p14"),
        _ => None,
    }
}

/// `p:transition` with its effect (`fallback`: a fade instead of an effect of a newer namespace).
fn transition_body(t: &Transition, with_dur: bool, fallback: bool) -> XmlElement {
    if fallback {
        let plain = Transition {
            kind: Some(TransitionKind::Fade),
            dir: None,
            attrs: Vec::new(),
            ..t.clone()
        };
        return transition_body(&plain, false, false);
    }
    let mut e = El::new("p:transition")
        .opt("spd", t.speed.as_ref())
        .optb("advClick", t.advance_on_click)
        .opt("advTm", t.advance_after_ms);
    if with_dur {
        e = e.opt("p14:dur", t.dur_ms);
    }
    if let Some(k) = &t.kind {
        let name = match k {
            TransitionKind::Cut => "p:cut".to_owned(),
            TransitionKind::Fade => "p:fade".to_owned(),
            TransitionKind::Push => "p:push".to_owned(),
            TransitionKind::Wipe => "p:wipe".to_owned(),
            TransitionKind::Cover => "p:cover".to_owned(),
            TransitionKind::Pull => "p:pull".to_owned(),
            TransitionKind::Split => "p:split".to_owned(),
            TransitionKind::Random => "p:random".to_owned(),
            TransitionKind::Other(n) if n.contains(':') => n.clone(),
            TransitionKind::Other(n) => format!("p:{n}"),
        };
        let attr = if matches!(k, TransitionKind::Split) {
            "orient"
        } else {
            "dir"
        };
        // The effect's attributes when known (catalog effects, effects as read); else an unmodelled
        // effect keeps its element as read, a modelled one its direction.
        let catalog = crate::transitions::recognise(&name, &[]);
        let fx = if t.attrs.is_empty() {
            let kept = matches!(k, TransitionKind::Other(_))
                .then(|| source_effect(t, &name))
                .flatten();
            kept.unwrap_or_else(|| match catalog {
                // A catalog effect writes the attributes of its variant (`dir` holds the variant).
                Some(d) => {
                    let mut el = El::new(&name);
                    for (a, v) in crate::transitions::attrs_for(d, t.dir.as_deref()) {
                        el = el.a(&a, v);
                    }
                    el.done()
                }
                None => El::new(&name).opt(attr, t.dir.as_ref()).done(),
            })
        } else {
            let mut el = El::new(&name);
            for (a, v) in &t.attrs {
                el = el.a(a, v);
            }
            el.done()
        };
        e = e.child(fx);
    }
    // §19.3.1.42 sndAc (after the effect, CT_SlideTransition).
    match &t.sound {
        Some(TransitionSound::Start {
            embed,
            name,
            looped,
        }) => {
            let snd = El::new("p:snd").a("r:embed", embed).a("name", name).done();
            let st = El::new("p:stSnd")
                .optb("loop", looped.then_some(true))
                .child(snd)
                .done();
            e = e.child(El::new("p:sndAc").child(st).done());
        }
        Some(TransitionSound::Stop) => {
            e = e.child(El::new("p:sndAc").child(El::new("p:endSnd").done()).done());
        }
        None => {}
    }
    e.done()
}

/// The effect child of the transition as read, when it is element `name`.
fn source_effect(t: &Transition, name: &str) -> Option<XmlElement> {
    let src = transition_el(&t.source.as_ref()?.xml)?;
    src.elements()
        .find(|c| !matches!(c.local(), "sndAc" | "extLst"))
        .filter(|c| c.name == name)
        .cloned()
}

#[must_use]
/// The kind of an effect element (`p:fade`, `fade`, `p14:vortex`).
pub fn kind_named(name: &str) -> TransitionKind {
    match name.trim_start_matches("p:") {
        "cut" => TransitionKind::Cut,
        "fade" => TransitionKind::Fade,
        "push" => TransitionKind::Push,
        "wipe" => TransitionKind::Wipe,
        "cover" => TransitionKind::Cover,
        "pull" => TransitionKind::Pull,
        "split" => TransitionKind::Split,
        "random" => TransitionKind::Random,
        other => TransitionKind::Other(other.to_owned()),
    }
}

/// Serialize a transition: the source when unchanged, otherwise a new element
/// (wrapped in `mc:AlternateContent` with a p14 Choice when it has a duration).
pub fn write_transition(t: &Transition) -> Extra {
    if let Some(src) = &t.source {
        if parse_transition(&src.xml, src.key).is_some_and(|p| same_transition(&p, t)) {
            return src.clone();
        }
    }
    // An effect of [MS-PPTX] (p14 / p15) or a p14:dur needs mc:AlternateContent; the fallback of a
    // newer effect is a fade.
    let ns = effect_ns(t);
    let xml = if t.dur_ms.is_some() || ns.is_some() {
        let mut choice = El::new("mc:Choice").a("xmlns:p14", NS_P14);
        if ns == Some("p15") {
            choice = choice.a("xmlns:p15", NS_P15);
        }
        if ns == Some("p159") {
            choice = choice.a("xmlns:p159", NS_P159);
        }
        El::new("mc:AlternateContent")
            .a("xmlns:mc", NS_MC)
            .child(
                choice
                    .a("Requires", ns.unwrap_or("p14"))
                    .child(transition_body(t, true, false))
                    .done(),
            )
            .child(
                El::new("mc:Fallback")
                    .child(transition_body(t, false, ns.is_some()))
                    .done(),
            )
            .done()
    } else {
        transition_body(t, false, false)
    };
    let key = if xml.name == "p:transition" {
        KEY_TRANSITION
    } else {
        KEY_TRANSITION - 1
    };
    Extra { key, xml }
}

// ---------------------------------------------------------------------------
// Timing
// ---------------------------------------------------------------------------

fn descendants<'a>(el: &'a XmlElement, out: &mut Vec<&'a XmlElement>) {
    for c in el.elements() {
        out.push(c);
        descendants(c, out);
    }
}

/// A behaviour (§19.5 set, anim, animClr, …) whose time node is an after effect (§19.5.29
/// cTn@afterEffect): what happens to the shape once the effect is done.
fn is_after_behaviour(b: &XmlElement) -> bool {
    b.child("p:cBhvr")
        .and_then(|c| c.child("p:cTn"))
        .and_then(|t| t.attr("afterEffect"))
        .and_then(parse_bool)
        .unwrap_or(false)
}

/// Descendants of an effect node without its after-effect behaviours and its sub time nodes
/// (§19.5 subTnLst: the effect's sound): what the effect itself does.
fn effect_descendants<'a>(el: &'a XmlElement, out: &mut Vec<&'a XmlElement>) {
    for c in el.elements() {
        if c.name == "p:subTnLst" || is_after_behaviour(c) {
            continue;
        }
        out.push(c);
        effect_descendants(c, out);
    }
}

/// The part of the shape a §19.5 spTgt names: §19.5 txEl (pRg), bg, graphicEl (DrawingML chart /
/// dgm, §20.1.2.2).
fn parse_target(sp: &XmlElement) -> Option<AnimTarget> {
    let c = sp.elements().next()?;
    match c.local() {
        "bg" => Some(AnimTarget::Background),
        "txEl" => {
            let r = c.child("p:pRg")?;
            Some(AnimTarget::Paragraphs {
                start: attr_int(r, "st")?,
                end: attr_int(r, "end")?,
            })
        }
        "graphicEl" => {
            let g = c.elements().next()?;
            match g.local() {
                "chart" => Some(AnimTarget::Chart {
                    series: attr_int(g, "seriesIdx").unwrap_or(-1),
                    category: attr_int(g, "categoryIdx").unwrap_or(-1),
                    step: g.attr("bldStep").unwrap_or("allPts").to_owned(),
                }),
                "dgm" => Some(AnimTarget::Diagram {
                    id: g
                        .attr("id")
                        .unwrap_or("{00000000-0000-0000-0000-000000000000}")
                        .to_owned(),
                    step: g.attr("bldStep").unwrap_or("sp").to_owned(),
                }),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The child of §19.5 spTgt naming target `t`.
fn target_xml(t: &AnimTarget) -> XmlElement {
    match t {
        AnimTarget::Background => El::new("p:bg").done(),
        AnimTarget::Paragraphs { start, end } => El::new("p:txEl")
            .child(El::new("p:pRg").a("st", start).a("end", end).done())
            .done(),
        AnimTarget::Chart {
            series,
            category,
            step,
        } => El::new("p:graphicEl")
            .child(
                El::new("a:chart")
                    .a("seriesIdx", series)
                    .a("categoryIdx", category)
                    .a("bldStep", step)
                    .done(),
            )
            .done(),
        AnimTarget::Diagram { id, step } => {
            let mut d = El::new("a:dgm").a("id", id);
            if step != "sp" {
                d = d.a("bldStep", step);
            }
            El::new("p:graphicEl").child(d.done()).done()
        }
    }
}

/// Point every §19.5 spTgt of shape `spid` under `el` at `target` (its children replaced).
fn put_target(el: &mut XmlElement, spid: u32, target: Option<&AnimTarget>) {
    for c in &mut el.children {
        let XmlNode::Element(e) = c else { continue };
        if e.name == "p:spTgt" && attr_int::<u32>(e, "spid") == Some(spid) {
            e.children = target
                .map(|t| vec![XmlNode::Element(target_xml(t))])
                .unwrap_or_default();
        } else {
            put_target(e, spid, target);
        }
    }
}

/// What happens after the effect, from its after-effect behaviours (§19.5.29 cTn@afterEffect): a
/// §19.5.2 animClr / §19.5.66 set of a colour dims the shape, a set of `style.visibility` to
/// `hidden` hides it.
fn parse_after(ctn: &XmlElement) -> Option<AnimAfter> {
    let kids = ctn.child("p:childTnLst")?;
    let mut dim: Option<(u32, Vec<String>)> = None;
    let mut hide = false;
    for b in kids.elements().filter(|b| is_after_behaviour(b)) {
        let mut d = Vec::new();
        descendants(b, &mut d);
        let attr = d
            .iter()
            .find(|e| e.name == "p:attrName")
            .map(|e| e.text())
            .unwrap_or_default();
        if attr == "style.visibility" {
            hide |= d
                .iter()
                .any(|e| e.name == "p:strVal" && e.attr("val") == Some("hidden"));
            continue;
        }
        let rgb = d
            .iter()
            .find(|e| e.local() == "srgbClr")
            .and_then(|e| e.attr("val"))
            .and_then(|v| u32::from_str_radix(v, 16).ok());
        if let Some(rgb) = rgb {
            let e = dim.get_or_insert((rgb, Vec::new()));
            if !e.1.contains(&attr) {
                e.1.push(attr);
            }
        }
    }
    match (dim, hide) {
        (Some((rgb, attrs)), _) => Some(AnimAfter::Dim { rgb, attrs }),
        (None, true) => Some(AnimAfter::Hide),
        _ => None,
    }
}

/// The sound of an effect: §19.5 subTnLst → audio → cMediaNode → tgtEl → sndTgt.
fn parse_sound(ctn: &XmlElement) -> Option<AnimSound> {
    let mut d = Vec::new();
    descendants(ctn.child("p:subTnLst")?, &mut d);
    let s = d.into_iter().find(|e| e.name == "p:sndTgt")?;
    Some(AnimSound {
        embed: s.attr("r:embed")?.to_owned(),
        name: s.attr("name").unwrap_or_default().to_owned(),
    })
}

fn delay_of(ctn: &XmlElement) -> u32 {
    ctn.child("p:stCondLst")
        .and_then(|l| l.child("p:cond"))
        .and_then(|c| attr_int::<u32>(c, "delay"))
        .unwrap_or(0)
}

/// Parse one effect node (cTn with presetClass / an effect nodeType).
fn parse_effect(ctn: &XmlElement) -> Option<Animation> {
    let trigger = match ctn.attr("nodeType")? {
        "clickEffect" => AnimTrigger::OnClick,
        "withEffect" => AnimTrigger::WithPrevious,
        "afterEffect" => AnimTrigger::AfterPrevious,
        _ => return None,
    };
    let mut all = Vec::new();
    effect_descendants(ctn, &mut all);
    let sp_tgt = all.iter().find(|e| e.name == "p:spTgt")?;
    let shape_id = attr_int(sp_tgt, "spid")?;
    let target = parse_target(sp_tgt);
    let class = match ctn.attr("presetClass") {
        Some("entr") | None => AnimClass::Entrance,
        Some("exit") => AnimClass::Exit,
        Some("emph") => AnimClass::Emphasis,
        Some("path") => AnimClass::Path,
        Some(o) => AnimClass::Other(o.to_owned()),
    };
    // Duration: latest end of the behaviour time nodes; §19.5.29 cTn@autoRev plays a node
    // forwards then backwards, twice its `dur`.
    let dur_ms = all
        .iter()
        .filter(|e| e.name == "p:cTn")
        .filter_map(|e| {
            let d = e.attr("dur")?.parse::<u32>().ok()?;
            let d = if matches!(e.attr("autoRev"), Some("1" | "true")) {
                d.saturating_mul(2)
            } else {
                d
            };
            Some(delay_of(e) + d)
        })
        .max()
        .unwrap_or(0);
    let filter = all
        .iter()
        .find(|e| e.name == "p:animEffect")
        .and_then(|e| e.attr("filter"));
    let anim_attr = all.iter().filter(|e| e.name == "p:anim").find_map(|a| {
        let mut v = Vec::new();
        descendants(a, &mut v);
        let attr = v.iter().find(|e| e.name == "p:attrName")?.text();
        // The off-slide end: the first value of an entrance, the last of an exit.
        let vals: Vec<&str> = v
            .iter()
            .filter(|e| e.name == "p:strVal")
            .filter_map(|e| e.attr("val"))
            .collect();
        let far = if class == AnimClass::Exit {
            vals.last()
        } else {
            vals.first()
        };
        let far = far.copied().unwrap_or_default();
        // A coordinate kept where it is (`#ppt_x` → `#ppt_x`) does not say where the shape
        // flies from: the other one does.
        if far.trim() == format!("#{attr}") {
            return None;
        }
        Some((attr, far.to_owned()))
    });
    let (effect, direction) = if let Some(f) = filter {
        if f.starts_with("fade") {
            (AnimEffect::Fade, None)
        } else if let Some(d) = f.strip_prefix("wipe(") {
            // wipe(down) starts at the bottom edge (measured: "From Bottom" writes it, and so it
            // plays), etc.
            let dir = match d.trim_end_matches(')') {
                "up" => "t",
                "left" => "l",
                "right" => "r",
                _ => "b",
            };
            (AnimEffect::Wipe, Some(dir.to_owned()))
        } else {
            (AnimEffect::Other, None)
        }
    } else if let Some((attr, first)) = anim_attr {
        let from_far = first.starts_with("1+");
        let dir = match (attr.as_str(), from_far) {
            ("ppt_x", true) => "r",
            ("ppt_x", false) => "l",
            ("ppt_y", true) => "b",
            _ => "t",
        };
        (AnimEffect::FlyIn, Some(dir.to_owned()))
    } else if all.iter().any(|e| e.name == "p:set") {
        (AnimEffect::Appear, None)
    } else {
        (AnimEffect::Other, None)
    };
    // Effects of the catalog by presetClass + presetID (§19.5.29), beyond the four modelled ones.
    // A catalog preset (§19.5.29 presetClass + presetID) names the effect, unless it is one of the
    // four modelled ones read from the behaviours.
    let unmodelled =
        effect == AnimEffect::Other || !matches!(class, AnimClass::Entrance | AnimClass::Exit);
    let named = attr_int::<u32>(ctn, "presetID")
        .and_then(|id| {
            crate::anim_catalog::recognise(ctn.attr("presetClass").unwrap_or("entr"), id)
        })
        .filter(|d| unmodelled || !matches!(d.id, "appear" | "flyIn" | "fade" | "wipe"));
    let (effect, direction) = match named {
        Some(d) => (
            AnimEffect::Named(d.id.to_owned()),
            crate::anim_catalog::dir_of(d, attr_int(ctn, "presetSubtype")).map(str::to_owned),
        ),
        None => (effect, direction),
    };
    Some(Animation {
        shape_id,
        class,
        effect,
        direction,
        trigger,
        delay_ms: delay_of(ctn),
        dur_ms,
        preset_id: attr_int(ctn, "presetID"),
        // §19.5.29 repeatCount: 1000ths, or `indefinite` (until the next click).
        repeat: match ctn.attr("repeatCount") {
            Some("indefinite") => Some(u32::MAX),
            Some(v) => v.parse::<u32>().ok().filter(|r| *r != 1000),
            None => None,
        },
        trigger_shape: None,
        trigger_bookmark: None,
        iterate: ctn.child("p:iterate").map(parse_iterate),
        preset_subtype: attr_int(ctn, "presetSubtype"),
        opts: AnimOptions {
            target,
            group_id: attr_int(ctn, "grpId"),
            after: parse_after(ctn),
            rewind: ctn.attr("fill") == Some("remove"),
            sound: parse_sound(ctn),
        },
        source: None,
    })
}

/// ECMA-376 Part 1, §19.5 iterate (CT_TLIterateData): `type` (ST_IterateType, default `el`),
/// `backwards`, and the time between pieces as §19.5 tmAbs (ms) or tmPct (1000ths of a percent).
fn parse_iterate(el: &XmlElement) -> AnimIterate {
    AnimIterate {
        kind: el.attr("type").unwrap_or("el").to_owned(),
        pct: el.child("p:tmPct").and_then(|t| attr_int(t, "val")),
        abs_ms: el.child("p:tmAbs").and_then(|t| attr_int(t, "val")),
        backwards: el.attr("backwards").and_then(parse_bool).unwrap_or(false),
    }
}

/// The §19.5 iterate element of the model.
fn iterate_xml(it: &AnimIterate) -> XmlElement {
    let mut e = El::new("p:iterate")
        .a("type", &it.kind)
        .optb("backwards", it.backwards.then_some(true));
    if let Some(a) = it.abs_ms {
        e = e.child(El::new("p:tmAbs").a("val", a).done());
    } else if let Some(p) = it.pct {
        e = e.child(El::new("p:tmPct").a("val", p).done());
    }
    e.done()
}

/// Put the model's iterate into an effect cTn (CT_TLCommonTimeNodeData sequence: stCondLst,
/// endCondLst, endSync, iterate, childTnLst, subTnLst), replacing the one there.
fn put_iterate(ctn: &mut XmlElement, it: Option<&AnimIterate>) {
    let had = ctn
        .children
        .iter()
        .position(|c| matches!(c, XmlNode::Element(e) if e.name == "p:iterate"));
    if let Some(i) = had {
        ctn.children.remove(i);
    }
    let Some(it) = it else { return };
    let at = ctn
        .children
        .iter()
        .position(|c| {
            matches!(c, XmlNode::Element(e) if matches!(e.name.as_str(), "p:childTnLst" | "p:subTnLst"))
        })
        .unwrap_or(ctn.children.len());
    ctn.children.insert(at, XmlNode::Element(iterate_xml(it)));
}

/// Multiply the durations and delays of the time nodes under an effect node by `k` (an effect
/// kept as read, given a new duration: §19.5.29 cTn@dur, §19.5.25 cond@delay).
fn scale_times(el: &mut XmlElement, k: f64) {
    for c in &mut el.children {
        let XmlNode::Element(e) = c else { continue };
        if e.name == "p:cTn" {
            for (n, v) in &mut e.attrs {
                if n == "dur" {
                    if let Ok(d) = v.parse::<f64>() {
                        *v = ((d * k).round().max(1.0) as u64).to_string();
                    }
                }
            }
        }
        if e.name == "p:cond" {
            for (n, v) in &mut e.attrs {
                if n == "delay" {
                    if let Ok(d) = v.parse::<f64>() {
                        *v = ((d * k).round() as u64).to_string();
                    }
                }
            }
        }
        scale_times(e, k);
    }
}

/// Effects whose behaviours are not modelled: their `p:par` is kept as read.
fn keeps_source(a: &Animation) -> bool {
    matches!(a.effect, AnimEffect::Other | AnimEffect::Named(_))
        || !matches!(a.class, AnimClass::Entrance | AnimClass::Exit)
}

/// The effect's `p:par` (§19.5.53) as it is written: the source of an effect kept as read,
/// otherwise generated from the model.
#[must_use]
pub fn effect_xml(a: &Animation) -> XmlElement {
    effect_node(&mut Ids(0), a)
}

/// The `p:timing` of a slide child: itself, or the one inside `mc:AlternateContent` (Choice
/// first: [MS-PPTX] §2.2.2 puts a timing using p14 extensions, e.g. bookmark triggers, there).
fn timing_el(el: &XmlElement) -> Option<&XmlElement> {
    match el.local() {
        "timing" => Some(el),
        "AlternateContent" => el
            .elements()
            .filter(|c| matches!(c.local(), "Choice" | "Fallback"))
            .find_map(|c| c.elements().find(|t| t.local() == "timing")),
        _ => None,
    }
}

/// Is this a timing (possibly wrapped in `mc:AlternateContent`)?
pub(crate) fn is_timing(el: &XmlElement) -> bool {
    timing_el(el).is_some()
}

/// Children of the root time node (§19.5.87 tnLst → §19.5.53 par → §19.5.29 cTn `tmRoot`).
fn root_children(timing: &XmlElement) -> Option<Vec<&XmlElement>> {
    let root = timing.child("p:tnLst")?.child("p:par")?.child("p:cTn")?;
    Some(root.child("p:childTnLst")?.elements().collect())
}

/// What starts an interactive sequence (§19.5.65 seq, cTn nodeType `interactiveSeq`): a click on
/// a shape (§19.5.25 cond `onClick` on a §19.5.72 spTgt) or a media bookmark ([MS-PPTX]
/// §2.3.1.1 bmkTgt `spid` + `bmkName`).
fn interactive_trigger(seq_ctn: &XmlElement) -> Option<(u32, Option<String>)> {
    let mut d = Vec::new();
    descendants(seq_ctn.child("p:stCondLst")?, &mut d);
    if let Some(spid) = d
        .iter()
        .find(|e| e.name == "p:spTgt")
        .and_then(|e| attr_int(e, "spid"))
    {
        return Some((spid, None));
    }
    let b = d.iter().find(|e| e.local() == "bmkTgt")?;
    Some((attr_int(b, "spid")?, Some(b.attr("bmkName")?.to_owned())))
}

/// A sequence of the root time node BlueOffice models.
enum Seq<'a> {
    Main(&'a XmlElement),
    Interactive(u32, Option<String>, &'a XmlElement),
}

fn seq_of(el: &XmlElement) -> Option<Seq<'_>> {
    if el.name != "p:seq" {
        return None;
    }
    let ctn = el.child("p:cTn")?;
    match ctn.attr("nodeType")? {
        "mainSeq" => Some(Seq::Main(ctn)),
        "interactiveSeq" => interactive_trigger(ctn).map(|(s, b)| Seq::Interactive(s, b, ctn)),
        _ => None,
    }
}

/// The effects of one sequence's time node, in document order.
fn seq_effects(
    seq: &XmlElement,
    shape: Option<u32>,
    bookmark: Option<&str>,
    out: &mut Vec<Animation>,
) {
    let mut all = Vec::new();
    descendants(seq, &mut all);
    let first = out.len();
    // §19.5.53 par → §19.5.29 cTn of each effect, in document order.
    for par in all.into_iter().filter(|e| e.name == "p:par") {
        let Some(ctn) = par.child("p:cTn") else {
            continue;
        };
        // An effect node that is an after effect (§19.5.29 cTn@afterEffect) hides the shape of an
        // earlier effect at the start of a later click step: "hide on next click" of that effect.
        if ctn.attr("afterEffect").and_then(parse_bool) == Some(true) {
            if let Some(h) = parse_effect(ctn) {
                if let Some(prev) = out[first..]
                    .iter_mut()
                    .rev()
                    .find(|p| p.shape_id == h.shape_id && p.opts.target == h.opts.target)
                {
                    prev.opts.after = Some(AnimAfter::HideOnClick);
                }
            }
            continue;
        }
        if let Some(mut a) = parse_effect(ctn) {
            a.trigger_shape = shape;
            a.trigger_bookmark = bookmark.map(str::to_owned);
            if keeps_source(&a) {
                a.source = Some(par.clone());
            }
            // A motion path of the catalog, recognised by its path.
            if a.class == AnimClass::Path && a.effect == AnimEffect::Other {
                if let Some(d) = path_by_play(&a, par) {
                    a.effect = AnimEffect::Named(d.to_owned());
                }
            }
            if let AnimEffect::Named(n) = &a.effect {
                if let Some(v) =
                    crate::anim_catalog::by_id(n).and_then(|d| variant_by_play(d, &a, par))
                {
                    a.direction = Some(v.to_owned());
                }
            }
            out.push(a);
        }
    }
}

/// Parse §19.3.1.48 timing (or its `mc:AlternateContent` wrapper): the effects of the main
/// sequence in order, then those of the interactive sequences; the other children of the root
/// time node (media nodes, …) are kept as read.
pub fn parse_timing(src: &XmlElement, key: u16) -> Timing {
    let el = timing_el(src).unwrap_or(src);
    let mut animations = Vec::new();
    let mut others = Vec::new();
    if let Some(kids) = root_children(el) {
        let mut main = None;
        let mut inter = Vec::new();
        for c in kids {
            match seq_of(c) {
                Some(Seq::Main(ctn)) if main.is_none() => main = Some(ctn),
                Some(Seq::Interactive(shape, bmk, ctn)) => inter.push((shape, bmk, ctn)),
                _ => others.push(c.clone()),
            }
        }
        if let Some(m) = main {
            seq_effects(m, None, None, &mut animations);
        }
        for (shape, bmk, ctn) in inter {
            seq_effects(ctn, Some(shape), bmk.as_deref(), &mut animations);
        }
    } else {
        // Not the usual tree: the sequences wherever they are.
        let mut all = Vec::new();
        descendants(el, &mut all);
        for c in all.into_iter().filter(|e| e.name == "p:seq") {
            match seq_of(c) {
                Some(Seq::Main(ctn)) => seq_effects(ctn, None, None, &mut animations),
                Some(Seq::Interactive(shape, bmk, ctn)) => {
                    seq_effects(ctn, Some(shape), bmk.as_deref(), &mut animations);
                }
                None => {}
            }
        }
    }
    let builds = el
        .child("p:bldLst")
        .map(|l| l.elements().map(parse_build).collect())
        .unwrap_or_default();
    Timing {
        animations,
        others,
        builds,
        source: Some(Extra {
            key,
            xml: src.clone(),
        }),
    }
}

// ---------------------------------------------------------------------------
// Builds (§19.5 bldLst)
// ---------------------------------------------------------------------------

/// One child of §19.5 bldLst: bldP (CT_TLBuildParagraph) and bldGraphic
/// (CT_TLGraphicalObjectBuild) are modelled, the others kept as read.
fn parse_build(el: &XmlElement) -> Build {
    let (Some(spid), Some(grp)) = (attr_int::<u32>(el, "spid"), attr_int::<u32>(el, "grpId"))
    else {
        return Build::Other(el.clone());
    };
    match el.name.as_str() {
        // A bldP with paragraph templates (tmplLst) is kept as read.
        "p:bldP" if el.elements().next().is_none() => Build::Paragraph(ParaBuild {
            shape_id: spid,
            group_id: grp,
            build: el.attr("build").unwrap_or("whole").to_owned(),
            level: attr_int(el, "bldLvl").unwrap_or(1),
            reverse: el.attr("rev").and_then(parse_bool).unwrap_or(false),
            anim_bg: el.attr("animBg").and_then(parse_bool).unwrap_or(false),
            attrs: el
                .attrs
                .iter()
                .filter(|(k, _)| {
                    !matches!(
                        k.as_str(),
                        "spid" | "grpId" | "build" | "bldLvl" | "rev" | "animBg"
                    )
                })
                .cloned()
                .collect(),
        }),
        "p:bldGraphic" => {
            if el.child("p:bldAsOne").is_some() {
                return Build::Graphic(GraphicBuild {
                    shape_id: spid,
                    group_id: grp,
                    sub: None,
                });
            }
            let Some(sub) = el.child("p:bldSub").and_then(|s| s.elements().next()) else {
                return Build::Other(el.clone());
            };
            let sub = match sub.local() {
                // DrawingML §20.1.2.2 bldChart (CT_AnimationChartBuildProperties).
                "bldChart" => GraphicSub::Chart {
                    build: sub.attr("bld").unwrap_or("allAtOnce").to_owned(),
                    anim_bg: sub.attr("animBg").and_then(parse_bool).unwrap_or(true),
                },
                // DrawingML §20.1.2.2 bldDgm (CT_AnimationDgmBuildProperties).
                "bldDgm" => GraphicSub::Diagram {
                    build: sub.attr("bld").unwrap_or("allAtOnce").to_owned(),
                    reverse: sub.attr("rev").and_then(parse_bool).unwrap_or(false),
                },
                _ => return Build::Other(el.clone()),
            };
            Build::Graphic(GraphicBuild {
                shape_id: spid,
                group_id: grp,
                sub: Some(sub),
            })
        }
        _ => Build::Other(el.clone()),
    }
}

/// The element of a build (§19.5 bldP / bldGraphic).
fn build_xml(b: &Build) -> XmlElement {
    match b {
        Build::Paragraph(p) => {
            let mut e = El::new("p:bldP")
                .a("spid", p.shape_id)
                .a("grpId", p.group_id);
            for (k, v) in &p.attrs {
                e = e.a(k, v);
            }
            if p.build != "whole" {
                e = e.a("build", &p.build);
            }
            if p.level != 1 {
                e = e.a("bldLvl", p.level);
            }
            e.optb("animBg", p.anim_bg.then_some(true))
                .optb("rev", p.reverse.then_some(true))
                .done()
        }
        Build::Graphic(g) => {
            let e = El::new("p:bldGraphic")
                .a("spid", g.shape_id)
                .a("grpId", g.group_id);
            let inner = match &g.sub {
                None => El::new("p:bldAsOne").done(),
                Some(GraphicSub::Chart { build, anim_bg }) => El::new("p:bldSub")
                    .child(
                        El::new("a:bldChart")
                            .a("bld", build)
                            .optb("animBg", (!anim_bg).then_some(false))
                            .done(),
                    )
                    .done(),
                Some(GraphicSub::Diagram { build, reverse }) => El::new("p:bldSub")
                    .child(
                        El::new("a:bldDgm")
                            .a("bld", build)
                            .optb("rev", reverse.then_some(true))
                            .done(),
                    )
                    .done(),
            };
            e.child(inner).done()
        }
        Build::Other(x) => x.clone(),
    }
}

/// An effect node without its after-effect behaviours and sound: what the effect itself plays.
fn without_extras(par: &XmlElement) -> XmlElement {
    let mut p = par.clone();
    for c in &mut p.children {
        if let XmlNode::Element(ctn) = c {
            if ctn.name == "p:cTn" {
                strip_extras(ctn);
            }
        }
    }
    p
}

/// Remove the after-effect behaviours (§19.5.29 cTn@afterEffect) and the sound (§19.5 subTnLst
/// holding an audio node with a sndTgt) of an effect cTn.
fn strip_extras(ctn: &mut XmlElement) {
    ctn.children.retain(|c| {
        let XmlNode::Element(e) = c else { return true };
        if e.name != "p:subTnLst" {
            return true;
        }
        let mut d = Vec::new();
        descendants(e, &mut d);
        !d.iter().any(|x| x.name == "p:sndTgt")
    });
    for c in &mut ctn.children {
        if let XmlNode::Element(e) = c {
            if e.name == "p:childTnLst" {
                e.children
                    .retain(|b| !matches!(b, XmlNode::Element(x) if is_after_behaviour(x)));
            }
        }
    }
}

/// §19.5.2 animClr of `attr` to sRGB `rgb`, an after effect starting at `delay` ms.
fn after_color(ids: &mut Ids, spid: u32, delay: u32, attr: &str, rgb: u32) -> XmlElement {
    El::new("p:animClr")
        .a("clrSpc", "rgb")
        .a("dir", "cw")
        .child(
            El::new("p:cBhvr")
                .a("override", "childStyle")
                .child(
                    El::new("p:cTn")
                        .a("id", ids.next())
                        .a("dur", 1)
                        .a("fill", "hold")
                        .a("afterEffect", 1)
                        .child(cond(&delay.to_string()))
                        .done(),
                )
                .child(tgt(spid))
                .child(attr_names(attr))
                .done(),
        )
        .child(
            El::new("p:to")
                .child(El::new("a:srgbClr").a("val", format!("{rgb:06X}")).done())
                .done(),
        )
        .done()
}

/// The after-effect behaviours of `a` (dim, hide once done), starting when one run of the effect
/// (all its runs, when repeated a number of times) ends.
fn after_behaviours(ids: &mut Ids, a: &Animation) -> Vec<XmlElement> {
    let runs = match a.repeat {
        Some(r) if r != u32::MAX => u64::from(a.dur_ms) * u64::from(r) / 1000,
        _ => u64::from(a.dur_ms),
    };
    let end = u32::try_from(runs).unwrap_or(u32::MAX);
    match &a.opts.after {
        Some(AnimAfter::Dim { rgb, attrs }) => attrs
            .iter()
            .map(|at| after_color(ids, a.shape_id, end, at, *rgb))
            .collect(),
        Some(AnimAfter::Hide) => {
            let mut s = set_visibility(ids, a.shape_id, end, false);
            mark_after(&mut s);
            vec![s]
        }
        Some(AnimAfter::HideOnClick) | None => Vec::new(),
    }
}

/// Mark the time node of behaviour `b` as an after effect (§19.5.29 cTn@afterEffect).
fn mark_after(b: &mut XmlElement) {
    for c in &mut b.children {
        let XmlNode::Element(bh) = c else { continue };
        if bh.name != "p:cBhvr" {
            continue;
        }
        for d in &mut bh.children {
            if let XmlNode::Element(t) = d {
                if t.name == "p:cTn" {
                    t.attrs.push(("afterEffect".into(), "1".into()));
                }
            }
        }
    }
}

/// §19.5 subTnLst of an effect with sound `s`: an audio node (CT_TLMediaNodeAudio) starting with
/// the effect node `effect_id` (cond `begin` of §19.5 tn), playing §19.5 sndTgt.
fn sound_xml(ids: &mut Ids, effect_id: &str, s: &AnimSound) -> XmlElement {
    let ctn = El::new("p:cTn")
        .a("id", ids.next())
        .a("display", 0)
        .a("masterRel", "sameClick")
        .child(
            El::new("p:stCondLst")
                .child(
                    El::new("p:cond")
                        .a("evt", "begin")
                        .a("delay", 0)
                        .child(El::new("p:tn").a("val", effect_id).done())
                        .done(),
                )
                .done(),
        )
        .done();
    El::new("p:subTnLst")
        .child(
            El::new("p:audio")
                .child(
                    El::new("p:cMediaNode")
                        .child(ctn)
                        .child(
                            El::new("p:tgtEl")
                                .child(
                                    El::new("p:sndTgt")
                                        .a("r:embed", &s.embed)
                                        .a("name", &s.name)
                                        .done(),
                                )
                                .done(),
                        )
                        .done(),
                )
                .done(),
        )
        .done()
}

/// Put the options of `a` into its effect node `par`: target, group, fill (rewind), after-effect
/// behaviours and sound, replacing what the node had.
fn put_options(ids: &mut Ids, par: &mut XmlElement, a: &Animation) {
    let after = after_behaviours(ids, a);
    if let Some(XmlNode::Element(ctn)) = par
        .children
        .iter_mut()
        .find(|c| matches!(c, XmlNode::Element(e) if e.name == "p:cTn"))
    {
        put_node_options(ids, ctn, a, &after);
    }
    put_target(par, a.shape_id, a.opts.target.as_ref());
}

fn put_node_options(ids: &mut Ids, ctn: &mut XmlElement, a: &Animation, after: &[XmlElement]) {
    strip_extras(ctn);
    // CT_TLCommonTimeNodeData attributes.
    ctn.attrs.retain(|(k, _)| k != "grpId" && k != "fill");
    // Before nodeType, where producers usually write them.
    let at = ctn
        .attrs
        .iter()
        .position(|(k, _)| k == "nodeType")
        .unwrap_or(ctn.attrs.len());
    let mut put = vec![(
        "fill".to_owned(),
        if a.opts.rewind { "remove" } else { "hold" }.to_owned(),
    )];
    if let Some(g) = a.opts.group_id {
        put.push(("grpId".into(), g.to_string()));
    }
    ctn.attrs.splice(at..at, put);
    if !after.is_empty() {
        let has_kids = ctn.child("p:childTnLst").is_some();
        if !has_kids {
            ctn.children
                .push(XmlNode::Element(El::new("p:childTnLst").done()));
        }
        for c in &mut ctn.children {
            if let XmlNode::Element(k) = c {
                if k.name == "p:childTnLst" {
                    k.children
                        .extend(after.iter().cloned().map(XmlNode::Element));
                }
            }
        }
    }
    if let Some(s) = &a.opts.sound {
        let id = ctn.attr("id").unwrap_or("0").to_owned();
        let snd = sound_xml(ids, &id, s);
        // subTnLst is the last child of CT_TLCommonTimeNodeData.
        ctn.children.push(XmlNode::Element(snd));
    }
}

/// The variant of catalog effect `d` whose behaviours do what `par` does (for variants without a
/// presetSubtype of their own, e.g. a spin's direction).
fn variant_by_play(
    d: &crate::anim_catalog::EffectDef,
    a: &Animation,
    par: &XmlElement,
) -> Option<&'static str> {
    use crate::anim_play::{effect_play, ShapeBase};
    if d.dirs.iter().all(|(_, s)| s.is_some()) {
        return None;
    }
    let base = ShapeBase {
        x: 0.4,
        y: 0.45,
        w: 0.2,
        h: 0.1,
    };
    // What the behaviours do, without their timing.
    let sig = |p: &crate::anim_play::EffectPlay| -> Vec<String> {
        p.tracks.iter().map(|t| format!("{:?}", t.kind)).collect()
    };
    let have = sig(&effect_play(&without_extras(par), &base));
    d.dirs.iter().map(|(v, _)| *v).find(|v| {
        let probe = Animation {
            direction: Some((*v).to_owned()),
            source: None,
            preset_id: None,
            preset_subtype: None,
            ..a.clone()
        };
        sig(&effect_play(&effect_node(&mut Ids(0), &probe), &base)) == have
    })
}

/// The catalog motion path that `par` plays.
fn path_by_play(a: &Animation, par: &XmlElement) -> Option<&'static str> {
    use crate::anim_play::{effect_play, ShapeBase, TrackKind};
    let base = ShapeBase {
        x: 0.5,
        y: 0.5,
        w: 0.1,
        h: 0.1,
    };
    let points = |x: &XmlElement| {
        effect_play(x, &base)
            .tracks
            .into_iter()
            .find_map(|t| match t.kind {
                TrackKind::Motion { points } => Some(points),
                _ => None,
            })
    };
    let have = points(&without_extras(par))?;
    crate::anim_catalog::EFFECTS
        .iter()
        .filter(|d| d.class == crate::anim_catalog::Class::Path)
        .find(|d| {
            let probe = Animation {
                effect: AnimEffect::Named(d.id.to_owned()),
                source: None,
                preset_id: None,
                preset_subtype: None,
                ..a.clone()
            };
            points(&effect_node(&mut Ids(0), &probe)).as_ref() == Some(&have)
        })
        .map(|d| d.id)
}

/// Allocates `cTn@id` values.
pub(crate) struct Ids(pub(crate) u32);

impl Ids {
    pub(crate) fn next(&mut self) -> u32 {
        self.0 += 1;
        self.0
    }
}

pub(crate) fn cond(delay: &str) -> XmlElement {
    El::new("p:stCondLst")
        .child(El::new("p:cond").a("delay", delay).done())
        .done()
}

pub(crate) fn tgt(spid: u32) -> XmlElement {
    El::new("p:tgtEl")
        .child(El::new("p:spTgt").a("spid", spid).done())
        .done()
}

pub(crate) fn attr_names(name: &str) -> XmlElement {
    El::new("p:attrNameLst")
        .child(El::new("p:attrName").text(name).done())
        .done()
}

/// §19.5.66 set of `style.visibility`.
pub(crate) fn set_visibility(ids: &mut Ids, spid: u32, delay: u32, visible: bool) -> XmlElement {
    El::new("p:set")
        .child(
            El::new("p:cBhvr")
                .child(
                    El::new("p:cTn")
                        .a("id", ids.next())
                        .a("dur", 1)
                        .a("fill", "hold")
                        .child(cond(&delay.to_string()))
                        .done(),
                )
                .child(tgt(spid))
                .child(attr_names("style.visibility"))
                .done(),
        )
        .child(
            El::new("p:to")
                .child(
                    El::new("p:strVal")
                        .a("val", if visible { "visible" } else { "hidden" })
                        .done(),
                )
                .done(),
        )
        .done()
}

/// §19.5.3 animEffect (transition filter).
pub(crate) fn anim_effect(
    ids: &mut Ids,
    spid: u32,
    dur: u32,
    filter: &str,
    dir: &str,
) -> XmlElement {
    El::new("p:animEffect")
        .a("transition", dir)
        .a("filter", filter)
        .child(
            El::new("p:cBhvr")
                .child(El::new("p:cTn").a("id", ids.next()).a("dur", dur).done())
                .child(tgt(spid))
                .done(),
        )
        .done()
}

/// §19.5.1 anim of one position attribute between two formula values.
pub(crate) fn anim_pos(
    ids: &mut Ids,
    spid: u32,
    dur: u32,
    attr: &str,
    from: &str,
    to: &str,
) -> XmlElement {
    let tav = |tm: &str, v: &str| {
        El::new("p:tav")
            .a("tm", tm)
            .child(
                El::new("p:val")
                    .child(El::new("p:strVal").a("val", v).done())
                    .done(),
            )
            .done()
    };
    El::new("p:anim")
        .a("calcmode", "lin")
        .a("valueType", "num")
        .child(
            El::new("p:cBhvr")
                .a("additive", "base")
                .child(
                    El::new("p:cTn")
                        .a("id", ids.next())
                        .a("dur", dur)
                        .a("fill", "hold")
                        .done(),
                )
                .child(tgt(spid))
                .child(attr_names(attr))
                .done(),
        )
        .child(
            El::new("p:tavLst")
                .child(tav("0", from))
                .child(tav("100000", to))
                .done(),
        )
        .done()
}

/// Give every time node of a reused effect a fresh `cTn@id` (§19.5.29: unique in the slide).
fn renumber(el: &mut XmlElement, ids: &mut Ids) {
    if el.name == "p:cTn" {
        let id = ids.next().to_string();
        match el.attrs.iter_mut().find(|(k, _)| k == "id") {
            Some((_, v)) => *v = id,
            None => el.attrs.insert(0, ("id".into(), id)),
        }
    }
    for c in &mut el.children {
        if let XmlNode::Element(e) = c {
            renumber(e, ids);
        }
    }
}

/// An unmodelled effect as read, with the trigger and delay of the model
/// (§19.5.29 cTn@nodeType, §19.5.73 stCondLst).
fn reused_effect(ids: &mut Ids, a: &Animation, src: &XmlElement) -> XmlElement {
    let mut par = src.clone();
    renumber(&mut par, ids);
    let node_type = node_type(a.trigger);
    for c in &mut par.children {
        let XmlNode::Element(ctn) = c else { continue };
        if ctn.name != "p:cTn" {
            continue;
        }
        // A new duration: every behaviour keeps its share of the effect's time.
        let was = parse_effect(ctn).map_or(0, |p| p.dur_ms);
        if was > 0 && was != a.dur_ms {
            scale_times(ctn, f64::from(a.dur_ms.max(1)) / f64::from(was));
        }
        put_iterate(ctn, a.iterate.as_ref());
        match ctn.attrs.iter_mut().find(|(k, _)| k == "nodeType") {
            Some((_, v)) => *v = node_type.to_owned(),
            None => ctn.attrs.push(("nodeType".into(), node_type.to_owned())),
        }
        // §19.5.29 repeatCount of the model.
        ctn.attrs.retain(|(k, _)| k != "repeatCount");
        if let Some(r) = repeat_attr(a.repeat) {
            ctn.attrs.push(("repeatCount".into(), r));
        }
        let delay = a.delay_ms.to_string();
        let at = ctn
            .children
            .iter()
            .position(|c| matches!(c, XmlNode::Element(e) if e.name == "p:stCondLst"));
        let Some(at) = at else {
            ctn.children.insert(0, XmlNode::Element(cond(&delay)));
            break;
        };
        if let XmlNode::Element(l) = &mut ctn.children[at] {
            let first = l.children.iter_mut().find_map(|c| match c {
                XmlNode::Element(e) if e.name == "p:cond" => Some(e),
                XmlNode::Element(_) | XmlNode::Text(_) => None,
            });
            if let Some(cnd) = first {
                match cnd.attrs.iter_mut().find(|(k, _)| k == "delay") {
                    Some((_, v)) => *v = delay,
                    None => cnd.attrs.push(("delay".into(), delay)),
                }
            }
        }
        break;
    }
    put_options(ids, &mut par, a);
    par
}

/// §19.5.29 repeatCount of a repeat (1000ths, `indefinite`).
fn repeat_attr(r: Option<u32>) -> Option<String> {
    match r {
        Some(u32::MAX) => Some("indefinite".into()),
        Some(n) if n != 1000 => Some(n.to_string()),
        _ => None,
    }
}

fn node_type(t: AnimTrigger) -> &'static str {
    match t {
        AnimTrigger::OnClick => "clickEffect",
        AnimTrigger::WithPrevious => "withEffect",
        AnimTrigger::AfterPrevious => "afterEffect",
    }
}

fn effect_node(ids: &mut Ids, a: &Animation) -> XmlElement {
    if let Some(src) = a.source.as_ref().filter(|_| keeps_source(a)) {
        return reused_effect(ids, a, src);
    }
    let id = ids.next();
    let dur = a.dur_ms.max(1);
    let exit = a.class == AnimClass::Exit;
    let dir = a.direction.as_deref().unwrap_or("b");
    let mut behaviours = Vec::new();
    let named = match &a.effect {
        AnimEffect::Named(n) => crate::anim_catalog::by_id(n),
        _ => None,
    };
    // Emphasis and motion paths act on a visible shape: no visibility sets.
    let shows = matches!(a.class, AnimClass::Entrance | AnimClass::Exit);
    if !exit && shows {
        behaviours.push(set_visibility(ids, a.shape_id, 0, true));
    }
    match &a.effect {
        AnimEffect::Fade => behaviours.push(anim_effect(
            ids,
            a.shape_id,
            dur,
            "fade",
            if exit { "out" } else { "in" },
        )),
        AnimEffect::Wipe => {
            let f = match dir {
                "t" => "wipe(up)",
                "l" => "wipe(left)",
                "r" => "wipe(right)",
                _ => "wipe(down)",
            };
            behaviours.push(anim_effect(
                ids,
                a.shape_id,
                dur,
                f,
                if exit { "out" } else { "in" },
            ));
        }
        AnimEffect::FlyIn => {
            let (attr, from, to) = match dir {
                "t" => ("ppt_y", "0-#ppt_h/2", "#ppt_y"),
                "l" => ("ppt_x", "0-#ppt_w/2", "#ppt_x"),
                "r" => ("ppt_x", "1+#ppt_w/2", "#ppt_x"),
                _ => ("ppt_y", "1+#ppt_h/2", "#ppt_y"),
            };
            let (from, to) = if exit { (to, from) } else { (from, to) };
            behaviours.push(anim_pos(ids, a.shape_id, dur, attr, from, to));
        }
        AnimEffect::Named(_) => {
            if let Some(d) = named {
                behaviours.extend(crate::anim_catalog::behaviours(
                    ids,
                    d,
                    a.direction.as_deref(),
                    a.shape_id,
                    dur,
                    exit,
                ));
            }
        }
        AnimEffect::Appear | AnimEffect::Other => {}
    }
    if exit && shows {
        let end = if matches!(a.effect, AnimEffect::Appear | AnimEffect::Other)
            || named.is_some_and(|d| d.id == "appear")
        {
            0
        } else {
            dur.saturating_sub(1)
        };
        behaviours.push(set_visibility(ids, a.shape_id, end, false));
    }
    let class = match &a.class {
        AnimClass::Entrance => "entr",
        AnimClass::Exit => "exit",
        AnimClass::Emphasis => "emph",
        AnimClass::Path => "path",
        AnimClass::Other(o) => o.as_str(),
    };
    // Preset ids as written by common producers (entrance: 1 appear, 2 fly, 10 fade, 22 wipe).
    let preset = a.preset_id.or(match a.effect {
        AnimEffect::Appear => Some(1),
        AnimEffect::FlyIn => Some(2),
        AnimEffect::Fade => Some(10),
        AnimEffect::Wipe => Some(22),
        AnimEffect::Named(_) => named.map(|d| d.preset),
        AnimEffect::Other => None,
    });
    let subtype = a.preset_subtype.or(match (&a.effect, dir) {
        (AnimEffect::Named(_), _) => {
            named.and_then(|d| crate::anim_catalog::subtype(d, a.direction.as_deref()))
        }
        (AnimEffect::FlyIn | AnimEffect::Wipe, "t") => Some(1),
        (AnimEffect::FlyIn | AnimEffect::Wipe, "r") => Some(2),
        (AnimEffect::FlyIn | AnimEffect::Wipe, "l") => Some(8),
        (AnimEffect::FlyIn | AnimEffect::Wipe, _) => Some(4),
        _ => Some(0),
    });
    let node_type = node_type(a.trigger);
    let mut kids = El::new("p:childTnLst");
    for b in behaviours {
        kids = kids.child(b);
    }
    let mut ctn = El::new("p:cTn")
        .a("id", id)
        .opt("presetID", preset)
        .a("presetClass", class)
        .opt("presetSubtype", subtype)
        .opt("repeatCount", repeat_attr(a.repeat))
        .a("fill", "hold")
        .a("nodeType", node_type)
        .child(cond(&a.delay_ms.to_string()));
    if let Some(it) = &a.iterate {
        ctn = ctn.child(iterate_xml(it));
    }
    let mut out = El::new("p:par").child(ctn.child(kids.done()).done()).done();
    put_options(ids, &mut out, a);
    out
}

/// A motion path drawn by the author (§19.5.4 animMotion, `path` in slide widths / heights from
/// the shape's position, `pathEditMode` relative): the effect node of a custom path.
#[must_use]
pub fn custom_path_effect(spid: u32, dur: u32, path: &str) -> XmlElement {
    let mut ids = Ids(0);
    let id = ids.next();
    let motion = El::new("p:animMotion")
        .a("origin", "layout")
        .a("path", path)
        .a("pathEditMode", "relative")
        .child(
            El::new("p:cBhvr")
                .child(
                    El::new("p:cTn")
                        .a("id", ids.next())
                        .a("dur", dur.max(1))
                        .a("fill", "hold")
                        .done(),
                )
                .child(tgt(spid))
                .done(),
        )
        .done();
    El::new("p:par")
        .child(
            El::new("p:cTn")
                .a("id", id)
                .a("presetClass", "path")
                .a("fill", "hold")
                .a("nodeType", "clickEffect")
                .child(cond("0"))
                .child(El::new("p:childTnLst").child(motion).done())
                .done(),
        )
        .done()
}

/// The `p:par` of a call to clip `spid`: §19.5.29 cTn `presetClass="mediacall"` with a §19.5
/// cmd of type `call` (preset 1 plays, 2 pauses or resumes, 3 stops).
pub(crate) fn media_call_effect(spid: u32, command: &str) -> XmlElement {
    let preset = match command {
        "togglePause" => 2,
        "stop" => 3,
        _ => 1,
    };
    let cmd = El::new("p:cmd")
        .a("type", "call")
        .a("cmd", command)
        .child(
            El::new("p:cBhvr")
                .child(
                    El::new("p:cTn")
                        .a("id", 2)
                        .a("dur", 1)
                        .a("fill", "hold")
                        .done(),
                )
                .child(tgt(spid))
                .done(),
        )
        .done();
    El::new("p:par")
        .child(
            El::new("p:cTn")
                .a("id", 1)
                .a("presetID", preset)
                .a("presetClass", "mediacall")
                .a("presetSubtype", 0)
                .a("fill", "hold")
                .a("nodeType", "clickEffect")
                .child(cond("0"))
                .child(El::new("p:childTnLst").child(cmd).done())
                .done(),
        )
        .done()
}

/// The media node of clip `spid` (§19.5 video, §19.5 audio; §19.5 cMediaNode).
pub(crate) fn media_node(spid: u32, video: bool) -> XmlElement {
    let media = El::new("p:cMediaNode")
        .a("vol", 100_000)
        .child(
            El::new("p:cTn")
                .a("id", 1)
                .a("fill", "hold")
                .a("display", 0)
                .child(cond("indefinite"))
                .done(),
        )
        .child(tgt(spid))
        .done();
    El::new(if video { "p:video" } else { "p:audio" })
        .child(media)
        .done()
}

fn motions_mut<'a>(el: &'a mut XmlElement, out: &mut Vec<&'a mut XmlElement>) {
    for c in &mut el.children {
        if let XmlNode::Element(e) = c {
            if e.name == "p:animMotion" {
                out.push(e);
            } else {
                motions_mut(e, out);
            }
        }
    }
}

/// The §19.5.4 animMotion@path of an effect node (the first motion behaviour).
#[must_use]
pub fn motion_path(par: &XmlElement) -> Option<String> {
    let mut all = Vec::new();
    descendants(par, &mut all);
    all.into_iter()
        .find(|e| e.name == "p:animMotion")
        .and_then(|m| m.attr("path"))
        .map(str::to_owned)
}

/// Set the §19.5.4 animMotion@path of every motion behaviour of an effect node; `false` when the
/// effect has none.
pub fn set_motion_path(par: &mut XmlElement, path: &str) -> bool {
    let mut ms = Vec::new();
    motions_mut(par, &mut ms);
    for m in &mut ms {
        match m.attrs.iter_mut().find(|(k, _)| k == "path") {
            Some((_, v)) => *v = path.to_owned(),
            None => m.attrs.push(("path".into(), path.to_owned())),
        }
        // The points written by the author no longer match: §19.5.4 ptsTypes describes them.
        m.attrs.retain(|(k, _)| k != "ptsTypes");
    }
    !ms.is_empty()
}

/// §19.5.4 animMotion@pathEditMode of an effect node: `fixed` (the path stays where it is on the
/// slide when the shape moves) or `relative` (it moves with the shape).
#[must_use]
pub fn path_locked(par: &XmlElement) -> bool {
    let mut all = Vec::new();
    descendants(par, &mut all);
    all.into_iter()
        .find(|e| e.name == "p:animMotion")
        .and_then(|m| m.attr("pathEditMode"))
        == Some("fixed")
}

/// Set §19.5.4 animMotion@pathEditMode (`fixed` when `locked`, else `relative`).
pub fn set_path_locked(par: &mut XmlElement, locked: bool) {
    let mut ms = Vec::new();
    motions_mut(par, &mut ms);
    let v = if locked { "fixed" } else { "relative" };
    for m in &mut ms {
        match m.attrs.iter_mut().find(|(k, _)| k == "pathEditMode") {
            Some((_, x)) => *x = v.to_owned(),
            None => m.attrs.push(("pathEditMode".into(), v.to_owned())),
        }
    }
}

/// Segments of a §19.5.4 path, absolute: (`M` | `L` | `C` | `Z`, points).
fn path_segments(path: &str) -> Vec<(char, Vec<(f64, f64)>)> {
    let mut toks: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in path.chars() {
        if ch.is_ascii_alphabetic() && (ch != 'e' || cur.is_empty()) {
            if !cur.is_empty() {
                toks.push(std::mem::take(&mut cur));
            }
            toks.push(ch.to_string());
        } else if ch == ' ' || ch == ',' {
            if !cur.is_empty() {
                toks.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        toks.push(cur);
    }
    let mut out: Vec<(char, Vec<(f64, f64)>)> = Vec::new();
    let (mut x, mut y, mut sx, mut sy) = (0.0, 0.0, 0.0, 0.0);
    let mut cmd = 'M';
    let mut i = 0;
    while i < toks.len() {
        let t = &toks[i];
        if t.len() == 1 && t.chars().all(|c| c.is_ascii_alphabetic()) {
            cmd = t.chars().next().unwrap_or('M');
            i += 1;
            match cmd {
                'Z' | 'z' => {
                    out.push(('Z', Vec::new()));
                    (x, y) = (sx, sy);
                }
                'E' | 'e' => break,
                _ => {}
            }
            continue;
        }
        let n = if cmd.eq_ignore_ascii_case(&'C') { 3 } else { 1 };
        let mut pts = Vec::with_capacity(n);
        for _ in 0..n {
            let a = toks.get(i).and_then(|v| v.parse::<f64>().ok());
            let b = toks.get(i + 1).and_then(|v| v.parse::<f64>().ok());
            let (Some(a), Some(b)) = (a, b) else {
                return out;
            };
            i += 2;
            pts.push(if cmd.is_ascii_lowercase() {
                (x + a, y + b)
            } else {
                (a, b)
            });
        }
        if cmd.is_ascii_lowercase() {
            // Relative control points are all measured from the segment's start.
            if let Some(&last) = pts.last() {
                (x, y) = last;
            }
        } else if let Some(&last) = pts.last() {
            (x, y) = last;
        }
        let up = cmd.to_ascii_uppercase();
        if up == 'M' {
            (sx, sy) = (x, y);
        }
        out.push((
            if matches!(up, 'M' | 'L' | 'C') {
                up
            } else {
                'L'
            },
            pts,
        ));
    }
    out
}

fn fmt_num(v: f64) -> String {
    let r = (v * 1_000_000.0).round() / 1_000_000.0;
    // `-0` reads as 0.
    if r == 0.0 {
        "0".into()
    } else {
        r.to_string()
    }
}

/// The path moved by (`dx`, `dy`) slide widths / heights (§19.5.4 path, absolute commands): a
/// locked path keeps its place on the slide when its shape moves by the opposite amount.
#[must_use]
pub fn shift_path(path: &str, dx: f64, dy: f64) -> String {
    let mut out = Vec::new();
    for (c, pts) in path_segments(path) {
        if c == 'Z' {
            out.push("Z".to_owned());
            continue;
        }
        let mut s = c.to_string();
        for (x, y) in pts {
            s.push_str(&format!(" {} {}", fmt_num(x + dx), fmt_num(y + dy)));
        }
        out.push(s);
    }
    let closed = out.last().is_some_and(|s| s == "Z");
    let mut s = out.join(" ");
    if !closed {
        s.push_str(" E");
    }
    s
}

/// One drawn piece of a path: from, control points, to.
type PathPiece = ((f64, f64), Vec<(f64, f64)>, (f64, f64));

/// The path run the other way (Reverse Path Direction): the shape starts where it ended and moves
/// back along the same curve (§19.5.4 path, absolute commands; `E` when open).
#[must_use]
pub fn reverse_path(path: &str) -> String {
    let segs = path_segments(path);
    // Points of the drawing order: start, then each segment's end with the controls leading to it.
    let closed = segs.iter().any(|(c, _)| *c == 'Z');
    let mut start: Option<(f64, f64)> = None;
    let mut cur = (0.0, 0.0);
    // (from, controls, to) of each drawn piece.
    let mut pieces: Vec<PathPiece> = Vec::new();
    for (c, pts) in &segs {
        match c {
            'M' => {
                if let Some(&p) = pts.first() {
                    cur = p;
                    start.get_or_insert(p);
                }
            }
            'L' => {
                if let Some(&p) = pts.first() {
                    start.get_or_insert(cur);
                    pieces.push((cur, Vec::new(), p));
                    cur = p;
                }
            }
            'C' => {
                if pts.len() == 3 {
                    start.get_or_insert(cur);
                    pieces.push((cur, vec![pts[0], pts[1]], pts[2]));
                    cur = pts[2];
                }
            }
            _ => {
                // Z: back to the start as a line.
                if let Some(s) = start {
                    if s != cur {
                        pieces.push((cur, Vec::new(), s));
                        cur = s;
                    }
                }
            }
        }
    }
    let p = |(x, y): (f64, f64)| format!("{} {}", fmt_num(x), fmt_num(y));
    let begin = pieces.last().map_or(start.unwrap_or((0.0, 0.0)), |l| l.2);
    let mut out = format!("M {}", p(begin));
    for (from, ctl, _) in pieces.iter().rev() {
        if ctl.len() == 2 {
            out.push_str(&format!(" C {} {} {}", p(ctl[1]), p(ctl[0]), p(*from)));
        } else {
            out.push_str(&format!(" L {}", p(*from)));
        }
    }
    out.push_str(if closed { " Z" } else { " E" });
    out
}

fn par(ids: &mut Ids, delay: &str, children: Vec<XmlElement>) -> XmlElement {
    let mut kids = El::new("p:childTnLst");
    for c in children {
        kids = kids.child(c);
    }
    El::new("p:par")
        .child(
            El::new("p:cTn")
                .a("id", ids.next())
                .a("fill", "hold")
                .child(cond(delay))
                .child(kids.done())
                .done(),
        )
        .done()
}

/// Build `p:timing` for a list of animations (§19.5 structure).
/// The click steps of a sequence: start groups of effects (after-previous starts a new group).
fn click_pars(ids: &mut Ids, anims: &[&Animation], auto_first: bool) -> Vec<XmlElement> {
    let mut clicks: Vec<Vec<Vec<&Animation>>> = Vec::new();
    for a in anims {
        match a.trigger {
            AnimTrigger::OnClick => clicks.push(vec![vec![a]]),
            AnimTrigger::WithPrevious => match clicks.last_mut().and_then(|c| c.last_mut()) {
                Some(g) => g.push(a),
                None => clicks.push(vec![vec![a]]),
            },
            AnimTrigger::AfterPrevious => match clicks.last_mut() {
                Some(c) => c.push(vec![a]),
                None => clicks.push(vec![vec![a]]),
            },
        }
    }
    let mut out = Vec::new();
    // Effects hidden at the start of the next click step ("hide on next click").
    let mut pending: Vec<&Animation> = Vec::new();
    for (ci, groups) in clicks.iter().enumerate() {
        let first_auto = ci == 0 && auto_first;
        let mut group_pars = Vec::new();
        let mut t = 0u32;
        let hides = std::mem::take(&mut pending);
        for (gi, g) in groups.iter().enumerate() {
            let mut effects: Vec<XmlElement> = g.iter().map(|a| effect_node(ids, a)).collect();
            if gi == 0 {
                for h in &hides {
                    effects.push(hide_node(ids, h, false));
                }
            }
            pending.extend(
                g.iter()
                    .copied()
                    .filter(|a| a.opts.after == Some(AnimAfter::HideOnClick)),
            );
            group_pars.push(par(ids, &t.to_string(), effects));
            t += g
                .iter()
                .map(|a| {
                    let runs = match a.repeat {
                        Some(r) if r != u32::MAX => u64::from(a.dur_ms) * u64::from(r) / 1000,
                        _ => u64::from(a.dur_ms),
                    };
                    a.delay_ms
                        .saturating_add(u32::try_from(runs).unwrap_or(u32::MAX))
                })
                .max()
                .unwrap_or(0);
        }
        out.push(par(
            ids,
            if first_auto { "0" } else { "indefinite" },
            group_pars,
        ));
    }
    // The last step's "hide on next click" effects: a click step of their own.
    if !pending.is_empty() {
        let hides: Vec<XmlElement> = pending
            .iter()
            .enumerate()
            .map(|(k, h)| hide_node(ids, h, k == 0))
            .collect();
        let group = par(ids, "0", hides);
        out.push(par(ids, "indefinite", vec![group]));
    }
    out
}

/// The after-effect node hiding the shape (part) of `a` at the start of a click step
/// (§19.5.29 cTn@afterEffect, an exit "appear": §19.5.66 set of `style.visibility`).
fn hide_node(ids: &mut Ids, a: &Animation, opens_step: bool) -> XmlElement {
    let id = ids.next();
    let mut set = set_visibility(ids, a.shape_id, 0, false);
    put_target(&mut set, a.shape_id, a.opts.target.as_ref());
    let mut ctn = El::new("p:cTn")
        .a("id", id)
        .a("presetID", 1)
        .a("presetClass", "exit")
        .a("presetSubtype", 0)
        .a("fill", "hold");
    if let Some(g) = a.opts.group_id {
        ctn = ctn.a("grpId", g);
    }
    ctn = ctn
        .a(
            "nodeType",
            if opens_step {
                "clickEffect"
            } else {
                "withEffect"
            },
        )
        .a("afterEffect", 1)
        .child(cond("0"))
        .child(El::new("p:childTnLst").child(set).done());
    El::new("p:par").child(ctn.done()).done()
}

fn build_timing(anims: &[Animation], others: &[XmlElement], builds: &[Build]) -> XmlElement {
    let mut ids = Ids(2);
    let cond_lst = |name: &str, evt: &str| {
        El::new(name)
            .child(
                El::new("p:cond")
                    .a("evt", evt)
                    .child(El::new("p:tgtEl").child(El::new("p:sldTgt").done()).done())
                    .done(),
            )
            .done()
    };
    let mut root = El::new("p:childTnLst");
    let main: Vec<&Animation> = anims.iter().filter(|a| a.trigger_shape.is_none()).collect();
    if !main.is_empty() {
        let first_auto = main
            .first()
            .is_some_and(|a| a.trigger != AnimTrigger::OnClick);
        let mut seq_kids = El::new("p:childTnLst");
        for c in click_pars(&mut ids, &main, first_auto) {
            seq_kids = seq_kids.child(c);
        }
        root = root.child(
            El::new("p:seq")
                .a("concurrent", 1)
                .a("nextAc", "seek")
                .child(
                    El::new("p:cTn")
                        .a("id", 2)
                        .a("dur", "indefinite")
                        .a("nodeType", "mainSeq")
                        .child(seq_kids.done())
                        .done(),
                )
                .child(cond_lst("p:prevCondLst", "onPrev"))
                .child(cond_lst("p:nextCondLst", "onNext"))
                .done(),
        );
    }
    // §19.5.65 interactive sequences: started by a click on their trigger shape, or by a media
    // bookmark of it ([MS-PPTX] §2.3.1.1 bmkTgt; event `onMediaBookmark` of ST_TLTriggerEvent,
    // ISO/IEC 29500-4 transitional schema).
    let mut triggers: Vec<(u32, Option<&str>)> = Vec::new();
    for a in anims {
        if let Some(t) = a.trigger_shape {
            let k = (t, a.trigger_bookmark.as_deref());
            if !triggers.contains(&k) {
                triggers.push(k);
            }
        }
    }
    for (t, bmk) in triggers {
        let group: Vec<&Animation> = anims
            .iter()
            .filter(|a| a.trigger_shape == Some(t) && a.trigger_bookmark.as_deref() == bmk)
            .collect();
        let on_click = || match bmk {
            None => El::new("p:cond")
                .a("evt", "onClick")
                .a("delay", 0)
                .child(tgt(t))
                .done(),
            Some(name) => El::new("p:cond")
                .a("evt", "onMediaBookmark")
                .a("delay", 0)
                .child(
                    El::new("p:tgtEl")
                        .child(El::new("p14:bmkTgt").a("spid", t).a("bmkName", name).done())
                        .done(),
                )
                .done(),
        };
        let mut kids = El::new("p:childTnLst");
        for c in click_pars(&mut ids, &group, true) {
            kids = kids.child(c);
        }
        let id = ids.next();
        root = root.child(
            El::new("p:seq")
                .a("concurrent", 1)
                .a("nextAc", "seek")
                .child(
                    El::new("p:cTn")
                        .a("id", id)
                        .a("restart", "whenNotActive")
                        .a("fill", "hold")
                        .a("evtFilter", "cancelBubble")
                        .a("nodeType", "interactiveSeq")
                        .child(El::new("p:stCondLst").child(on_click()).done())
                        .child(
                            El::new("p:endSync")
                                .a("evt", "end")
                                .a("delay", 0)
                                .child(El::new("p:rtn").a("val", "all").done())
                                .done(),
                        )
                        .child(kids.done())
                        .done(),
                )
                .child(El::new("p:nextCondLst").child(on_click()).done())
                .done(),
        );
    }
    // Media nodes and other children as read, with fresh time node ids.
    for o in others {
        let mut o = o.clone();
        renumber(&mut o, &mut ids);
        root = root.child(o);
    }
    let mut timing = El::new("p:timing").child(
        El::new("p:tnLst")
            .child(
                El::new("p:par")
                    .child(
                        El::new("p:cTn")
                            .a("id", 1)
                            .a("dur", "indefinite")
                            .a("restart", "never")
                            .a("nodeType", "tmRoot")
                            .child(root.done())
                            .done(),
                    )
                    .done(),
            )
            .done(),
    );
    // §19.5 bldLst: the builds of the effects written (a build without effects is left out).
    let used: Vec<&Build> = builds
        .iter()
        .filter(|b| {
            b.key().is_some_and(|(spid, grp)| {
                anims
                    .iter()
                    .any(|a| a.shape_id == spid && a.opts.group_id == Some(grp))
            })
        })
        .collect();
    if !used.is_empty() {
        let mut l = El::new("p:bldLst");
        for b in used {
            l = l.child(build_xml(b));
        }
        timing = timing.child(l.done());
    }
    timing.done()
}

/// Serialize timing: the source when the animations and the other time nodes are unchanged.
///
/// A timing with bookmark-triggered sequences ([MS-PPTX] §2.3.1.1 bmkTgt) is written in
/// `mc:AlternateContent` as [MS-PPTX] §2.2.2 requires: the p14 Choice holds it all, the Fallback
/// the same timing without those sequences.
pub fn write_timing(t: &Timing) -> Option<Extra> {
    if let Some(src) = &t.source {
        let p = parse_timing(&src.xml, src.key);
        if p.animations == t.animations && p.others == t.others && p.builds == t.builds {
            return Some(src.clone());
        }
    }
    if t.animations.is_empty() && t.others.is_empty() {
        return None;
    }
    let full = build_timing(&t.animations, &t.others, &t.builds);
    if t.animations.iter().all(|a| a.trigger_bookmark.is_none()) {
        return Some(Extra {
            key: KEY_TIMING,
            xml: full,
        });
    }
    let plain: Vec<Animation> = t
        .animations
        .iter()
        .filter(|a| a.trigger_bookmark.is_none())
        .cloned()
        .collect();
    let mut fallback = El::new("mc:Fallback");
    if !plain.is_empty() || !t.others.is_empty() {
        fallback = fallback.child(build_timing(&plain, &t.others, &t.builds));
    }
    let xml = El::new("mc:AlternateContent")
        .a("xmlns:mc", NS_MC)
        .child(
            El::new("mc:Choice")
                .a("xmlns:p14", NS_P14)
                .a("Requires", "p14")
                .child(full)
                .done(),
        )
        .child(fallback.done())
        .done();
    Some(Extra {
        key: KEY_TIMING + 1,
        xml,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_drawingml::dom::parse;

    fn anim(effect: AnimEffect, dir: Option<&str>, trigger: AnimTrigger) -> Animation {
        Animation {
            shape_id: 4,
            class: AnimClass::Entrance,
            effect,
            direction: dir.map(str::to_owned),
            trigger,
            delay_ms: 0,
            dur_ms: 500,
            preset_id: None,
            preset_subtype: None,
            repeat: None,
            trigger_shape: None,
            trigger_bookmark: None,
            iterate: None,
            opts: AnimOptions::default(),
            source: None,
        }
    }

    #[test]
    fn transition_alternate_content() {
        let xml = r#"<mc:AlternateContent xmlns:mc="m"><mc:Choice xmlns:p14="x" Requires="p14"><p:transition spd="slow" p14:dur="1200" advTm="3000"><p:push dir="u"/></p:transition></mc:Choice><mc:Fallback><p:transition spd="slow" advTm="3000"><p:push dir="u"/></p:transition></mc:Fallback></mc:AlternateContent>"#;
        let el = parse(xml.as_bytes(), "/t").unwrap();
        let t = parse_transition(&el, 5).unwrap();
        assert_eq!(t.kind, Some(TransitionKind::Push));
        assert_eq!(t.dir.as_deref(), Some("u"));
        assert_eq!(t.dur_ms, Some(1200));
        assert_eq!(t.advance_after_ms, Some(3000));
        assert_eq!(write_transition(&t).xml, el);
        let mut edited = t.clone();
        edited.kind = Some(TransitionKind::Wipe);
        let w = write_transition(&edited);
        let back = parse_transition(&w.xml, w.key).unwrap();
        assert!(same_transition(&back, &edited));
    }

    #[test]
    fn a_wipe_starts_at_the_side_it_names() {
        for (dir, filter) in [
            ("t", "wipe(up)"),
            ("l", "wipe(left)"),
            ("r", "wipe(right)"),
            ("b", "wipe(down)"),
        ] {
            let t = Timing {
                animations: vec![anim(AnimEffect::Wipe, Some(dir), AnimTrigger::OnClick)],
                ..Timing::default()
            };
            let x = write_timing(&t).unwrap();
            let mut xml = String::new();
            bo_drawingml::dom::write_element(&x.xml, &mut xml);
            assert!(
                xml.contains(&format!("filter=\"{filter}\"")),
                "{dir}: {xml}"
            );
            let back = parse_timing(&x.xml, x.key);
            assert_eq!(back.animations[0].effect, AnimEffect::Wipe);
            assert_eq!(back.animations[0].direction.as_deref(), Some(dir));
        }
    }

    #[test]
    fn generated_timing_parses_back() {
        let mut a2 = anim(AnimEffect::FlyIn, Some("l"), AnimTrigger::AfterPrevious);
        a2.shape_id = 5;
        let mut a4 = anim(AnimEffect::Fade, None, AnimTrigger::OnClick);
        a4.class = AnimClass::Exit;
        let anims = vec![
            anim(AnimEffect::Fade, None, AnimTrigger::OnClick),
            a2,
            anim(AnimEffect::Wipe, Some("t"), AnimTrigger::WithPrevious),
            anim(AnimEffect::Appear, None, AnimTrigger::OnClick),
            a4,
        ];
        let t = Timing {
            animations: anims.clone(),
            others: vec![],
            builds: vec![],
            source: None,
        };
        let x = write_timing(&t).unwrap();
        let mut back = parse_timing(&x.xml, x.key);
        for a in &mut back.animations {
            a.preset_id = None;
            a.preset_subtype = None;
        }
        // Appear has a 1 ms visibility set.
        back.animations[3].dur_ms = 500;
        assert_eq!(back.animations, anims);
    }

    #[test]
    fn unknown_effects_survive_a_regenerated_sequence() {
        // An emphasis (grow, §19.5.4 animScale) after a fade: editing the fade
        // regenerates the sequence; the emphasis is written as read.
        let xml = r#"<p:timing><p:tnLst><p:par><p:cTn id="1" dur="indefinite" nodeType="tmRoot"><p:childTnLst><p:seq concurrent="1" nextAc="seek"><p:cTn id="2" dur="indefinite" nodeType="mainSeq"><p:childTnLst><p:par><p:cTn id="3" fill="hold"><p:stCondLst><p:cond delay="indefinite"/></p:stCondLst><p:childTnLst><p:par><p:cTn id="4" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:par><p:cTn id="5" presetID="10" presetClass="entr" presetSubtype="0" fill="hold" nodeType="clickEffect"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:set><p:cBhvr><p:cTn id="6" dur="1" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst></p:cTn><p:tgtEl><p:spTgt spid="4"/></p:tgtEl><p:attrNameLst><p:attrName>style.visibility</p:attrName></p:attrNameLst></p:cBhvr><p:to><p:strVal val="visible"/></p:to></p:set><p:animEffect transition="in" filter="fade"><p:cBhvr><p:cTn id="7" dur="500"/><p:tgtEl><p:spTgt spid="4"/></p:tgtEl></p:cBhvr></p:animEffect></p:childTnLst></p:cTn></p:par><p:par><p:cTn id="8" presetID="6" presetClass="emph" presetSubtype="0" fill="hold" nodeType="withEffect"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:animScale><p:cBhvr><p:cTn id="9" dur="2000" fill="hold"/><p:tgtEl><p:spTgt spid="5"/></p:tgtEl></p:cBhvr><p:by x="150000" y="150000"/></p:animScale></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn><p:prevCondLst><p:cond evt="onPrev" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:prevCondLst><p:nextCondLst><p:cond evt="onNext" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:nextCondLst></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst></p:timing>"#;
        let el = parse(xml.as_bytes(), "/t").unwrap();
        let t = parse_timing(&el, KEY_TIMING);
        assert_eq!(t.animations.len(), 2);
        assert_eq!(t.animations[1].class, AnimClass::Emphasis);
        assert!(t.animations[1].source.is_some());
        assert!(t.animations[0].source.is_none());
        assert_eq!(write_timing(&t).unwrap().xml, el);

        let mut edited = t.clone();
        edited.animations[0].dur_ms = 900;
        edited.animations[1].trigger = AnimTrigger::AfterPrevious;
        edited.animations[1].delay_ms = 250;
        let w = write_timing(&edited).unwrap();
        let mut text = String::new();
        bo_drawingml::dom::write_element(&w.xml, &mut text);
        assert!(text.contains(r#"<p:by x="150000" y="150000"/>"#), "{text}");
        let back = parse_timing(&w.xml, w.key);
        assert_eq!(back.animations.len(), 2);
        assert_eq!(back.animations[0].dur_ms, 900);
        let b = &back.animations[1];
        assert_eq!(
            (b.class.clone(), b.trigger, b.delay_ms, b.shape_id),
            (AnimClass::Emphasis, AnimTrigger::AfterPrevious, 250, 5)
        );
        // Time node ids stay unique.
        let mut all = Vec::new();
        descendants(&w.xml, &mut all);
        let mut ids: Vec<&str> = all
            .iter()
            .filter(|e| e.name == "p:cTn")
            .filter_map(|e| e.attr("id"))
            .collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n);
    }

    #[test]
    fn unknown_transition_keeps_its_element() {
        let xml = r#"<p:transition spd="med"><p:dissolve thruBlk="1"/></p:transition>"#;
        let el = parse(xml.as_bytes(), "/t").unwrap();
        let mut t = parse_transition(&el, KEY_TRANSITION).unwrap();
        assert_eq!(t.kind, Some(TransitionKind::Other("dissolve".into())));
        t.speed = Some("slow".into());
        t.advance_after_ms = Some(2000);
        let w = write_transition(&t);
        let mut text = String::new();
        bo_drawingml::dom::write_element(&w.xml, &mut text);
        assert!(text.contains(r#"<p:dissolve thruBlk="1"/>"#), "{text}");
        assert!(text.contains(r#"spd="slow""#), "{text}");
    }

    #[test]
    fn media_nodes_survive_a_regenerated_sequence() {
        // A fade on click plus the §19.5 p:video node of clip 7: editing the fade regenerates
        // the tree; the media node is written after the sequences, with a fresh id.
        let xml = r#"<p:timing><p:tnLst><p:par><p:cTn id="1" dur="indefinite" restart="never" nodeType="tmRoot"><p:childTnLst><p:seq concurrent="1" nextAc="seek"><p:cTn id="2" dur="indefinite" nodeType="mainSeq"><p:childTnLst><p:par><p:cTn id="3" fill="hold"><p:stCondLst><p:cond delay="indefinite"/></p:stCondLst><p:childTnLst><p:par><p:cTn id="4" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:par><p:cTn id="5" presetID="10" presetClass="entr" presetSubtype="0" fill="hold" nodeType="clickEffect"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:set><p:cBhvr><p:cTn id="6" dur="1" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst></p:cTn><p:tgtEl><p:spTgt spid="4"/></p:tgtEl><p:attrNameLst><p:attrName>style.visibility</p:attrName></p:attrNameLst></p:cBhvr><p:to><p:strVal val="visible"/></p:to></p:set><p:animEffect transition="in" filter="fade"><p:cBhvr><p:cTn id="7" dur="500"/><p:tgtEl><p:spTgt spid="4"/></p:tgtEl></p:cBhvr></p:animEffect></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn><p:prevCondLst><p:cond evt="onPrev" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:prevCondLst><p:nextCondLst><p:cond evt="onNext" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:nextCondLst></p:seq><p:video><p:cMediaNode vol="80000" numSld="2"><p:cTn id="8" fill="hold" display="0"><p:stCondLst><p:cond delay="indefinite"/></p:stCondLst></p:cTn><p:tgtEl><p:spTgt spid="7"/></p:tgtEl></p:cMediaNode></p:video></p:childTnLst></p:cTn></p:par></p:tnLst></p:timing>"#;
        let el = parse(xml.as_bytes(), "/t").unwrap();
        let t = parse_timing(&el, KEY_TIMING);
        assert_eq!(t.animations.len(), 1);
        assert_eq!(t.others.len(), 1);
        assert_eq!(t.others[0].name, "p:video");
        assert_eq!(write_timing(&t).unwrap().xml, el);
        let mut edited = t.clone();
        edited.animations[0].dur_ms = 800;
        let w = write_timing(&edited).unwrap();
        let back = parse_timing(&w.xml, w.key);
        assert_eq!(back.animations[0].dur_ms, 800);
        assert_eq!(back.others.len(), 1);
        let node = &back.others[0];
        let cm = node.child("p:cMediaNode").unwrap();
        assert_eq!(cm.attr("vol"), Some("80000"));
        assert_eq!(cm.attr("numSld"), Some("2"));
        // Unique time node ids.
        let mut all = Vec::new();
        descendants(&w.xml, &mut all);
        let mut ids: Vec<&str> = all
            .iter()
            .filter(|e| e.name == "p:cTn")
            .filter_map(|e| e.attr("id"))
            .collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n);
        // Only media nodes left: still written.
        let only = Timing {
            animations: vec![],
            others: t.others.clone(),
            builds: vec![],
            source: None,
        };
        assert!(write_timing(&only).is_some());
    }

    #[test]
    fn bookmark_sequences_go_in_alternate_content() {
        let mut a = anim(AnimEffect::Fade, None, AnimTrigger::OnClick);
        a.trigger_shape = Some(9);
        a.trigger_bookmark = Some("B".into());
        let plain = anim(AnimEffect::Appear, None, AnimTrigger::OnClick);
        let t = Timing {
            animations: vec![plain.clone(), a.clone()],
            others: vec![],
            builds: vec![],
            source: None,
        };
        let w = write_timing(&t).unwrap();
        // [MS-PPTX] §2.2.2: mc:AlternateContent, p14 Choice, Fallback without bmkTgt.
        assert_eq!(w.xml.name, "mc:AlternateContent");
        assert_eq!(w.key, KEY_TIMING + 1);
        let choice = w.xml.child("mc:Choice").unwrap();
        assert_eq!(choice.attr("Requires"), Some("p14"));
        let mut text = String::new();
        bo_drawingml::dom::write_element(choice, &mut text);
        assert!(
            text.contains(r#"<p:cond evt="onMediaBookmark" delay="0"><p:tgtEl><p14:bmkTgt spid="9" bmkName="B"/></p:tgtEl></p:cond>"#),
            "{text}"
        );
        let mut fb = String::new();
        bo_drawingml::dom::write_element(w.xml.child("mc:Fallback").unwrap(), &mut fb);
        assert!(!fb.contains("bmkTgt"), "{fb}");
        assert!(fb.contains("mainSeq"), "{fb}");
        // Read back from the Choice: the trigger and its bookmark.
        let back = parse_timing(&w.xml, w.key);
        assert_eq!(back.animations.len(), 2);
        assert_eq!(back.animations[1].trigger_shape, Some(9));
        assert_eq!(back.animations[1].trigger_bookmark.as_deref(), Some("B"));
        assert!(is_timing(&w.xml));
        assert!(!is_transition(&w.xml));
        // The timeline: the bookmark sequence counts its own clicks.
        let tl = back.timeline();
        assert_eq!((tl[0].click, tl[1].click), (1, 1));
        assert_eq!(back.click_count(), 1);
    }

    // source: ECMA-376 Part 1, §19.5 iterate (CT_TLIterateData) sits between stCondLst and
    // childTnLst of the effect cTn; type wd / lt, tmPct; read back into the model.
    #[test]
    fn text_iteration_is_written_in_place_and_read_back() {
        let mut a = anim(AnimEffect::Fade, None, AnimTrigger::OnClick);
        a.iterate = Some(AnimIterate {
            kind: "wd".into(),
            pct: Some(10_000),
            abs_ms: None,
            backwards: false,
        });
        let par = effect_xml(&a);
        let ctn = par.child("p:cTn").unwrap();
        let order: Vec<&str> = ctn.elements().map(|e| e.name.as_str()).collect();
        assert_eq!(order, vec!["p:stCondLst", "p:iterate", "p:childTnLst"]);
        let back = parse_effect(ctn).unwrap();
        assert_eq!(back.iterate, a.iterate);
        assert_eq!(a.iterate.as_ref().unwrap().step_ms(500), 50);
        // Kept as read (an unmodelled effect): the model's iterate replaces the source's.
        let mut b = anim(AnimEffect::Other, None, AnimTrigger::OnClick);
        b.source = Some(par.clone());
        b.iterate = Some(AnimIterate {
            kind: "lt".into(),
            pct: None,
            abs_ms: Some(80),
            backwards: true,
        });
        let x = effect_xml(&b);
        let it = x.child("p:cTn").unwrap().child("p:iterate").unwrap();
        assert_eq!(
            (it.attr("type"), it.attr("backwards")),
            (Some("lt"), Some("1"))
        );
        assert_eq!(it.child("p:tmAbs").and_then(|t| t.attr("val")), Some("80"));
        b.iterate = None;
        assert!(effect_xml(&b)
            .child("p:cTn")
            .unwrap()
            .child("p:iterate")
            .is_none());
    }

    // source: §19.5.29 cTn@dur — an effect kept as read takes a new duration by scaling the
    // durations and delays of its behaviours (a 400 ms fade starting at 100 ms, now 1000 ms in
    // all: 800 ms from 200 ms).
    #[test]
    fn kept_effects_take_a_new_duration() {
        let xml = r#"<p:par><p:cTn id="3" presetClass="emph" presetID="99" nodeType="clickEffect"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:animEffect transition="in" filter="fade"><p:cBhvr><p:cTn id="4" dur="400"><p:stCondLst><p:cond delay="100"/></p:stCondLst></p:cTn><p:tgtEl><p:spTgt spid="4"/></p:tgtEl></p:cBhvr></p:animEffect></p:childTnLst></p:cTn></p:par>"#;
        let par = bo_drawingml::dom::parse(xml.as_bytes(), "/t.xml").unwrap();
        let mut a = parse_effect(par.child("p:cTn").unwrap()).unwrap();
        assert_eq!(a.dur_ms, 500);
        a.source = Some(par);
        a.dur_ms = 1000;
        let out = effect_xml(&a);
        let mut all = Vec::new();
        descendants(&out, &mut all);
        let inner = all
            .iter()
            .find(|e| e.name == "p:cTn" && e.attr("dur").is_some())
            .unwrap();
        assert_eq!(inner.attr("dur"), Some("800"));
        assert_eq!(delay_of(inner), 200);
        assert_eq!(
            parse_effect(out.child("p:cTn").unwrap()).unwrap().dur_ms,
            1000
        );
    }

    // source: §19.5.4 animMotion@path — a path run backwards visits the same points in the other
    // order, curves with their control points swapped; a closed path stays closed.
    #[test]
    fn motion_paths_reverse_and_lock() {
        assert_eq!(reverse_path("M 0 0 L 0.25 0 E"), "M 0.25 0 L 0 0 E");
        assert_eq!(
            reverse_path("M 0 0 C 0.1 0 0.2 0.1 0.2 0.2 L 0.3 0.2 E"),
            "M 0.3 0.2 L 0.2 0.2 C 0.2 0.1 0.1 0 0 0 E"
        );
        // Relative commands and a closing Z (back to the start as a line).
        assert_eq!(
            reverse_path("m 0 0 l 0.1 0 l 0 0.1 z"),
            "M 0 0 L 0.1 0.1 L 0.1 0 L 0 0 Z"
        );
        // Reversed twice: the same points.
        let p = "M 0 0 L 0.2 0.05 C 0.3 0.1 0.35 0.2 0.4 0.1 L 0.5 0 E";
        assert_eq!(reverse_path(&reverse_path(p)), p);
        let mut par = custom_path_effect(7, 900, p);
        assert_eq!(motion_path(&par).as_deref(), Some(p));
        assert!(!path_locked(&par));
        set_path_locked(&mut par, true);
        assert!(path_locked(&par));
        assert!(set_motion_path(&mut par, "M 0 0 L 1 1 E"));
        assert_eq!(motion_path(&par).as_deref(), Some("M 0 0 L 1 1 E"));
        let a = parse_effect(par.child("p:cTn").unwrap()).unwrap();
        assert_eq!((a.class, a.dur_ms, a.shape_id), (AnimClass::Path, 900, 7));
    }

    fn xml_text(el: &XmlElement) -> String {
        let mut t = String::new();
        bo_drawingml::dom::write_element(el, &mut t);
        t
    }

    fn reparsed(t: &Timing) -> (Timing, String) {
        let w = write_timing(t).unwrap();
        let mut back = parse_timing(&w.xml, w.key);
        for a in &mut back.animations {
            a.preset_id = None;
            a.preset_subtype = None;
        }
        back.source = None;
        (back, xml_text(&w.xml))
    }

    // source: ECMA-376 Part 1, §19.5 spTgt children (bg, txEl/pRg, graphicEl with DrawingML chart /
    // dgm, §20.1.2.2), §19.5.29 cTn@grpId and §19.5 bldLst (bldP, bldGraphic with bldSub /
    // bldAsOne): every option is written where the schema puts it and read back unchanged.
    #[test]
    fn targets_and_builds_round_trip() {
        let with = |trigger, target: Option<AnimTarget>, shape: u32| {
            let mut a = anim(AnimEffect::Fade, None, trigger);
            a.shape_id = shape;
            a.opts.target = target;
            a.opts.group_id = Some(0);
            a
        };
        let anims = vec![
            with(AnimTrigger::OnClick, Some(AnimTarget::Background), 4),
            with(
                AnimTrigger::WithPrevious,
                Some(AnimTarget::Paragraphs { start: 0, end: 0 }),
                4,
            ),
            with(
                AnimTrigger::OnClick,
                Some(AnimTarget::Paragraphs { start: 1, end: 2 }),
                4,
            ),
            with(
                AnimTrigger::OnClick,
                Some(AnimTarget::Chart {
                    series: 1,
                    category: -1,
                    step: "series".into(),
                }),
                5,
            ),
            with(
                AnimTrigger::OnClick,
                Some(AnimTarget::Diagram {
                    id: "{11111111-2222-3333-4444-555555555555}".into(),
                    step: "sp".into(),
                }),
                6,
            ),
            with(AnimTrigger::OnClick, None, 7),
        ];
        let builds = vec![
            Build::Paragraph(ParaBuild {
                shape_id: 4,
                group_id: 0,
                build: "p".into(),
                level: 2,
                reverse: true,
                anim_bg: true,
                attrs: vec![("uiExpand".into(), "1".into())],
            }),
            Build::Graphic(GraphicBuild {
                shape_id: 5,
                group_id: 0,
                sub: Some(GraphicSub::Chart {
                    build: "series".into(),
                    anim_bg: false,
                }),
            }),
            Build::Graphic(GraphicBuild {
                shape_id: 6,
                group_id: 0,
                sub: Some(GraphicSub::Diagram {
                    build: "lvlOne".into(),
                    reverse: true,
                }),
            }),
            Build::Graphic(GraphicBuild {
                shape_id: 7,
                group_id: 0,
                sub: None,
            }),
            // No effect of shape 9: left out.
            Build::Graphic(GraphicBuild {
                shape_id: 9,
                group_id: 0,
                sub: None,
            }),
        ];
        let t = Timing {
            animations: anims.clone(),
            others: vec![],
            builds: builds.clone(),
            source: None,
        };
        let (back, text) = reparsed(&t);
        assert_eq!(back.animations, anims);
        assert_eq!(back.builds, builds[..4].to_vec());
        for frag in [
            r#"<p:spTgt spid="4"><p:bg/></p:spTgt>"#,
            r#"<p:spTgt spid="4"><p:txEl><p:pRg st="1" end="2"/></p:txEl></p:spTgt>"#,
            r#"<p:spTgt spid="5"><p:graphicEl><a:chart seriesIdx="1" categoryIdx="-1" bldStep="series"/></p:graphicEl></p:spTgt>"#,
            r#"<p:spTgt spid="6"><p:graphicEl><a:dgm id="{11111111-2222-3333-4444-555555555555}"/></p:graphicEl></p:spTgt>"#,
            r#"<p:bldP spid="4" grpId="0" uiExpand="1" build="p" bldLvl="2" animBg="1" rev="1"/>"#,
            r#"<p:bldGraphic spid="5" grpId="0"><p:bldSub><a:bldChart bld="series" animBg="0"/></p:bldSub></p:bldGraphic>"#,
            r#"<p:bldGraphic spid="6" grpId="0"><p:bldSub><a:bldDgm bld="lvlOne" rev="1"/></p:bldSub></p:bldGraphic>"#,
            r#"<p:bldGraphic spid="7" grpId="0"><p:bldAsOne/></p:bldGraphic>"#,
            r#"grpId="0" nodeType="clickEffect""#,
        ] {
            assert!(text.contains(frag), "{frag}\n{text}");
        }
        assert!(!text.contains(r#"spid="9""#), "{text}");
        // bldLst follows tnLst (CT_SlideTiming).
        assert!(text.contains("</p:tnLst><p:bldLst>"), "{text}");
        // Every behaviour of a paragraph effect targets the paragraphs.
        assert_eq!(text.matches(r#"<p:pRg st="1" end="2"/>"#).count(), 2);
    }

    // source: a paragraph build as another application writes it (bldP build="p", effects with
    // grpId and txEl targets): read into the model, written back verbatim while unchanged, and
    // its build list survives an edit that regenerates the tree.
    #[test]
    fn a_paragraph_build_from_a_file_survives_edits() {
        let fx = |id: u32, st: u32| {
            format!(
                r#"<p:par><p:cTn id="{id}" fill="hold"><p:stCondLst><p:cond delay="indefinite"/></p:stCondLst><p:childTnLst><p:par><p:cTn id="{}" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:par><p:cTn id="{}" presetID="10" presetClass="entr" presetSubtype="0" grpId="0" nodeType="clickEffect"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:set><p:cBhvr><p:cTn id="{}" dur="1" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst></p:cTn><p:tgtEl><p:spTgt spid="3"><p:txEl><p:pRg st="{st}" end="{st}"/></p:txEl></p:spTgt></p:tgtEl><p:attrNameLst><p:attrName>style.visibility</p:attrName></p:attrNameLst></p:cBhvr><p:to><p:strVal val="visible"/></p:to></p:set><p:animEffect transition="in" filter="fade"><p:cBhvr><p:cTn id="{}" dur="500"/><p:tgtEl><p:spTgt spid="3"><p:txEl><p:pRg st="{st}" end="{st}"/></p:txEl></p:spTgt></p:tgtEl></p:cBhvr></p:animEffect></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par>"#,
                id + 1,
                id + 2,
                id + 3,
                id + 4
            )
        };
        let xml = format!(
            r#"<p:timing><p:tnLst><p:par><p:cTn id="1" dur="indefinite" restart="never" nodeType="tmRoot"><p:childTnLst><p:seq concurrent="1" nextAc="seek"><p:cTn id="2" dur="indefinite" nodeType="mainSeq"><p:childTnLst>{}{}</p:childTnLst></p:cTn><p:prevCondLst><p:cond evt="onPrev" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:prevCondLst><p:nextCondLst><p:cond evt="onNext" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:nextCondLst></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst><p:bldLst><p:bldP spid="3" grpId="0" build="p"/></p:bldLst></p:timing>"#,
            fx(3, 0),
            fx(8, 1)
        );
        let el = parse(xml.as_bytes(), "/t").unwrap();
        let t = parse_timing(&el, KEY_TIMING);
        assert_eq!(t.animations.len(), 2);
        assert_eq!(
            t.animations[1].opts.target,
            Some(AnimTarget::Paragraphs { start: 1, end: 1 })
        );
        assert_eq!(t.animations[0].opts.group_id, Some(0));
        let Build::Paragraph(p) = &t.builds[0] else {
            panic!("{:?}", t.builds)
        };
        assert_eq!((p.shape_id, p.build.as_str(), p.level), (3, "p", 1));
        assert_eq!(write_timing(&t).unwrap().xml, el);
        let mut edited = t.clone();
        edited.animations[1].dur_ms = 900;
        let (back, text) = reparsed(&edited);
        assert_eq!(back.builds, t.builds);
        assert_eq!(back.animations[1].dur_ms, 900);
        assert_eq!(back.animations[1].opts.target, t.animations[1].opts.target);
        assert!(text.contains(r#"<p:bldLst><p:bldP spid="3" grpId="0" build="p"/></p:bldLst>"#));
    }

    // source: §19.5.29 cTn@afterEffect (dim: §19.5.2 animClr to a colour; hide: §19.5.66 set of
    // style.visibility; hide on next click: an after-effect node opening the next step), cTn@fill
    // `remove` (rewind) and the effect's sound (§19.5 subTnLst → audio → cMediaNode → sndTgt).
    #[test]
    fn after_effects_rewind_and_sound_round_trip() {
        let mut dim = anim(AnimEffect::Fade, None, AnimTrigger::OnClick);
        dim.opts.after = Some(AnimAfter::Dim {
            rgb: 0x80_80_80,
            attrs: vec!["style.color".into()],
        });
        dim.opts.sound = Some(AnimSound {
            embed: "rId7".into(),
            name: "chime.wav".into(),
        });
        let mut hide = anim(AnimEffect::Wipe, Some("l"), AnimTrigger::AfterPrevious);
        hide.shape_id = 5;
        hide.opts.after = Some(AnimAfter::Hide);
        let mut rewind = anim(AnimEffect::FlyIn, Some("b"), AnimTrigger::OnClick);
        rewind.shape_id = 6;
        rewind.opts.rewind = true;
        let mut on_click = anim(AnimEffect::Fade, None, AnimTrigger::OnClick);
        on_click.shape_id = 7;
        on_click.opts.after = Some(AnimAfter::HideOnClick);
        on_click.opts.target = Some(AnimTarget::Paragraphs { start: 0, end: 0 });
        // An effect kept as read (an emphasis) takes the options too.
        let mut spin = anim(
            AnimEffect::Named("spin".into()),
            Some("cw"),
            AnimTrigger::OnClick,
        );
        spin.class = AnimClass::Emphasis;
        spin.shape_id = 8;
        spin.source = Some(effect_xml(&spin));
        spin.opts.after = Some(AnimAfter::HideOnClick);
        spin.opts.rewind = true;
        let anims = vec![dim, hide, rewind, on_click, spin];
        let t = Timing {
            animations: anims.clone(),
            ..Timing::default()
        };
        // 4 clicks of effects and one more hiding the last one.
        assert_eq!(t.click_count(), 5);
        let (mut back, text) = reparsed(&t);
        back.animations[4].source = anims[4].source.clone();
        back.animations[4].direction = anims[4].direction.clone();
        back.animations[4].effect = anims[4].effect.clone();
        assert_eq!(back.animations, anims);
        assert_eq!(back.click_count(), 5);
        for frag in [
            r#"afterEffect="1"><p:stCondLst><p:cond delay="500"/></p:stCondLst></p:cTn><p:tgtEl><p:spTgt spid="4"/></p:tgtEl><p:attrNameLst><p:attrName>style.color</p:attrName></p:attrNameLst></p:cBhvr><p:to><a:srgbClr val="808080"/></p:to></p:animClr>"#,
            r#"<p:tgtEl><p:sndTgt r:embed="rId7" name="chime.wav"/></p:tgtEl>"#,
            r#"<p:cond evt="begin" delay="0"><p:tn val="#,
            r#"fill="remove""#,
            r#"<p:strVal val="hidden"/>"#,
        ] {
            assert!(text.contains(frag), "{frag}\n{text}");
        }
        // Step 4 (shape 8) also hides paragraph 0 of shape 7; step 5 only hides shape 8.
        assert_eq!(
            text.matches(r#"nodeType="clickEffect" afterEffect="1""#)
                .count(),
            1
        );
        assert_eq!(
            text.matches(r#"nodeType="withEffect" afterEffect="1""#)
                .count(),
            1
        );
        // The after effects do not count in the effect's duration.
        assert_eq!(back.animations[0].dur_ms, 500);
        // What the effect plays leaves the sound and after effects out.
        let x = effect_xml(&anims[0]);
        let mut d = Vec::new();
        effect_descendants(x.child("p:cTn").unwrap(), &mut d);
        assert!(!d
            .iter()
            .any(|e| e.name == "p:animClr" || e.name == "p:sndTgt"));
        // Options removed: none left in the XML.
        let mut plain = t.clone();
        for a in &mut plain.animations {
            a.opts = AnimOptions::default();
        }
        let (_, text) = reparsed(&plain);
        assert!(
            !text.contains(r#"afterEffect="1""#) && !text.contains("sndTgt"),
            "{text}"
        );
        assert!(!text.contains("remove"), "{text}");
    }
}
