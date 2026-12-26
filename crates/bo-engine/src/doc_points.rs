//! Edit Points of a document's shape and Edit Wrap Points of a floating object: the outline of
//! the object at the selection as points of the page, and one change of it.
//!
//! JSON commands (through `Engine::command_json`), `of`: `outline` or `wrap`:
//! - `{"cmd":"drawingPoints","of":…[,"edit":…]}` answers `{"drawingPoints":{"page":…,"paths":…}}`
//!   ([`crate::point_edit::PathOut`]) or `null`; with an `edit`, the outline after it, the
//!   document unchanged (what a drag shows);
//! - `{"cmd":"editDrawingPoint","of":…,"edit":…}` changes it, one undo step. A preset shape
//!   becomes a freeform (ECMA-376 Part 1, §20.1.9.8 custGeom); the wrap polygon (§20.4.2.16)
//!   has straight sides only, and an object without one gets it with tight wrapping.
//!
//! `edit` is [`crate::point_edit::PointEdit`], the one of slides.

use crate::doc_drawing_layout::{follow_outline, outline_polygon};
use crate::point_edit::{self, Edited, Frame, PathOut, PointEdit};
use crate::Result;
use bo_model::slide::{CustomGeometry, GeomPath, Geometry, Guide, PathCommand};
use bo_model::{Emu, Image, Wrap};
use serde::Deserialize;
use serde_json::{json, Value};

/// Side of the square of a wrap polygon (§20.4.2.16).
const UNITS: i64 = 21_600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Of {
    Outline,
    Wrap,
}

type Refused<T> = std::result::Result<T, String>;

/// The geometry of a document's shape.
pub(crate) fn geometry_of(sh: &bo_model::Shape) -> Geometry {
    let custom = sh
        .style
        .as_deref()
        .and_then(|s| s.cust_geom.as_deref())
        .and_then(|xml| {
            let doc = format!(
                "<w xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">{xml}</w>"
            );
            let root = bo_drawingml::dom::parse(doc.as_bytes(), "custGeom").ok()?;
            let el = root.elements().next()?;
            Some(bo_drawingml::props::parse_cust_geom(el))
        });
    match custom {
        Some(c) => Geometry::Custom(c),
        None => Geometry::Preset {
            name: sh.preset.clone(),
            av: sh
                .adjust
                .iter()
                .map(|(n, v)| Guide {
                    name: n.clone(),
                    fmla: format!("val {v}"),
                })
                .collect(),
        },
    }
}

/// Where the shape `img`, laid out at `[x, y, w, h]`, is on its page (§20.1.7.6 xfrm: the flips,
/// then the turn about the centre).
fn frame_of(img: &Image, [x, y, w, h]: [f32; 4]) -> Frame<'static> {
    let [x, y, w, h] = [x, y, w, h].map(f64::from);
    let (fh, fv) = img
        .shape
        .as_ref()
        .map_or((false, false), |s| (s.flip_h, s.flip_v));
    let (sin, cos) = (f64::from(img.rotation) / 60_000.0).to_radians().sin_cos();
    Frame {
        w,
        h,
        to_page: Box::new(move |a, b| {
            let (dx, dy) = (
                if fh { w / 2.0 - a } else { a - w / 2.0 },
                if fv { h / 2.0 - b } else { b - h / 2.0 },
            );
            (
                x + w / 2.0 + dx * cos - dy * sin,
                y + h / 2.0 + dx * sin + dy * cos,
            )
        }),
        to_local: Box::new(move |a, b| {
            let (dx, dy) = (a - x - w / 2.0, b - y - h / 2.0);
            let (u, v) = (dx * cos + dy * sin, dy * cos - dx * sin);
            (
                if fh { w / 2.0 - u } else { u + w / 2.0 },
                if fv { h / 2.0 - v } else { v + h / 2.0 },
            )
        }),
    }
}

