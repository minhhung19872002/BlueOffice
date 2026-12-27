//! Copied cells pasted as a picture, and pictures linked to their cells
//! ([`bo_sheet::camera`]), which are drawn from the cells each time.

use super::cmd::Recalc;
use super::shape_arrange::{place_frame, set_frame, Turn};
use super::shape_xml;
use super::shapes_copy::{image_name, last_id, new_key};
use super::SheetEngine;
use crate::{EngineError, Result};
use bo_model::sheet::{CellRange, CellRef, ControlPlacement, SheetShapeGroup};
use bo_render::{Command, PageList};
use bo_sheet::camera;
use bo_sheet::geometry::Rect;
use bo_sheet::render::{render_viewport, DrawingOverlay, RenderOptions};
use bo_sheet::viewport::Viewport;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Most rows and columns a picture shows.
const MAX_CELLS: (u32, u32) = (500, 100);
/// Pixels to the point of the stored picture, less for a large one.
const PIXELS: f64 = 4.0;
/// Longest side of the stored picture in pixels.
const MAX_SIDE: f64 = 8000.0;

fn bad(msg: &str) -> EngineError {
    EngineError::Sheet(msg.into())
}

fn clamp(r: CellRange) -> CellRange {
    let row = r.last.row.min(r.first.row + MAX_CELLS.0 - 1);
    let col = r.last.col.min(r.first.col + MAX_CELLS.1 - 1);
    CellRange::new(r.first, CellRef::new(row, col))
}

impl SheetEngine {
    /// The cells of `range` as they are on the screen, without a ground of their own.
    fn cells_page(&mut self, sheet: usize, range: CellRange) -> Result<PageList> {
        let range = clamp(range);
        self.geometry(sheet)?;
        let wb = self.wb.as_deref().ok_or(EngineError::NoDocument)?;
        let geom = self
            .geometry
            .get(sheet)
            .and_then(Option::as_ref)
            .ok_or(EngineError::NoDocument)?;
        let at = geom.range_rect(range);
        if at.w <= 0.0 || at.h <= 0.0 {
            return Err(bad("the cells are hidden"));
        }
        let vp = Viewport {
            scroll_x: at.x,
            scroll_y: at.y,
            width: at.w,
            height: at.h,
            header_width: 0.0,
            header_height: 0.0,
        };
        let opts = RenderOptions {
            locale: self.locale,
            now: self.live.now(),
            headers: Some(false),
            ignore_frozen: true,
            // Not the linked pictures themselves: one could show its own place.
            drawings: self.drawings.clone(),
            images: self.web_images.states(),
            ..RenderOptions::default()
        };
        let mut page = render_viewport(wb, sheet, geom, &vp, &opts, &mut self.fonts);
        let ground = page.commands.iter().position(|c| {
            matches!(c, Command::FillRect { w, h, color, .. }
                if *color == opts.background && *w >= page.width - 0.5 && *h >= page.height - 0.5)
        });
        if let Some(i) = ground {
            page.commands.remove(i);
        }
        Ok(page)
    }

    fn cells_png(&self, page: &PageList) -> Result<Vec<u8>> {
        let side = f64::from(page.width.max(page.height)).max(1.0);
        let scale = PIXELS.min(MAX_SIDE / side) as f32;
        let wb = self.wb()?;
        let mut images = bo_raster::Images::new();
        for c in &page.commands {
            if let Command::Image { image, .. } = c {
                if let Some(b) = super::smartart_cmd::image_bytes(wb, image) {
                    images.insert(image.clone(), b.to_vec());
                }
            }
        }
        let map = bo_raster::render_layer(page, &self.fonts, scale, &images)?;
        map.encode_png().map_err(|_| bad("no picture"))
    }

    /// Pastes the copied cells as a picture with its corner in `at`; `linked`: it shows the
    /// cells as they are later too. `{ index }`, `null` without copied cells.
    pub(super) fn paste_picture(
        &mut self,
        sheet: usize,
        at: CellRef,
        linked: bool,
        name: &str,
    ) -> Result<Value> {
        let Some((from, range)) = self.clip.as_ref().map(|c| (c.sheet, c.pictured())) else {
            return Ok(Value::Null);
        };
        let range = range.ok_or_else(|| EngineError::Sheet(super::clip_parts::AREAS.into()))?;
        self.refresh_drawings();
        let page = self.cells_page(from, range)?;
        let png = self.cells_png(&page)?;
        let geom = self.geometry(sheet)?.clone();
        let place = Rect {
            x: geom.col_x(at.col),
            y: geom.row_y(at.row),
            w: f64::from(page.width),
            h: f64::from(page.height),
        };
        self.edit(sheet, Recalc::No, |wb, _| {
            let id = last_id(&wb.sheets[sheet].shape_groups) + 1;
            let name = bo_opc::xml::escape(&format!("{name} {}", id - 1));
            let (part, link) = if linked {
                let source = &wb.sheets[from].name;
                let text = format!(
                    "{}!{}",
                    bo_sheet::cells::quote_sheet(source),
                    absolute(range)
                );
                (own_part(wb), camera::extension(&text))
            } else {
                (image_name(wb, "", &png)?, String::new())
            };
            let xml = format!(
                r#"<xdr:pic><xdr:nvPicPr><xdr:cNvPr id="{id}" name="{name}"/><xdr:cNvPicPr><a:picLocks noChangeAspect="1"/>{link}</xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="{part}"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic>"#
            );
            let mut e = shape_xml::parse(&xml).ok_or_else(|| bad("no picture"))?;
            let turn = Turn {
                rot: 0,
                flip_h: false,
                flip_v: false,
            };
            set_frame(&mut e, place, turn);
            let mut g = SheetShapeGroup {
                to: Some(CellRef::default()),
                placement: ControlPlacement::Move,
                key: new_key(wb),
                grp_sp: shape_xml::to_text(&e),
                images: vec![(part, png)],
                ..SheetShapeGroup::default()
            };
            place_frame(&mut g, 0, &geom, place);
            let list = &mut wb.sheets[sheet].shape_groups;
            list.push(g);
            Ok(json!({ "index": list.len() - 1 }))
        })
    }

