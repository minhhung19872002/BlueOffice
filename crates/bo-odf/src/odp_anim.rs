//! Entrance, exit and emphasis effects and motion paths of a presentation page (ODF 1.3 Part 3, §19 `anim:*` with SMIL 2.0
//! timing): the page's `anim:par` timing root holding the main sequence, one `anim:par` per
//! click, per start time within a click and per effect.

use crate::dom::Element;
use crate::ns::{DRAW, PRESENTATION, SMIL, TEXT};
use std::fmt::Write as _;

/// `anim:` namespace (ODF 1.3 Part 3, §3.5 animation elements).
pub(crate) const ANIM: &str = "urn:oasis:names:tc:opendocument:xmlns:animation:1.0";
/// `xml:` namespace (`xml:id`).
const XML: &str = "http://www.w3.org/XML/1998/namespace";

/// §19.428 presentation:preset-class of an effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OdpAnimClass {
    /// `entrance`.
    #[default]
    Entrance,
    /// `exit`.
    Exit,
    /// `emphasis`.
    Emphasis,
    /// `motion-path`.
    MotionPath,
    /// `media-call`: starts, pauses or stops a clip (effects `mediaStart`,
    /// `mediaTogglePause`, `mediaStop`).
    MediaCall,
}

impl OdpAnimClass {
    fn name(self) -> &'static str {
        match self {
            Self::Entrance => "entrance",
            Self::Exit => "exit",
            Self::Emphasis => "emphasis",
            Self::MotionPath => "motion-path",
            Self::MediaCall => "media-call",
        }
    }
}

/// An effect of the page's main sequence.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OdpAnim {
    /// Indexes of the shapes it plays on (in [`crate::OdpSlide::shapes`]).
    pub shapes: Vec<usize>,
    /// The paragraphs of the (one) shape it plays on, first and last; `None`: the whole shape.
    pub paragraphs: Option<(u32, u32)>,
    /// Entrance, exit, emphasis or motion path.
    pub class: OdpAnimClass,
    /// The effect: `appear`, `fade`, `flyIn`, `wipe`, `blinds`, `box`, `circle`, `diamond`,
    /// `dissolve`, `plus`, `randomBars`, `wedge`, `spin`, `custom` (a motion path) or another
    /// name kept as its preset id.
    pub effect: String,
    /// The preset id and sub type of a file PowerPoint wrote, which numbers them; read only.
    pub preset: Option<(u32, Option<u32>)>,
    /// The motion of a motion path: SVG path data in slide widths and heights from where the
    /// shape is (§19.556 svg:path of anim:animateMotion), without PowerPoint's end mark `E`.
    pub path: Option<String>,
    /// Where it comes from or goes to (`l`, `r`, `t`, `b`, `in`, `out`, `horz`, `vert`, …).
    pub direction: Option<String>,
    /// §19.427 presentation:node-type: `on-click`, `with-previous` or `after-previous`.
    pub trigger: String,
    /// Delay before it starts, ms.
    pub delay_ms: u32,
    /// Duration, ms.
    pub dur_ms: u32,
}

/// The `xml:id` / `draw:id` that animations of slide `slide` use to name shape `z`.
pub(crate) fn shape_id(slide: usize, z: usize) -> String {
    format!("bo{slide}s{z}")
}

/// The `xml:id` / `text:id` that animations use to name paragraph `n` of shape `z`.
pub(crate) fn paragraph_id(slide: usize, z: usize, n: usize) -> String {
    format!("bo{slide}s{z}p{n}")
}

/// What an element id of a page names: shapes, or a paragraph of one.
pub(crate) struct Target {
    pub id: String,
    pub shapes: Vec<usize>,
    pub paragraph: Option<u32>,
}

