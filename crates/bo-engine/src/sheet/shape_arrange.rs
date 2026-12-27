//! Align, distribute, group, ungroup, turn and flip the pictures, shapes and groups over the
//! cells, and their names and visibility (ECMA-376 Part 1, §20.5.2.17 grpSp, §20.1.7.5 and
//! §20.1.7.6 xfrm).

use super::cmd::Recalc;
use super::shape_xml::{self, attr, find, find_mut, local, set_attr};
use super::shapes_copy::{last_id, new_key};
use super::SheetEngine;
use crate::{EngineError, Result};
use bo_model::sheet::{
    CellRef, Chart, ChartAnchor, ChartInGroup, ControlPlacement, SheetShapeGroup, Workbook,
};
use bo_model::slide::{XmlElement, XmlNode};
use bo_pptx::diagram::turned_upright;
use bo_sheet::geometry::{Rect, SheetGeometry};
use bo_sheet::shapes::{chart_box, markers_of, place_shape, rect_emu, shape_box};
use bo_sheet::viewport::right_to_left;
use bo_xlsx::chart_write::detach_chart;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const EMU: f64 = 12_700.0;

/// How [`SheetEngine::align_shapes`] places objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShapeAlign {
    /// Left edges in line.
    Left,
    /// Centres in line, one above the other.
    Center,
    /// Right edges in line.
    Right,
    /// Top edges in line.
    Top,
    /// Centres in line, side by side.
    Middle,
    /// Bottom edges in line.
    Bottom,
    /// The same gap between them from left to right.
    DistributeH,
    /// The same gap between them from top to bottom.
    DistributeV,
}

/// Turn and flips of an object (§20.1.7.6 `xfrm@rot`, `@flipH`, `@flipV`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Turn {
    /// 60 000ths of a degree, clockwise.
    pub(super) rot: i32,
    pub(super) flip_h: bool,
    pub(super) flip_v: bool,
}

const FULL: i32 = 21_600_000;

fn bad(msg: &str) -> EngineError {
    EngineError::Sheet(msg.into())
}

fn missing() -> EngineError {
    bad("no such object")
}

fn on(x: &XmlElement, name: &str) -> bool {
    matches!(attr(x, name), Some("1" | "true"))
}

pub(super) fn turn_of(obj: &XmlElement) -> Turn {
    shape_xml::frame(obj).map_or_else(Turn::default, |x| Turn {
        rot: (attr(x, "rot").and_then(|v| v.parse::<i32>().ok())).map_or(0, |r| r.rem_euclid(FULL)),
        flip_h: on(x, "flipH"),
        flip_v: on(x, "flipV"),
    })
}

/// Turn and flips of the object `xml`.
pub(super) fn turn(xml: &str) -> Turn {
    // Most objects have none: not worth parsing.
    if !xml.contains(" rot=\"") && !xml.contains(" flip") {
        return Turn::default();
    }
    shape_xml::parse(xml).map_or_else(Turn::default, |e| turn_of(&e))
}

/// The objects a command is for: by their places in the sheet's lists.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Picks<'a> {
    /// Pictures, shapes and groups.
    pub(super) shapes: &'a [usize],
    pub(super) charts: &'a [usize],
}

/// An object that is moved, aligned or grouped.
#[derive(Debug, Clone)]
pub(super) enum Item {
    Shape(SheetShapeGroup),
    Chart(Box<Chart>),
}

impl Item {
    fn z(&self) -> Option<i64> {
        match self {
            Item::Shape(g) => g.z,
            Item::Chart(c) => c.z,
        }
    }
}

/// Puts chart `index` of `sheet` at `r` (points of the sheet).
pub(super) fn place_chart(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    geom: &SheetGeometry,
    r: Rect,
) -> Result<()> {
    let (from, to) = markers_of(geom, r);
    if bo_xlsx::chart_write::move_chart(wb, sheet, index, from, to, Some(rect_emu(r))) {
        Ok(())
    } else {
        Err(bad("this chart cannot be moved"))
    }
}

