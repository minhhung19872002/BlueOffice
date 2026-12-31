//! Copy, cut, paste and duplicate of the pictures, shapes, groups and charts over the cells
//! (ECMA-376 Part 1, §20.5.2.33 anchors). A copy names its images, so it can be put on another
//! sheet or into another workbook.

use super::clip_data::ChartSource;
use super::cmd::Recalc;
use super::drawing_insert::image_ext;
use super::shape_arrange::{chart_link, place_chart, Picks};
use super::shape_xml;
use super::smartart_cmd::image_bytes;
use super::SheetEngine;
use crate::{EngineError, Result};
use base64::Engine as _;
use bo_model::sheet::{
    CellRef, Chart, ChartAnchor, ChartInGroup, ControlPlacement, SheetShapeGroup, Workbook,
};
use bo_model::slide::XmlElement;
use bo_opc::xml::{escape, unescape};
use bo_sheet::chart::with_live_caches;
use bo_sheet::geometry::{Rect, SheetGeometry};
use bo_sheet::numfmt::Locale;
use bo_sheet::shapes::{chart_box, place_shape, shape_box};
use bo_xlsx::chart_write::{add_chart_parts, chart_parts};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// How far a copy is put from an object at its place (points, both ways; measured).
const STEP: f64 = 12.0;

fn bad(msg: &str) -> EngineError {
    EngineError::Sheet(msg.into())
}

/// An object on the clipboard.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Copied {
    /// Its element; images by part name. Empty: a chart.
    xml: String,
    /// Left, top, width and height on its sheet (points).
    rect: [f64; 4],
    placement: ControlPlacement,
    /// Image parts by name, base64.
    images: Vec<(String, String)>,
    /// The chart, or those in the group.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    charts: Vec<CopiedChart>,
}

impl Copied {
    /// Whether it is somewhere a sheet can show it.
    pub(super) fn placed(&self) -> bool {
        self.rect.iter().all(|v| v.is_finite() && v.abs() < 1e8)
    }

    /// The references of its charts.
    pub(super) fn refs(&self) -> impl Iterator<Item = &String> {
        (self.charts.iter())
            .flat_map(|c| &c.chart.plots)
            .flat_map(|p| &p.series)
            .flat_map(|s| [&s.name_ref, &s.cat_ref, &s.val_ref])
            .flatten()
    }

    /// Its charts with the values the cells of `sheet` have now: in another workbook they show
    /// what they bring, and a part with other values is written anew.
    pub(super) fn take_values(&mut self, wb: &Workbook, sheet: usize, locale: &Locale) {
        for c in &mut self.charts {
            let now = with_live_caches(wb, sheet, &c.chart, locale);
            if now != c.chart {
                c.chart = Chart { dirty: true, ..now };
            }
        }
    }
}

/// A chart on the clipboard.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CopiedChart {
    chart: Chart,
    /// Its parts by name with their content types, base64; empty: written from the model.
    #[serde(default)]
    parts: Vec<(String, Option<String>, String)>,
}

fn b64() -> &'static base64::engine::GeneralPurpose {
    &base64::engine::general_purpose::STANDARD
}

impl CopiedChart {
    fn new(wb: &Workbook, chart: &Chart) -> CopiedChart {
        CopiedChart {
            chart: chart.clone(),
            parts: (chart_parts(wb, chart).unwrap_or_default().into_iter())
                .map(|(n, ct, data)| (n, ct, b64().encode(data)))
                .collect(),
        }
    }