/// The ids of the `count` paragraphs of shape `z`, read from element `e`.
pub(crate) fn paragraph_ids(e: &Element, z: usize, count: usize, out: &mut Vec<Target>) {
    let mut all = Vec::new();
    descendants(e, 0, &mut all);
    let paras: Vec<_> = all
        .iter()
        .filter(|p| p.is(TEXT, "p") || p.is(TEXT, "h"))
        .collect();
    // Another count: paragraphs of something else inside the shape.
    if paras.len() != count {
        return;
    }
    for (n, p) in paras.iter().enumerate() {
        if let Some(id) = p.attr(XML, "id").or_else(|| p.attr(TEXT, "id")) {
            out.push(Target {
                id: id.to_owned(),
                shapes: vec![z],
                paragraph: u32::try_from(n).ok(),
            });
        }
    }
}

/// `ooo-media-start` … of a media call (the ids LibreOffice's list of presets has).
fn media_preset(effect: &str) -> &'static str {
    match effect {
        "mediaTogglePause" => "ooo-media-toggle-pause",
        "mediaStop" => "ooo-media-stop",
        _ => "ooo-media-start",
    }
}

/// A SMIL clock value in seconds (SMIL 2.0 §10.3.1 Clock-value, timecount form).
fn secs(ms: u32) -> String {
    format!("{}s", f64::from(ms) / 1000.0)
}

/// Milliseconds of a SMIL clock value (`0.5s`, `500ms`, `2`, `0:00:01.5`); `None` for
/// `indefinite` and event values.
fn clock_ms(v: &str) -> Option<u32> {
    let v = v.trim();
    let (num, scale) = if let Some(n) = v.strip_suffix("ms") {
        (n, 1.0)
    } else if let Some(n) = v.strip_suffix('s') {
        (n, 1000.0)
    } else if let Some(n) = v.strip_suffix("min") {
        (n, 60_000.0)
    } else if let Some(n) = v.strip_suffix('h') {
        (n, 3_600_000.0)
    } else if v.contains(':') {
        let mut total = 0.0;
        for part in v.split(':') {
            total = total * 60.0 + part.parse::<f64>().ok()?;
        }
        return to_ms(total * 1000.0);
    } else {
        (v, 1000.0)
    };
    to_ms(num.trim().parse::<f64>().ok()? * scale)
}

fn to_ms(ms: f64) -> Option<u32> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    (ms.is_finite() && ms >= 0.0).then(|| ms.round().min(f64::from(u32::MAX)) as u32)
}

/// SMIL 2.0 transition filter (`smil:type`, `smil:subtype`, reversed) playing an effect. Only the
/// types PowerPoint plays from an `.odp` file: it leaves out an effect with any other filter
/// (`barWipe`, `blindsWipe`, `dissolve`, `randomBarWipe`, …), so those play as a fade; the preset
/// id keeps their name.
fn filter(effect: &str, dir: Option<&str>) -> Option<(&'static str, &'static str, bool)> {
    let inward = dir == Some("in");
    Some(match effect {
        "wipe" | "peek" => match dir {
            Some("l") => ("slideWipe", "fromLeft", false),
            Some("r") => ("slideWipe", "fromRight", false),
            Some("t") => ("slideWipe", "fromTop", false),
            _ => ("slideWipe", "fromBottom", false),
        },
        "split" => match dir {
            Some("vertIn") => ("barnDoorWipe", "vertical", true),
            Some("vertOut") => ("barnDoorWipe", "vertical", false),
            Some("horzOut") => ("barnDoorWipe", "horizontal", false),
            _ => ("barnDoorWipe", "horizontal", true),
        },
        "wheel" if dir == Some("4") => ("pinWheelWipe", "fourBlade", false),
        "wheel" if dir != Some("1") => ("pinWheelWipe", "twoBladeVertical", false),
        "box" => ("irisWipe", "rectangle", inward),
        "circle" => ("ellipseWipe", "circle", inward),
        "diamond" => ("irisWipe", "diamond", inward),
        "plus" => ("fourBoxWipe", "cornersIn", inward),
        "wedge" => ("fanWipe", "centerTop", false),
        "appear" | "flyIn" | "crawl" => return None,
        // `fade`, and effects without a SMIL filter, which play as a fade (the preset id
        // keeps their name).
        _ => ("fade", "crossfade", false),
    })
}