/// A free id for the frame of a chart in a group: its part, or a name no other one has.
pub(super) fn chart_link(wb: &Workbook, chart: &Chart) -> String {
    if !chart.part.is_empty() {
        return chart.part.clone();
    }
    let used = |id: &str| {
        (wb.sheets.iter().flat_map(|s| &s.charts))
            .any(|c| c.in_group.as_ref().is_some_and(|g| g.id == id))
    };
    (1..=usize::MAX)
        .map(|n| format!("#chart{n}"))
        .find(|id| !used(id))
        .unwrap_or_default()
}

/// Whether `xml` is a group with a chart in it: like a chart, it does not turn.
pub(super) fn holds_chart(xml: &str) -> bool {
    xml.contains("<xdr:graphicFrame")
}

fn swapped(r: Rect) -> Rect {
    Rect {
        x: r.x + (r.w - r.h) / 2.0,
        y: r.y + (r.h - r.w) / 2.0,
        w: r.h,
        h: r.w,
    }
}

/// The box of `g` before it is turned: the anchor of an object that stands is that box turned by
/// a right angle.
pub(super) fn frame_of(g: &SheetShapeGroup, rot: i32, geom: &SheetGeometry) -> Rect {
    let b = shape_box(g, geom);
    if turned_upright(rot) {
        swapped(b)
    } else {
        b
    }
}

/// Puts `g` so that its box before turning is `r`.
pub(super) fn place_frame(g: &mut SheetShapeGroup, rot: i32, geom: &SheetGeometry, r: Rect) {
    place_shape(g, geom, if turned_upright(rot) { swapped(r) } else { r });
}

/// The upright box around `r` turned by `rot`.
pub(super) fn bounds(r: Rect, rot: i32) -> Rect {
    let a = (f64::from(rot) / 60_000.0).to_radians();
    let (s, c) = (a.sin().abs(), a.cos().abs());
    let (w, h) = (r.w * c + r.h * s, r.w * s + r.h * c);
    Rect {
        x: r.x + (r.w - w) / 2.0,
        y: r.y + (r.h - h) / 2.0,
        w,
        h,
    }
}

fn union(list: &[Rect]) -> Rect {
    let min = |f: fn(&Rect) -> f64| list.iter().map(f).fold(f64::MAX, f64::min);
    let max = |f: fn(&Rect) -> f64| list.iter().map(f).fold(f64::MIN, f64::max);
    let (x, y) = (min(|r| r.x), min(|r| r.y));
    Rect {
        x,
        y,
        w: max(|r| r.x + r.w) - x,
        h: max(|r| r.y + r.h) - y,
    }
}

/// How far each of `boxes` moves.
/// Box `r` in `frame` seen from its other side: what is in a group keeps its place on
/// screen, whichever way the columns run.
fn mirrored_in(r: Rect, frame: Rect) -> Rect {
    Rect {
        x: 2.0 * frame.x + frame.w - r.x - r.w,
        ..r
    }
}

fn aligned(boxes: &[Rect], how: ShapeAlign) -> Vec<(f64, f64)> {
    use ShapeAlign as A;
    let all = union(boxes);
    if matches!(how, A::DistributeH | A::DistributeV) {
        let across = how == A::DistributeH;
        let span = |r: &Rect| if across { (r.x, r.w) } else { (r.y, r.h) };
        let mut order: Vec<usize> = (0..boxes.len()).collect();
        // By their middles, as they are seen in a row.
        let middle = |i: usize| {
            let (at, size) = span(&boxes[i]);
            at + size / 2.0
        };
        order.sort_by(|a, b| middle(*a).total_cmp(&middle(*b)));
        let used: f64 = boxes.iter().map(|r| span(r).1).sum();
        let mut out = vec![(0.0, 0.0); boxes.len()];
        let (Some(first), Some(last)) = (order.first(), order.last()) else {
            return out;
        };
        let start = span(&boxes[*first]).0;
        let end = span(&boxes[*last]);
        #[allow(clippy::cast_precision_loss)]
        let gap = (end.0 + end.1 - start - used) / (boxes.len().max(2) - 1) as f64;
        let mut at = start;
        for i in order {
            let (was, size) = span(&boxes[i]);
            out[i] = if across {
                (at - was, 0.0)
            } else {
                (0.0, at - was)
            };
            at += size + gap;
        }
        return out;
    }
    boxes
        .iter()
        .map(|r| match how {
            A::Left => (all.x - r.x, 0.0),
            A::Center => (all.x + all.w / 2.0 - r.x - r.w / 2.0, 0.0),
            A::Right => (all.x + all.w - r.x - r.w, 0.0),
            A::Top => (0.0, all.y - r.y),
            A::Middle => (0.0, all.y + all.h / 2.0 - r.y - r.h / 2.0),
            A::Bottom | A::DistributeH | A::DistributeV => (0.0, all.y + all.h - r.y - r.h),
        })
        .collect()
}

