//! The Layout dialog of BlueDoc's drawing objects (picture, shape, text box, group): position,
//! text wrapping and size of the object at the selection, read and set in one undo step.
//!
//! JSON commands (through `Engine::command_json`):
//! `{"cmd":"drawingLayout"}` answers `{"drawingLayout": {…}|null}` ([`DrawingLayout`]);
//! `{"cmd":"setDrawingLayout", …}` takes any part of [`LayoutPatch`].
//!
//! ECMA-376 Part 1: §20.4.2.3 anchor (`locked`, `allowOverlap`, `layoutInCell`, `dist*`),
//! §20.4.2.10 positionH, §20.4.2.11 positionV, §20.4.2.12 posOffset, §20.4.2.1 / §20.4.2.2
//! align, §20.1.2.2.19 graphicFrameLocks, [MS-DOCX] `wp14` percentages, §20.4.2.15–20.4.2.20 wrapping, §20.4.3.7 `ST_WrapText`, §20.4.2.16 wrapPolygon.

use crate::Result;
use bo_layout::LineSource;
use bo_model::relative::{self, Percent};
use bo_model::{Anchor, Emu, Image, PageSetup, Wrap, WrapText};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// §20.4.3.4 `ST_RelFromH`.
const FROM_H: [&str; 8] = [
    "margin",
    "page",
    "column",
    "character",
    "leftMargin",
    "rightMargin",
    "insideMargin",
    "outsideMargin",
];
/// §20.4.3.5 `ST_RelFromV`.
const FROM_V: [&str; 8] = [
    "margin",
    "page",
    "paragraph",
    "line",
    "topMargin",
    "bottomMargin",
    "insideMargin",
    "outsideMargin",
];
/// §20.4.3.1 `ST_AlignH`.
const ALIGN_H: [&str; 5] = ["left", "center", "right", "inside", "outside"];
/// §20.4.3.2 `ST_AlignV`.
const ALIGN_V: [&str; 5] = ["top", "center", "bottom", "inside", "outside"];

/// Largest side of an object and largest distance, points (22 inches).
const MAX_PT: f32 = 1_584.0;

/// One axis of the position.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Axis {
    /// `relativeFrom`.
    pub relative: String,
    /// Alignment; without one the offset counts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<String>,
    /// Offset in points.
    #[serde(default)]
    pub offset: f32,
    /// Relative position: percent of the page or margin `relative` names, instead of `offset`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<f32>,
}

/// A side in percent of the page, the text area or a margin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Share {
    /// `relativeFrom`.
    pub relative: String,
    /// Percent.
    pub percent: f32,
}

/// What the dialog shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawingLayout {
    /// `inline`, `square`, `tight`, `through`, `topAndBottom`, `behind` or `inFront`.
    pub wrap: &'static str,
    /// `bothSides`, `left`, `right` or `largest`.
    pub wrap_text: &'static str,
    /// Distance from the text in points: top, bottom, left, right.
    pub dist: [f32; 4],
    /// Horizontal position (absent in line with the text).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal: Option<Axis>,
    /// Vertical position (absent in line with the text).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical: Option<Axis>,
    /// The object moves with its paragraph.
    pub move_with_text: bool,
    /// Lock anchor.
    pub locked: bool,
    /// Allow overlap.
    pub overlap: bool,
    /// Layout in table cell.
    pub in_cell: bool,
    /// Width in points.
    pub width: f32,
    /// Height in points.
    pub height: f32,
    /// The width in percent, when it follows the page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relative_width: Option<Share>,
    /// The height in percent, when it follows the page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relative_height: Option<Share>,
    /// Lock aspect ratio.
    pub lock_aspect: bool,
    /// Left edge and width of the areas a percentage is of, points.
    pub areas_h: std::collections::BTreeMap<&'static str, [f32; 2]>,
    /// Top edge and height of the areas a percentage is of, points.
    pub areas_v: std::collections::BTreeMap<&'static str, [f32; 2]>,
    /// Turn in degrees clockwise; absent for a group, which cannot be turned.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f32>,
    /// A picture's own size in points (96 dpi), as cropped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original: Option<[f32; 2]>,
}