/// The wrap polygon of `img` as a closed path. It is in the box before the turn (§20.4.2.16),
/// where the layout keeps the text out.
fn wrap_path(img: &Image) -> Refused<CustomGeometry> {
    let a = img.anchor.as_ref().ok_or("wrapFloating")?;
    let mut points = if a.polygon_points.len() >= 3 {
        a.polygon_points.clone()
    } else if let Some([x0, y0, x1, y1]) = a.polygon {
        vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
    } else {
        outline_polygon(img).unwrap_or_else(|| vec![(0, 0), (UNITS, 0), (UNITS, UNITS), (0, UNITS)])
    };
    if points.len() > 3 && points.first() == points.last() {
        points.pop();
    }
    let mut commands: Vec<PathCommand> = points
        .iter()
        .enumerate()
        .map(|(i, (x, y))| {
            let (x, y) = (x.to_string(), y.to_string());
            if i == 0 {
                PathCommand::MoveTo(x, y)
            } else {
                PathCommand::LineTo(x, y)
            }
        })
        .collect();
    commands.push(PathCommand::Close);
    Ok(CustomGeometry {
        paths: vec![GeomPath {
            w: Some(UNITS),
            h: Some(UNITS),
            commands,
            ..GeomPath::default()
        }],
        ..CustomGeometry::default()
    })
}

/// The box of the wrap polygon: as laid out, neither flipped nor turned.
fn wrap_frame([x, y, w, h]: [f32; 4]) -> Frame<'static> {
    let [x, y, w, h] = [x, y, w, h].map(f64::from);
    Frame {
        w,
        h,
        to_page: Box::new(move |a, b| (x + a, y + b)),
        to_local: Box::new(move |a, b| (a - x, b - y)),
    }
}

/// The outline of the shape `img` with literal paths.
fn shape_path(img: &Image) -> Refused<CustomGeometry> {
    let sh = img.shape.as_deref().ok_or("noFreeform")?;
    if sh.art.is_some() || img.width.0 < 1_000 || img.height.0 < 1_000 {
        return Err("noFreeform".into());
    }
    Ok(bo_drawingml::freeform::editable(
        Some(&geometry_of(sh)),
        img.width.0,
        img.height.0,
    ))
}

/// `img` after `edit` of its wrap polygon.
fn wrap_edited(img: &Image, at: [f32; 4], edit: &PointEdit) -> Refused<Image> {
    if !matches!(
        edit,
        PointEdit::Move { .. } | PointEdit::Add { .. } | PointEdit::Delete { .. }
    ) {
        return Err("noPoint".into());
    }
    let mut c = wrap_path(img)?;
    // The polygon keeps the square of the object: its own box is not fitted.
    point_edit::change(&mut c, &wrap_frame(at), edit)?;
    let num = |s: &str| s.parse::<i64>().unwrap_or(0);
    let mut points: Vec<(i64, i64)> = c.paths[0]
        .commands
        .iter()
        .filter_map(|p| match p {
            PathCommand::MoveTo(x, y) | PathCommand::LineTo(x, y) => Some((num(x), num(y))),
            _ => None,
        })
        .collect();
    points.push(points[0]);
    let mut img = img.clone();
    if let Some(a) = img.anchor.as_mut() {
        let (x, y) = (|| points.iter().map(|p| p.0), || points.iter().map(|p| p.1));
        a.polygon = Some([
            x().min().unwrap_or(0),
            y().min().unwrap_or(0),
            x().max().unwrap_or(UNITS),
            y().max().unwrap_or(UNITS),
        ]);
        a.polygon_points = points;
        if !matches!(a.wrap, Wrap::Tight | Wrap::Through) {
            a.wrap = Wrap::Tight;
            a.behind = false;
        }
    }
    Ok(img)
}

/// `img` after `edit` of its outline, and its new box on the page.
fn shape_edited(img: &Image, at: [f32; 4], edit: &PointEdit) -> Refused<(Image, [f32; 4])> {
    let mut c = shape_path(img)?;
    let frame = frame_of(img, at);
    let Edited {
        bounds: [x0, y0, x1, y1],
        refit,
    } = point_edit::apply(&mut c, &frame, edit)?;
    let mut new = img.clone();
    let sh = new.shape.as_mut().ok_or("noFreeform")?;
    let mut xml = String::new();
    bo_drawingml::dom::write_element(&bo_drawingml::props::write_cust_geom(&c), &mut xml);
    sh.style.get_or_insert_with(Default::default).cust_geom = Some(xml);
    sh.adjust.clear();
    let mut to = at;
    if refit {
        #[allow(clippy::cast_possible_truncation)]
        let pt = |v: f64| v as f32;
        // The box turns about its centre: the new centre is where the old frame shows it.
        let (w, h) = (x1 - x0, y1 - y0);
        let (cx, cy) = (frame.to_page)(f64::midpoint(x0, x1), f64::midpoint(y0, y1));
        to = [pt(cx - w / 2.0), pt(cy - h / 2.0), pt(w), pt(h)];
        (new.width, new.height) = (Emu::from_pt(to[2]), Emu::from_pt(to[3]));
        if let Some(a) = new.anchor.as_mut() {
            // An aligned object is placed by its offset from now on, or its points would move
            // away under the pointer.
            if a.h_align.take().is_some() {
                (a.h_relative, a.x) = ("page".into(), Emu::from_pt(to[0]));
            } else {
                a.x = Emu(a.x.0 + Emu::from_pt(to[0] - at[0]).0);
            }
            if a.v_align.take().is_some() {
                (a.v_relative, a.y) = ("page".into(), Emu::from_pt(to[1]));
            } else {
                a.y = Emu(a.y.0 + Emu::from_pt(to[1] - at[1]).0);
            }
        }
    }
    // Tight text follows the new outline, unless its polygon was made by hand.
    let own = outline_polygon(img);
    if let Some(a) = new.anchor.as_mut() {
        if a.polygon_points.is_empty() || own.as_ref() == Some(&a.polygon_points) {
            a.polygon = None;
            a.polygon_points.clear();
        }
    }
    follow_outline(&mut new);
    Ok((new, to))
}