fn element(name: &str, attrs: &[(&str, String)], children: Vec<XmlElement>) -> XmlElement {
    XmlElement {
        name: name.to_owned(),
        attrs: (attrs.iter())
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect(),
        children: children.into_iter().map(XmlNode::Element).collect(),
    }
}

#[allow(clippy::cast_possible_truncation)]
fn emu(pt: f64) -> String {
    ((pt * EMU).round() as i64).to_string()
}

/// `a:off` and `a:ext` (or `chOff` and `chExt`) of a box in points.
fn corner_and_size(prefix: &str, names: [&str; 2], r: Rect) -> [XmlElement; 2] {
    let n = |s: &str| format!("{prefix}{s}");
    [
        element(&n(names[0]), &[("x", emu(r.x)), ("y", emu(r.y))], vec![]),
        element(&n(names[1]), &[("cx", emu(r.w)), ("cy", emu(r.h))], vec![]),
    ]
}

/// The four numbers of a corner and a size element.
pub(super) fn read_box(x: &XmlElement, names: [&str; 2]) -> Option<Rect> {
    let num = |e: &XmlElement, k: &str| attr(e, k)?.parse::<f64>().ok().map(|v| v / EMU);
    let (off, ext) = (find(x, names[0])?, find(x, names[1])?);
    Some(Rect {
        x: num(off, "x")?,
        y: num(off, "y")?,
        w: num(ext, "cx")?,
        h: num(ext, "cy")?,
    })
}

/// Writes box and turn into the transform of `obj`, which it gets when it has none.
pub(super) fn set_frame(obj: &mut XmlElement, r: Rect, t: Turn) -> bool {
    if local(&obj.name) == "graphicFrame" {
        // §20.5.2.36 xfrm of the frame itself; it does not turn.
        let Some(x) = find_mut(obj, "xfrm") else {
            return false;
        };
        x.children = corner_and_size("a:", ["off", "ext"], r)
            .into_iter()
            .map(XmlNode::Element)
            .collect();
        return true;
    }
    let group = local(&obj.name) == "grpSp";
    let Some(props) = find_mut(obj, if group { "grpSpPr" } else { "spPr" }) else {
        return false;
    };
    // The prefix DrawingML has here.
    let prefix = shape_xml::elements(props)
        .find_map(|e| e.name.rsplit_once(':').map(|(p, _)| format!("{p}:")))
        .unwrap_or_else(|| "a:".to_owned());
    if find(props, "xfrm").is_none() {
        let x = element(&format!("{prefix}xfrm"), &[], vec![]);
        props.children.insert(0, XmlNode::Element(x));
    }
    let Some(x) = find_mut(props, "xfrm") else {
        return false;
    };
    set_attr(x, "rot", (t.rot != 0).then(|| t.rot.to_string()));
    set_attr(x, "flipH", t.flip_h.then(|| "1".to_owned()));
    set_attr(x, "flipV", t.flip_v.then(|| "1".to_owned()));
    // A group without a child space has the one its box was.
    let old = read_box(x, ["off", "ext"]);
    let mut kept: Vec<XmlElement> = shape_xml::elements(x)
        .filter(|e| matches!(local(&e.name), "chOff" | "chExt"))
        .cloned()
        .collect();
    if group && kept.len() < 2 {
        kept = corner_and_size(&prefix, ["chOff", "chExt"], old.unwrap_or(r)).into();
    }
    x.children = corner_and_size(&prefix, ["off", "ext"], r)
        .into_iter()
        .chain(kept)
        .map(XmlNode::Element)
        .collect();
    true
}

fn is_object(e: &XmlElement) -> bool {
    matches!(
        local(&e.name),
        "sp" | "grpSp" | "pic" | "cxnSp" | "graphicFrame"
    )
}

