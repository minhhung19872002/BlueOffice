//! The animations of a `.ppt` slide ([MS-PPT] §2.8): a tree of time nodes with the same nodes and
//! values as the one of ECMA-376 Part 1, §19.5, so it is read into elements of those names.

use crate::bytes::{i32_at, u32_at, utf16};
use crate::ppt::{children, Hdr};
use bo_opc::{Limits, Package};

const RT_ROUND_TRIP_ANIMATION: u16 = 0x2B0B;

const RT_PROG_TAGS: u16 = 0x1388;
const RT_PROG_BINARY_TAG: u16 = 0x138A;
const RT_BINARY_TAG_DATA: u16 = 0x138B;
const RT_BUILD_LIST: u16 = 0x2B02;
const RT_BUILD_ATOM: u16 = 0x2B03;
const RT_PARA_BUILD: u16 = 0x2B08;
const RT_PARA_BUILD_ATOM: u16 = 0x2B09;
const RT_VISUAL_SHAPE_ATOM: u16 = 0x2AFB;
const RT_VISUAL_PAGE_ATOM: u16 = 0x2B01;
const RT_CONDITION: u16 = 0xF125;
const RT_TIME_NODE: u16 = 0xF127;
const RT_CONDITION_ATOM: u16 = 0xF128;
const RT_MODIFIER: u16 = 0xF129;
const RT_BEHAVIOR: u16 = 0xF12A;
const RT_ANIMATE: u16 = 0xF12B;
const RT_COLOR: u16 = 0xF12C;
const RT_EFFECT: u16 = 0xF12D;
const RT_MOTION: u16 = 0xF12E;
const RT_ROTATION: u16 = 0xF12F;
const RT_SCALE: u16 = 0xF130;
const RT_SET: u16 = 0xF131;
const RT_COMMAND: u16 = 0xF132;
const RT_BEHAVIOR_ATOM: u16 = 0xF133;
const RT_VISUAL_ELEMENT: u16 = 0xF13C;
const RT_PROPERTY_LIST: u16 = 0xF13D;
const RT_NAME_LIST: u16 = 0xF13E;
const RT_VALUE_LIST: u16 = 0xF13F;
const RT_ITERATE: u16 = 0xF140;
const RT_SEQUENCE: u16 = 0xF141;
const RT_VARIANT: u16 = 0xF142;
const RT_VALUE_ATOM: u16 = 0xF143;
const RT_EXT_TIME_NODE: u16 = 0xF144;
const RT_SUB_EFFECT: u16 = 0xF145;

const MAX_DEPTH: usize = 32;
const MAX_NODES: usize = 20_000;

/// An element of the timing, named and with the values of ECMA-376 Part 1, §19.5. A `spid` is
/// the number the shape has in the file ([`crate::PptShape::id`], or a group of its `group`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PptTimeElement {
    /// Local name.
    pub name: &'static str,
    /// Attributes in the order they are written; one without a name is the text of the element.
    pub attrs: Vec<(&'static str, String)>,
    /// Children.
    pub children: Vec<PptTimeElement>,
}

impl PptTimeElement {
    fn new(name: &'static str) -> Self {
        PptTimeElement {
            name,
            ..Self::default()
        }
    }

    fn with(name: &'static str, children: Vec<PptTimeElement>) -> Self {
        PptTimeElement {
            children,
            ..Self::new(name)
        }
    }

    // Numbers and texts as they come.
    #[allow(clippy::needless_pass_by_value)]
    fn attr(mut self, name: &'static str, value: impl ToString) -> Self {
        self.attrs.push((name, value.to_string()));
        self
    }

    #[allow(clippy::needless_pass_by_value)]
    fn put(&mut self, name: &'static str, value: impl ToString) {
        self.attrs.push((name, value.to_string()));
    }

    /// The value of an attribute.
    pub fn get(&self, name: &str) -> Option<&str> {
        let (_, v) = self.attrs.iter().find(|(k, _)| *k == name)?;
        Some(v)
    }
}

type El = PptTimeElement;

/// The animations of a slide.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PptTiming {
    /// The root time node (`par`).
    pub root: PptTimeElement,
    /// How texts are built (`bldP`).
    pub builds: Vec<PptTimeElement>,
}

/// The animations as the `timing` of ECMA-376 Part 1, §19.3.1.48, which newer versions write beside
/// or instead of the records (RT_RoundTripAnimationAtom12Atom, [MS-PPT] §2.13.24): the only place
/// of effects on the parts of a chart or a diagram.
pub(crate) fn newer(slide: &[u8]) -> Option<String> {
    let list = children(slide);
    let (_, blob) = list
        .iter()
        .find(|(h, _)| h.typ == RT_ROUND_TRIP_ANIMATION)?;
    let limits = Limits {
        max_total_size: 16 << 20,
        ..Limits::default()
    };
    let pkg = Package::read(blob, &limits).ok()?;
    let rels = pkg.relationships("/").ok()?;
    let rel = rels
        .iter()
        .find(|r| r.rel_type.rsplit('/').next() == Some("timingInfo"))?;
    let part = pkg.part(&bo_opc::resolve_target("/", &rel.target))?;
    String::from_utf8(part.data.clone()).ok()
}