/// A change of the dialog; what is left out stays.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LayoutPatch {
    /// See [`DrawingLayout::wrap`].
    pub wrap: Option<String>,
    /// See [`DrawingLayout::wrap_text`].
    pub wrap_text: Option<String>,
    /// See [`DrawingLayout::dist`].
    pub dist: Option<[f32; 4]>,
    /// Horizontal position.
    pub horizontal: Option<Axis>,
    /// Vertical position.
    pub vertical: Option<Axis>,
    /// Keep the place on the page, but count it from the paragraph (`true`) or the page.
    pub move_with_text: Option<bool>,
    /// Lock anchor.
    pub locked: Option<bool>,
    /// Allow overlap.
    pub overlap: Option<bool>,
    /// Layout in table cell.
    pub in_cell: Option<bool>,
    /// Width in points; it no longer follows the page.
    pub width: Option<f32>,
    /// Height in points; it no longer follows the page.
    pub height: Option<f32>,
    /// Width in percent.
    pub relative_width: Option<Share>,
    /// Height in percent.
    pub relative_height: Option<Share>,
    /// Lock aspect ratio.
    pub lock_aspect: Option<bool>,
    /// Turn in degrees clockwise.
    pub rotation: Option<f32>,
}

fn wrap_name(anchor: Option<&Anchor>) -> &'static str {
    let Some(a) = anchor else { return "inline" };
    match a.wrap {
        Wrap::Square => "square",
        Wrap::Tight => "tight",
        Wrap::Through => "through",
        Wrap::TopAndBottom => "topAndBottom",
        Wrap::None if a.behind => "behind",
        Wrap::None => "inFront",
    }
}

fn side_name(w: WrapText) -> &'static str {
    match w {
        WrapText::BothSides => "bothSides",
        WrapText::Left => "left",
        WrapText::Right => "right",
        WrapText::Largest => "largest",
    }
}

fn side_of(name: &str) -> Option<WrapText> {
    Some(match name {
        "bothSides" => WrapText::BothSides,
        "left" => WrapText::Left,
        "right" => WrapText::Right,
        "largest" => WrapText::Largest,
        _ => return None,
    })
}

fn moves_with_text(a: &Anchor) -> bool {
    matches!(a.v_relative.as_str(), "paragraph" | "line")
}

/// Points of a wrap polygon (§20.4.2.16) before it is thinned out.
const MAX_POINTS: usize = 400;

/// Points of the outline of shape `img` in the 21 600-unit square of §20.4.2.16: its largest
/// filled path. `None` for a rectangle, for a turned shape (the square is the box before the
/// turn) and for what is not a shape.
pub(crate) fn outline_polygon(img: &Image) -> Option<Vec<(i64, i64)>> {
    use bo_drawingml::geom::{FillMode, Seg};
    use bo_model::slide::Geometry;
    let sh = img.shape.as_deref()?;
    let geom = crate::doc_points::geometry_of(sh);
    let plain = matches!(&geom, Geometry::Preset { name, .. } if name == "rect");
    if img.rotation != 0 || plain {
        return None;
    }
    let (w, h) = (
        f64::from(img.width.to_pt()).max(1.0),
        f64::from(img.height.to_pt()).max(1.0),
    );
    let geom = match &geom {
        Geometry::Preset { name, av } => bo_drawingml::geom::eval_preset(name, av, w, h)?.ok()?,
        Geometry::Custom(c) => bo_drawingml::geom::eval_custom_pt(c, &[], w, h).ok()?,
    };
    let flat = |segs: &[Seg]| {
        let mut out: Vec<(f64, f64)> = Vec::new();
        let mut at = (0.0, 0.0);
        for s in segs {
            match *s {
                // A second contour is a hole: text stays outside the first.
                Seg::Move(..) if !out.is_empty() => break,
                Seg::Move(x, y) | Seg::Line(x, y) => {
                    out.push((x, y));
                    at = (x, y);
                }
                Seg::Quad(a, b, x, y) => {
                    for i in 1..=8 {
                        let t = f64::from(i) / 8.0;
                        let k = 1.0 - t;
                        out.push((
                            k * k * at.0 + 2.0 * k * t * a + t * t * x,
                            k * k * at.1 + 2.0 * k * t * b + t * t * y,
                        ));
                    }
                    at = (x, y);
                }
                Seg::Cubic(a, b, c, d, x, y) => {
                    for i in 1..=8 {
                        let t = f64::from(i) / 8.0;
                        let k = 1.0 - t;
                        let (p, q, r, s) = (k * k * k, 3.0 * k * k * t, 3.0 * k * t * t, t * t * t);
                        out.push((
                            p * at.0 + q * a + r * c + s * x,
                            p * at.1 + q * b + r * d + s * y,
                        ));
                    }
                    at = (x, y);
                }
                Seg::Close => break,
            }
        }
        out
    };
    let area = |p: &[(f64, f64)]| {
        p.iter()
            .zip(p.iter().cycle().skip(1))
            .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
            .sum::<f64>()
            .abs()
    };
    let mut points = geom
        .paths
        .iter()
        .filter(|p| p.fill != FillMode::None)
        .map(|p| flat(&p.segs))
        .max_by(|a, b| area(a).total_cmp(&area(b)))
        .filter(|p| p.len() >= 3 && p.len() <= MAX_POINTS)?;
    points.push(points[0]);
    #[allow(clippy::cast_possible_truncation)]
    let unit = |v: f64, size: f64| (v / size * 21_600.0).round() as i64;
    Some(
        points
            .into_iter()
            .map(|(x, y)| (unit(x, w), unit(y, h)))
            .collect(),
    )
}