/// How many objects are in the group `obj` (0: no group).
fn members(obj: &XmlElement) -> usize {
    if local(&obj.name) != "grpSp" {
        return 0;
    }
    shape_xml::elements(obj).filter(|e| is_object(e)).count()
}

/// Whether `xml` is a group of several objects.
pub(super) fn is_group(xml: &str) -> bool {
    xml.starts_with("<xdr:grpSp") && shape_xml::parse(xml).is_some_and(|e| members(&e) > 1)
}

/// The members of the group `obj`, which is at `frame`, with their boxes and turns outside it.
fn freed(obj: &XmlElement, frame: Rect) -> Vec<(XmlElement, Rect, Turn)> {
    let t = turn_of(obj);
    let x = shape_xml::frame(obj);
    let space = x
        .and_then(|x| read_box(x, ["chOff", "chExt"]).or_else(|| read_box(x, ["off", "ext"])))
        .filter(|s| s.w > 0.0 || s.h > 0.0)
        .unwrap_or(frame);
    let k = |of: f64, by: f64| if by > 0.0 { of / by } else { 1.0 };
    let (kx, ky) = (k(frame.w, space.w), k(frame.h, space.h));
    let fill = find(obj, "grpSpPr").and_then(|p| {
        shape_xml::elements(p).find(|e| {
            matches!(
                local(&e.name),
                "noFill" | "solidFill" | "gradFill" | "blipFill" | "pattFill"
            )
        })
    });
    let middle = (frame.x + frame.w / 2.0, frame.y + frame.h / 2.0);
    let (sin, cos) = (f64::from(t.rot) / 60_000.0).to_radians().sin_cos();
    let mut out = Vec::new();
    for child in shape_xml::elements(obj).filter(|e| is_object(e)) {
        let Some(b) = shape_xml::frame(child).and_then(|x| read_box(x, ["off", "ext"])) else {
            continue;
        };
        let own = turn_of(child);
        let (w, h) = (b.w * kx, b.h * ky);
        // From the middle of the group: mirrored, then turned with it.
        let mut dx = frame.x + (b.x - space.x) * kx + w / 2.0 - middle.0;
        let mut dy = frame.y + (b.y - space.y) * ky + h / 2.0 - middle.1;
        if t.flip_h {
            dx = -dx;
        }
        if t.flip_v {
            dy = -dy;
        }
        // A mirror turns the other way round.
        let rot = if t.flip_h == t.flip_v {
            own.rot
        } else {
            -own.rot
        };
        let r = Rect {
            x: middle.0 + dx * cos - dy * sin - w / 2.0,
            y: middle.1 + dx * sin + dy * cos - h / 2.0,
            w,
            h,
        };
        let turn = Turn {
            rot: (rot + t.rot).rem_euclid(FULL),
            flip_h: own.flip_h != t.flip_h,
            flip_v: own.flip_v != t.flip_v,
        };
        let mut child = child.clone();
        // §20.1.8.35 grpFill: the group's fill, which is gone with it.
        if let (Some(fill), Some(p)) = (fill, find_mut(&mut child, "spPr")) {
            if let Some(own) = find_mut(p, "grpFill") {
                *own = fill.clone();
            }
        }
        out.push((child, r, turn));
    }
    out
}

impl SheetEngine {
    /// Objects `picks` with their turns and boxes before turning; `least` of them.
    fn picked(
        &mut self,
        sheet: usize,
        picks: Picks<'_>,
        least: usize,
    ) -> Result<Vec<(usize, Item, Turn, Rect)>> {
        let mut charts = picks.charts.to_vec();
        charts.sort_unstable();
        charts.dedup();
        let shapes = if picks.shapes.is_empty() {
            Vec::new()
        } else {
            self.framed(sheet, picks.shapes, 1)?
        };
        if shapes.len() + charts.len() < least {
            return Err(bad("too few objects"));
        }
        let ws = self.sheet(sheet)?;
        let found: Option<Vec<_>> = (charts.iter())
            .map(|&i| {
                Some((
                    i,
                    ws.charts.get(i).filter(|c| c.in_group.is_none())?.clone(),
                ))
            })
            .collect();
        let found = found.ok_or_else(missing)?;
        let geom = self.geometry(sheet)?;
        let mut list: Vec<_> = (shapes.into_iter())
            .map(|(i, g, t, r)| (i, Item::Shape(g), t, r))
            .collect();
        list.extend(found.into_iter().map(|(i, c)| {
            let r = chart_box(&c, geom);
            (i, Item::Chart(Box::new(c)), Turn::default(), r)
        }));
        Ok(list)
    }