/// The animations of a slide: PP10SlideBinaryTagExtension (§2.5.24) among its programmable tags.
pub(crate) fn timing(slide: &[u8]) -> Option<PptTiming> {
    let tags = children(slide)
        .into_iter()
        .filter(|(h, _)| h.typ == RT_PROG_TAGS)
        .flat_map(|(_, d)| children(d))
        .filter(|(h, _)| h.typ == RT_PROG_BINARY_TAG)
        .flat_map(|(_, d)| children(d))
        .filter(|(h, _)| h.typ == RT_BINARY_TAG_DATA);
    for (_, data) in tags {
        let records = children(data);
        let Some((_, root)) = records.iter().find(|(h, _)| h.typ == RT_EXT_TIME_NODE) else {
            continue;
        };
        let mut ids = 0;
        let Some(root) = node(root, false, 0, &mut ids) else {
            continue;
        };
        let builds = records
            .iter()
            .filter(|(h, _)| h.typ == RT_BUILD_LIST)
            .flat_map(|(_, d)| children(d))
            .filter(|(h, _)| h.typ == RT_PARA_BUILD)
            .filter_map(|(_, d)| build(d))
            .collect();
        // Without a node below the root nothing plays.
        let plays =
            (root.children.iter().flat_map(|ctn| &ctn.children)).any(|c| c.name == "childTnLst");
        return plays.then_some(PptTiming { root, builds });
    }
    None
}

/// A value of a list (§2.8.78 TimeVariant).
#[derive(Debug, Clone, PartialEq)]
enum Value {
    Bool(bool),
    Int(i32),
    Float(f32),
    Text(String),
}

fn value(d: &[u8]) -> Option<Value> {
    Some(match d.first()? {
        0 => Value::Bool(*d.get(1)? != 0),
        1 => Value::Int(i32_at(d, 1).ok()?),
        2 => Value::Float(f32_at(d, 1)?),
        3 => Value::Text(text(d.get(1..)?)),
        _ => return None,
    })
}

fn f32_at(d: &[u8], at: usize) -> Option<f32> {
    let v = f32::from_bits(u32_at(d, at).ok()?);
    v.is_finite().then_some(v)
}

fn text(d: &[u8]) -> String {
    let s = utf16(d);
    s.trim_end_matches('\0').to_owned()
}

/// The properties of a list by their number.
fn properties(records: &[(Hdr, &[u8])]) -> Vec<(u16, Value)> {
    records
        .iter()
        .filter(|(h, _)| h.typ == RT_PROPERTY_LIST)
        .flat_map(|(_, d)| children(d))
        .filter(|(h, _)| h.typ == RT_VARIANT)
        .filter_map(|(h, d)| Some((h.instance, value(d)?)))
        .collect()
}

/// The string of instance 1 beside a behaviour: its effect, path, value or command.
fn string(records: &[(Hdr, &[u8])], instance: u16) -> Option<String> {
    let (_, d) = records
        .iter()
        .find(|(h, _)| h.typ == RT_VARIANT && h.instance == instance)?;
    match value(d)? {
        Value::Text(s) => Some(s),
        _ => None,
    }
}

/// 1/1000 % (ECMA-376 Part 1, §22.9.2.9).
fn share(v: f32) -> i64 {
    (f64::from(v) * 100_000.0).round() as i64
}

const CLASSES: [&str; 6] = ["entr", "exit", "emph", "path", "verb", "mediacall"];
const ROLES: [&str; 9] = [
    "clickEffect",
    "withEffect",
    "afterEffect",
    "mainSeq",
    "interactiveSeq",
    "clickPar",
    "withGroup",
    "afterGroup",
    "tmRoot",
];