    /// The linked pictures: their keys and the cells they show.
    fn linked_pictures(&self) -> Vec<(String, usize, CellRange)> {
        let Some(wb) = self.wb.as_deref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (i, ws) in wb.sheets.iter().enumerate() {
            for g in ws.shape_groups.iter().filter(|g| !g.hidden) {
                let at = camera::range_of(&g.grp_sp)
                    .and_then(|r| bo_sheet::cells::resolve_ref(wb, i, &r));
                if let Some((sheet, range)) = at {
                    out.push((g.key.clone(), sheet, range));
                }
            }
        }
        out
    }

    /// The drawings over the cells, the linked pictures with what their cells show now.
    pub(super) fn live_drawings(&mut self) -> Arc<BTreeMap<String, DrawingOverlay>> {
        let linked = self.linked_pictures();
        if linked.is_empty() {
            return self.drawings.clone();
        }
        let mut out = (*self.drawings).clone();
        for (key, sheet, range) in linked {
            let Ok(page) = self.cells_page(sheet, range) else {
                continue;
            };
            let Some(old) = out.get_mut(&key) else {
                continue;
            };
            old.commands = shown_in(&old.commands, &page, (old.w, old.h));
        }
        Arc::new(out)
    }

    /// Before saving: the stored pictures of new or changed linked pictures are those of now,
    /// for programs that do not know the link.
    pub(super) fn store_linked_pictures(&mut self) {
        self.refresh_drawings();
        for (key, sheet, range) in self.linked_pictures() {
            let png = self
                .cells_page(sheet, range)
                .and_then(|p| self.cells_png(&p));
            let Ok(png) = png else { continue };
            let Some(wb) = self.wb.as_deref_mut() else {
                return;
            };
            let all = wb.sheets.iter_mut().flat_map(|s| &mut s.shape_groups);
            for g in all.filter(|g| g.key == key && !g.in_file) {
                if let [(_, bytes)] = g.images.as_mut_slice() {
                    bytes.clone_from(&png);
                }
            }
        }
    }
}

/// The drawing of a picture with the cells of `page` in the place of its image, its frame and
/// turn as they are.
fn shown_in(old: &[Command], page: &PageList, (w, h): (f64, f64)) -> Vec<Command> {
    let put = |x: f32, y: f32, w: f32, h: f32| {
        let mut v = vec![
            Command::PushClip { x, y, w, h },
            Command::PushTransform {
                m: [w / page.width, 0.0, 0.0, h / page.height, x, y],
            },
        ];
        v.extend(page.commands.iter().cloned());
        v.extend([Command::PopTransform, Command::PopClip]);
        v
    };
    let mut out = Vec::new();
    let mut found = false;
    for c in old {
        match c {
            Command::Image {
                x,
                y,
                w,
                h,
                rotation,
                ..
            } if !found && *rotation == 0.0 => {
                found = true;
                out.extend(put(*x, *y, *w, *h));
            }
            c => out.push(c.clone()),
        }
    }
    if !found {
        // A stored picture that is not drawn (a metafile).
        out.extend(put(0.0, 0.0, w as f32, h as f32));
    }
    out
}

fn absolute(r: CellRange) -> String {
    let cell = |c: CellRef| format!("${}${}", bo_model::sheet::col_to_letters(c.col), c.row + 1);
    if r.first == r.last {
        cell(r.first)
    } else {
        format!("{}:{}", cell(r.first), cell(r.last))
    }
}