/// Gives a tight-wrapped shape the polygon of its outline, unless it has one of its own (from
/// the file, or edited).
pub(crate) fn follow_outline(img: &mut Image) {
    let tight = img
        .anchor
        .as_ref()
        .is_some_and(|a| matches!(a.wrap, Wrap::Tight | Wrap::Through) && a.polygon.is_none());
    if !tight {
        return;
    }
    let Some(points) = outline_polygon(img) else {
        return;
    };
    if let Some(a) = img.anchor.as_mut() {
        let x = || points.iter().map(|p| p.0);
        let y = || points.iter().map(|p| p.1);
        a.polygon = Some([
            x().min().unwrap_or(0),
            y().min().unwrap_or(0),
            x().max().unwrap_or(21_600),
            y().max().unwrap_or(21_600),
        ]);
        a.polygon_points = points;
    }
}

/// Areas of the page a percentage can be of, across it.
const AREAS_H: [&str; 6] = [
    "margin",
    "page",
    "leftMargin",
    "rightMargin",
    "insideMargin",
    "outsideMargin",
];
/// The same down the page.
const AREAS_V: [&str; 6] = [
    "margin",
    "page",
    "topMargin",
    "bottomMargin",
    "insideMargin",
    "outsideMargin",
];

/// `percent` of `relative`, at least `min` percent.
fn percent(
    relative: &str,
    percent: f32,
    areas: &[&str],
    min: f32,
) -> std::result::Result<Percent, String> {
    if !percent.is_finite() || !areas.contains(&relative) {
        return Err("badPosition".into());
    }
    #[allow(clippy::cast_possible_truncation)]
    Ok(Percent {
        relative: relative.to_owned(),
        value: (percent.clamp(min, 1_000.0) * 1_000.0).round() as i32,
        gave: Emu(0),
    })
}

fn shown(p: &Percent) -> Share {
    Share {
        relative: p.relative.clone(),
        percent: p.value as f32 / 1_000.0,
    }
}

fn axis(a: &Axis, from: &[&str], aligns: &[&str]) -> std::result::Result<(), String> {
    let known = from.contains(&a.relative.as_str())
        && a.align.as_deref().is_none_or(|v| aligns.contains(&v));
    if known && a.offset.is_finite() {
        Ok(())
    } else {
        Err("badPosition".into())
    }
}

