//! Draw tab of BlueSheet (CORE-INK-001): hand drawing over the cells. Every stroke is an object
//! of its own ([`bo_xlsx::ink`]), so that selecting, moving, turning, copying and undoing it work
//! as for any shape; the InkML, the erasers and the shape recogniser are those of BlueSlide.
//!
//! Points come and go as the view shows them. Inside, ink is worked on in points of the sheet
//! that run to the right: on a sheet whose columns run from the right they are negative.

use super::cmd::Recalc;
use super::shape_arrange::{frame_of, place_frame, turn, Turn};
use super::shapes_cmd::{shape_name, DrawingView};
use super::shapes_copy::{last_id, new_key};
use super::smartart_cmd::image_bytes;
use super::{SheetEngine, ViewRequest};
use crate::slide_edit::ink::{tip_parts, InkStrokeIn, InkStrokeOut};
use crate::slide_edit::ink_recognize::{self as rec, Fit, Pt, Recognized, ShapeKind};
use crate::{EngineError, Result};
use bo_drawingml::ink::{tips, EraseMode, InkDoc, NewStroke, Placement, Tip, TipAt, Trace};
use bo_model::sheet::{CellRef, ControlPlacement, SheetShapeGroup, Workbook};
use bo_render::{push_ink, Command, Paint, Rgba};
use bo_sheet::geometry::{Rect, SheetGeometry};
use bo_sheet::viewport::right_to_left;
use bo_xlsx::ink;
use serde::Serialize;
use serde_json::{json, Value};
use std::fmt::Write as _;

/// EMU per point.
const EMU_PT: f64 = 12_700.0;

/// `commands` of the object `xml`, one freeform after another, with the colour of its
/// highlighters multiplied with the cells below, as the ink itself says.
pub(super) fn blended(wb: &Workbook, xml: &str, commands: Vec<Command>) -> Vec<Command> {
    let Some(doc) = ink::part_of(xml)
        .and_then(|part| image_bytes(wb, part))
        .and_then(InkDoc::parse)
    else {
        return commands;
    };
    let mut looks = ink::multiplies(&doc).into_iter();
    let mut out = Vec::with_capacity(commands.len());
    for c in commands {
        match c {
            Command::Path {
                segs,
                fill: Some(Paint::Solid { color }),
                stroke: None,
            } => {
                let multiply = looks.next().flatten();
                let Rgba(r, g, b, a) = color;
                push_ink(&mut out, segs, [r, g, b], f64::from(a) / 255.0, multiply);
            }
            c => out.push(c),
        }
    }
    out
}

fn bad(msg: &str) -> EngineError {
    EngineError::Sheet(msg.into())
}

/// An ink object in view, in points of the view.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct InkObjectOut {
    /// Its number in the sheet's list of shapes.
    id: usize,
    name: String,
    /// Frame before turning, `[x, y, w, h]`.
    rect: [f64; 4],
    strokes: Vec<InkStrokeOut>,
}

/// An ink object of a sheet.
struct Obj {
    index: usize,
    shape: SheetShapeGroup,
    doc: InkDoc,
    traces: Vec<Trace>,
    place: Placement,
    turn: Turn,
    /// Its frame before turning, in points that run to the right.
    rect: Rect,
}

impl Obj {
    fn center(&self) -> Pt {
        let r = self.rect;
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    }

    /// A point of the frame where the object shows it (§20.1.7.6 xfrm: flipped, then turned).
    fn map(&self, x: f64, y: f64) -> Pt {
        let c = self.center();
        let (mut dx, mut dy) = (x - self.rect.w / 2.0, y - self.rect.h / 2.0);
        if self.turn.flip_h {
            dx = -dx;
        }
        if self.turn.flip_v {
            dy = -dy;
        }
        // 60 000ths of a degree (§20.1.10.3 ST_Angle).
        let (s, k) = (f64::from(self.turn.rot) / 60_000.0).to_radians().sin_cos();
        (c.0 + dx * k - dy * s, c.1 + dx * s + dy * k)
    }

    fn tips(&self, t: &Trace) -> Vec<TipAt> {
        let mut list = tips(t, &self.place);
        for p in &mut list {
            (p.x, p.y) = self.map(p.x, p.y);
        }
        list
    }