/// A free image part of one linked picture (its bytes change with the cells).
fn own_part(wb: &bo_model::sheet::Workbook) -> String {
    (1..=usize::MAX)
        .map(|n| format!("/xl/media/cells_image{n}.png"))
        .find(|c| super::smartart_cmd::image_bytes(wb, c).is_none())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> SheetEngine {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("a.xlsx").unwrap();
        for (r, c, v) in [(0, 0, "111"), (0, 1, "222"), (1, 0, "333")] {
            e.set_input(0, r, c, v).unwrap();
        }
        run(
            &mut e,
            &json!({ "cmd": "copy", "sheet": 0,
            "range": { "r0": 0, "c0": 0, "r1": 1, "c1": 1 } }),
        );
        e
    }

    fn run(e: &mut SheetEngine, cmd: &Value) -> Value {
        serde_json::from_str(&e.exec_json(&cmd.to_string()).unwrap()).unwrap()
    }

    fn paste(e: &mut SheetEngine, linked: bool) -> Value {
        run(
            e,
            &json!({ "cmd": "pastePicture", "sheet": 0, "row": 3, "col": 4,
            "linked": linked, "name": "Picture" }),
        )
    }

    /// How often `text` (longer than a row number) is drawn on the sheet.
    fn drawn(e: &mut SheetEngine, text: &str) -> usize {
        let vp = Viewport::new(600.0, 300.0);
        let page = e.render_viewport_with(0, &vp, |_| {}).unwrap();
        let hit = |c: &&Command| matches!(c, Command::Glyphs { text: t, .. } if t == text);
        page.commands.iter().filter(hit).count()
    }

    #[test]
    fn a_linked_picture_shows_the_cells_of_now() {
        let mut e = engine();
        assert_eq!(drawn(&mut e, "111"), 1);
        assert_eq!(paste(&mut e, true)["index"], 0);
        assert_eq!(drawn(&mut e, "111"), 2);
        e.set_input(0, 0, 0, "444").unwrap();
        assert_eq!((drawn(&mut e, "111"), drawn(&mut e, "444")), (0, 2));
        // Its reference follows the cells, and it is there again after saving.
        e.rename_sheet(0, "My data").unwrap();
        e.structural(0, true, 0, 1, false).unwrap();
        let bytes = e.save("xlsx", 0).unwrap();
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&bytes, "a.xlsx").unwrap();
        let g = &back.workbook().unwrap().sheets[0].shape_groups[0];
        assert_eq!(
            camera::range_of(&g.grp_sp).as_deref(),
            Some("'My data'!$A$2:$B$3")
        );
        assert_eq!(drawn(&mut back, "444"), 2);
        e.undo().unwrap();
        e.undo().unwrap();
        e.undo().unwrap();
        e.undo().unwrap();
        assert_eq!(e.workbook().unwrap().sheets[0].shape_groups.len(), 0);
    }

    /// A linked picture of a file, also in the alternate content the reference writes, is read,
    /// drawn from its cells and stays one picture when its cells move.
    #[test]
    fn a_linked_picture_of_a_file_follows_its_cells() {
        let mut e = engine();
        paste(&mut e, true);
        let plain = e.save("xlsx", 0).unwrap();
        let mut pkg = bo_opc::Package::read(&plain, &bo_opc::Limits::default()).unwrap();
        let name = "/xl/drawings/drawing1.xml";
        let xml = String::from_utf8(pkg.part(name).unwrap().data.clone()).unwrap();
        let wrapped = xml
            .replace("<xdr:twoCellAnchor", r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" Requires="a14"><xdr:twoCellAnchor"#)
            .replace("</xdr:twoCellAnchor>", "</xdr:twoCellAnchor></mc:Choice><mc:Fallback/></mc:AlternateContent>");
        assert_ne!(wrapped, xml);
        pkg.put_part(name, wrapped.into_bytes());
        for bytes in [plain, pkg.write().unwrap()] {
            let mut e = SheetEngine::with_bundled_fonts();
            e.open(&bytes, "a.xlsx").unwrap();
            assert_eq!(drawn(&mut e, "111"), 2);
            e.structural(0, true, 0, 2, false).unwrap();
            let bytes = e.save("xlsx", 0).unwrap();
            let mut back = SheetEngine::with_bundled_fonts();
            back.open(&bytes, "a.xlsx").unwrap();
            let groups = &back.workbook().unwrap().sheets[0].shape_groups;
            assert_eq!(groups.len(), 1);
            assert_eq!(groups[0].from.row, 5);
            assert_eq!(
                camera::range_of(&groups[0].grp_sp).as_deref(),
                Some("Sheet1!$A$3:$B$4")
            );
            assert_eq!(drawn(&mut back, "111"), 2);
        }
    }

    #[test]
    fn a_picture_stays_as_it_was_pasted() {
        let mut e = engine();
        paste(&mut e, false);
        e.set_input(0, 0, 0, "444").unwrap();
        assert_eq!((drawn(&mut e, "111"), drawn(&mut e, "444")), (0, 1));
        let g = &e.workbook().unwrap().sheets[0].shape_groups[0];
        assert_eq!(camera::range_of(&g.grp_sp), None);
        let (_, png) = &g.images[0];
        let (w, h) = crate::edit::image_size(png).unwrap();
        assert!(w > 300 && h > 100, "{w}x{h}");
        // Without copied cells there is nothing to paste.
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("a.xlsx").unwrap();
        assert_eq!(paste(&mut e, true), Value::Null);
    }
}