/// The effect a filter plays: [`filter`]'s and those of other applications.
fn effect_of_filter(ty: &str, sub: &str, reverse: bool) -> (&'static str, Option<&'static str>) {
    let inward = reverse.then_some("in");
    match (ty, sub) {
        ("barWipe", "leftToRight") => ("wipe", Some(if reverse { "r" } else { "l" })),
        ("barWipe", _) => ("wipe", Some(if reverse { "b" } else { "t" })),
        ("slideWipe", "fromLeft") => ("wipe", Some("l")),
        ("slideWipe", "fromRight") => ("wipe", Some("r")),
        ("slideWipe", "fromTop") => ("wipe", Some("t")),
        ("slideWipe", _) => ("wipe", Some("b")),
        ("barnDoorWipe", "vertical") => ("split", Some(if reverse { "vertIn" } else { "vertOut" })),
        ("barnDoorWipe", _) => ("split", Some(if reverse { "horzIn" } else { "horzOut" })),
        ("pinWheelWipe", "fourBlade") => ("wheel", Some("4")),
        ("pinWheelWipe", _) => ("wheel", Some("2")),
        ("blindsWipe", "vertical") => ("blinds", Some("vert")),
        ("blindsWipe", _) => ("blinds", Some("horz")),
        ("randomBarWipe", "vertical") => ("randomBars", Some("vert")),
        ("randomBarWipe", _) => ("randomBars", Some("horz")),
        ("irisWipe", "diamond") => ("diamond", inward),
        ("irisWipe", _) => ("box", inward),
        ("ellipseWipe", _) => ("circle", inward),
        ("fourBoxWipe", _) => ("plus", inward),
        ("dissolve", _) => ("dissolve", None),
        ("fanWipe", _) => ("wedge", None),
        _ => ("fade", None),
    }
}

/// `flyIn`: the animated coordinate and where the shape starts off the page (§19.415
/// smil:values with the shape's `x`, `y`, `width` and `height`).
fn fly(dir: Option<&str>) -> (&'static str, &'static str) {
    match dir {
        Some("t") => ("y", "0-height/2"),
        Some("l") => ("x", "0-width/2"),
        Some("r") => ("x", "1+width/2"),
        _ => ("y", "1+height/2"),
    }
}