/// A time node (§2.8.15 ExtTimeNodeContainer, §2.8.16 SubEffectContainer `sub`).
fn node(d: &[u8], sub: bool, depth: usize, ids: &mut usize) -> Option<El> {
    *ids += 1;
    if depth > MAX_DEPTH || *ids > MAX_NODES {
        return None;
    }
    let records = children(d);
    let atom = records.iter().find(|(h, _)| h.typ == RT_TIME_NODE)?.1;
    let at = |i: usize| u32_at(atom, i).unwrap_or(0);
    let used = at(28);
    let kind = if used & 8 != 0 { at(8) } else { 0 };
    let props = properties(&records);
    let int = |id: u16| {
        props.iter().find_map(|(k, v)| match v {
            Value::Int(n) if *k == id => Some(*n),
            _ => None,
        })
    };
    let flag = |id: u16| {
        props.iter().find_map(|(k, v)| match v {
            Value::Bool(b) if *k == id => Some(*b),
            _ => None,
        })
    };
    let words = |id: u16| {
        props.iter().find_map(|(k, v)| match v {
            Value::Text(s) if *k == id => Some(s.clone()),
            _ => None,
        })
    };
    let mut ctn = El::new("cTn").attr("id", *ids);
    if let Some(id) = int(9) {
        ctn.put("presetID", id);
    }
    // §2.8.24 TimeEffectType → ECMA-376 Part 1, §19.7.25 ST_TLTimeNodePresetClassType.
    if let Some(c) = int(0xB).and_then(|v| nth(&CLASSES, v, 1)) {
        ctn.put("presetClass", c);
    }
    if let Some(v) = int(0xA) {
        ctn.put("presetSubtype", v);
    }
    if used & 0x10 != 0 {
        let v = at(24).cast_signed();
        ctn.put("dur", time(v));
    }
    let modifiers: Vec<(u32, f32)> = records
        .iter()
        .filter(|(h, _)| h.typ == RT_MODIFIER)
        .filter_map(|(_, d)| Some((u32_at(d, 0).ok()?, f32_at(d, 4)?)))
        .collect();
    // §2.8.77 TimeModifierAtom.
    for (id, name) in (0..).zip([
        "repeatCount",
        "repeatDur",
        "spd",
        "accel",
        "decel",
        "autoRev",
    ]) {
        let Some((_, v)) = modifiers.iter().find(|(k, _)| *k == id) else {
            continue;
        };
        match id {
            _ if id < 2 && *v > 1e9 => ctn.put(name, "indefinite"),
            0 => ctn.put(name, (f64::from(*v) * 1000.0).round() as i64),
            1 => ctn.put(name, v.round() as i64),
            5 if *v != 0.0 => ctn.put(name, 1),
            5 => {}
            _ => ctn.put(name, share(*v)),
        }
    }
    if used & 2 != 0 {
        ctn.put(
            "restart",
            match at(4) {
                1 => "always",
                2 => "whenNotActive",
                _ => "never",
            },
        );
    }
    if used & 1 != 0 {
        ctn.put(
            "fill",
            match at(12) {
                1 | 4 => "remove",
                2 => "transition",
                _ => "hold",
            },
        );
    }
    if let Some(v) = words(0x10) {
        ctn.put("tmFilter", v);
    }
    if let Some(v) = words(0x11) {
        ctn.put("evtFilter", v);
    }
    if int(2) == Some(1) {
        ctn.put("display", 0);
    }
    if let Some(v) = int(5) {
        ctn.put("masterRel", if v == 2 { "nextClick" } else { "sameClick" });
    }
    if let Some(v) = int(0x13) {
        ctn.put("grpId", v.max(0));
    }
    if flag(0xD) == Some(true) {
        ctn.put("afterEffect", 1);
    }
    // §2.8.28 TimeEffectNodeType → §19.7.24 ST_TLTimeNodeType.
    if let Some(r) = int(0x14).and_then(|v| nth(&ROLES, v, 1)) {
        ctn.put("nodeType", r);
    }
    if flag(0x15) == Some(true) {
        ctn.put("nodePh", 1);
    }
    let conditions = |instance: u16| -> Vec<El> {
        records
            .iter()
            .filter(|(h, _)| h.typ == RT_CONDITION && h.instance == instance)
            .filter_map(|(_, d)| condition(d))
            .collect()
    };
    let mut list = |name: &'static str, of: Vec<El>| {
        if !of.is_empty() {
            ctn.children.push(El::with(name, of));
        }
    };
    list("stCondLst", conditions(1));
    list("endCondLst", conditions(2));
    if let Some((_, d)) = records
        .iter()
        .find(|(h, _)| h.typ == RT_CONDITION && h.instance == 5)
    {
        if let Some(c) = condition(d) {
            ctn.children.push(El {
                name: "endSync",
                ..c
            });
        }
    }
    if let Some((_, d)) = records.iter().find(|(h, _)| h.typ == RT_ITERATE) {
        ctn.children.push(iterate(d));
    }
    let own = |t: u16| {
        records
            .iter()
            .filter(move |(h, _)| h.typ == t)
            .map(|(_, d)| *d)
    };
    let below: Vec<El> = own(RT_EXT_TIME_NODE)
        .filter_map(|d| node(d, false, depth + 1, ids))
        .collect();
    let after: Vec<El> = own(RT_SUB_EFFECT)
        .filter_map(|d| node(d, true, depth + 1, ids))
        .collect();
    let mut list = |name: &'static str, of: Vec<El>| {
        if !of.is_empty() {
            ctn.children.push(El::with(name, of));
        }
    };
    list("childTnLst", below);
    list("subTnLst", after);
    match kind {
        // §2.13.36 TimeNodeTypeEnum.
        1 => Some(sequence(&records, ctn, &conditions)),
        3 => behaviour(&records, ctn),
        4 => {
            let target = target(own(RT_VISUAL_ELEMENT).next()?)?;
            let video = target.1 == 4;
            let mut media = El::new("cMediaNode");
            if let Some((_, Value::Float(v))) = props.iter().find(|(k, _)| *k == 0x16) {
                media.put("vol", share(v.clamp(0.0, 1.0)));
            }
            if flag(0x17) == Some(true) {
                media.put("mute", 1);
            }
            if let Some(n) = int(0xF).filter(|n| *n > 1) {
                media.put("numSld", n);
            }
            if flag(0x12) == Some(true) {
                media.put("showWhenStopped", 0);
            }
            media.children = vec![ctn, El::with("tgtEl", vec![target.0])];
            Some(El::with(if video { "video" } else { "audio" }, vec![media]))
        }
        _ if sub => None,
        _ => Some(El::with("par", vec![ctn])),
    }
}