/// The points of `img` that `of` names.
fn points(img: &Image, at: [f32; 4], of: Of) -> Refused<Vec<PathOut>> {
    match of {
        Of::Outline => point_edit::outline(&shape_path(img)?, &frame_of(img, at)),
        Of::Wrap => point_edit::outline(&wrap_path(img)?, &wrap_frame(at)),
    }
    .ok_or_else(|| "noFreeform".into())
}

impl crate::Engine {
    /// Runs `drawingPoints` / `editDrawingPoint`; `None`: another command.
    pub(crate) fn doc_points_command(&mut self, v: &Value) -> Result<Option<String>> {
        let asks = match v.get("cmd").and_then(Value::as_str) {
            Some("drawingPoints") => true,
            Some("editDrawingPoint") => false,
            _ => return Ok(None),
        };
        if asks {
            return Ok(Some(match self.drawing_points(v) {
                Ok(p) => json!({ "drawingPoints": p }).to_string(),
                Err(e) => json!({ "drawingPoints": null, "error": e }).to_string(),
            }));
        }
        let error = self.edit_drawing_point(v).err();
        let mut r = self.doc_picture_command(crate::picture_tools::PictureCommand::PictureInfo)?;
        if error.is_some() {
            r.error = error;
        }
        Ok(Some(serde_json::to_string(&r).unwrap_or_default()))
    }

    /// The object at the selection, its page and its box there.
    fn object_on_page(&self) -> Option<(Image, usize, [f32; 4])> {
        let s = self.session.as_ref()?;
        let img = s.tools_object()?;
        let (para, at) = s.tools_object_position()?;
        let (page, frame) = self.object_frame(para, at)?;
        Some((img, page, frame))
    }

    fn drawing_points(&self, v: &Value) -> Refused<Value> {
        let of = part(v)?;
        let (mut img, page, mut at) = self.object_on_page().ok_or("noPicture")?;
        if let Some(edit) = edit_of(v)? {
            match of {
                Of::Outline => (img, at) = shape_edited(&img, at, &edit)?,
                Of::Wrap => img = wrap_edited(&img, at, &edit)?,
            }
        }
        Ok(json!({ "page": page, "paths": points(&img, at, of)? }))
    }

    fn edit_drawing_point(&mut self, v: &Value) -> Refused<()> {
        let of = part(v)?;
        let edit = edit_of(v)?.ok_or("noPoint")?;
        if self.sec.read_only {
            return Err(crate::security::READ_ONLY.into());
        }
        let (old, _, at) = self.object_on_page().ok_or("noPicture")?;
        let new = match of {
            Of::Outline => shape_edited(&old, at, &edit)?.0,
            Of::Wrap => wrap_edited(&old, at, &edit)?,
        };
        if new == old {
            return Ok(());
        }
        self.session
            .as_mut()
            .ok_or("noPicture")?
            .update_drawing_object(|img| *img = new)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

fn part(v: &Value) -> Refused<Of> {
    serde_json::from_value(v.get("of").cloned().unwrap_or_default())
        .map_err(|_| "noPoint".to_owned())
}

fn edit_of(v: &Value) -> Refused<Option<PointEdit>> {
    match v.get("edit") {
        None | Some(Value::Null) => Ok(None),
        Some(e) => serde_json::from_value(e.clone())
            .map(Some)
            .map_err(|_| "noPoint".to_owned()),
    }
}