/// `img` with `patch`; `top` is the top of the object and of its paragraph on the page (points),
/// when both are shown there.
fn patched(
    img: &Image,
    patch: &LayoutPatch,
    top: Option<(f32, f32)>,
    page: &PageSetup,
) -> std::result::Result<Image, String> {
    let mut percents = img.percents();
    let mut img = img.clone();
    let wrapped = patch.wrap.is_some();
    if let Some(w) = &patch.wrap {
        img.anchor = crate::doc_chart::anchor_for(w, img.anchor.as_ref()).map_err(|_| "badWrap")?;
    }
    if let Some(a) = img.anchor.as_mut() {
        if let Some(s) = &patch.wrap_text {
            a.wrap_text = side_of(s).ok_or("badWrap")?;
        }
        if let Some(d) = patch.dist {
            if d.iter().any(|v| !v.is_finite()) {
                return Err("badSize".into());
            }
            a.dist = d.map(|v| Emu::from_pt(v.clamp(0.0, MAX_PT)));
        }
        if let Some(h) = &patch.horizontal {
            axis(h, &FROM_H, &ALIGN_H)?;
            a.h_relative.clone_from(&h.relative);
            a.h_align.clone_from(&h.align);
            a.x = Emu::from_pt(h.offset.clamp(-MAX_PT, MAX_PT));
            percents.x = h
                .percent
                .map(|v| percent(&h.relative, v, &AREAS_H, -1_000.0))
                .transpose()?;
        }
        if let Some(v) = &patch.vertical {
            axis(v, &FROM_V, &ALIGN_V)?;
            a.v_relative.clone_from(&v.relative);
            a.v_align.clone_from(&v.align);
            a.y = Emu::from_pt(v.offset.clamp(-MAX_PT, MAX_PT));
            percents.y = v
                .percent
                .map(|p| percent(&v.relative, p, &AREAS_V, -1_000.0))
                .transpose()?;
        }
        if let (Some(with), Some((y, para))) = (patch.move_with_text, top) {
            if with != moves_with_text(a) {
                a.v_align = None;
                percents.y = None;
                (a.v_relative, a.y) = if with {
                    ("paragraph".into(), Emu::from_pt(y - para))
                } else {
                    ("page".into(), Emu::from_pt(y))
                };
            }
        }
        if let Some(v) = patch.locked {
            a.flags.locked = v;
        }
        if let Some(v) = patch.overlap {
            a.flags.no_overlap = !v;
        }
        if let Some(v) = patch.in_cell {
            a.flags.out_of_cell = !v;
        }
    }
    for (new, side, share) in [
        (patch.width, &mut img.width, &mut percents.width),
        (patch.height, &mut img.height, &mut percents.height),
    ] {
        if let Some(v) = new {
            if !v.is_finite() || v <= 0.0 {
                return Err("badSize".into());
            }
            *side = Emu::from_pt(v.clamp(1.0, MAX_PT));
            *share = None;
        }
    }
    if let Some(w) = &patch.relative_width {
        percents.width = Some(percent(&w.relative, w.percent, &AREAS_H, 1.0)?);
    }
    if let Some(h) = &patch.relative_height {
        percents.height = Some(percent(&h.relative, h.percent, &AREAS_V, 1.0)?);
    }
    // Only what floats follows the page.
    img.set_percents(percents, page);
    if let Some(lock) = patch.lock_aspect {
        if lock != img.locks_aspect() {
            img.set_lock_aspect(Some(lock));
        }
    }
    if let Some(deg) = patch.rotation {
        if !deg.is_finite() {
            return Err("badSize".into());
        }
        if img.shape.is_none() && bo_model::diagram::is_group_name(&img.media) {
            return Err("groupTurn".into());
        }
        #[allow(clippy::cast_possible_truncation)]
        let units = (f64::from(deg) * 60_000.0).round() as i64;
        img.rotation = i32::try_from(units.rem_euclid(21_600_000)).unwrap_or(0);
    }
    if wrapped {
        follow_outline(&mut img);
    }
    Ok(img)
}

/// The offsets of `new` in points when nothing else changed.
fn only_moved(old: &Image, new: &Image) -> Option<(f32, f32)> {
    let to = new.anchor.as_ref()?;
    let mut same = old.clone();
    let a = same.anchor.as_mut()?;
    (a.x, a.y) = (to.x, to.y);
    (same == *new).then(|| (to.x.to_pt(), to.y.to_pt()))
}

impl crate::Engine {
    /// Layout of the drawing object at the selection.
    pub fn drawing_layout(&self) -> Option<DrawingLayout> {
        let s = self.session.as_ref()?;
        let img = s.tools_object()?;
        let a = img.anchor.as_ref();
        let dist = a.map_or([0.0, 0.0, 9.0, 9.0], |a| a.dist.map(Emu::to_pt));
        let on = |relative: &str, align: &Option<String>, v: Emu, p: &Option<Percent>| Axis {
            relative: p.as_ref().map_or(relative, |p| &p.relative).to_owned(),
            align: align.clone(),
            offset: v.to_pt(),
            percent: p.as_ref().map(|p| shown(p).percent),
        };
        let percents = img.percents();
        let page = self.object_page_setup();
        let pt = |(at, size): (Emu, Emu)| [at.to_pt(), size.to_pt()];
        let flags = a.map(|a| a.flags).unwrap_or_default();
        let group = img.shape.is_none() && bo_model::diagram::is_group_name(&img.media);
        let original = (img.shape.is_none() && !group)
            .then(|| s.doc().media.get(&img.media))
            .flatten()
            .and_then(|b| crate::edit::image_size(b))
            .map(|(w, h)| {
                // 96 dpi: 1 px = 0.75 pt; what is cropped away does not count.
                let [l, t, r, b] = img.crop.unwrap_or([0; 4]).map(|v| v as f32 / 100_000.0);
                [
                    w as f32 * 0.75 * (1.0 - l - r).max(0.001),
                    h as f32 * 0.75 * (1.0 - t - b).max(0.001),
                ]
            });
        Some(DrawingLayout {
            wrap: wrap_name(a),
            wrap_text: side_name(a.map(|a| a.wrap_text).unwrap_or_default()),
            dist,
            horizontal: a.map(|a| on(&a.h_relative, &a.h_align, a.x, &percents.x)),
            vertical: a.map(|a| on(&a.v_relative, &a.v_align, a.y, &percents.y)),
            move_with_text: a.is_none_or(moves_with_text),
            locked: flags.locked,
            overlap: !flags.no_overlap,
            in_cell: !flags.out_of_cell,
            width: img.width.to_pt(),
            height: img.height.to_pt(),
            relative_width: percents.width.as_ref().map(shown),
            relative_height: percents.height.as_ref().map(shown),
            lock_aspect: img.locks_aspect(),
            areas_h: AREAS_H.map(|n| (n, pt(relative::area_h(&page, n)))).into(),
            areas_v: AREAS_V.map(|n| (n, pt(relative::area_v(&page, n)))).into(),
            rotation: (!group).then(|| crate::nav::turn_degrees(&img)),
            original,
        })
    }