    /// Objects `indexes` with their turns and boxes before turning.
    fn framed(
        &mut self,
        sheet: usize,
        indexes: &[usize],
        least: usize,
    ) -> Result<Vec<(usize, SheetShapeGroup, Turn, Rect)>> {
        let mut list = indexes.to_vec();
        list.sort_unstable();
        list.dedup();
        if list.len() < least {
            return Err(bad("too few objects"));
        }
        let ws = self.sheet(sheet)?;
        let found: Option<Vec<_>> = (list.iter())
            .map(|&i| Some((i, ws.shape_groups.get(i)?.clone())))
            .collect();
        let geom = self.geometry(sheet)?;
        Ok(found
            .ok_or_else(missing)?
            .into_iter()
            .map(|(i, g)| {
                let t = turn(&g.grp_sp);
                let r = frame_of(&g, t.rot, geom);
                (i, g, t, r)
            })
            .collect())
    }

    /// Aligns objects with each other, or gives them equal gaps.
    pub(super) fn align_shapes(
        &mut self,
        sheet: usize,
        picks: Picks<'_>,
        how: ShapeAlign,
    ) -> Result<Value> {
        let gaps = matches!(how, ShapeAlign::DistributeH | ShapeAlign::DistributeV);
        let mut list = self.picked(sheet, picks, if gaps { 3 } else { 2 })?;
        let boxes: Vec<Rect> = list.iter().map(|(_, _, t, r)| bounds(*r, t.rot)).collect();
        // As they are seen: on a sheet that runs from the right a box starts at its right edge.
        let how = match how {
            ShapeAlign::Left if right_to_left(self.sheet(sheet)?) => ShapeAlign::Right,
            ShapeAlign::Right if right_to_left(self.sheet(sheet)?) => ShapeAlign::Left,
            other => other,
        };
        let moves = aligned(&boxes, how);
        if moves.iter().all(|(x, y)| x.abs() < 0.01 && y.abs() < 0.01) {
            return Ok(json!({ "changed": false }));
        }
        let geom = self.geometry(sheet)?.clone();
        for ((.., r), (dx, dy)) in list.iter_mut().zip(moves) {
            r.x += dx;
            r.y += dy;
        }
        self.edit(sheet, Recalc::No, |wb, _| {
            for (i, item, t, r) in list {
                match item {
                    Item::Shape(mut g) => {
                        place_frame(&mut g, t.rot, &geom, r);
                        *wb.sheets[sheet]
                            .shape_groups
                            .get_mut(i)
                            .ok_or_else(missing)? = g;
                    }
                    Item::Chart(_) => place_chart(wb, sheet, i, &geom, r)?,
                }
            }
            Ok(json!({ "changed": true }))
        })
    }

    /// Turns objects by `by` degrees or to `to`, and flips them where they are.
    pub(super) fn turn_shapes(
        &mut self,
        sheet: usize,
        indexes: &[usize],
        by: f64,
        to: Option<f64>,
        flip: [bool; 2],
    ) -> Result<Value> {
        if !by.is_finite() || to.is_some_and(|v| !v.is_finite()) {
            return Err(bad("bad angle"));
        }
        let mut list = self.framed(sheet, indexes, 1)?;
        if list.iter().any(|(_, g, ..)| holds_chart(&g.grp_sp)) {
            return Err(bad("a chart cannot be turned"));
        }
        #[allow(clippy::cast_possible_truncation)]
        let units = |deg: f64| ((deg.rem_euclid(360.0) * 60_000.0).round() as i32) % FULL;
        let geom = self.geometry(sheet)?;
        let mut changed = false;
        for (_, g, t, r) in &mut list {
            let was = *t;
            t.rot = to.map_or_else(|| (t.rot + units(by)) % FULL, units);
            // Seen as in a mirror: a turned object leans the other way.
            if flip[0] != flip[1] {
                t.rot = (FULL - t.rot) % FULL;
            }
            t.flip_h ^= flip[0];
            t.flip_v ^= flip[1];
            changed |= *t != was;
            place_frame(g, t.rot, geom, *r);
        }
        if !changed {
            return Ok(json!({ "changed": false }));
        }
        self.edit(sheet, Recalc::No, |wb, _| {
            for (i, g, t, r) in list {
                let done = bo_xlsx::group::edit_object(wb, sheet, i, &|xml| {
                    let mut e = shape_xml::parse(xml)?;
                    set_frame(&mut e, r, t).then(|| shape_xml::to_text(&e))
                });
                let own = wb.sheets[sheet].shape_groups.get_mut(i);
                let (true, Some(own)) = (done, own) else {
                    return Err(bad("the object does not turn"));
                };
                (own.from, own.from_off) = (g.from, g.from_off);
                (own.to, own.to_off, own.ext) = (g.to, g.to_off, g.ext);
            }
            Ok(json!({ "changed": true }))
        })
    }