/// The name a number stands for, the first being number `first`.
fn nth(names: &[&'static str], v: i32, first: i32) -> Option<&'static str> {
    names
        .get(usize::try_from(v.checked_sub(first)?).ok()?)
        .copied()
}

fn time(v: i32) -> String {
    if v < 0 {
        "indefinite".to_owned()
    } else {
        v.to_string()
    }
}

fn sequence(records: &[(Hdr, &[u8])], ctn: El, conditions: &dyn Fn(u16) -> Vec<El>) -> El {
    let mut seq = El::new("seq");
    if let Some((_, d)) = records.iter().find(|(h, _)| h.typ == RT_SEQUENCE) {
        let at = |i: usize| u32_at(d, i).unwrap_or(0);
        let used = at(16);
        for (bit, at_, name, on) in [
            (0, at(0), "concurrent", "1"),
            (1, at(4), "nextAc", "seek"),
            (2, at(8), "prevAc", "skipTimed"),
        ] {
            if used & (1 << bit) != 0 && at_ == 1 {
                seq.put(name, on);
            }
        }
    }
    seq.children.push(ctn);
    for (instance, name) in [(4, "prevCondLst"), (3, "nextCondLst")] {
        let of = conditions(instance);
        if !of.is_empty() {
            seq.children.push(El::with(name, of));
        }
    }
    seq
}

/// §2.8.75 TimeConditionContainer → `cond`.
fn condition(d: &[u8]) -> Option<El> {
    let records = children(d);
    let atom = records.iter().find(|(h, _)| h.typ == RT_CONDITION_ATOM)?.1;
    let at = |i: usize| u32_at(atom, i).unwrap_or(0);
    let mut c = El::new("cond");
    let event = match at(4) {
        1 => Some("onBegin"),
        3 => Some("begin"),
        4 => Some("end"),
        5 => Some("onClick"),
        7 => Some("onMouseOver"),
        9 => Some("onNext"),
        10 => Some("onPrev"),
        11 => Some("onStopAudio"),
        _ => None,
    };
    if let Some(e) = event {
        c.put("evt", e);
    }
    c.put("delay", time(at(12).cast_signed()));
    // §2.13.41 TriggerObjectEnum.
    match at(0) {
        1 => {
            let v = records.iter().find(|(h, _)| h.typ == RT_VISUAL_ELEMENT)?.1;
            c.children.push(El::with("tgtEl", vec![target(v)?.0]));
        }
        2 => c.children.push(El::new("tn").attr("val", at(8))),
        3 => c.children.push(El::new("rtn").attr("val", "all")),
        _ => {}
    }
    Some(c)
}

/// §2.8.73 TimeIterateDataAtom.
fn iterate(d: &[u8]) -> El {
    let at = |i: usize| u32_at(d, i).unwrap_or(0);
    let used = at(16);
    let of = |bit: u32, i: usize, usual: u32| if used & (1 << bit) != 0 { at(i) } else { usual };
    let mut it = El::new("iterate").attr(
        "type",
        match of(1, 4, 0) {
            1 => "wd",
            2 => "lt",
            _ => "el",
        },
    );
    if of(0, 8, 1) == 0 {
        it.put("backwards", 1);
    }
    let v = of(2, 0, 0);
    it.children.push(if of(3, 12, 0) == 1 {
        El::new("tmPct").attr("val", (interval(v, 0.1) * 1000.0).round() as i64)
    } else {
        El::new("tmAbs").attr("val", interval(v, 1.0).round() as i64)
    });
    it
}

/// The interval of an iteration: files have a floating-point number (of percents), where the
/// specification says a whole one of `unit`s.
fn interval(v: u32, unit: f64) -> f64 {
    let f = f32::from_bits(v);
    if f.is_finite() && f >= 1e-3 {
        f64::from(f)
    } else {
        f64::from(v) * unit
    }
}

/// §2.8.44 ClientVisualElementContainer → what stands in `tgtEl`, and its kind (§2.13.40).
fn target(d: &[u8]) -> Option<(El, u32)> {
    let (h, atom) = children(d).into_iter().next()?;
    if h.typ == RT_VISUAL_PAGE_ATOM {
        return Some((El::new("sldTgt"), 1));
    }
    if h.typ != RT_VISUAL_SHAPE_ATOM || u32_at(atom, 4).ok()? != 1 {
        // A sound without a shape.
        return None;
    }
    let kind = u32_at(atom, 0).ok()?;
    let mut t = El::new("spTgt").attr("spid", u32_at(atom, 8).ok()?);
    match kind {
        2 => {
            let (st, end) = (u32_at(atom, 12).ok()?, u32_at(atom, 16).ok()?);
            let range = El::new("charRg").attr("st", st).attr("end", end);
            t.children.push(El::with("txEl", vec![range]));
        }
        6 => t.children.push(El::new("bg")),
        _ => {}
    }
    Some((t, kind))
}

fn point(name: &'static str, x: Option<f32>, y: Option<f32>) -> Option<El> {
    let v = |v: Option<f32>| Some((f64::from(v?) * 1000.0).round() as i64);
    Some(El::new(name).attr("x", v(x)?).attr("y", v(y)?))
}

/// A behaviour with its `cBhvr`.
fn behaviour(records: &[(Hdr, &[u8])], ctn: El) -> Option<El> {
    let (h, d) = records
        .iter()
        .find(|(h, _)| (RT_ANIMATE..=RT_COMMAND).contains(&h.typ))?;
    let inner = children(d);
    let atom = inner
        .iter()
        // §2.13.24: the atoms of the behaviours in the order of their containers.
        .find(|(a, _)| a.typ == h.typ + (0xF134 - RT_ANIMATE))
        .map_or(&[][..], |(_, d)| *d);
    let used = u32_at(atom, if h.typ == RT_ANIMATE { 4 } else { 0 }).unwrap_or(0);
    let on = |bit: u32| used & (1 << bit) != 0;
    let (_, common) = inner.iter().find(|(h, _)| h.typ == RT_BEHAVIOR)?;
    let common = children(common);
    let props = properties(&common);
    let mut bhvr = El::new("cBhvr");
    if let Some((_, b)) = common.iter().find(|(h, _)| h.typ == RT_BEHAVIOR_ATOM) {
        if u32_at(b, 0).unwrap_or(0) & 1 != 0 {
            let add = u32_at(b, 4).unwrap_or(0) == 1;
            bhvr.put("additive", if add { "sum" } else { "base" });
        }
    }
    if props.contains(&(6, Value::Int(1))) {
        bhvr.put("override", "childStyle");
    }
    bhvr.children.push(ctn);
    let to = common.iter().find(|(h, _)| h.typ == RT_VISUAL_ELEMENT)?.1;
    bhvr.children.push(El::with("tgtEl", vec![target(to)?.0]));
    let names: Vec<El> = common
        .iter()
        .filter(|(h, _)| h.typ == RT_NAME_LIST)
        .flat_map(|(_, d)| children(d))
        .filter_map(|(_, d)| match value(d)? {
            Value::Text(s) => Some(El::new("attrName").attr("", s)),
            _ => None,
        })
        .collect();
    if !names.is_empty() {
        bhvr.children.push(El::with("attrNameLst", names));
    }
    let float = |i: usize| f32_at(atom, i);
    Some(match h.typ {
        RT_ANIMATE => {
            let mut a = El::new("anim");
            for (bit, instance, name) in [(0, 1, "by"), (1, 2, "from"), (2, 3, "to")] {
                if let Some(v) = string(&inner, instance).filter(|_| on(bit)) {
                    a.put(name, v);
                }
            }
            if on(3) {
                let modes = ["discrete", "lin", "fmla"];
                let v = u32_at(atom, 0).unwrap_or(1) as usize;
                a.put("calcmode", modes.get(v).unwrap_or(&"lin"));
            }
            if on(5) {
                let types = ["str", "num", "clr"];
                let v = u32_at(atom, 8).unwrap_or(1) as usize;
                a.put("valueType", types.get(v).unwrap_or(&"num"));
            }
            a.children.push(bhvr);
            let values: Vec<El> = inner
                .iter()
                .filter(|(h, _)| h.typ == RT_VALUE_LIST && on(4))
                .flat_map(|(_, d)| key_points(d))
                .collect();
            if !values.is_empty() {
                a.children.push(El::with("tavLst", values));
            }
            a
        }
        RT_COLOR => {
            let hsl = on(3) && props.contains(&(4, Value::Int(1)));
            let mut a = El::new("animClr").attr("clrSpc", if hsl { "hsl" } else { "rgb" });
            if on(4) {
                let ccw = props.contains(&(5, Value::Int(1)));
                a.put("dir", if ccw { "ccw" } else { "cw" });
            }
            a.children.push(bhvr);
            for (bit, at, name) in [(0, 4, "by"), (1, 20, "from"), (2, 36, "to")] {
                if let Some(c) = atom
                    .get(at..)
                    .filter(|_| on(bit))
                    .and_then(|d| color(d, bit == 0))
                {
                    a.children.push(El::with(name, vec![c]));
                }
            }
            a
        }
        RT_EFFECT => {
            let out = on(0) && u32_at(atom, 4).unwrap_or(0) == 1;
            let mut a = El::new("animEffect").attr("transition", if out { "out" } else { "in" });
            if let Some(v) = string(&inner, 1).filter(|_| on(1)) {
                a.put("filter", v);
            }
            a.children.push(bhvr);
            a
        }
        RT_MOTION => {
            let slide = on(3) && u32_at(atom, 28).unwrap_or(0) != 2;
            let mut a =
                El::new("animMotion").attr("origin", if slide { "parent" } else { "layout" });
            if let Some(v) = string(&inner, 1).filter(|_| on(4)) {
                a.put("path", v);
            }
            let fixed = props.contains(&(3, Value::Bool(false)));
            a.put("pathEditMode", if fixed { "fixed" } else { "relative" });
            let of = |id: u16| {
                props.iter().find_map(|(k, v)| match v {
                    Value::Float(f) if *k == id => Some(*f),
                    _ => None,
                })
            };
            if let Some(v) = of(7).filter(|_| on(6)) {
                a.put("rAng", (f64::from(v) * 60_000.0).round() as i64);
            }
            if let Some((_, Value::Text(t))) = props.iter().find(|(k, _)| *k == 10 && on(7)) {
                a.put("ptsTypes", t);
            }
            a.children.push(bhvr);
            for (bit, at, name) in [(0, 4, "by"), (1, 12, "from"), (2, 20, "to")] {
                if on(bit) {
                    a.children.extend(point(name, float(at), float(at + 4)));
                }
            }
            if on(6) {
                a.children.extend(point("rCtr", of(8), of(9)));
            }
            a
        }
        RT_ROTATION => {
            let mut a = El::new("animRot");
            for (bit, at, name) in [(0, 4, "by"), (1, 8, "from"), (2, 12, "to")] {
                if let Some(v) = float(at).filter(|_| on(bit)) {
                    a.put(name, (f64::from(v) * 60_000.0).round() as i64);
                }
            }
            a.children.push(bhvr);
            a
        }
        RT_SCALE => {
            let mut a = El::new("animScale");
            if on(3) && atom.get(28).is_some_and(|v| *v != 0) {
                a.put("zoomContents", 1);
            }
            a.children.push(bhvr);
            for (bit, at, name) in [(0, 4, "by"), (1, 12, "from"), (2, 20, "to")] {
                if on(bit) {
                    a.children.extend(point(name, float(at), float(at + 4)));
                }
            }
            a
        }
        RT_SET => {
            let mut a = El::with("set", vec![bhvr]);
            if let Some(v) = string(&inner, 1).filter(|_| on(0)) {
                a.children
                    .push(El::with("to", vec![El::new("strVal").attr("val", v)]));
            }
            a
        }
        _ => {
            let types = ["evt", "call", "verb"];
            let v = if on(0) {
                u32_at(atom, 4).unwrap_or(1)
            } else {
                1
            };
            let mut a = El::new("cmd").attr("type", types.get(v as usize).unwrap_or(&"call"));
            a.put(
                "cmd",
                string(&inner, 1).filter(|_| on(1)).unwrap_or_default(),
            );
            a.children.push(bhvr);
            a
        }
    })
}

/// §2.8.31 TimeAnimationValueListContainer: times, each with the value and formula after it.
fn key_points(d: &[u8]) -> Vec<El> {
    let mut out: Vec<El> = Vec::new();
    for (h, d) in children(d) {
        match h.typ {
            RT_VALUE_ATOM => {
                let t = i32_at(d, 0).unwrap_or(0);
                out.push(El::new("tav").attr("tm", if t < 0 { t } else { t * 100 }));
            }
            RT_VARIANT => {
                let Some((tav, v)) = out.last_mut().zip(value(d)) else {
                    continue;
                };
                match (h.instance, v) {
                    (1, Value::Text(s)) if s.is_empty() => {}
                    (1, Value::Text(s)) => tav.put("fmla", s),
                    (0, v) => {
                        let v = match v {
                            Value::Bool(b) => El::new("boolVal").attr("val", u8::from(b)),
                            Value::Int(i) => El::new("intVal").attr("val", i),
                            Value::Float(f) => El::new("fltVal").attr("val", f),
                            Value::Text(s) => El::new("strVal").attr("val", s),
                        };
                        tav.children.push(El::with("val", vec![v]));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    // Times of -1000 are spread evenly.
    let n = out.len().saturating_sub(1).max(1);
    for (i, t) in out.iter_mut().enumerate() {
        if let Some((_, v)) = t.attrs.first_mut().filter(|(_, v)| v.starts_with('-')) {
            *v = (100_000 * i / n).to_string();
        }
    }
    out
}

/// §2.8.55 TimeAnimateColorBy, §2.8.58 TimeAnimateColor.
fn color(d: &[u8], offset: bool) -> Option<El> {
    let at = |i: usize| i32_at(d, i).unwrap_or(0);
    let [a, b, c] = [at(4), at(8), at(12)];
    // A share of 255 in 1/1000 %.
    let of = |v: i32| i64::from(v.clamp(-255, 255)) * 100_000 / 255;
    Some(match at(0) {
        0 if offset => El::new("rgb")
            .attr("r", of(a))
            .attr("g", of(b))
            .attr("b", of(c)),
        1 if offset => El::new("hsl")
            .attr("h", i64::from(a.clamp(-255, 255)) * 21_600_000 / 255)
            .attr("s", of(b))
            .attr("l", of(c)),
        0 => {
            let [r, g, b] = [a, b, c].map(|v| v.clamp(0, 255));
            El::new("srgbClr").attr("val", format!("{r:02X}{g:02X}{b:02X}"))
        }
        // §2.4.17: background, text, shadow, title, fill, accent, link, followed link.
        2 => {
            const NAMES: [&str; 8] = [
                "bg1", "tx1", "bg2", "tx2", "accent1", "accent2", "hlink", "folHlink",
            ];
            El::new("schemeClr").attr("val", nth(&NAMES, a, 0)?)
        }
        _ => return None,
    })
}

/// §2.8.6 ParaBuildContainer → `bldP`.
fn build(d: &[u8]) -> Option<El> {
    let records = children(d);
    let one = |t: u16| records.iter().find(|(h, _)| h.typ == t).map(|(_, d)| *d);
    let (atom, para) = (one(RT_BUILD_ATOM)?, one(RT_PARA_BUILD_ATOM)?);
    let mut b = El::new("bldP")
        .attr("spid", u32_at(atom, 8).ok()?)
        .attr("grpId", u32_at(atom, 4).ok()?);
    let on = |i: usize| para.get(i).is_some_and(|v| *v != 0);
    match u32_at(para, 0).ok()? {
        0 => b.put("build", "allAtOnce"),
        1 => {
            b.put("build", "p");
            let level = u32_at(para, 4).unwrap_or(1).clamp(1, 9);
            if level > 1 {
                b.put("bldLvl", level);
            }
        }
        2 => b.put("build", "cust"),
        _ => {}
    }
    if on(8) {
        b.put("animBg", 1);
    }
    if on(9) {
        b.put("rev", 1);
    }
    if on(11) {
        b.put("advAuto", u32_at(para, 12).unwrap_or(0));
    }
    Some(b)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::ppt::tests::rec;

    fn words(v: &[u32]) -> Vec<u8> {
        v.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    fn cont(instance: u16, typ: u16, parts: &[Vec<u8>]) -> Vec<u8> {
        rec(0x0F, instance, typ, &parts.concat())
    }

    fn variant(instance: u16, kind: u8, data: &[u8]) -> Vec<u8> {
        rec(0, instance, RT_VARIANT, &[&[kind], data].concat())
    }

    fn string(instance: u16, s: &str) -> Vec<u8> {
        let units = s.encode_utf16().chain([0]);
        let b: Vec<u8> = units.flat_map(u16::to_le_bytes).collect();
        variant(instance, 3, &b)
    }

    fn atom(restart: u32, kind: u32, fill: u32, duration: u32, used: u32) -> Vec<u8> {
        let v = [0, restart, kind, fill, 0, 0, duration, used];
        rec(0, 0, RT_TIME_NODE, &words(&v))
    }

    fn shape_target(kind: u32, id: u32, st: u32, end: u32) -> Vec<u8> {
        let a = rec(0, 0, RT_VISUAL_SHAPE_ATOM, &words(&[kind, 1, id, st, end]));
        cont(0, RT_VISUAL_ELEMENT, &[a])
    }

    fn xml(e: &El) -> String {
        let mut out = format!("<{}", e.name);
        for (k, v) in e.attrs.iter().filter(|(k, _)| !k.is_empty()) {
            out += &format!(" {k}={v}");
        }
        out += ">";
        out += e.get("").unwrap_or_default();
        out += &e.children.iter().map(xml).collect::<String>();
        out + "/"
    }

    #[test]
    fn a_tree_of_time_nodes_is_read() {
        let list = |parts: &[Vec<u8>]| cont(0, RT_PROPERTY_LIST, parts);
        let bhvr = cont(
            0,
            RT_BEHAVIOR,
            &[
                rec(0, 0, RT_BEHAVIOR_ATOM, &words(&[4, 0, 0, 0])),
                cont(1, RT_NAME_LIST, &[string(0, "ppt_y")]),
                shape_target(2, 1027, 0, 6),
            ],
        );
        let animate = cont(
            0,
            RT_ANIMATE,
            &[
                rec(0, 0, 0xF134, &words(&[1, 0x38, 1])),
                cont(
                    0,
                    RT_VALUE_LIST,
                    &[
                        rec(0, 0, RT_VALUE_ATOM, &words(&[0])),
                        string(0, "1+#ppt_h/2"),
                        string(1, ""),
                        rec(0, 0, RT_VALUE_ATOM, &words(&[1000])),
                        string(0, "#ppt_y"),
                        string(1, ""),
                    ],
                ),
                bhvr,
            ],
        );
        let behaviour = cont(1, RT_EXT_TIME_NODE, &[atom(0, 3, 0, 500, 0x18), animate]);
        let int = |instance: u16, v: i32| variant(instance, 1, &v.to_le_bytes());
        let delay = cont(
            1,
            RT_CONDITION,
            &[rec(0, 0, RT_CONDITION_ATOM, &words(&[0; 4]))],
        );
        let effect = cont(
            1,
            RT_EXT_TIME_NODE,
            &[
                atom(0, 0, 3, 0, 1),
                list(&[
                    int(9, 2),
                    int(0xB, 1),
                    int(0xA, 4),
                    int(0x13, 0),
                    int(0x14, 1),
                ]),
                delay,
                rec(0, 0, RT_MODIFIER, &words(&[0, 3f32.to_bits()])),
                behaviour,
            ],
        );
        let root = cont(
            1,
            RT_EXT_TIME_NODE,
            &[atom(3, 0, 0, u32::MAX, 0x12), list(&[int(0x14, 9)]), effect],
        );
        let builds = cont(
            0,
            RT_BUILD_LIST,
            &[cont(
                0,
                RT_PARA_BUILD,
                &[
                    rec(0, 0, RT_BUILD_ATOM, &words(&[1, 0, 1027, 1])),
                    rec(1, 0, RT_PARA_BUILD_ATOM, &words(&[1, 2, 0, 0])),
                ],
            )],
        );
        let tag = |data: &[Vec<u8>]| {
            let data = rec(0, 0, RT_BINARY_TAG_DATA, &data.concat());
            cont(0, RT_PROG_TAGS, &[cont(0, RT_PROG_BINARY_TAG, &[data])])
        };
        let t = timing(&tag(&[root, builds])).unwrap();
        assert_eq!(
            xml(&t.root).trim_end_matches('/'),
            "<par><cTn id=1 dur=indefinite restart=never nodeType=tmRoot><childTnLst>\
             <par><cTn id=2 presetID=2 presetClass=entr presetSubtype=4 repeatCount=3000 fill=hold \
             grpId=0 nodeType=clickEffect><stCondLst><cond delay=0>//<childTnLst>\
             <anim calcmode=lin valueType=num><cBhvr><cTn id=3 dur=500>/<tgtEl><spTgt spid=1027>\
             <txEl><charRg st=0 end=6>////<attrNameLst><attrName>ppt_y///\
             <tavLst><tav tm=0><val><strVal val=1+#ppt_h/2>///\
             <tav tm=100000><val><strVal val=#ppt_y>"
        );
        assert_eq!(
            xml(&t.builds[0]),
            "<bldP spid=1027 grpId=0 build=p bldLvl=2>/"
        );
        // Broken off anywhere, it is read as far as it goes.
        let all = tag(&[cont(1, RT_EXT_TIME_NODE, &[atom(0, 1, 0, 0, 8)])]);
        for n in 0..all.len() {
            let _ = timing(&all[..n]);
        }
        assert_eq!(timing(&[]), None);
    }
}