    /// Page setup of the section that holds the object at the selection.
    fn object_page_setup(&self) -> PageSetup {
        let of = || {
            let s = self.session.as_ref()?;
            let (para, _) = s.tools_object_position()?;
            let paths = bo_model::index::body_paragraphs(s.doc());
            let section = *paths.get(para)?.first()?;
            Some(s.doc().sections.get(section)?.page)
        };
        of().unwrap_or_default()
    }

    /// Tops of the object at the selection and of its paragraph, on the page that shows both.
    fn tops_on_page(&self) -> Option<(f32, f32)> {
        let (para, at) = self.session.as_ref()?.tools_object_position()?;
        let (page, [_, y, ..]) = self.object_frame(para, at)?;
        let lines = &self.layout()?.pages.get(page)?.lines;
        let top = lines
            .iter()
            .filter(|l| matches!(l.source, LineSource::Body(p) if p as usize == para))
            .map(|l| l.top)
            .min_by(f32::total_cmp)?;
        Some((y, top))
    }

    /// Runs `drawingLayout` / `setDrawingLayout`; `None`: another command.
    pub(crate) fn doc_drawing_layout_command(
        &mut self,
        v: &Value,
        now: Option<i64>,
    ) -> Result<Option<String>> {
        match v.get("cmd").and_then(Value::as_str) {
            Some("drawingLayout") => {
                return Ok(Some(
                    json!({ "drawingLayout": self.drawing_layout() }).to_string(),
                ))
            }
            Some("setDrawingLayout") => {}
            _ => return Ok(None),
        }
        // A tracked move is dated by the clock of the host.
        if let Some(ms) = now.or_else(crate::review::system_ms) {
            self.apply_clock_ms(ms);
        }
        let error = self.set_drawing_layout(v).err();
        // The answer of the picture commands: new layout, format state and the open text box.
        let mut r = self.doc_picture_command(crate::picture_tools::PictureCommand::PictureInfo)?;
        if error.is_some() {
            r.error = error;
        }
        if let Some(s) = self.session.as_ref().filter(|s| s.track_changes()) {
            r.review = Some(crate::review::review_state(s, self.markup_options()));
        }
        Ok(Some(serde_json::to_string(&r).unwrap_or_default()))
    }

    fn set_drawing_layout(&mut self, v: &Value) -> std::result::Result<(), String> {
        let patch: LayoutPatch =
            serde_json::from_value(v.clone()).map_err(|_| "badPosition".to_owned())?;
        if self.sec.read_only {
            return Err(crate::security::READ_ONLY.into());
        }
        let top = self.tops_on_page();
        let page = self.object_page_setup();
        let s = self.session.as_mut().ok_or("noPicture")?;
        let old = s.tools_object().ok_or("noPicture")?;
        let new = patched(&old, &patch, top, &page)?;
        if new == old {
            return Ok(());
        }
        // A floating picture that only moves: a tracked move when changes are tracked.
        let picture = s.tools_picture().as_ref() == Some(&old);
        if let (true, Some(to)) = (picture, only_moved(&old, &new)) {
            return s
                .set_picture_position(to.0, to.1)
                .map(|_| ())
                .map_err(|e| e.to_string());
        }
        s.update_drawing_object(|img| *img = new)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}