    /// Makes one group of objects: `{ indexes: [group] }`.
    pub(super) fn group_shapes(&mut self, sheet: usize, picks: Picks<'_>) -> Result<Value> {
        let mut list = self.picked(sheet, picks, 2)?;
        // Back to front.
        list.sort_by_key(|(i, o, ..)| (o.z().is_none(), o.z(), *i));
        let ex = |c: &Chart| c.plots.first().is_some_and(|p| p.kind.is_ex());
        if (list.iter()).any(|(_, o, ..)| matches!(o, Item::Chart(c) if ex(c))) {
            return Err(bad("this type of chart cannot be grouped"));
        }
        let frame = union(&list.iter().map(|(.., r)| *r).collect::<Vec<_>>());
        if right_to_left(self.sheet(sheet)?) {
            for (.., r) in &mut list {
                *r = mirrored_in(*r, frame);
            }
        }
        let geom = self.geometry(sheet)?.clone();
        self.edit(sheet, Recalc::No, |wb, _| {
            let id = last_id(&wb.sheets[sheet].shape_groups) + 1;
            let mut children = Vec::new();
            let mut images: Vec<(String, Vec<u8>)> = Vec::new();
            for (n, (i, item, t, r)) in list.iter().enumerate() {
                let (xml, own): (_, &[_]) = match item {
                    Item::Shape(g) => (g.grp_sp.clone(), &g.images),
                    Item::Chart(c) => {
                        let link = chart_link(wb, c);
                        // Its number in the group: the id of the group itself is the highest.
                        let k = (id as usize + 1 + n).to_string();
                        let name = format!("Chart {}", i + 1);
                        let props = [("id", k.as_str()), ("name", name.as_str())];
                        let own = &mut wb.sheets[sheet].charts[*i];
                        own.in_group = Some(ChartInGroup {
                            id: link.clone(),
                            ..ChartInGroup::default()
                        });
                        let xml = bo_xlsx::group::chart_frame(&link, &props, "<xdr:xfrm/>");
                        (xml, &[])
                    }
                };
                let mut e = shape_xml::parse(&xml).ok_or_else(missing)?;
                if !set_frame(&mut e, *r, *t) {
                    return Err(bad("the object cannot be grouped"));
                }
                children.push(e);
                for i in own {
                    if !images.contains(i) {
                        images.push(i.clone());
                    }
                }
            }
            let xfrm = corner_and_size("a:", ["off", "ext"], frame)
                .into_iter()
                .chain(corner_and_size("a:", ["chOff", "chExt"], frame))
                .collect();
            let props = [
                ("id", id.to_string()),
                ("name", format!("Group {}", id - 1)),
            ];
            let mut parts = vec![
                element(
                    "xdr:nvGrpSpPr",
                    &[],
                    vec![
                        element("xdr:cNvPr", &props, vec![]),
                        element("xdr:cNvGrpSpPr", &[], vec![]),
                    ],
                ),
                element("xdr:grpSpPr", &[], vec![element("a:xfrm", &[], xfrm)]),
            ];
            parts.append(&mut children);
            let mut group = SheetShapeGroup {
                to: Some(CellRef::default()),
                placement: (list.iter())
                    .find_map(|(_, o, ..)| match o {
                        Item::Shape(g) => Some(g.placement),
                        Item::Chart(_) => None,
                    })
                    .unwrap_or(ControlPlacement::MoveAndSize),
                key: new_key(wb),
                grp_sp: shape_xml::to_text(&element("xdr:grpSp", &[], parts)),
                images,
                ..SheetShapeGroup::default()
            };
            place_shape(&mut group, &geom, frame);
            let mut gone = Vec::new();
            for (i, o, ..) in &list {
                match o {
                    Item::Shape(_) => gone.push(*i),
                    // Its anchor goes, the chart stays in its place in the list.
                    Item::Chart(_) => {
                        let charts = &mut wb.sheets[sheet].charts;
                        let at = charts.get_mut(*i).and_then(|c| c.in_group.take());
                        let mut c = detach_chart(wb, sheet, *i).ok_or_else(missing)?;
                        c.in_group = at;
                        wb.sheets[sheet].charts.insert(*i, c);
                    }
                }
            }
            gone.sort_unstable();
            for i in gone.into_iter().rev() {
                if !bo_xlsx::group::take_shape(wb, sheet, i) {
                    return Err(missing());
                }
            }
            let ws = &mut wb.sheets[sheet];
            let key = group.key.clone();
            ws.shape_groups.push(group);
            bo_xlsx::group::link_charts(ws, &key);
            Ok(json!({ "indexes": [ws.shape_groups.len() - 1] }))
        })
    }