    /// The frame of `doc`, what is left of the ink, which stays where it is.
    fn rest(&self, doc: &InkDoc) -> Option<Rect> {
        let (np, size) = Placement::natural(&doc.traces())?;
        let s = self.place.scale;
        let (w, h) = (size.0 * s.0, size.1 * s.1);
        let left = (np.min.0 - self.place.min.0) * s.0;
        let top = (np.min.1 - self.place.min.1) * s.1;
        // It turns about its own centre.
        let c = self.map(left + w / 2.0, top + h / 2.0);
        Some(Rect {
            x: c.0 - w / 2.0,
            y: c.1 - h / 2.0,
            w,
            h,
        })
    }
}

/// Box `r` between points of the sheet and points that run to the right (either way).
fn mirrored(rtl: bool, r: Rect) -> Rect {
    if rtl {
        Rect { x: -r.x - r.w, ..r }
    } else {
        r
    }
}

/// A free name for an ink part.
fn free_name(wb: &Workbook) -> String {
    (1..=usize::MAX)
        .map(ink::ink_name)
        .find(|n| image_bytes(wb, n).is_none())
        .unwrap_or_default()
}

#[allow(clippy::cast_possible_truncation)]
fn emu(pt: f64) -> i64 {
    (pt * EMU_PT).round() as i64
}

/// Colour, width (points) and opacity a converted shape is drawn with.
struct Pen {
    color: String,
    width: f64,
    opacity: f64,
}