/// `fadeIn` ↔ `fade-in`.
fn kebab(id: &str) -> String {
    let mut out = String::new();
    for c in id.chars() {
        if c.is_ascii_uppercase() {
            out.push('-');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn camel(id: &str) -> String {
    let mut out = String::new();
    let mut up = false;
    for c in id.chars() {
        if c == '-' {
            up = true;
        } else if up {
            out.push(c.to_ascii_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// §19.429 presentation:preset-sub-type of a direction.
fn sub_type(dir: &str) -> String {
    match dir {
        "l" => "from-left".into(),
        "r" => "from-right".into(),
        "t" => "from-top".into(),
        "b" => "from-bottom".into(),
        "horz" => "horizontal".into(),
        "vert" => "vertical".into(),
        other => other.to_owned(),
    }
}

fn direction_of(sub: &str) -> String {
    match sub {
        "from-left" => "l".into(),
        "from-right" => "r".into(),
        "from-top" => "t".into(),
        "from-bottom" => "b".into(),
        "horizontal" => "horz".into(),
        "vertical" => "vert".into(),
        other => other.to_owned(),
    }
}

/// One effect's `anim:par` (§19.4 anim:par with §19.428 presentation:preset-class and
/// §19.427 presentation:node-type) setting visibility (§19.2 anim:set) and playing the
/// filter (§19.10 anim:transitionFilter) or the motion (§19.1 anim:animate).
fn write_effect(out: &mut String, slide: usize, a: &OdpAnim) {
    let class = a.class.name();
    let exit = a.class == OdpAnimClass::Exit;
    // Emphasis effects and motion paths act on a visible shape: no visibility sets.
    let shows = matches!(a.class, OdpAnimClass::Entrance | OdpAnimClass::Exit);
    let dir = a.direction.as_deref();
    let dur = secs(a.dur_ms.max(1));
    let _ = write!(
        out,
        r#"<anim:par smil:begin="{}" smil:fill="hold" presentation:node-type="{}" presentation:preset-class="{class}" presentation:preset-id="{}""#,
        secs(a.delay_ms),
        crate::dom::escape(&a.trigger),
        if a.class == OdpAnimClass::MediaCall {
            media_preset(&a.effect).to_owned()
        } else {
            crate::dom::escape(&format!("ooo-{class}-{}", kebab(&a.effect)))
        }
    );
    if let Some(d) = dir {
        let _ = write!(
            out,
            r#" presentation:preset-sub-type="{}""#,
            crate::dom::escape(&sub_type(d))
        );
    }
    out.push('>');
    let ids: Vec<String> = match (a.paragraphs, a.shapes.first()) {
        (Some((first, last)), Some(&z)) => (first..=last.min(first.saturating_add(9999)))
            .map(|n| paragraph_id(slide, z, n as usize))
            .collect(),
        _ => a.shapes.iter().map(|&z| shape_id(slide, z)).collect(),
    };
    for id in ids {
        if a.class == OdpAnimClass::MediaCall {
            // §15.6.1 anim:command with §19.5 anim:command: `play` from the start of the clip
            // (§15.6.2 anim:param `media-time`), `toggle-pause`, `stop`.
            let (command, param) = match a.effect.as_str() {
                "mediaTogglePause" => ("toggle-pause", ""),
                "mediaStop" => ("stop", ""),
                _ => (
                    "play",
                    r#"<anim:param anim:name="media-time" anim:value="0"/>"#,
                ),
            };
            let _ = write!(
                out,
                r#"<anim:command smil:begin="0s" smil:targetElement="{id}" anim:command="{command}">{param}</anim:command>"#
            );
            continue;
        }
        // `appear` is only the set: it lasts the effect's duration.
        let set_dur = if a.effect == "appear" {
            dur.as_str()
        } else {
            "0.001s"
        };
        let set = |out: &mut String, begin: &str, to: &str| {
            let _ = write!(
                out,
                r#"<anim:set smil:begin="{begin}" smil:dur="{set_dur}" smil:fill="hold" smil:targetElement="{id}" smil:attributeName="visibility" smil:to="{to}"/>"#
            );
        };
        if shows && !exit {
            set(out, "0s", "visible");
        }
        if a.class == OdpAnimClass::MotionPath {
            // §19.5 anim:animateMotion along the path, from where the shape is. Without the
            // smil:attributeName the schema asks for: SMIL leaves it undefined for motion, no
            // application writes it and PowerPoint drops the effect that has one.
            let path = a.path.as_deref().unwrap_or("M 0 0");
            let _ = write!(
                out,
                r#"<anim:animateMotion smil:dur="{dur}" smil:fill="hold" smil:targetElement="{id}" svg:path="{}"/>"#,
                crate::dom::escape(path)
            );
        } else if a.class == OdpAnimClass::Emphasis {
            if a.effect == "spin" {
                // §19.1 anim:animate of the angle by a full turn (PowerPoint leaves out an
                // effect with §19.8 anim:animateTransform).
                let _ = write!(
                    out,
                    r#"<anim:animate smil:dur="{dur}" smil:fill="hold" smil:targetElement="{id}" smil:attributeName="rotate" smil:by="{}360"/>"#,
                    if dir == Some("ccw") { "-" } else { "" }
                );
            } else {
                // Other emphasis effects keep their name as the preset id only: the shape stays
                // shown for the effect's time.
                let _ = write!(
                    out,
                    r#"<anim:set smil:begin="0s" smil:dur="{dur}" smil:fill="hold" smil:targetElement="{id}" smil:attributeName="visibility" smil:to="visible"/>"#
                );
            }
        } else if matches!(a.effect.as_str(), "flyIn" | "crawl") {
            let (attr, off) = fly(dir);
            let values = if exit {
                format!("{attr};{off}")
            } else {
                format!("{off};{attr}")
            };
            let _ = write!(
                out,
                r#"<anim:animate smil:dur="{dur}" smil:fill="hold" smil:targetElement="{id}" smil:attributeName="{attr}" smil:values="{values}" smil:keyTimes="0;1"/>"#
            );
        } else if let Some((ty, sub, reverse)) = filter(&a.effect, dir) {
            let _ = write!(
                out,
                r#"<anim:transitionFilter smil:dur="{dur}" smil:targetElement="{id}" smil:type="{ty}" smil:subtype="{sub}"{}{}/>"#,
                if reverse {
                    r#" smil:direction="reverse""#
                } else {
                    ""
                },
                if exit { r#" smil:mode="out""# } else { "" }
            );
        }
        if exit {
            // It is gone when the effect ends, not later.
            set(out, &secs(a.dur_ms.saturating_sub(1)), "hidden");
        }
    }
    out.push_str("</anim:par>");
}

/// The page's timing root (§19.4 anim:par, node-type `timing-root`) with the main sequence
/// (§19.9 anim:seq, `main-sequence`): a child per click (begin `indefinite`, or `0s` for
/// effects before the first click), inside it a child per start time (effects after the
/// previous one start when it ends).
pub(crate) fn write_animations(out: &mut String, slide: usize, anims: &[OdpAnim]) {
    let anims: Vec<&OdpAnim> = anims.iter().filter(|a| !a.shapes.is_empty()).collect();
    if anims.is_empty() {
        return;
    }
    // (starts on a click, start groups).
    let mut clicks: Vec<(bool, Vec<Vec<&OdpAnim>>)> = Vec::new();
    for a in anims {
        match clicks.last_mut() {
            Some((_, groups)) if a.trigger != "on-click" => {
                if a.trigger == "after-previous" || groups.is_empty() {
                    groups.push(vec![a]);
                } else if let Some(g) = groups.last_mut() {
                    g.push(a);
                }
            }
            _ => clicks.push((a.trigger == "on-click", vec![vec![a]])),
        }
    }
    out.push_str(r#"<anim:par presentation:node-type="timing-root"><anim:seq presentation:node-type="main-sequence">"#);
    for (click, groups) in clicks {
        let _ = write!(
            out,
            r#"<anim:par smil:begin="{}">"#,
            if click { "indefinite" } else { "0s" }
        );
        let mut t = 0u32;
        for g in groups {
            let _ = write!(out, r#"<anim:par smil:begin="{}">"#, secs(t));
            for a in &g {
                write_effect(out, slide, a);
            }
            out.push_str("</anim:par>");
            let end = g
                .iter()
                .map(|a| a.delay_ms.saturating_add(a.dur_ms))
                .max()
                .unwrap_or(0);
            t = t.saturating_add(end);
        }
        out.push_str("</anim:par>");
    }
    out.push_str("</anim:seq></anim:par>");
}

/// The id naming a shape element (`xml:id`, else the older `draw:id`).
pub(crate) fn element_id(e: &Element) -> Option<&str> {
    e.attr(XML, "id").or_else(|| e.attr(DRAW, "id"))
}

fn descendants<'a>(e: &'a Element, depth: usize, out: &mut Vec<&'a Element>) {
    if depth > crate::dom::MAX_DEPTH {
        return;
    }
    for c in e.elements() {
        out.push(c);
        descendants(c, depth + 1, out);
    }
}

/// The effects of an effect node: its preset class and id name it; the filter or motion it
/// plays names effects without a known preset id.
fn read_effect(par: &Element, ids: &[Target]) -> Option<OdpAnim> {
    let class = match par.attr(PRESENTATION, "preset-class")? {
        "entrance" => OdpAnimClass::Entrance,
        "exit" => OdpAnimClass::Exit,
        "emphasis" => OdpAnimClass::Emphasis,
        "motion-path" => OdpAnimClass::MotionPath,
        "media-call" => OdpAnimClass::MediaCall,
        _ => return None,
    };
    let exit = class == OdpAnimClass::Exit;
    let mut all = Vec::new();
    descendants(par, 0, &mut all);
    let mut shapes = Vec::new();
    let mut paragraphs: Option<(u32, u32)> = None;
    let mut whole = false;
    for e in &all {
        if let Some(t) = e.attr(SMIL, "targetElement") {
            for target in ids.iter().filter(|x| x.id == t) {
                for z in &target.shapes {
                    if !shapes.contains(z) {
                        shapes.push(*z);
                    }
                }
                match target.paragraph {
                    Some(n) => {
                        let (a, b) = paragraphs.unwrap_or((n, n));
                        paragraphs = Some((a.min(n), b.max(n)));
                    }
                    None => whole = true,
                }
            }
        }
    }
    // Paragraphs of one shape only: together with a shape, or in several, they all play.
    let paragraphs = paragraphs.filter(|_| !whole && shapes.len() == 1);
    if shapes.is_empty() {
        return None;
    }
    let played = all.iter().find(|e| {
        e.ns == ANIM
            && matches!(
                e.name.as_str(),
                "transitionFilter" | "animate" | "animateMotion" | "animateTransform"
            )
    });
    let dur_ms = played
        .or_else(|| all.iter().find(|e| e.is(ANIM, "set")))
        .and_then(|e| e.attr(SMIL, "dur"))
        .and_then(clock_ms)
        .unwrap_or(1);
    let path = played
        .filter(|e| e.name == "animateMotion")
        .and_then(|e| e.attr(crate::ns::SVG, "path"))
        .map(str::to_owned);
    let (mut effect, mut direction) = match played {
        Some(e) if e.name == "animateMotion" => ("custom".to_owned(), None),
        Some(e)
            if e.name == "animateTransform"
                || (class == OdpAnimClass::Emphasis && e.attr(SMIL, "by").is_some()) =>
        {
            let back = e.attr(SMIL, "by").is_some_and(|b| b.starts_with('-'));
            (
                "spin".to_owned(),
                Some(if back { "ccw" } else { "cw" }.to_owned()),
            )
        }
        _ if class == OdpAnimClass::Emphasis => ("emphasis".to_owned(), None),
        _ if class == OdpAnimClass::MediaCall => {
            let command = all
                .iter()
                .find(|e| e.is(ANIM, "command"))
                .and_then(|e| e.attr(ANIM, "command"));
            let effect = match command {
                Some("play") => "mediaStart",
                Some("toggle-pause") => "mediaTogglePause",
                Some("stop") => "mediaStop",
                _ => return None,
            };
            (effect.to_owned(), None)
        }
        Some(e) if e.name == "transitionFilter" => {
            let (f, d) = effect_of_filter(
                e.attr(SMIL, "type").unwrap_or_default(),
                e.attr(SMIL, "subtype").unwrap_or_default(),
                e.attr(SMIL, "direction") == Some("reverse"),
            );
            (f.to_owned(), d.map(str::to_owned))
        }
        Some(e) => {
            let attr = e.attr(SMIL, "attributeName").unwrap_or_default();
            let values = e.attr(SMIL, "values").unwrap_or_default();
            let off = if exit {
                values.rsplit(';').next()
            } else {
                values.split(';').next()
            }
            .unwrap_or_default();
            let d = match (attr, off.starts_with('0')) {
                ("x", true) => "l",
                ("x", false) => "r",
                (_, true) => "t",
                _ => "b",
            };
            ("flyIn".to_owned(), Some(d.to_owned()))
        }
        None => ("appear".to_owned(), None),
    };
    if class == OdpAnimClass::MotionPath && path.is_none() {
        return None;
    }
    let preset = par.attr(PRESENTATION, "preset-id").and_then(|p| {
        [
            "ooo-entrance-",
            "ooo-exit-",
            "ooo-emphasis-",
            "ooo-motion-path-",
        ]
        .iter()
        .find_map(|pre| p.strip_prefix(pre))
    });
    if let Some(p) = preset {
        let named = match p {
            "fade-in" | "fade-out" | "fade-in-and-out" => "fade".to_owned(),
            "fly-in" | "fly-out" => "flyIn".to_owned(),
            "disappear" => "appear".to_owned(),
            "venetian-blinds" => "blinds".to_owned(),
            "dissolve-in" | "dissolve-out" => "dissolve".to_owned(),
            other => camel(other),
        };
        effect = named;
    }
    // PowerPoint numbers its presets (`2`, sub type `8`) as in its own files.
    let number = |name: &str| {
        par.attr(PRESENTATION, name)
            .and_then(|p| p.parse::<u32>().ok())
    };
    let preset = number("preset-id").map(|id| (id, number("preset-sub-type")));
    if let (None, Some(s)) = (preset, par.attr(PRESENTATION, "preset-sub-type")) {
        direction = Some(direction_of(s));
    }
    Some(OdpAnim {
        shapes,
        paragraphs,
        class,
        preset,
        effect,
        path,
        direction,
        trigger: par
            .attr(PRESENTATION, "node-type")
            .filter(|t| matches!(*t, "on-click" | "with-previous" | "after-previous"))
            .unwrap_or("with-previous")
            .to_owned(),
        delay_ms: par.attr(SMIL, "begin").and_then(clock_ms).unwrap_or(0),
        dur_ms,
    })
}

fn collect(e: &Element, ids: &[Target], depth: usize, out: &mut Vec<OdpAnim>) {
    if depth > crate::dom::MAX_DEPTH || out.len() >= 4096 {
        return;
    }
    for c in e.elements() {
        if c.ns != ANIM {
            continue;
        }
        if c.attr(PRESENTATION, "preset-class").is_some() {
            out.extend(read_effect(c, ids));
        } else if c
            .attr(PRESENTATION, "node-type")
            .is_none_or(|t| !matches!(t, "interactive-sequence"))
        {
            collect(c, ids, depth + 1, out);
        }
    }
}

/// The main-sequence effects of a page; `ids` maps element ids to the shapes and paragraphs
/// they produced.
pub(crate) fn read_animations(page: &Element, ids: &[Target]) -> Vec<OdpAnim> {
    let mut out = Vec::new();
    for root in page.elements().filter(|e| e.ns == ANIM) {
        collect(root, ids, 0, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_values() {
        assert_eq!(clock_ms("0.5s"), Some(500));
        assert_eq!(clock_ms("250ms"), Some(250));
        assert_eq!(clock_ms("2"), Some(2000));
        assert_eq!(clock_ms("0:00:01.5"), Some(1500));
        assert_eq!(clock_ms("indefinite"), None);
        assert_eq!(secs(1500), "1.5s");
    }

    #[test]
    fn effect_names_round_trip_through_preset_ids() {
        for id in ["randomBars", "flyIn", "zoom", "growTurn"] {
            assert_eq!(camel(&kebab(id)), id);
        }
        for (e, d) in [
            ("wipe", Some("l")),
            ("wipe", Some("b")),
            ("split", Some("vertIn")),
            ("split", Some("horzOut")),
            ("wheel", Some("4")),
            ("box", Some("in")),
            ("circle", None),
            ("plus", Some("in")),
        ] {
            let (ty, sub, rev) = filter(e, d).unwrap();
            let (back, dir) = effect_of_filter(ty, sub, rev);
            assert_eq!((back, dir), (e, d));
        }
        // Filters of other applications.
        assert_eq!(
            effect_of_filter("blindsWipe", "vertical", false),
            ("blinds", Some("vert"))
        );
        assert_eq!(
            effect_of_filter("barWipe", "leftToRight", true),
            ("wipe", Some("r"))
        );
    }
}
