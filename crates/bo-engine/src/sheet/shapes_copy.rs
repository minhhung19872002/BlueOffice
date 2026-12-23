//! Copy, cut, paste and duplicate of the pictures, shapes and groups over the cells
//! (ECMA-376 Part 1, §20.5.2.33 anchors). A copy names its images, so it can be put on another
//! sheet or into another workbook.

use super::cmd::Recalc;
use super::drawing_insert::image_ext;
use super::shape_xml;
use super::smartart_cmd::image_bytes;
use super::SheetEngine;
use crate::{EngineError, Result};
use base64::Engine as _;
use bo_model::sheet::{CellRef, ControlPlacement, SheetShapeGroup, Workbook};
use bo_model::slide::XmlElement;
use bo_opc::xml::{escape, unescape};
use bo_sheet::geometry::{Rect, SheetGeometry};
use bo_sheet::shapes::{place_shape, shape_box};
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
struct Copied {
    /// Its element; images by part name.
    xml: String,
    /// Left, top, width and height on its sheet (points).
    rect: [f64; 4],
    placement: ControlPlacement,
    /// Image parts by name, base64.
    images: Vec<(String, String)>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Clip {
    shapes: Vec<Copied>,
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
    fn clip(&mut self, sheet: usize, indexes: &[usize]) -> Result<Clip> {
        self.geometry(sheet)?;
        let geom = (self.geometry.get(sheet))
            .and_then(Option::as_ref)
            .ok_or(EngineError::NoDocument)?;
        let wb = self.wb.as_deref().ok_or(EngineError::NoDocument)?;
        let ws = &wb.sheets[sheet];
        let mut list = Vec::new();
        for &i in indexes {
            let g = (ws.shape_groups.get(i)).ok_or_else(|| bad("no such object"))?;
            list.push((g.z, i, g));
        }
        if list.is_empty() {
            return Err(bad("no such object"));
        }
        // Bottom first: the copies keep their order.
        list.sort_by_key(|(z, i, _)| (z.is_none(), *z, *i));
        let b64 = &base64::engine::general_purpose::STANDARD;
        let shapes = list
            .into_iter()
            .map(|(_, _, g)| {
                let r = shape_box(g, geom);
                Copied {
                    xml: g.grp_sp.clone(),
                    rect: [r.x, r.y, r.w, r.h],
                    placement: g.placement,
                    images: (parts(&g.grp_sp).into_iter())
                        .filter_map(|n| Some((b64.encode(image_bytes(wb, &n)?), n)))
                        .map(|(data, n)| (n, data))
                        .collect(),
                }
            })
            .collect();
        Ok(Clip { shapes })
    }

    /// Objects `indexes` as text for a clipboard; `cut` takes them away.
    pub(super) fn copy_shapes(
        &mut self,
        sheet: usize,
        indexes: &[usize],
        cut: bool,
    ) -> Result<Value> {
        let clip = self.clip(sheet, indexes)?;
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
        if cut {
            self.delete_shapes(sheet, indexes)?;
        }
        Ok(json!({ "data": data, "text": text.replace(shape_xml::LINE, "\n") }))
    }

    /// Deletes objects `indexes` as one undo step.
    pub(super) fn delete_shapes(&mut self, sheet: usize, indexes: &[usize]) -> Result<Value> {
        let mut list = indexes.to_vec();
        list.sort_unstable();
        list.dedup();
        self.edit(sheet, Recalc::No, |wb, _| {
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
    ) -> Result<Value> {
        let clip: Clip = serde_json::from_str(data).map_err(|_| bad("not objects of a sheet"))?;
        let ok = |s: &Copied| {
            s.rect.iter().all(|v| v.is_finite() && *v >= 0.0)
                && shape_xml::parse(&s.xml).is_some_and(|e| {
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
        self.add_copies(sheet, &clip.shapes, by, true)
    }

    /// Copies of objects `indexes`, `by` points away or the usual step.
    pub(super) fn duplicate_shapes(
        &mut self,
        sheet: usize,
        indexes: &[usize],
        by: Option<[f64; 2]>,
    ) -> Result<Value> {
        if by.is_some_and(|b| b.iter().any(|v| !v.is_finite())) {
            return Err(bad("bad distance"));
        }
        let clip = self.clip(sheet, indexes)?;
        self.add_copies(sheet, &clip.shapes, by.unwrap_or_default(), by.is_none())
    }

    fn add_copies(
        &mut self,
        sheet: usize,
        shapes: &[Copied],
        [dx, dy]: [f64; 2],
        step: bool,
    ) -> Result<Value> {
        let geom: SheetGeometry = self.geometry(sheet)?.clone();
        let there: Vec<Rect> = (self.sheet(sheet)?.shape_groups.iter())
            .map(|g| shape_box(g, &geom))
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
        let b64 = &base64::engine::general_purpose::STANDARD;
        self.edit(sheet, Recalc::No, |wb, _| {
            let mut added = Vec::new();
            for s in shapes {
                let mut xml = s.xml.clone();
                let mut images = Vec::new();
                for (name, data) in &s.images {
                    let bytes = b64
                        .decode(data)
                        .map_err(|_| bad("not objects of a sheet"))?;
                    let new = image_name(wb, name, &bytes)?;
                    if new != *name {
                        let attr = |n: &str| format!(" r:embed=\"{}\"", escape(n));
                        xml = xml.replace(&attr(name), &attr(&new));
                    }
                    if !wb.opaque.parts.iter().any(|p| p.name == new) {
                        images.push((new, bytes));
                    }
                }
                let key = new_key(wb);
                let ws = &mut wb.sheets[sheet];
                let id = last_id(&ws.shape_groups) + 1;
                let mut g = SheetShapeGroup {
                    to: Some(CellRef::default()),
                    placement: s.placement,
                    key,
                    grp_sp: renamed(&xml, id).ok_or_else(|| bad("not objects of a sheet"))?,
                    images,
                    ..SheetShapeGroup::default()
                };
                place_shape(&mut g, &geom, at(s, d));
                added.push(ws.shape_groups.len());
                ws.shape_groups.push(g);
            }
            Ok(json!({ "indexes": added }))
        })
    }
}