/// The shape a stroke was recognised as (§20.1.9.18 prstGeom without fill, the outline in the
/// colour and width of the pen), with its frame before turning.
fn shape_of(r: &Recognized, pen: &Pen, id: u32, name: &str) -> (String, i32, Rect) {
    let (mut turn, mut heads, mut adjust) = (String::new(), String::new(), String::new());
    let (rect, rot) = match r.fit {
        Fit::Line {
            from,
            to,
            head_from,
            head_to,
        } => {
            if to.0 < from.0 {
                turn.push_str(r#" flipH="1""#);
            }
            if to.1 < from.1 {
                turn.push_str(r#" flipV="1""#);
            }
            // §20.1.8.38 headEnd, §20.1.8.57 tailEnd.
            if head_from {
                heads.push_str(r#"<a:headEnd type="triangle"/>"#);
            }
            if head_to {
                heads.push_str(r#"<a:tailEnd type="triangle"/>"#);
            }
            let rect = Rect {
                x: from.0.min(to.0),
                y: from.1.min(to.1),
                w: (to.0 - from.0).abs(),
                h: (to.1 - from.1).abs(),
            };
            (rect, 0)
        }
        Fit::Frame {
            center,
            w,
            h,
            rot,
            adj,
        } => {
            if let Some(a) = adj {
                #[allow(clippy::cast_possible_truncation)]
                let v = (a.clamp(0.0, 1.0) * 100_000.0).round() as i64;
                adjust = format!(r#"<a:gd name="adj" fmla="val {v}"/>"#);
            }
            #[allow(clippy::cast_possible_truncation)]
            let rot = (rot.rem_euclid(360.0) * 60_000.0).round() as i32 % 21_600_000;
            if rot != 0 {
                let _ = write!(turn, r#" rot="{rot}""#);
            }
            let (w, h) = (w.max(1.0), h.max(1.0));
            let rect = Rect {
                x: center.0 - w / 2.0,
                y: center.1 - h / 2.0,
                w,
                h,
            };
            (rect, rot)
        }
    };
    let alpha = if pen.opacity < 1.0 {
        #[allow(clippy::cast_possible_truncation)]
        let v = (pen.opacity * 100_000.0).round() as i64;
        format!(r#"<a:alpha val="{v}"/>"#)
    } else {
        String::new()
    };
    // Hundredths of a point: InkML stores widths in its own units.
    let width = emu((pen.width.clamp(0.25, 200.0) * 100.0).round() / 100.0);
    let color = bo_opc::xml::escape(pen.color.trim_start_matches('#'));
    let line = matches!(r.kind, ShapeKind::Line | ShapeKind::Arrow);
    let (tag, nv, own) = if line {
        ("cxnSp", "nvCxnSpPr", "cNvCxnSpPr")
    } else {
        ("sp", "nvSpPr", "cNvSpPr")
    };
    let link = if line { "" } else { r#" textlink="""# };
    let name = bo_opc::xml::escape(name);
    let xml = format!(
        concat!(
            r#"<xdr:{tag} macro=""{link}><xdr:{nv}><xdr:cNvPr id="{id}" name="{name}"/><xdr:{own}/></xdr:{nv}>"#,
            r#"<xdr:spPr><a:xfrm{turn}><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>"#,
            r#"<a:prstGeom prst="{preset}"><a:avLst>{adjust}</a:avLst></a:prstGeom><a:noFill/>"#,
            r#"<a:ln w="{width}" cap="rnd"><a:solidFill><a:srgbClr val="{color}">{alpha}</a:srgbClr></a:solidFill><a:round/>{heads}</a:ln></xdr:spPr></xdr:{tag}>"#
        ),
        tag = tag,
        link = link,
        nv = nv,
        id = id,
        name = name,
        own = own,
        turn = turn,
        x = emu(rect.x),
        y = emu(rect.y),
        cx = emu(rect.w),
        cy = emu(rect.h),
        preset = r.kind.preset(),
        adjust = adjust,
        width = width,
        color = color,
        alpha = alpha,
        heads = heads,
    );
    (xml, rot, rect)
}

/// A new object at `rect` (points of the sheet).
fn placed(
    wb: &Workbook,
    geom: &SheetGeometry,
    xml: String,
    rot: i32,
    rect: Rect,
    images: Vec<(String, Vec<u8>)>,
) -> SheetShapeGroup {
    let mut g = SheetShapeGroup {
        to: Some(CellRef::default()),
        // As the reference anchors ink: it moves with the cells and keeps its size.
        placement: ControlPlacement::Move,
        key: new_key(wb),
        grp_sp: xml,
        images,
        ..SheetShapeGroup::default()
    };
    place_frame(&mut g, rot, geom, rect);
    g
}

/// The object of the model for `doc` at `rect` (points of the sheet) and its new part.
fn ink_object(
    wb: &Workbook,
    doc: &InkDoc,
    (id, name): (&str, &str),
    turn: Turn,
    r: Rect,
) -> Option<(String, (String, Vec<u8>))> {
    let part = free_name(wb);
    let rot = turn.rot.to_string();
    let mut how = Vec::new();
    if turn.rot != 0 {
        how.push(("rot", rot.as_str()));
    }
    if turn.flip_h {
        how.push(("flipH", "1"));
    }
    if turn.flip_v {
        how.push(("flipV", "1"));
    }
    let props = [("id", id), ("name", name)];
    let xml = ink::object(doc, &part, &props, &how, (r.x, r.y, r.w, r.h))?;
    Some((xml, (part, doc.to_bytes())))
}

/// Puts `new` in the place of object `index`, or takes the object out.
fn replace(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    new: Option<SheetShapeGroup>,
) -> Result<()> {
    if !bo_xlsx::group::remove_shape(wb, sheet, index) {
        return Err(bad("no such object"));
    }
    if let Some(g) = new {
        wb.sheets[sheet].shape_groups.insert(index, g);
    }
    Ok(())
}

/// An ink object, what is left of its ink and the shapes that come in its place.
type Changed<'a> = (&'a Obj, InkDoc, Vec<(Recognized, Pen)>);

impl SheetEngine {
    fn ink_objects(&mut self, sheet: usize) -> Result<Vec<Obj>> {
        let rtl = right_to_left(self.sheet(sheet)?);
        let geom = self.geometry(sheet)?.clone();
        let wb = self.wb.as_deref().ok_or(EngineError::NoDocument)?;
        let ws = wb.sheets.get(sheet).ok_or_else(|| bad("no such sheet"))?;
        let found = ws.shape_groups.iter().enumerate().filter_map(|(index, g)| {
            let doc = InkDoc::parse(image_bytes(wb, ink::part_of(&g.grp_sp)?)?)?;
            if g.hidden {
                return None;
            }
            let traces = doc.traces();
            let turn = turn(&g.grp_sp);
            let rect = mirrored(rtl, frame_of(g, turn.rot, &geom));
            Some(Obj {
                index,
                place: Placement::fit(&traces, rect.w, rect.h)?,
                shape: g.clone(),
                doc,
                traces,
                turn,
                rect,
            })
        });
        Ok(found.collect())
    }

    /// Points of `view` as points that run to the right; what leaves the cells goes on from where
    /// it was over them.
    fn ink_points(
        &mut self,
        sheet: usize,
        view: Option<DrawingView>,
        points: &[[f64; 2]],
    ) -> Result<Vec<[f64; 2]>> {
        let sane = |v: &f64| v.is_finite() && v.abs() < 1e7;
        if points.is_empty() || points.len() > 100_000 || !points.iter().flatten().all(sane) {
            return Err(bad("badInk"));
        }
        let Some(view) = view else {
            return Ok(points.to_vec());
        };
        let rtl = right_to_left(self.sheet(sheet)?);
        // From the view to the sheet, where the first point over the cells is.
        let mut by = None;
        for p in points {
            if let Ok((x, y)) = self.under(sheet, view, p[0], p[1]) {
                let x = if rtl { -x } else { x };
                by = Some((x - p[0], y - p[1]));
                break;
            }
        }
        let (dx, dy) = by.ok_or_else(|| bad("not over the cells"))?;
        Ok(points.iter().map(|p| [p[0] + dx, p[1] + dy]).collect())
    }

    /// The ink of a sheet that `view` shows: `{ objects, hidden }`.
    pub(super) fn ink_list(&mut self, sheet: usize, view: Option<DrawingView>) -> Result<Value> {
        let mut out = Vec::new();
        for o in self.ink_objects(sheet)? {
            // How far the view is from the sheet there.
            let (dx, dy) = match view {
                None => (0.0, 0.0),
                Some(v) => {
                    let (layout, geom) = self.layout(&ViewRequest {
                        sheet,
                        scroll_x: v.scroll_x,
                        scroll_y: v.scroll_y,
                        width: v.width,
                        height: v.height,
                    })?;
                    let b = frame_of(&o.shape, o.turn.rot, geom);
                    let from = o.shape.from;
                    let Some(at) = layout.box_screen_rect(from.row, from.col, b) else {
                        continue;
                    };
                    (at.x - o.rect.x, at.y - o.rect.y)
                }
            };
            let strokes = o
                .traces
                .iter()
                .map(|t| InkStrokeOut {
                    points: (o.tips(t).iter())
                        .map(|p| [p.x + dx, p.y + dy, 2.0 * p.rx.max(p.ry)])
                        .collect(),
                    times: t.samples.iter().map(|s| s.t).collect(),
                    color: t.brush.hex(),
                    opacity: t.brush.opacity(),
                    highlighter: t.brush.is_highlighter(),
                    rect_tip: t.brush.tip == Tip::Rectangle,
                    tip: tip_parts(&t.brush, o.tips(t).first().map(|p| (p.rx, p.ry))),
                })
                .collect();
            out.push(InkObjectOut {
                id: o.index,
                name: shape_name(&o.shape.grp_sp).unwrap_or_default(),
                rect: [o.rect.x + dx, o.rect.y + dy, o.rect.w, o.rect.h],
                strokes,
            });
        }
        Ok(json!({ "objects": out, "hidden": self.ink_hidden }))
    }

    /// Draws a stroke over the cells: `{ index }`; with `auto` the shape it looks like, if it
    /// does: `{ index, shape }`.
    pub(super) fn add_ink(
        &mut self,
        sheet: usize,
        view: Option<DrawingView>,
        stroke: &InkStrokeIn,
        name: &str,
        auto: Option<&str>,
    ) -> Result<Value> {
        let points = self.ink_points(sheet, view, &stroke.points)?;
        if !stroke.width.is_finite() {
            return Err(bad("badInk"));
        }
        let rtl = right_to_left(self.sheet(sheet)?);
        let geom = self.geometry(sheet)?.clone();
        // Nothing stands left of the first column or above the first row.
        let inside = |r: Rect| {
            let r = mirrored(rtl, r);
            Rect {
                x: r.x.max(0.0),
                y: r.y.max(0.0),
                ..r
            }
        };
        let width = stroke.width.clamp(0.1, 200.0);
        let seen = auto.filter(|_| !stroke.highlighter).and_then(|base| {
            let pts: Vec<Pt> = points.iter().map(|p| (p[0], p[1])).collect();
            Some((base, rec::recognize_stroke(&pts)?))
        });
        if let Some((base, found)) = seen {
            return self.edit(sheet, Recalc::No, |wb, _| {
                let id = last_id(&wb.sheets[sheet].shape_groups) + 1;
                let pen = Pen {
                    color: stroke.color.clone(),
                    width,
                    opacity: 1.0,
                };
                let (xml, rot, r) = shape_of(&found, &pen, id, &format!("{base} {}", id - 1));
                let g = placed(wb, &geom, xml, rot, inside(r), Vec::new());
                let list = &mut wb.sheets[sheet].shape_groups;
                list.push(g);
                Ok(json!({ "index": list.len() - 1, "shape": found.kind }))
            });
        }
        let doc = InkDoc::from_strokes(&[NewStroke {
            points,
            pressure: stroke.pressure.clone(),
            times: stroke.times.clone(),
            color: stroke.color.clone(),
            width,
            highlighter: stroke.highlighter,
        }]);
        let (p, size) = Placement::natural(&doc.traces()).ok_or_else(|| bad("badInk"))?;
        let rect = inside(Rect {
            x: p.min.0,
            y: p.min.1,
            w: size.0,
            h: size.1,
        });
        self.edit(sheet, Recalc::No, |wb, _| {
            let id = last_id(&wb.sheets[sheet].shape_groups) + 1;
            let name = format!("{name} {}", id - 1);
            let own = (id.to_string(), name);
            let (xml, part) = ink_object(wb, &doc, (&own.0, &own.1), Turn::default(), rect)
                .ok_or_else(|| bad("badInk"))?;
            let g = placed(wb, &geom, xml, 0, rect, vec![part]);
            let list = &mut wb.sheets[sheet].shape_groups;
            list.push(g);
            Ok(json!({ "index": list.len() - 1 }))
        })
    }

    /// Writes the ink that changed: what is left of each object (`None`: nothing) and the shapes
    /// that come in its place (element, turn and frame).
    fn put_ink(&mut self, sheet: usize, changed: Vec<Changed<'_>>, name: &str) -> Result<()> {
        let rtl = right_to_left(self.sheet(sheet)?);
        let geom = self.geometry(sheet)?.clone();
        self.edit(sheet, Recalc::No, |wb, _| {
            // From the last one: the numbers of the others stay.
            let mut changed = changed;
            changed.sort_by_key(|(o, ..)| std::cmp::Reverse(o.index));
            for (o, doc, shapes) in changed {
                let rest = o.rest(&doc).map(|r| mirrored(rtl, r));
                let id = shape_id(&o.shape.grp_sp).unwrap_or_default();
                let own = shape_name(&o.shape.grp_sp).unwrap_or_default();
                let left = rest.and_then(|r| {
                    let (xml, part) = ink_object(wb, &doc, (&id, &own), o.turn, r)?;
                    let mut g = placed(wb, &geom, xml, o.turn.rot, r, vec![part]);
                    g.z = o.shape.z;
                    g.placement = o.shape.placement;
                    Some(g)
                });
                let mut at = o.index + usize::from(left.is_some());
                replace(wb, sheet, o.index, left)?;
                for (found, pen) in shapes {
                    let id = last_id(&wb.sheets[sheet].shape_groups) + 1;
                    let (xml, rot, r) = shape_of(&found, &pen, id, &format!("{name} {}", id - 1));
                    let mut g = placed(wb, &geom, xml, rot, mirrored(rtl, r), Vec::new());
                    g.z = o.shape.z;
                    let list = &mut wb.sheets[sheet].shape_groups;
                    at = at.min(list.len());
                    list.insert(at, g);
                    at += 1;
                }
            }
            Ok(json!({}))
        })?;
        Ok(())
    }

    /// Erases along a path: `{ changed }`.
    pub(super) fn erase_ink(
        &mut self,
        sheet: usize,
        view: Option<DrawingView>,
        points: &[[f64; 2]],
        radius: f64,
        mode: EraseMode,
    ) -> Result<Value> {
        let path: Vec<Pt> = (self.ink_points(sheet, view, points)?.iter())
            .map(|p| (p[0], p[1]))
            .collect();
        let radius = if radius.is_finite() {
            radius.clamp(0.0, 500.0)
        } else {
            0.0
        };
        let objects = self.ink_objects(sheet)?;
        let changed: Vec<_> = objects
            .iter()
            .filter_map(|o| {
                let tips: Vec<Vec<TipAt>> = o.traces.iter().map(|t| o.tips(t)).collect();
                let doc = o.doc.erased(&tips, &path, radius, mode)?;
                Some((o, doc, Vec::new()))
            })
            .collect();
        if changed.is_empty() {
            return Ok(json!({ "changed": false }));
        }
        self.put_ink(sheet, changed, "")?;
        Ok(json!({ "changed": true }))
    }

    /// Deletes all ink of a sheet: `{ count }`.
    pub(super) fn delete_ink(&mut self, sheet: usize) -> Result<Value> {
        let list = &self.sheet(sheet)?.shape_groups;
        let gone: Vec<usize> = (list.iter().enumerate())
            .filter(|(_, g)| ink::part_of(&g.grp_sp).is_some())
            .map(|(i, _)| i)
            .collect();
        if gone.is_empty() {
            return Ok(json!({ "count": 0 }));
        }
        self.edit(sheet, Recalc::No, |wb, _| {
            for &i in gone.iter().rev() {
                replace(wb, sheet, i, None)?;
            }
            Ok(json!({ "count": gone.len() }))
        })
    }

    /// Turns the strokes of objects `indexes` (none: of all) that look like a shape into it:
    /// `{ shapes, kept }`.
    pub(super) fn ink_to_shapes(
        &mut self,
        sheet: usize,
        indexes: &[usize],
        name: &str,
    ) -> Result<Value> {
        let mut objects = self.ink_objects(sheet)?;
        objects.retain(|o| indexes.is_empty() || indexes.contains(&o.index));
        let mut refs = Vec::new();
        let mut kept = 0;
        for (oi, o) in objects.iter().enumerate() {
            for (ti, t) in o.traces.iter().enumerate() {
                if t.brush.is_highlighter() {
                    kept += 1;
                } else {
                    refs.push((oi, ti));
                }
            }
        }
        let pts: Vec<Vec<Pt>> = refs
            .iter()
            .map(|&(o, t)| {
                let o = &objects[o];
                o.tips(&o.traces[t]).iter().map(|p| (p.x, p.y)).collect()
            })
            .collect();
        let units = rec::recognize_strokes(&pts);
        kept += refs.len() - units.iter().map(|u| u.strokes.len()).sum::<usize>();
        let mut gone: Vec<Vec<usize>> = vec![Vec::new(); objects.len()];
        let mut made: Vec<Vec<(Recognized, Pen)>> = objects.iter().map(|_| Vec::new()).collect();
        let mut shapes = Vec::new();
        for u in units {
            // The first stroke (the shaft of an arrow) gives the pen and the place.
            let Some(&(oi, ti)) = u.strokes.first().and_then(|&i| refs.get(i)) else {
                continue;
            };
            let o = &objects[oi];
            let brush = &o.traces[ti].brush;
            shapes.push(u.rec.kind);
            let pen = Pen {
                color: brush.hex(),
                width: brush.width * o.place.pen.0.midpoint(o.place.pen.1),
                opacity: brush.opacity(),
            };
            made[oi].push((u.rec, pen));
            for &(o, t) in u.strokes.iter().filter_map(|&i| refs.get(i)) {
                gone[o].push(t);
            }
        }
        let changed: Vec<_> = objects
            .iter()
            .zip(gone)
            .zip(made)
            .filter(|((_, g), _)| !g.is_empty())
            .map(|((o, mut g), made)| {
                g.sort_unstable();
                g.dedup();
                let mut doc = o.doc.clone();
                doc.remove_traces(&g);
                (o, doc, made)
            })
            .collect();
        if !changed.is_empty() {
            self.put_ink(sheet, changed, name)?;
        }
        Ok(json!({ "shapes": shapes, "kept": kept }))
    }

    /// Hides the ink of the workbook or shows it again: a view setting, not saved.
    pub(super) fn hide_ink(&mut self, hidden: bool) -> Value {
        self.ink_hidden = hidden;
        json!({ "hidden": hidden })
    }
}

/// `cNvPr@id` of the object `xml` of the model.
fn shape_id(xml: &str) -> Option<String> {
    let at = xml.find("cNvPr id=\"")? + "cNvPr id=\"".len();
    Some(xml[at..at + xml[at..].find('"')?].to_owned())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn engine() -> SheetEngine {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("ink.xlsx").unwrap();
        e
    }

    fn run(e: &mut SheetEngine, cmd: &Value) -> Value {
        serde_json::from_str(&e.exec_json(&cmd.to_string()).unwrap()).unwrap()
    }

    fn line(y: f64) -> Value {
        json!({ "points": [[100.0, y], [150.0, y], [200.0, y]], "color": "E71224", "width": 2.0 })
    }

    fn draw(e: &mut SheetEngine, stroke: &Value) -> Value {
        run(
            e,
            &json!({ "cmd": "addInk", "sheet": 0, "stroke": stroke, "name": "Ink" }),
        )
    }

    fn ink(e: &mut SheetEngine) -> Vec<Value> {
        let v = run(e, &json!({ "cmd": "ink", "sheet": 0 }));
        v["objects"].as_array().unwrap().clone()
    }

    fn save(e: &mut SheetEngine) -> bo_opc::Package {
        let bytes = e.save("xlsx", 0).unwrap();
        bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap()
    }

    fn part(pkg: &bo_opc::Package, name: &str) -> String {
        String::from_utf8(pkg.part(name).unwrap().data.clone()).unwrap()
    }

    #[test]
    fn a_stroke_goes_into_the_file_and_comes_back() {
        let mut e = engine();
        draw(&mut e, &line(50.0));
        let pkg = save(&mut e);
        let xml = part(&pkg, "/xl/drawings/drawing1.xml");
        assert!(xml.contains("<xdr:contentPart "), "{xml}");
        assert!(xml.contains(r#"Requires="xdr14""#), "{xml}");
        let rels = part(&pkg, "/xl/drawings/_rels/drawing1.xml.rels");
        assert!(rels.contains("relationships/customXml"), "{rels}");
        assert!(part(&pkg, "/xl/ink/ink1.xml").contains("E71224"));

        let bytes = e.save("xlsx", 0).unwrap();
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&bytes, "ink.xlsx").unwrap();
        let list = ink(&mut back);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["name"], "Ink 1");
        let p = &list[0]["strokes"][0]["points"][1];
        assert!((p[0].as_f64().unwrap() - 150.0).abs() < 0.1, "{p}");
        assert!((p[1].as_f64().unwrap() - 50.0).abs() < 0.1, "{p}");

        // Renamed, the ink is still ink; erased, nothing of it is in the file.
        run(
            &mut back,
            &json!({ "cmd": "setShapeProps", "sheet": 0, "indexes": [0], "name": "Mark" }),
        );
        assert_eq!(ink(&mut back)[0]["name"], "Mark");
        let pkg = save(&mut back);
        assert!(part(&pkg, "/xl/drawings/drawing1.xml").contains(r#"name="Mark""#));
        back.undo().unwrap();
        run(
            &mut back,
            &json!({ "cmd": "eraseInk", "sheet": 0, "points": [[150.0, 40.0], [150.0, 60.0]], "radius": 4.0 }),
        );
        assert_eq!(ink(&mut back).len(), 0);
        let pkg = save(&mut back);
        assert!(pkg.part("/xl/ink/ink1.xml").is_none());
        back.undo().unwrap();
        assert_eq!(ink(&mut back).len(), 1);
    }

    #[test]
    fn the_frame_is_the_box_of_the_points_and_the_pen_keeps_its_width() {
        let mut e = engine();
        draw(
            &mut e,
            &json!({ "points": [[100.0, 50.0], [200.0, 80.0]], "color": "FFE600", "width": 14.0 }),
        );
        let o = &ink(&mut e)[0];
        for (i, v) in [100.0, 50.0, 100.0, 30.0].iter().enumerate() {
            assert!((o["rect"][i].as_f64().unwrap() - v).abs() < 0.1, "{o}");
        }
        run(
            &mut e,
            &json!({ "cmd": "moveShape", "sheet": 0, "index": 0, "size": [100.0, 0.0] }),
        );
        let p = &ink(&mut e)[0]["strokes"][0]["points"][1];
        assert!((p[0].as_f64().unwrap() - 300.0).abs() < 0.1, "{p}");
        assert!((p[2].as_f64().unwrap() - 14.0).abs() < 0.1, "{p}");
    }

    #[test]
    fn a_highlighter_multiplies_on_the_screen_and_in_a_pdf() {
        let blends = |e: &mut SheetEngine| {
            e.refresh_drawings();
            let all = e.drawings.values().flat_map(|d| &d.commands);
            all.filter(|c| matches!(c, Command::PushGroup { blend: Some(_), .. }))
                .count()
        };
        let mut e = engine();
        draw(&mut e, &line(50.0));
        assert_eq!(blends(&mut e), 0);
        draw(
            &mut e,
            &json!({ "points": [[100.0, 90.0], [200.0, 90.0]], "color": "FFE600", "width": 14.0, "highlighter": true }),
        );
        assert_eq!(blends(&mut e), 1);
        // Where nothing blends (the fallback of the file) it is a half opaque shape.
        let xml = part(&save(&mut e), "/xl/drawings/drawing1.xml");
        assert!(xml.contains("<a:alpha "), "{xml}");
        let bytes = e.export_pdf().unwrap();
        let has = |w: &[u8]| bytes.windows(w.len()).any(|x| x == w);
        assert!(has(b"/BM /Multiply") || has(b"/BM/Multiply"));
    }

    #[test]
    fn a_point_eraser_leaves_the_rest_where_it_was() {
        let mut e = engine();
        let points: Vec<[f64; 2]> = (0..=40)
            .map(|i| [100.0 + f64::from(i) * 5.0, 50.0])
            .collect();
        draw(
            &mut e,
            &json!({ "points": points, "color": "000000", "width": 1.0 }),
        );
        let cmd = json!({ "cmd": "eraseInk", "sheet": 0, "points": [[110.0, 50.0]], "radius": 12.0, "mode": "point" });
        assert_eq!(run(&mut e, &cmd)["changed"], true);
        let list = ink(&mut e);
        let kept = list[0]["strokes"][0]["points"].as_array().unwrap();
        assert!(
            (kept[0][0].as_f64().unwrap() - 125.0).abs() < 0.1,
            "{kept:?}"
        );
        assert!((kept.last().unwrap()[0].as_f64().unwrap() - 300.0).abs() < 0.1);
        let far =
            json!({ "cmd": "eraseInk", "sheet": 0, "points": [[10.0, 200.0]], "radius": 4.0 });
        assert_eq!(run(&mut e, &far)["changed"], false);
    }

    #[test]
    fn ink_becomes_the_shape_it_looks_like() {
        let mut e = engine();
        let ring: Vec<[f64; 2]> = (0..=48)
            .map(|i| {
                let a = f64::from(i) * std::f64::consts::TAU / 48.0;
                [200.0 + 40.0 * a.cos(), 120.0 + 40.0 * a.sin()]
            })
            .collect();
        draw(
            &mut e,
            &json!({ "points": ring, "color": "0000FF", "width": 1.5 }),
        );
        let r = run(
            &mut e,
            &json!({ "cmd": "inkToShapes", "sheet": 0, "name": "Shape" }),
        );
        assert_eq!(r["shapes"], json!(["circle"]));
        assert_eq!(ink(&mut e).len(), 0);
        let xml = part(&save(&mut e), "/xl/drawings/drawing1.xml");
        assert!(xml.contains(r#"prst="ellipse""#), "{xml}");
        assert!(!xml.contains("contentPart"), "{xml}");
        e.undo().unwrap();
        assert_eq!(ink(&mut e).len(), 1);

        let r = run(
            &mut e,
            &json!({ "cmd": "addInk", "sheet": 0, "stroke": line(20.0), "name": "Ink", "autoShape": "Line" }),
        );
        assert_eq!(r["shape"], "line");
        assert_eq!(ink(&mut e).len(), 1);
    }

    #[test]
    fn hidden_ink_is_not_drawn_and_all_of_it_can_go() {
        let mut e = engine();
        for y in [50.0, 80.0] {
            draw(&mut e, &line(y));
        }
        let view = ViewRequest {
            sheet: 0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            width: 500.0,
            height: 300.0,
        };
        let shown = e.render(&view).unwrap().commands.len();
        run(&mut e, &json!({ "cmd": "hideInk", "hidden": true }));
        assert!(e.render(&view).unwrap().commands.len() < shown);
        run(&mut e, &json!({ "cmd": "hideInk", "hidden": false }));
        assert_eq!(e.render(&view).unwrap().commands.len(), shown);
        let r = run(&mut e, &json!({ "cmd": "deleteInk", "sheet": 0 }));
        assert_eq!(r["count"], 2);
        e.undo().unwrap();
        assert_eq!(ink(&mut e).len(), 2);
    }

    #[test]
    fn ink_stays_under_the_pen_on_a_sheet_from_right_to_left() {
        let mut e = engine();
        e.wb.as_deref_mut().unwrap().sheets[0].views = vec![bo_model::sheet::SheetView {
            right_to_left: true,
            ..Default::default()
        }];
        let view = json!({ "scrollX": 0.0, "scrollY": 0.0, "width": 500.0, "height": 300.0 });
        run(
            &mut e,
            &json!({ "cmd": "addInk", "sheet": 0, "view": view, "stroke": line(100.0), "name": "Ink" }),
        );
        let v = run(&mut e, &json!({ "cmd": "ink", "sheet": 0, "view": view }));
        let p = &v["objects"][0]["strokes"][0]["points"];
        assert!((p[0][0].as_f64().unwrap() - 100.0).abs() < 0.1, "{p}");
        assert!((p[2][0].as_f64().unwrap() - 200.0).abs() < 0.1, "{p}");
        assert!((p[0][1].as_f64().unwrap() - 100.0).abs() < 0.1, "{p}");
    }
}