    /// Takes the groups among `indexes` apart: `{ indexes }` of what was in them.
    pub(super) fn ungroup_shapes(&mut self, sheet: usize, indexes: &[usize]) -> Result<Value> {
        let mut list = self.framed(sheet, indexes, 1)?;
        list.retain(|(_, g, ..)| is_group(&g.grp_sp));
        if list.is_empty() {
            return Err(bad("no group"));
        }
        let rtl = right_to_left(self.sheet(sheet)?);
        let geom = self.geometry(sheet)?.clone();
        self.edit(sheet, Recalc::No, |wb, _| {
            let mut new = Vec::new();
            let mut charts = Vec::new();
            for (i, g, _, r) in list.iter().rev() {
                let e = shape_xml::parse(&g.grp_sp).ok_or_else(missing)?;
                for (n, (mut child, b, t)) in freed(&e, *r).into_iter().enumerate() {
                    let b = if rtl { mirrored_in(b, *r) } else { b };
                    if local(&child.name) == "graphicFrame" {
                        let id = bo_xlsx::group::frame_chart(&shape_xml::to_text(&child));
                        charts.push((id.ok_or_else(missing)?, g.key.clone(), b, g.z));
                        continue;
                    }
                    if !set_frame(&mut child, b, t) {
                        return Err(bad("the group cannot be taken apart"));
                    }
                    let mut s = SheetShapeGroup {
                        // The places of the group: they keep their order there.
                        z: g.z,
                        to: Some(CellRef::default()),
                        placement: g.placement,
                        grp_sp: shape_xml::to_text(&child),
                        images: if n == 0 { g.images.clone() } else { Vec::new() },
                        ..SheetShapeGroup::default()
                    };
                    place_frame(&mut s, t.rot, &geom, b);
                    new.push(s);
                }
                if !bo_xlsx::group::take_shape(wb, sheet, *i) {
                    return Err(missing());
                }
            }
            let mut freed_charts = Vec::new();
            for (id, key, b, z) in charts {
                let own = |c: &Chart| {
                    (c.in_group.as_ref()).is_some_and(|at| at.key == key && at.id == id)
                };
                let ws = &mut wb.sheets[sheet];
                let Some(i) = ws.charts.iter().position(own) else {
                    continue;
                };
                let c = &mut ws.charts[i];
                (c.in_group, c.z) = (None, z);
                (c.anchor, c.pos, c.ext) = (ChartAnchor::TwoCell, None, None);
                place_chart(wb, sheet, i, &geom, b)?;
                freed_charts.push(i);
            }
            freed_charts.sort_unstable();
            let first = wb.sheets[sheet].shape_groups.len();
            for mut s in new {
                s.key = new_key(wb);
                let key = s.key.clone();
                let ws = &mut wb.sheets[sheet];
                ws.shape_groups.push(s);
                bo_xlsx::group::link_charts(ws, &key);
            }
            let last = wb.sheets[sheet].shape_groups.len();
            Ok(json!({ "indexes": (first..last).collect::<Vec<_>>(), "charts": freed_charts }))
        })
    }