    /// The copy as a new chart of `wb`, not yet in a sheet.
    fn made(&self, wb: &mut Workbook) -> Option<Chart> {
        let parts = (self.parts.iter())
            .map(|(n, ct, data)| Some((n.clone(), ct.clone(), b64().decode(data).ok()?)))
            .collect::<Option<Vec<_>>>()?;
        let known = |n: &str| n.starts_with("/xl/charts/");
        let part = if !parts.is_empty() && parts.iter().all(|(n, ..)| known(n)) {
            add_chart_parts(wb, &parts)
        } else {
            None
        };
        Some(Chart {
            z: None,
            dirty: self.chart.dirty || part.is_none(),
            unplaced: part.is_some(),
            part: part.unwrap_or_default(),
            in_group: None,
            anchor: ChartAnchor::TwoCell,
            pos: None,
            ext: None,
            ..self.chart.clone()
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Clip {
    shapes: Vec<Copied>,
    /// What their charts read, for another workbook.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<ChartSource>,
}

/// The image parts an element names.
fn parts(xml: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for at in xml.split(" r:embed=\"").skip(1) {
        let name = unescape(at.split('"').next().unwrap_or_default());
        if name.starts_with('/') && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// The highest `cNvPr@id` (§20.5.2.8) of the objects of a sheet.
pub(super) fn last_id(shapes: &[SheetShapeGroup]) -> u32 {
    shapes
        .iter()
        .flat_map(|g| g.grp_sp.split("cNvPr id=\"").skip(1))
        .filter_map(|x| x.split('"').next()?.parse().ok())
        .max()
        .unwrap_or(1)
}

/// `xml` as object `id`: a name that ends in a number counts on, as in the reference.
fn renamed(xml: &str, id: u32) -> Option<String> {
    let mut e = shape_xml::parse(xml)?;
    let p = shape_xml::props_mut(&mut e)?;
    let name = shape_xml::attr(p, "name").unwrap_or_default().to_owned();
    if let Some((base, n)) = name.rsplit_once(' ') {
        if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) {
            shape_xml::set_attr(p, "name", Some(format!("{base} {}", id - 1)));
        }
    }
    shape_xml::set_attr(p, "id", Some(id.to_string()));
    Some(shape_xml::to_text(&e))
}

/// A free key of a new object of the workbook.
pub(super) fn new_key(wb: &Workbook) -> String {
    (1..=usize::MAX)
        .map(|n| bo_model::diagram::group_name("/xl", n))
        .find(|k| (wb.sheets.iter().flat_map(|s| &s.shape_groups)).all(|g| g.key != *k))
        .unwrap_or_default()
}

/// The name image `bytes` has in the workbook: `name` when that part is the same picture, else
/// a free one, and whether it is new.
pub(super) fn image_name(wb: &Workbook, name: &str, bytes: &[u8]) -> Result<String> {
    if image_bytes(wb, name).is_some_and(|b| b == bytes) {
        return Ok(name.to_owned());
    }
    if bo_xlsx::ink::is_ink_name(name) {
        // Copied ink has strokes of its own.
        if bo_drawingml::ink::InkDoc::parse(bytes).is_none() {
            return Err(bad("badInk"));
        }
        return (1..=usize::MAX)
            .map(bo_xlsx::ink::ink_name)
            .find(|c| image_bytes(wb, c).is_none_or(|b| b == bytes))
            .ok_or_else(|| bad("badInk"));
    }
    let ext = image_ext(bytes).ok_or_else(|| bad("unknown picture format"))?;
    (1..=u32::MAX)
        .map(|n| format!("/xl/media/drawing_image{n}.{ext}"))
        .find(|c| image_bytes(wb, c).is_none_or(|b| b == bytes))
        .ok_or_else(|| bad("unknown picture format"))
}

/// Where the first object goes from its place `r`: on by [`STEP`] while one is right there.
fn free_step(there: &[Rect], r: Rect) -> f64 {
    let near = |a: f64, b: f64| (a - b).abs() < 0.5;
    let taken = |d: f64| {
        there
            .iter()
            .any(|t| near(t.x, r.x + d) && near(t.y, r.y + d) && near(t.w, r.w) && near(t.h, r.h))
    };
    let mut d = 0.0;
    while taken(d) {
        d += STEP;
    }
    d
}

impl SheetEngine {
    /// Copies of objects `picks` of `sheet` with the places `at` gives them (chart or not,
    /// index).
    pub(super) fn copies_at(
        &mut self,
        sheet: usize,
        picks: Picks<'_>,
        at: impl Fn(bool, usize) -> Option<Rect>,
    ) -> Result<Vec<Copied>> {
        let mut list = self.copied(sheet, picks)?;
        for (_, i, copy) in &mut list {
            if let Some(r) = at(copy.xml.is_empty(), *i) {
                copy.rect = [r.x, r.y, r.w, r.h];
            }
        }
        Ok(list.into_iter().map(|(_, _, copy)| copy).collect())
    }

    /// Puts copies on the sheet, each where its place says.
    pub(super) fn put_copies(&mut self, sheet: usize, copies: &[Copied]) -> Result<()> {
        self.add_copies(sheet, copies, [0.0, 0.0], false, None)
            .map(|_| ())
    }

    fn clip(&mut self, sheet: usize, picks: Picks<'_>) -> Result<Clip> {
        let list = self.copied(sheet, picks)?;
        Ok(Clip {
            shapes: list.into_iter().map(|(_, _, copy)| copy).collect(),
            source: None,
        })
    }

    /// The objects with their level and index, bottom first: copies keep their order.
    fn copied(
        &mut self,
        sheet: usize,
        picks: Picks<'_>,
    ) -> Result<Vec<(Option<i64>, usize, Copied)>> {
        self.geometry(sheet)?;
        let geom = (self.geometry.get(sheet))
            .and_then(Option::as_ref)
            .ok_or(EngineError::NoDocument)?;
        let wb = self.wb.as_deref().ok_or(EngineError::NoDocument)?;
        let ws = &wb.sheets[sheet];
        let mut list = Vec::new();
        for &i in picks.shapes {
            let g = (ws.shape_groups.get(i)).ok_or_else(|| bad("no such object"))?;
            let r = shape_box(g, geom);
            let charts = (ws.charts.iter())
                .filter(|c| c.in_group.as_ref().is_some_and(|at| at.key == g.key))
                .map(|c| CopiedChart::new(wb, c))
                .collect();
            let copy = Copied {
                xml: g.grp_sp.clone(),
                rect: [r.x, r.y, r.w, r.h],
                placement: g.placement,
                images: (parts(&g.grp_sp).into_iter())
                    .filter_map(|n| Some((b64().encode(image_bytes(wb, &n)?), n)))
                    .map(|(data, n)| (n, data))
                    .collect(),
                charts,
            };
            list.push((g.z, i, copy));
        }
        for &i in picks.charts {
            let c = (ws.charts.get(i).filter(|c| c.in_group.is_none()))
                .ok_or_else(|| bad("no such object"))?;
            let r = chart_box(c, geom);
            let copy = Copied {
                xml: String::new(),
                rect: [r.x, r.y, r.w, r.h],
                placement: ControlPlacement::MoveAndSize,
                images: Vec::new(),
                charts: vec![CopiedChart::new(wb, c)],
            };
            list.push((c.z, i, copy));
        }
        if list.is_empty() {
            return Err(bad("no such object"));
        }
        list.sort_by_key(|(z, i, _)| (z.is_none(), *z, *i));
        Ok(list)
    }

    /// Objects `picks` as text for a clipboard; `cut` takes them away. `name`: the file they
    /// are of, for charts pasted into another workbook.
    pub(super) fn copy_shapes(
        &mut self,
        sheet: usize,
        picks: Picks<'_>,
        cut: bool,
        name: Option<&str>,
    ) -> Result<Value> {
        let mut clip = self.clip(sheet, picks)?;
        if let Some(name) = name {
            // With the values the cells have now, not those of the file.
            for c in clip.shapes.iter_mut().flat_map(|s| &mut s.charts) {
                let now = self.live_chart(sheet, &c.chart);
                if now != c.chart {
                    c.chart = Chart { dirty: true, ..now };
                }
            }
            let wb = self.wb()?;
            clip.source = ChartSource::of(wb, &wb.sheets[sheet].name, name, &clip.shapes);
        }
        let data = serde_json::to_string(&clip).map_err(|e| bad(&e.to_string()))?;
        // What another program pastes: the texts of the shapes, else their names.
        let read = |f: &dyn Fn(&XmlElement) -> Option<String>| -> String {
            let all: Vec<String> = (clip.shapes.iter())
                .filter_map(|s| f(&shape_xml::parse(&s.xml)?))
                .filter(|t| !t.trim().is_empty())
                .collect();
            all.join("\n")
        };
        let mut text = read(&|e| shape_xml::body(e).map(shape_xml::text_of));
        if text.is_empty() {
            text = read(&|e| shape_xml::name(e).map(str::to_owned));
        }
        if text.is_empty() {
            let titles = clip.shapes.iter().flat_map(|s| &s.charts);
            text = (titles.filter_map(|c| c.chart.title.clone()))
                .collect::<Vec<_>>()
                .join("\n");
        }
        if cut {
            self.delete_shapes(sheet, picks)?;
        }
        Ok(json!({ "data": data, "text": text.replace(shape_xml::LINE, "\n") }))
    }

    /// Deletes objects `picks` as one undo step.
    pub(super) fn delete_shapes(&mut self, sheet: usize, picks: Picks<'_>) -> Result<Value> {
        let sorted = |list: &[usize]| {
            let mut list = list.to_vec();
            list.sort_unstable();
            list.dedup();
            list
        };
        let (list, charts) = (sorted(picks.shapes), sorted(picks.charts));
        self.edit(sheet, Recalc::No, |wb, _| {
            // Before the groups, whose charts are in the same list.
            for &i in charts.iter().rev() {
                let own = wb.sheets[sheet].charts.get(i);
                if own.is_none_or(|c| c.in_group.is_some())
                    || !bo_xlsx::chart_write::remove_chart(wb, sheet, i)
                {
                    return Err(bad("no such object"));
                }
            }
            for &i in list.iter().rev() {
                if !bo_xlsx::group::remove_shape(wb, sheet, i) {
                    return Err(bad("no such object"));
                }
            }
            Ok(json!({ "ok": true }))
        })
    }

    /// Puts the objects of clipboard text `data` on the sheet.
    pub(super) fn paste_shapes(
        &mut self,
        sheet: usize,
        data: &str,
        at: Option<[u32; 2]>,
        foreign: bool,
    ) -> Result<Value> {
        let clip: Clip = serde_json::from_str(data).map_err(|_| bad("not objects of a sheet"))?;
        let ok = |s: &Copied| {
            let at = s.rect.iter().all(|v| v.is_finite() && *v >= 0.0);
            if s.xml.is_empty() {
                return at && s.charts.len() == 1;
            }
            at && shape_xml::parse(&s.xml).is_some_and(|e| {
                matches!(
                    e.name.as_str(),
                    "xdr:grpSp" | "xdr:sp" | "xdr:pic" | "xdr:cxnSp"
                )
            })
        };
        if clip.shapes.is_empty() || !clip.shapes.iter().all(ok) {
            return Err(bad("not objects of a sheet"));
        }
        let min = |k: usize| {
            clip.shapes
                .iter()
                .map(|s| s.rect[k])
                .fold(f64::MAX, f64::min)
        };
        let (left, top) = (min(0), min(1));
        let geom = self.geometry(sheet)?;
        let by = at.map_or([0.0, 0.0], |[r, c]| {
            [geom.col_x(c) - left, geom.row_y(r) - top]
        });
        let source = clip.source.as_ref().filter(|_| foreign);
        self.add_copies(sheet, &clip.shapes, by, true, source)
    }

    /// Every object of sheet `from` at its place on sheet `to`, a copy of that sheet.
    pub(super) fn copy_all_objects(&mut self, from: usize, to: usize) -> Result<()> {
        let ws = self.sheet(from)?;
        let shapes: Vec<usize> = (0..ws.shape_groups.len()).collect();
        let charts: Vec<usize> = (0..ws.charts.len())
            .filter(|&i| ws.charts[i].in_group.is_none())
            .collect();
        if shapes.is_empty() && charts.is_empty() {
            return Ok(());
        }
        let picks = Picks {
            shapes: &shapes,
            charts: &charts,
        };
        let clip = self.clip(from, picks)?;
        self.add_copies(to, &clip.shapes, [0.0, 0.0], false, None)?;
        Ok(())
    }

    /// Copies of objects `picks`, `by` points away or the usual step.
    pub(super) fn duplicate_shapes(
        &mut self,
        sheet: usize,
        picks: Picks<'_>,
        by: Option<[f64; 2]>,
    ) -> Result<Value> {
        if by.is_some_and(|b| b.iter().any(|v| !v.is_finite())) {
            return Err(bad("bad distance"));
        }
        let clip = self.clip(sheet, picks)?;
        let step = by.is_none();
        self.add_copies(sheet, &clip.shapes, by.unwrap_or_default(), step, None)
    }

    fn add_copies(
        &mut self,
        sheet: usize,
        shapes: &[Copied],
        [dx, dy]: [f64; 2],
        step: bool,
        source: Option<&ChartSource>,
    ) -> Result<Value> {
        let geom: SheetGeometry = self.geometry(sheet)?.clone();
        let ws = self.sheet(sheet)?;
        let dx = super::shapes_cmd::along(ws, dx, 0.0);
        let charts = ws.charts.iter().filter(|c| c.in_group.is_none());
        let there: Vec<Rect> = (ws.shape_groups.iter())
            .map(|g| shape_box(g, &geom))
            .chain(charts.map(|c| chart_box(c, &geom)))
            .collect();
        let at = |s: &Copied, d: f64| Rect {
            x: s.rect[0] + dx + d,
            y: s.rect[1] + dy + d,
            w: s.rect[2],
            h: s.rect[3],
        };
        let d = match shapes.first() {
            Some(s) if step => free_step(&there, at(s, 0.0)),
            _ => 0.0,
        };
        self.edit(sheet, Recalc::No, |wb, _| {
            let not = || bad("not objects of a sheet");
            let mut added = Vec::new();
            let mut charts = Vec::new();
            let before = wb.sheets[sheet].charts.len();
            for s in shapes {
                if s.xml.is_empty() {
                    let copy = s.charts.first().ok_or_else(not)?;
                    let c = copy.made(wb).ok_or_else(not)?;
                    let i = wb.sheets[sheet].charts.len();
                    wb.sheets[sheet].charts.push(c);
                    place_chart(wb, sheet, i, &geom, at(s, d))?;
                    charts.push(i);
                    continue;
                }
                let mut xml = s.xml.clone();
                let mut images = Vec::new();
                for (name, data) in &s.images {
                    let bytes = b64().decode(data).map_err(|_| not())?;
                    let new = image_name(wb, name, &bytes)?;
                    if new != *name {
                        let attr = |n: &str| format!(" r:embed=\"{}\"", escape(n));
                        xml = xml.replace(&attr(name), &attr(&new));
                    }
                    if !wb.opaque.parts.iter().any(|p| p.name == new) {
                        images.push((new, bytes));
                    }
                }
                for copy in &s.charts {
                    let Some(was) = &copy.chart.in_group else {
                        return Err(not());
                    };
                    let mut c = copy.made(wb).ok_or_else(not)?;
                    let link = chart_link(wb, &c);
                    let attr = |n: &str| format!(" r:id=\"{}\"", escape(n));
                    xml = xml.replace(&attr(&was.id), &attr(&link));
                    c.in_group = Some(ChartInGroup {
                        id: link,
                        ..ChartInGroup::default()
                    });
                    wb.sheets[sheet].charts.push(c);
                }
                let key = new_key(wb);
                let ws = &mut wb.sheets[sheet];
                let id = last_id(&ws.shape_groups) + 1;
                let mut g = SheetShapeGroup {
                    to: Some(CellRef::default()),
                    placement: s.placement,
                    key: key.clone(),
                    grp_sp: renamed(&xml, id).ok_or_else(not)?,
                    images,
                    ..SheetShapeGroup::default()
                };
                place_shape(&mut g, &geom, at(s, d));
                added.push(ws.shape_groups.len());
                ws.shape_groups.push(g);
                bo_xlsx::group::link_charts(ws, &key);
            }
            if let Some(source) = source {
                let mut all = std::mem::take(&mut wb.sheets[sheet].charts);
                source.relink(wb, all.get_mut(before..).unwrap_or_default());
                wb.sheets[sheet].charts = all;
            }
            Ok(json!({ "indexes": added, "charts": charts }))
        })
    }
}