    /// Names an object, or hides and shows objects.
    pub(super) fn set_shape_props(
        &mut self,
        sheet: usize,
        indexes: &[usize],
        name: Option<&str>,
        descr: Option<&str>,
        hidden: Option<bool>,
    ) -> Result<Value> {
        let name = name.map(str::trim);
        if name.is_some_and(str::is_empty) {
            return Err(bad("an object needs a name"));
        }
        self.framed(sheet, indexes, 1)?;
        self.edit(sheet, Recalc::No, |wb, _| {
            for &i in indexes {
                let done = bo_xlsx::group::edit_object(wb, sheet, i, &|xml| {
                    let mut e = shape_xml::parse(xml)?;
                    let p = shape_xml::props_mut(&mut e)?;
                    if let Some(n) = name {
                        set_attr(p, "name", Some(n.to_owned()));
                    }
                    if let Some(d) = descr {
                        set_attr(p, "descr", (!d.is_empty()).then(|| d.to_owned()));
                    }
                    if let Some(h) = hidden {
                        set_attr(p, "hidden", h.then(|| "1".to_owned()));
                    }
                    Some(shape_xml::to_text(&e))
                });
                if !done {
                    return Err(missing());
                }
            }
            Ok(json!({ "changed": true }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Rect, b: [f64; 4]) {
        let v = [a.x, a.y, a.w, a.h];
        assert!((0..4).all(|k| (v[k] - b[k]).abs() < 0.02), "{v:?} {b:?}");
    }

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    /// Numbers read from the reference application: a group of three, its width doubled, turned
    /// by 20°.
    #[test]
    fn a_turned_and_stretched_group_comes_apart_as_in_the_reference() {
        let sp = |x: f64, y: f64, w: f64, h: f64, rot: i32| {
            format!(
                r#"<xdr:sp><xdr:spPr><a:xfrm rot="{rot}"><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm></xdr:spPr></xdr:sp>"#,
                emu(x),
                emu(y),
                emu(w),
                emu(h)
            )
        };
        let xml = format!(
            r#"<xdr:grpSp><xdr:nvGrpSpPr/><xdr:grpSpPr><a:xfrm rot="1200000"><a:off x="0" y="0"/><a:ext cx="1" cy="1"/><a:chOff x="{}" y="{}"/><a:chExt cx="{}" cy="{}"/></a:xfrm></xdr:grpSpPr>{}{}</xdr:grpSp>"#,
            emu(20.0),
            emu(150.0),
            emu(330.0),
            emu(120.0),
            sp(20.0, 150.0, 60.0, 40.0, 0),
            sp(300.0, 220.0, 50.0, 50.0, 1_800_000),
        );
        let e = shape_xml::parse(&xml).unwrap();
        let out = freed(&e, rect(10.049_29, 206.433_3, 660.0, 120.0));
        near(out[0].1, [40.013_07, 116.500_2, 120.0, 40.0]);
        near(out[1].1, [541.192_5, 370.088_2, 100.0, 50.0]);
        assert_eq!((out[0].2.rot, out[1].2.rot), (1_200_000, 3_000_000));
    }

    #[test]
    fn objects_line_up_by_what_is_seen_of_them() {
        // An oval of 40 × 30 turned by 30° at the left edge of 20: 24.82 as in the reference.
        let oval = bounds(rect(100.0, 10.0, 40.0, 30.0), 1_800_000);
        let moves = aligned(&[rect(20.0, 80.0, 60.0, 20.0), oval], ShapeAlign::Left);
        assert!((100.0 + moves[1].0 - 24.820_55).abs() < 0.001, "{moves:?}");
        let row = [
            rect(0.0, 0.0, 10.0, 5.0),
            rect(90.0, 0.0, 10.0, 5.0),
            rect(20.0, 0.0, 30.0, 5.0),
        ];
        let moves = aligned(&row, ShapeAlign::DistributeH);
        assert_eq!(moves[0].0, 0.0);
        assert_eq!(moves[1].0, 0.0);
        assert!((moves[2].0 - 15.0).abs() < 1e-9);
        let down = aligned(&row, ShapeAlign::Bottom);
        assert!(down.iter().all(|m| m.1 == 0.0));
    }
}
