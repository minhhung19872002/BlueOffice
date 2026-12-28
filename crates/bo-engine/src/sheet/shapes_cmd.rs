//! Pictures, shapes and groups over the cells: where they are on the drawn grid, what of them
//! the mouse hits, moving and sizing them (ECMA-376 Part 1, §20.5.2 anchors).

use super::cmd::Recalc;
use super::shape_arrange::{frame_of, holds_chart, is_group, place_chart, place_frame, turn};
use super::{drawing_cells, SheetEngine, ViewRequest};
use crate::{EngineError, Result};
use bo_model::sheet::{Chart, DrawingKind, SheetShapeGroup, Worksheet};
use bo_sheet::geometry::{Rect, SheetGeometry};
use bo_sheet::shapes::chart_box;
use bo_sheet::viewport::right_to_left;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// How far from a line the mouse still hits it (points).
const REACH: f64 = 4.0;

/// The part of the grid shown, as in [`ViewRequest`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawingView {
    /// Horizontal scroll offset in points.
    pub scroll_x: f64,
    /// Vertical scroll offset in points.
    pub scroll_y: f64,
    /// Viewport width in points.
    pub width: f64,
    /// Viewport height in points.
    pub height: f64,
}

/// What of an object's box takes the mouse.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Outline {
    /// All of it.
    Box,
    /// Its edge: a shape without fill and text.
    Edge,
    /// A straight line from the top left corner, or from the bottom left one.
    Line {
        /// From the bottom left to the top right corner.
        rising: bool,
    },
}

/// An object of the sheet as the mouse meets it.
#[derive(Debug, Clone)]
pub(super) struct HitArea {
    /// The object without its drawing.
    shape: SheetShapeGroup,
    /// Its turn, 60 000ths of a degree.
    rot: i32,
    outline: Outline,
}

/// The tag of the first element `name` in `xml`.
fn tag<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let s = xml.find(&format!("<{name}"))?;
    Some(&xml[s..s + xml[s..].find('>')?])
}

fn on(tag: &str, attr: &str) -> bool {
    ["1", "true"]
        .iter()
        .any(|v| tag.contains(&format!(" {attr}=\"{v}\"")))
}

/// `cNvPr@name` (§20.5.2.8) of an object.
pub(super) fn shape_name(xml: &str) -> Option<String> {
    let t = tag(xml, "xdr:cNvPr ")?;
    let s = t.find(" name=\"")? + 7;
    let name = bo_opc::xml::unescape(&t[s..s + t[s..].find('"')?]);
    (!name.is_empty()).then_some(name)
}

/// `cNvPr@descr` (§20.5.2.8), the alt text of an object.
fn shape_descr(xml: &str) -> Option<String> {
    let t = tag(xml, "xdr:cNvPr ")?;
    let s = t.find(" descr=\"")? + 8;
    Some(bo_opc::xml::unescape(&t[s..s + t[s..].find('"')?]))
}

/// What an object is: `shape`, `picture`, `line` or `group`.
fn object_kind(xml: &str) -> &'static str {
    match xml.trim_start_matches("<xdr:").get(..2) {
        Some("pi") => "picture",
        Some("cx") => "line",
        Some("gr") => "group",
        _ => "shape",
    }
}

fn outline(xml: &str) -> Outline {
    let line = xml.starts_with("<xdr:cxnSp");
    if !line && !xml.starts_with("<xdr:sp") {
        return Outline::Box;
    }
    let preset = tag(xml, "a:prstGeom ").unwrap_or_default();
    if preset.contains("\"line\"") || preset.contains("\"straightConnector1\"") {
        let x = tag(xml, "a:xfrm").unwrap_or_default();
        // One flip of the two makes it rise (§20.1.7.6 xfrm@flipH, @flipV).
        return Outline::Line {
            rising: on(x, "flipH") != on(x, "flipV"),
        };
    }
    let props = xml
        .split("<a:ln")
        .next()
        .and_then(|x| x.split("<xdr:spPr").nth(1))
        .unwrap_or_default();
    let written = xml.contains("<a:t>") || bo_xlsx::equation::is_equation(xml);
    if props.contains("<a:noFill") && !written {
        Outline::Edge
    } else {
        Outline::Box
    }
}

/// A chart with its anchor only.
pub(super) fn anchor_of(c: &Chart) -> Chart {
    Chart {
        from: c.from,
        from_off: c.from_off,
        to: c.to,
        to_off: c.to_off,
        anchor: c.anchor,
        pos: c.pos,
        ext: c.ext,
        ..Chart::default()
    }
}

impl HitArea {
    pub(super) fn new(g: &SheetShapeGroup) -> HitArea {
        HitArea {
            shape: SheetShapeGroup {
                from: g.from,
                from_off: g.from_off,
                to: g.to,
                to_off: g.to_off,
                ext: g.ext,
                placement: g.placement,
                ..SheetShapeGroup::default()
            },
            rot: turn(&g.grp_sp).rot,
            outline: outline(&g.grp_sp),
        }
    }

    /// Its box before turning, in points of the sheet.
    pub(super) fn frame(&self, geom: &SheetGeometry) -> Rect {
        frame_of(&self.shape, self.rot, geom)
    }

    /// Whether point (`x`, `y`) of the sheet is on the object.
    pub(super) fn contains(&self, geom: &SheetGeometry, x: f64, y: f64) -> bool {
        let r = frame_of(&self.shape, self.rot, geom);
        // Back to where the point is on the object that is not turned.
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let (sin, cos) = (-f64::from(self.rot) / 60_000.0).to_radians().sin_cos();
        let (dx, dy) = (x - cx, y - cy);
        let (x, y) = (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos);
        let grown =
            |d: f64| x >= r.x - d && x <= r.x + r.w + d && y >= r.y - d && y <= r.y + r.h + d;
        match self.outline {
            Outline::Box => grown(0.0),
            Outline::Edge => {
                let inside = x > r.x + REACH
                    && x < r.x + r.w - REACH
                    && y > r.y + REACH
                    && y < r.y + r.h - REACH;
                grown(REACH) && !inside
            }
            Outline::Line { rising } => {
                let (y0, dy) = if rising {
                    (r.y + r.h, -r.h)
                } else {
                    (r.y, r.h)
                };
                let len = r.w.hypot(r.h).max(0.01);
                let off = ((x - r.x) * dy - (y - y0) * r.w) / len;
                grown(REACH) && off.abs() <= REACH
            }
        }
    }
}

/// How far the start of a box goes along the columns of `ws` when its left edge goes `by`
/// points to the right on screen and it gets `wider`: on a sheet that runs from the right
/// it starts at its right edge.
pub(super) fn along(ws: &Worksheet, by: f64, wider: f64) -> f64 {
    along_dir(right_to_left(ws), by, wider)
}

pub(super) fn along_dir(rtl: bool, by: f64, wider: f64) -> f64 {
    if rtl {
        -by - wider
    } else {
        by
    }
}

impl SheetEngine {
    /// The objects over the cells, back to front; with `view`, their boxes on the drawn grid.
    pub(super) fn drawings_list(
        &mut self,
        sheet: usize,
        view: Option<DrawingView>,
    ) -> Result<Value> {
        let ws = self.sheet(sheet)?;
        let mut list = Vec::new();
        let mut shapes = Vec::new();
        for (r, _) in ws.drawings() {
            let Some((from, to)) = drawing_cells(ws, r) else {
                continue;
            };
            let shape = (r.kind == DrawingKind::ShapeGroup)
                .then(|| ws.shape_groups.get(r.index))
                .flatten();
            let mut v = json!({ "kind": r.kind, "index": r.index,
                "from": [from.row, from.col], "to": [to.row, to.col] });
            if let Some(g) = shape {
                v["name"] = json!(shape_name(&g.grp_sp));
                v["descr"] = json!(shape_descr(&g.grp_sp));
                v["link"] = super::shape_link_cmd::link_of(&g.grp_sp);
                v["macro"] = json!(super::shape_link_cmd::macro_of(&g.grp_sp));
                v["object"] = json!(object_kind(&g.grp_sp));
                v["hidden"] = json!(g.hidden);
                v["group"] = json!(is_group(&g.grp_sp));
                // A chart does not turn, nor does a group with one.
                v["turns"] = json!(!holds_chart(&g.grp_sp));
                v["takesText"] = json!(super::shape_text_cmd::takes_text(&g.grp_sp));
                v["equation"] = json!(bo_xlsx::equation::is_equation(&g.grp_sp));
                v["ink"] = json!(bo_xlsx::ink::part_of(&g.grp_sp).is_some());
                // §20.1.2.2.31 picLocks, §20.1.2.2.34 spLocks: noChangeAspect.
                let own = g.grp_sp.split("<xdr:spPr").next().unwrap_or_default();
                v["lockAspect"] = json!(own.contains(" noChangeAspect=\"1\""));
            }
            if r.kind == DrawingKind::Chart {
                let name = ws.charts.get(r.index).and_then(|c| c.macro_name.as_deref());
                v["macro"] = json!(name.and_then(super::shape_link_cmd::shown_macro));
            }
            let chart = (r.kind == DrawingKind::Chart)
                .then(|| ws.charts.get(r.index).map(anchor_of))
                .flatten();
            list.push((v, from, to, chart));
            shapes.push(shape.map(HitArea::new));
        }
        let Some(view) = view else {
            return Ok(list.into_iter().map(|(v, ..)| v).collect());
        };
        let req = ViewRequest {
            sheet,
            scroll_x: view.scroll_x,
            scroll_y: view.scroll_y,
            width: view.width,
            height: view.height,
        };
        let (layout, geom) = self.layout(&req)?;
        Ok(list
            .into_iter()
            .zip(shapes)
            .map(|((mut v, from, to, chart), shape)| {
                let b = if let Some(s) = &shape {
                    v["rotation"] = json!(f64::from(s.rot) / 60_000.0);
                    frame_of(&s.shape, s.rot, geom)
                } else if let Some(c) = &chart {
                    chart_box(c, geom)
                } else {
                    let (x, y) = (geom.col_x(from.col), geom.row_y(from.row));
                    Rect {
                        x,
                        y,
                        w: (geom.col_x(to.col) - x).max(0.0),
                        h: (geom.row_y(to.row) - y).max(0.0),
                    }
                };
                v["rect"] = json!(layout
                    .box_screen_rect(from.row, from.col, b)
                    .map(|at| json!({ "x": at.x, "y": at.y, "w": at.w, "h": at.h })));
                v
            })
            .collect())
    }

    /// Moves chart `index` by `by` and changes its size by `size` points.
    pub(super) fn move_chart_by(
        &mut self,
        sheet: usize,
        index: usize,
        by: [f64; 2],
        size: [f64; 2],
    ) -> Result<Value> {
        if by.iter().chain(&size).any(|v| !v.is_finite()) {
            return Err(EngineError::Sheet("bad distance".into()));
        }
        let c = (self.sheet(sheet)?.charts.get(index))
            .filter(|c| c.in_group.is_none())
            .map(anchor_of)
            .ok_or_else(|| EngineError::Sheet("no such chart".into()))?;
        let geom = self.geometry(sheet)?.clone();
        let b = chart_box(&c, &geom);
        let w = (b.w + size[0]).max(1.0);
        let to = Rect {
            x: (b.x + along(self.sheet(sheet)?, by[0], w - b.w)).max(0.0),
            y: (b.y + by[1]).max(0.0),
            w,
            h: (b.h + size[1]).max(1.0),
        };
        if to == b {
            return Ok(json!({ "changed": false }));
        }
        self.edit(sheet, Recalc::No, |wb, _| {
            place_chart(wb, sheet, index, &geom, to)?;
            Ok(json!({ "changed": true }))
        })
    }

    /// Moves object `index` by `by` and changes its size by `size` points.
    pub(super) fn move_shape(
        &mut self,
        sheet: usize,
        index: usize,
        by: [f64; 2],
        size: [f64; 2],
    ) -> Result<Value> {
        let missing = || EngineError::Sheet("no such object".into());
        if by.iter().chain(&size).any(|v| !v.is_finite()) {
            return Err(EngineError::Sheet("bad distance".into()));
        }
        let mut g = self
            .sheet(sheet)?
            .shape_groups
            .get(index)
            .ok_or_else(missing)?
            .clone();
        let rtl = right_to_left(self.sheet(sheet)?);
        let dx = |by, wider| along_dir(rtl, by, wider);
        let geom = self.geometry(sheet)?;
        let rot = turn(&g.grp_sp).rot;
        let b = frame_of(&g, rot, geom);
        // A line may be flat; anything else keeps a point to hold.
        let least = |was: f64| was.min(1.0);
        let w = (b.w + size[0]).max(least(b.w));
        let to = Rect {
            x: b.x + dx(by[0], w - b.w),
            y: b.y + by[1],
            w,
            h: (b.h + size[1]).max(least(b.h)),
        };
        if to == b {
            return Ok(json!({ "changed": false }));
        }
        place_frame(&mut g, rot, geom, to);
        self.edit(sheet, Recalc::No, |wb, _| {
            *wb.sheets[sheet]
                .shape_groups
                .get_mut(index)
                .ok_or_else(missing)? = g;
            Ok(json!({ "changed": true }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{HitInfo, SheetEngine, ViewRequest};
    use super::*;
    use bo_model::sheet::{OpaquePart, OpaqueRel};

    const VIEW: ViewRequest = ViewRequest {
        sheet: 0,
        scroll_x: 0.0,
        scroll_y: 0.0,
        width: 900.0,
        height: 500.0,
    };

    fn sp(id: u32, name: &str, props: &str) -> String {
        format!(
            r#"<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="{id}" name="{name}"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="9" cy="9"/></a:xfrm>{props}</xdr:spPr></xdr:sp>"#
        )
    }

    /// A workbook whose drawing part holds one object of every kind.
    fn file() -> Vec<u8> {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("a.xlsx").unwrap();
        e.set_input(0, 0, 0, "1").unwrap();
        let wb = e.wb.as_deref_mut().unwrap();
        wb.sheets[0].rels.push(OpaqueRel {
            id: "rId9".into(),
            rel_type: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing"
                .into(),
            target: "/xl/drawings/drawing1.xml".into(),
            external: false,
        });
        wb.sheets[0].unknown.push(bo_model::sheet::RawXml {
            after: "sheetData".into(),
            xml: r#"<drawing r:id="rId9"/>"#.into(),
        });
        let rect = r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#;
        let two = |edit: &str, r0: u32, r1: u32, object: &str| {
            format!(
                r"<xdr:twoCellAnchor{edit}><xdr:from><xdr:col>1</xdr:col><xdr:colOff>63500</xdr:colOff><xdr:row>{r0}</xdr:row><xdr:rowOff>25400</xdr:rowOff></xdr:from><xdr:to><xdr:col>3</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{r1}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>{object}<xdr:clientData/></xdr:twoCellAnchor>"
            )
        };
        let pic = r#"<xdr:pic><xdr:nvPicPr><xdr:cNvPr id="2" name="Logo &amp; co"/><xdr:cNvPicPr><a:picLocks noChangeAspect="1"/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="rId1"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="9" cy="9"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic>"#;
        let line = r#"<xdr:cxnSp macro=""><xdr:nvCxnSpPr><xdr:cNvPr id="5" name="Line"/><xdr:cNvCxnSpPr/></xdr:nvCxnSpPr><xdr:spPr><a:xfrm flipV="1"><a:off x="0" y="0"/><a:ext cx="9" cy="9"/></a:xfrm><a:prstGeom prst="line"><a:avLst/></a:prstGeom><a:ln w="12700"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln></xdr:spPr></xdr:cxnSp>"#;
        let drawing = format!(
            r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">{}<xdr:oneCellAnchor><xdr:from><xdr:col>5</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx="1270000" cy="635000"/>{}<xdr:clientData/></xdr:oneCellAnchor><xdr:absoluteAnchor><xdr:pos x="5080000" y="2540000"/><xdr:ext cx="1270000" cy="635000"/>{}<xdr:clientData/></xdr:absoluteAnchor>{}{}{}</xdr:wsDr>"#,
            two(r#" editAs="oneCell""#, 1, 6, pic),
            sp(3, "Frame", &format!("{rect}<a:noFill/>")),
            sp(
                4,
                "Free",
                r#"<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst><a:path w="10" h="10"><a:moveTo><a:pt x="0" y="0"/></a:moveTo><a:lnTo><a:pt x="10" y="0"/></a:lnTo><a:lnTo><a:pt x="10" y="10"/></a:lnTo><a:close/></a:path></a:pathLst></a:custGeom><a:solidFill><a:srgbClr val="00B050"/></a:solidFill>"#
            ),
            two("", 8, 12, line),
            two(
                "",
                14,
                16,
                &sp(6, "Unseen", rect).replace(r#"name="Unseen""#, r#"name="Unseen" hidden="1""#)
            ),
            two(
                "",
                18,
                24,
                &format!(
                    r#"<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="7" name="Group"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="20" cy="10"/><a:chOff x="0" y="0"/><a:chExt cx="20" cy="10"/></a:xfrm></xdr:grpSpPr>{}{}</xdr:grpSp>"#,
                    pic.replace(r#"id="2""#, r#"id="8""#),
                    sp(
                        9,
                        "Right",
                        &format!(r#"{rect}<a:solidFill><a:srgbClr val="4472C4"/></a:solidFill>"#)
                    )
                    .replace(r#"<a:off x="0""#, r#"<a:off x="11""#),
                )
            ),
        );
        let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/></Relationships>"#;
        let png = crate::doc_picture::svg_fallback(
            br##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="#0a0"/></svg>"##,
        )
        .unwrap()
        .0;
        for (name, kind, data) in [
            (
                "/xl/drawings/drawing1.xml",
                Some("application/vnd.openxmlformats-officedocument.drawing+xml"),
                drawing.into_bytes(),
            ),
            (
                "/xl/drawings/_rels/drawing1.xml.rels",
                None,
                rels.as_bytes().to_vec(),
            ),
            ("/xl/media/image1.png", Some("image/png"), png),
        ] {
            wb.opaque.parts.push(OpaquePart {
                name: name.into(),
                content_type: kind.map(str::to_owned),
                data,
            });
        }
        let bytes = e.save("xlsx", 0).unwrap();
        if std::env::var_os("BO_WRITE_CORPUS").is_some() {
            let corpus = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/corpus/sheet");
            std::fs::write(format!("{corpus}/drawing-objects-1.xlsx"), &bytes).unwrap();
        }
        bytes
    }

    fn open(bytes: &[u8]) -> SheetEngine {
        let mut e = SheetEngine::with_bundled_fonts();
        e.open(bytes, "a.xlsx").unwrap();
        e
    }

    fn run(e: &mut SheetEngine, c: &Value) -> Value {
        serde_json::from_str(&e.exec_json(&c.to_string()).unwrap()).unwrap()
    }

    fn list(e: &mut SheetEngine) -> Vec<Value> {
        let view = json!({ "scrollX": 0, "scrollY": 0, "width": 900, "height": 500 });
        run(e, &json!({ "cmd": "drawings", "sheet": 0, "view": view }))
            .as_array()
            .unwrap()
            .clone()
    }

    fn rect(v: &Value) -> [f64; 4] {
        ["x", "y", "w", "h"].map(|k| v["rect"][k].as_f64().unwrap())
    }

    fn hit(e: &mut SheetEngine, x: f64, y: f64) -> Option<usize> {
        match e.hit_test(&VIEW, x, y).unwrap() {
            HitInfo::Shape { index, .. } => Some(index),
            _ => None,
        }
    }

    // source: ECMA-376 Part 1, §20.5.2.33, §20.5.2.24 and §20.5.2.1 (the three anchors),
    // §20.5.2.25 pic, §20.5.2.29 sp, §20.5.2.13 cxnSp.
    #[test]
    fn objects_of_a_file_are_drawn_hit_moved_and_deleted() {
        let mut e = open(&file());
        let all = list(&mut e);
        let names: Vec<_> = all.iter().map(|v| v["name"].as_str().unwrap()).collect();
        assert_eq!(
            names,
            ["Logo & co", "Frame", "Free", "Line", "Unseen", "Group"]
        );
        assert_eq!(all[4]["hidden"], true);
        assert_eq!(all[0]["lockAspect"], true);
        assert_eq!(all[1]["lockAspect"], false);
        let [px, py, pw, ph] = rect(&all[0]);
        let [fx, fy, fw, fh] = rect(&all[1]);
        assert!((fw - 100.0).abs() < 0.01 && (fh - 50.0).abs() < 0.01);
        // Drawn: the picture by its part, the filled free form, the line.
        let page = serde_json::to_string(&e.render(&VIEW).unwrap()).unwrap();
        assert!(page.contains("/xl/media/image1.png"), "{page}");
        // The free form (00B050) and the line (FF0000), each with its colour.
        for rgb in [[0, 176, 80], [255, 0, 0]] {
            let colour = format!("{},{},{}", rgb[0], rgb[1], rgb[2]);
            let named = format!("{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
            assert!(
                page.contains(&colour) || page.to_lowercase().contains(&named),
                "{colour}: {page}"
            );
        }
        let media = run(
            &mut e,
            &json!({ "cmd": "cellMedia", "id": "/xl/media/image1.png" }),
        );
        assert!(media.as_str().is_some_and(|b| b.starts_with("iVBORw0KGgo")));
        // Hit: all of a picture, the edge of an unfilled shape, a line and not its box.
        assert_eq!(hit(&mut e, px + pw / 2.0, py + ph / 2.0), Some(0));
        assert_eq!(hit(&mut e, px - 2.0, py + ph / 2.0), None);
        assert_eq!(hit(&mut e, fx + fw / 2.0, fy + fh / 2.0), None);
        assert_eq!(hit(&mut e, fx + 1.0, fy + fh / 2.0), Some(1));
        let [lx, ly, lw, lh] = rect(&all[3]);
        assert_eq!(hit(&mut e, lx + lw / 2.0, ly + lh / 2.0), Some(3));
        assert_eq!(hit(&mut e, lx + 3.0, ly + lh - 3.0), Some(3));
        assert_eq!(hit(&mut e, lx + 6.0, ly + 6.0), None);
        let [ux, uy, uw, uh] = rect(&all[4]);
        assert_eq!(hit(&mut e, ux + uw / 2.0, uy + uh / 2.0), None);
        // Every kind of anchor moves and sizes to the point, and is saved so.
        for index in 0..4 {
            let r = run(
                &mut e,
                &json!({ "cmd": "moveShape", "sheet": 0, "index": index, "by": [11.5, 7.25],
                    "size": [20.0, 5.0] }),
            );
            assert_eq!(r["changed"], true);
        }
        let check = |now: &[Value]| {
            for (a, b) in all.iter().zip(now).take(4) {
                let (a, b) = (rect(a), rect(b));
                for (k, d) in [11.5, 7.25, 20.0, 5.0].iter().enumerate() {
                    assert!((b[k] - a[k] - d).abs() < 0.01, "{k}: {a:?} {b:?}");
                }
            }
        };
        check(&list(&mut e));
        let saved = e.save("xlsx", 0).unwrap();
        let mut back = open(&saved);
        check(&list(&mut back));
        assert!(e.undo().unwrap());
        // Deleted with its anchor; the others stay as they are.
        run(
            &mut back,
            &json!({ "cmd": "deleteShape", "sheet": 0, "index": 1 }),
        );
        let mut again = open(&back.save("xlsx", 0).unwrap());
        let left = list(&mut again);
        assert_eq!(left.len(), 5);
        assert_eq!(left[1]["name"], "Free");
        assert_eq!(rect(&left[0]), rect(&list(&mut back)[0]));
        assert!(back.undo().unwrap());
        assert_eq!(list(&mut back).len(), 6);
    }

    #[test]
    fn a_picture_keeps_its_size_when_a_column_under_it_grows() {
        let mut e = open(&file());
        let was = rect(&list(&mut e)[0]);
        run(
            &mut e,
            &json!({ "cmd": "resize", "sheet": 0, "rows": false, "first": 1, "last": 1, "size": 150.0 }),
        );
        let now = rect(&list(&mut e)[0]);
        assert!((now[2] - was[2]).abs() < 0.01, "{was:?} {now:?}");
        // Rows above push it down, also in the saved file.
        e.structural(0, true, 0, 1, false).unwrap();
        let down = rect(&list(&mut e)[0]);
        assert!(down[1] > now[1] + 5.0);
        let mut back = open(&e.save("xlsx", 0).unwrap());
        assert_eq!(rect(&list(&mut back)[0]), down);
    }

    fn names(e: &mut SheetEngine) -> Vec<String> {
        (list(e).iter())
            .map(|v| v["name"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn copies_go_where_the_reference_puts_them() {
        let mut e = open(&file());
        let was = rect(&list(&mut e)[1]);
        let near = |a: [f64; 4], b: [f64; 4]| {
            assert!((0..4).all(|k| (a[k] - b[k]).abs() < 0.02), "{a:?} {b:?}");
        };
        let on = |d: f64| [was[0] + d, was[1] + d, was[2], was[3]];
        let dup = json!({ "cmd": "duplicateShapes", "sheet": 0, "indexes": [1] });
        assert_eq!(run(&mut e, &dup)["indexes"], json!([6]));
        near(rect(&list(&mut e)[6]), on(12.0));
        // The place beside it is taken: the next one.
        run(&mut e, &dup);
        near(rect(&list(&mut e)[7]), on(24.0));
        // Dropped with Ctrl: right there.
        run(
            &mut e,
            &json!({ "cmd": "duplicateShapes", "sheet": 0, "indexes": [1], "by": [30.0, 5.0] }),
        );
        near(
            rect(&list(&mut e)[8]),
            [was[0] + 30.0, was[1] + 5.0, was[2], was[3]],
        );
        // Pasted at a cell, twice.
        let data = run(
            &mut e,
            &json!({ "cmd": "copyShapes", "sheet": 0, "indexes": [0, 1] }),
        )["data"]
            .clone();
        let paste = json!({ "cmd": "pasteShapes", "sheet": 0, "data": data, "at": [11, 7] });
        assert_eq!(run(&mut e, &paste)["indexes"], json!([9, 10]));
        run(&mut e, &paste);
        let all = list(&mut e);
        let (a, b) = (rect(&all[9]), rect(&all[11]));
        near(b, [a[0] + 12.0, a[1] + 12.0, a[2], a[3]]);
        // The corner of the box around the two is the cell's: the picture is the left one, the
        // rectangle the upper one. They keep their distance.
        let copies = e.sheet(0).unwrap().shape_groups[9..11].to_vec();
        assert_eq!((copies[0].from.col, copies[0].from_off.0), (7, 0));
        assert_eq!((copies[1].from.row, copies[1].from_off.1), (11, 0));
        let (p, q) = (rect(&all[0]), rect(&all[1]));
        let r = rect(&all[10]);
        assert!((r[0] - a[0] - (q[0] - p[0])).abs() < 0.02);
        assert!((r[1] - a[1] - (q[1] - p[1])).abs() < 0.02);
        assert!(e.undo().unwrap());
        assert_eq!(list(&mut e).len(), 11);
    }

    // §20.5.2.8 cNvPr@id / @name of copies; §15.2.14 image parts in another workbook.
    #[test]
    fn copies_are_saved_and_go_to_another_workbook() {
        let mut e = open(&file());
        let data = run(
            &mut e,
            &json!({ "cmd": "copyShapes", "sheet": 0, "indexes": [0, 3, 5], "cut": true }),
        )["data"]
            .clone();
        assert_eq!(names(&mut e), ["Frame", "Free", "Unseen"]);
        assert!(e.undo().unwrap());
        assert_eq!(list(&mut e).len(), 6);
        // On the same sheet the picture stays one part.
        run(
            &mut e,
            &json!({ "cmd": "pasteShapes", "sheet": 0, "data": data }),
        );
        let saved = e.save("xlsx", 0).unwrap();
        let pkg = bo_opc::Package::read(&saved, &bo_opc::Limits::default()).unwrap();
        let media = (pkg.parts().iter())
            .filter(|p| p.name.starts_with("/xl/media/"))
            .count();
        assert_eq!(media, 1);
        let mut back = open(&saved);
        assert_eq!(list(&mut back).len(), 9);
        assert_eq!(
            back.sheet(0).unwrap().shape_groups[6].placement,
            back.sheet(0).unwrap().shape_groups[0].placement
        );
        let mut other = SheetEngine::with_bundled_fonts();
        other.new_workbook("b.xlsx").unwrap();
        run(
            &mut other,
            &json!({ "cmd": "pasteShapes", "sheet": 0, "data": data, "at": [2, 2] }),
        );
        let mut other = open(&other.save("xlsx", 0).unwrap());
        assert_eq!(names(&mut other), ["Logo & co", "Line", "Group"]);
        let page = serde_json::to_string(&other.render(&VIEW).unwrap()).unwrap();
        assert!(page.contains("/xl/media/drawing_image1.png"), "{page}");
        // Nothing but objects of a sheet comes in.
        for bad in ["", "{}", r#"{"shapes":[]}"#] {
            let c = json!({ "cmd": "pasteShapes", "sheet": 0, "data": bad });
            assert!(other.exec_json(&c.to_string()).is_err());
        }
    }

    #[test]
    fn a_numbered_name_counts_on() {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("a.xlsx").unwrap();
        let shape = json!({ "shapes": [{ "xml": sp(2, "Rectangle 1", ""), "rect": [0, 0, 90, 40],
            "placement": "move", "images": [] }] });
        for _ in 0..2 {
            run(
                &mut e,
                &json!({ "cmd": "pasteShapes", "sheet": 0, "data": shape.to_string() }),
            );
        }
        assert_eq!(names(&mut e), ["Rectangle 1", "Rectangle 2"]);
    }

    // §20.5.2.35 txBody of an object of the file: the part itself is changed.
    #[test]
    fn text_is_typed_into_a_shape_of_the_file() {
        let mut e = open(&file());
        let ask = json!({ "cmd": "shapeText", "sheet": 0, "index": 2 });
        let was = run(&mut e, &ask);
        assert_eq!(was["text"], "");
        assert_eq!(was["size"].as_f64(), Some(11.0));
        for index in [0, 3, 5] {
            let q = json!({ "cmd": "shapeText", "sheet": 0, "index": index });
            assert_eq!(run(&mut e, &q), Value::Null);
            let c = json!({ "cmd": "setShapeText", "sheet": 0, "index": index, "text": "a" });
            assert!(e.exec_json(&c.to_string()).is_err());
        }
        let set = json!({ "cmd": "setShapeText", "sheet": 0, "index": 2, "text": "Một\nhai" });
        assert_eq!(run(&mut e, &set)["changed"], true);
        assert_eq!(run(&mut e, &set)["changed"], false);
        let shown = |e: &mut SheetEngine| {
            serde_json::to_string(&e.render(&VIEW).unwrap())
                .unwrap()
                .contains("hai")
        };
        assert!(shown(&mut e));
        // While it is typed the editor shows the text, not the grid.
        run(
            &mut e,
            &json!({ "cmd": "typeInShape", "sheet": 0, "index": 2 }),
        );
        assert!(!shown(&mut e));
        run(&mut e, &json!({ "cmd": "typeInShape", "sheet": 0 }));
        assert!(shown(&mut e));
        let mut back = open(&e.save("xlsx", 0).unwrap());
        assert_eq!(run(&mut back, &ask)["text"], "Một\nhai");
        assert_eq!(names(&mut back), names(&mut e));
        assert!(e.undo().unwrap());
        assert!(!shown(&mut e));
        assert_eq!(run(&mut e, &ask)["text"], "");
    }

    #[test]
    fn a_protected_sheet_keeps_its_objects() {
        let mut e = open(&file());
        e.exec_json(&json!({ "cmd": "protectSheet", "sheet": 0 }).to_string())
            .unwrap();
        for c in [
            json!({ "cmd": "deleteShape", "sheet": 0, "index": 0 }),
            json!({ "cmd": "moveShape", "sheet": 0, "index": 0, "by": [5, 5] }),
            json!({ "cmd": "duplicateShapes", "sheet": 0, "indexes": [0] }),
            json!({ "cmd": "copyShapes", "sheet": 0, "indexes": [0], "cut": true }),
            json!({ "cmd": "setShapeText", "sheet": 0, "index": 2, "text": "a" }),
        ] {
            assert!(e.exec_json(&c.to_string()).is_err(), "{c}");
        }
        assert_eq!(list(&mut e).len(), 6);
    }

    // §20.5.2.17 grpSp, §20.1.7.5 its xfrm: members keep their places in the file.
    #[test]
    fn objects_are_grouped_turned_and_taken_apart() {
        let mut e = open(&file());
        let was = list(&mut e);
        let seen = |v: &Value| (v["name"].clone(), rect(v), v["rotation"].as_f64().unwrap());
        let one = |i: usize| json!([i]);
        let r = run(
            &mut e,
            &json!({ "cmd": "groupShapes", "sheet": 0, "indexes": [2, 1] }),
        );
        assert_eq!(r["indexes"], one(4));
        let all = list(&mut e);
        // On top, as wide as the two.
        let g = all.last().unwrap();
        assert_eq!(
            (g["index"].as_u64(), g["group"].as_bool()),
            (Some(4), Some(true))
        );
        assert!(g["name"].as_str().unwrap().starts_with("Group "), "{g}");
        let (a, b, box_) = (rect(&was[1]), rect(&was[2]), rect(g));
        assert!((box_[0] - a[0].min(b[0])).abs() < 0.02);
        assert!((box_[2] - ((a[0] + a[2]).max(b[0] + b[2]) - a[0].min(b[0]))).abs() < 0.02);
        // Saved, opened and taken apart: the two as they were.
        let mut back = open(&e.save("xlsx", 0).unwrap());
        let at = (list(&mut back).iter())
            .find(|v| v["name"] == g["name"])
            .unwrap()["index"]
            .clone();
        let r = run(
            &mut back,
            &json!({ "cmd": "ungroupShapes", "sheet": 0, "indexes": [at] }),
        );
        assert_eq!(r["indexes"].as_array().unwrap().len(), 2);
        let mut back = open(&back.save("xlsx", 0).unwrap());
        let now = list(&mut back);
        assert_eq!(now.len(), 6);
        for old in &was[1..3] {
            let (name, r, rot) = seen(old);
            let new = seen(now.iter().find(|v| v["name"] == name).unwrap());
            assert!(
                (0..4).all(|k| (new.1[k] - r[k]).abs() < 0.05),
                "{new:?} {r:?}"
            );
            assert_eq!(new.2, rot);
        }
        // Nothing to take apart, one object is no group.
        for c in ["ungroupShapes", "groupShapes"] {
            let c = json!({ "cmd": c, "sheet": 0, "indexes": [0] });
            assert!(e.exec_json(&c.to_string()).is_err());
        }
    }

    // §20.1.7.6 xfrm@rot, @flipH; the anchor of an object that stands is its turned box.
    #[test]
    fn turning_keeps_the_middle_and_the_size() {
        let mut e = open(&file());
        // Away from the edge: an object that stands is moved in, not over it.
        for index in 0..2 {
            run(
                &mut e,
                &json!({ "cmd": "moveShape", "sheet": 0, "index": index, "by": [0, 60],
                    "size": [0, 0] }),
            );
        }
        let was = list(&mut e);
        let turn = |e: &mut SheetEngine, c: Value| {
            let mut v = json!({ "cmd": "turnShapes", "sheet": 0, "indexes": [0, 1] });
            v.as_object_mut()
                .unwrap()
                .extend(c.as_object().unwrap().clone());
            run(e, &v)
        };
        turn(&mut e, json!({ "by": 90 }));
        let check = |e: &mut SheetEngine, deg: f64| {
            for (a, b) in was.iter().zip(list(e)).take(2) {
                let r = rect(&b);
                assert!((0..4).all(|k| (r[k] - rect(a)[k]).abs() < 0.05), "{a} {b}");
                assert_eq!(b["rotation"].as_f64(), Some(deg));
            }
        };
        check(&mut e, 90.0);
        // The picture stands where it is hit now, and not at its old corner.
        let [x, y, w, h] = rect(&was[0]);
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        assert_eq!(hit(&mut e, cx, cy), Some(0));
        let long = w.max(h) / 2.0 - 3.0;
        let (ox, oy) = if w > h { (long, 0.0) } else { (0.0, long) };
        assert_ne!(hit(&mut e, cx + ox, cy + oy), Some(0));
        assert_eq!(hit(&mut e, cx + oy, cy + ox), Some(0));
        turn(&mut e, json!({ "to": 30 }));
        // Mirrored it leans the other way.
        turn(&mut e, json!({ "flip": [true, false] }));
        check(&mut e, 330.0);
        let mut back = open(&e.save("xlsx", 0).unwrap());
        check(&mut back, 330.0);
        // Moved and sized as it is before turning.
        run(
            &mut back,
            &json!({ "cmd": "moveShape", "sheet": 0, "index": 1, "by": [10, 0], "size": [5, 0] }),
        );
        let r = rect(&list(&mut back)[1]);
        assert!((r[0] - rect(&was[1])[0] - 10.0).abs() < 0.05);
        assert!((r[2] - rect(&was[1])[2] - 5.0).abs() < 0.05);
    }

    #[test]
    fn objects_are_aligned_named_and_hidden() {
        let mut e = open(&file());
        run(
            &mut e,
            &json!({ "cmd": "alignShapes", "sheet": 0, "indexes": [0, 1, 3], "to": "left" }),
        );
        let all = list(&mut e);
        let x = |i: usize| rect(&all[i])[0];
        assert!((x(0) - x(1)).abs() < 0.02 && (x(0) - x(3)).abs() < 0.02);
        let set = json!({ "cmd": "setShapeProps", "sheet": 0, "indexes": [1], "name": "A & <b>" });
        run(&mut e, &set);
        run(
            &mut e,
            &json!({ "cmd": "setShapeProps", "sheet": 0, "indexes": [0, 4], "hidden": true }),
        );
        run(
            &mut e,
            &json!({ "cmd": "setShapeProps", "sheet": 0, "indexes": [4], "hidden": false }),
        );
        let mut back = open(&e.save("xlsx", 0).unwrap());
        let all = list(&mut back);
        assert_eq!(all[1]["name"], "A & <b>");
        assert_eq!(all[0]["hidden"], true);
        assert_eq!(all[4]["hidden"], false);
    }

    fn format(e: &mut SheetEngine, indexes: &[usize], command: &Value) -> Value {
        run(
            e,
            &json!({ "cmd": "formatShapes", "sheet": 0, "indexes": indexes, "command": command }),
        )
    }

    fn drawing_part(bytes: &[u8]) -> String {
        let p = bo_opc::Package::read(bytes, &bo_opc::Limits::default()).unwrap();
        String::from_utf8(p.part("/xl/drawings/drawing1.xml").unwrap().data.clone()).unwrap()
    }

    // source: ECMA-376 Part 1, §20.1.8.54 solidFill, §20.1.2.2.24 ln, §20.1.4.2.15 style.
    #[test]
    fn shapes_take_the_format_commands_of_a_slide() {
        let mut e = open(&file());
        let r = format(&mut e, &[1], &json!({ "cmd": "shapeFormat" }));
        assert_eq!(r["changed"], false);
        assert_eq!(r["result"]["shapeFormat"]["fill"]["kind"], "none", "{r}");
        let before = list(&mut e);
        let red = json!({ "kind": "solid", "color": { "rgb": "FF0000", "transparency": 0 } });
        let r = format(
            &mut e,
            &[1, 2],
            &json!({ "cmd": "setShapeFill", "fill": red }),
        );
        assert_eq!(r["changed"], true, "{r}");
        let r = format(
            &mut e,
            &[1],
            &json!({ "cmd": "setShapeLine", "line": { "fill": red } }),
        );
        assert_eq!(r["changed"], true, "{r}");
        // Where they were, under their names.
        let after = list(&mut e);
        for (a, b) in before.iter().zip(&after) {
            assert_eq!((&a["name"], &a["rect"]), (&b["name"], &b["rect"]));
        }
        let xml = drawing_part(&e.save("xlsx", 0).unwrap());
        assert_eq!(xml.matches("FF0000").count(), 4, "{xml}");
        assert!(!xml.contains("<p:") && !xml.contains("nvPr/>"), "{xml}");
        assert!(xml.contains(r#"id="3" name="Frame""#), "{xml}");
        // One step each.
        for _ in 0..2 {
            assert!(e.undo().unwrap());
        }
        let xml = drawing_part(&e.save("xlsx", 0).unwrap());
        assert_eq!(xml.matches("FF0000").count(), 1, "{xml}");
        let r = format(&mut e, &[1], &json!({ "cmd": "quickStyle", "style": 9 }));
        assert_eq!(r["changed"], true, "{r}");
        assert!(e
            .exec_json(
                r#"{"cmd":"formatShapes","sheet":0,"indexes":[1],"command":{"cmd":"deleteShapes"}}"#
            )
            .is_err());
    }

    // source: ECMA-376 Part 1, §20.1.8.55 srcRect, §20.1.9.18 prstGeom.
    #[test]
    fn a_picture_becomes_a_captioned_diagram_in_one_step() {
        let mut e = open(&file());
        let before = list(&mut e);
        let cmd = json!({
            "cmd": "picturesToSmartArt", "sheet": 0, "indexes": [0],
            "layout": "pictureStrip", "text": "[Text]",
        });
        let r: Value = serde_json::from_str(&e.exec_json(&cmd.to_string()).unwrap()).unwrap();
        assert_eq!(r["smartArt"]["items"][0]["text"], "[Text]", "{r}");
        assert!(r["smartArt"]["items"][0]["picture"].is_string(), "{r}");
        // The picture is gone, the diagram is there.
        assert_eq!(list(&mut e).len(), before.len());
        // A shape is not a picture; a diagram is made of all or nothing.
        let n = list(&mut e)
            .iter()
            .position(|o| o["object"] == "shape")
            .unwrap();
        let bad = json!({
            "cmd": "picturesToSmartArt", "sheet": 0, "indexes": [n],
            "layout": "picture", "text": "[Text]",
        });
        assert!(e.exec_json(&bad.to_string()).is_err());
        assert_eq!(e.wb.as_deref().unwrap().sheets[0].diagrams.len(), 1);
        assert!(e.undo().unwrap());
        assert_eq!(list(&mut e), before);
        assert_eq!(e.wb.as_deref().unwrap().sheets[0].diagrams, []);
    }

    #[test]
    fn a_picture_is_cropped_styled_and_drawn_with_an_effect() {
        let mut e = open(&file());
        // The menu of the artistic effects only reads: the picture as it is, then each effect.
        let r = format(
            &mut e,
            &[0],
            &json!({ "cmd": "pictureArtisticPreviews", "size": 24 }),
        );
        assert_eq!(r["changed"], false, "{r}");
        let previews = r["result"]["picture"]["previews"].as_array().unwrap();
        assert_eq!(
            previews.len(),
            crate::doc_picstyle::artistic_names().count() + 1
        );
        let [x, y, w, h] = rect(&list(&mut e)[0]);
        let r = format(
            &mut e,
            &[0],
            &json!({ "cmd": "pictureCrop", "crop": [50000, 0, 0, 0] }),
        );
        assert_eq!(r["changed"], true, "{r}");
        let now = rect(&list(&mut e)[0]);
        for (a, b) in now.iter().zip([x + w / 2.0, y, w / 2.0, h]) {
            assert!((a - b).abs() < 0.05, "{now:?}");
        }
        let xml = drawing_part(&e.save("xlsx", 0).unwrap());
        // The relationship of the file stays.
        assert!(xml.contains(r#"r:embed="rId1""#), "{xml}");
        assert!(xml.contains(r#"<a:srcRect l="50000""#), "{xml}");
        let r = format(
            &mut e,
            &[0],
            &json!({ "cmd": "pictureQuickStyle", "index": 4 }),
        );
        assert_eq!(r["changed"], true, "{r}");
        let xml = drawing_part(&e.save("xlsx", 0).unwrap());
        assert!(
            xml.contains(r#"prst="ellipse""#) && xml.contains("softEdge"),
            "{xml}"
        );
        // A copy with the effect is shown, the original stays in the file.
        let art = json!({ "cmd": "pictureArtistic", "name": "artisticBlur" });
        assert_eq!(format(&mut e, &[0], &art)["changed"], true);
        assert_eq!(list(&mut e)[0]["name"], "Logo & co");
        let saved = e.save("xlsx", 0).unwrap();
        let xml = drawing_part(&saved);
        assert!(xml.contains("artisticBlur"), "{xml}");
        let mut again = open(&saved);
        let page = serde_json::to_string(&again.render(&VIEW).unwrap()).unwrap();
        assert!(page.contains("/xl/media/"), "{page}");
    }

    /// `clrScheme` part of the theme in a saved file.
    fn saved_theme(file: &[u8]) -> Option<String> {
        let pkg = bo_opc::Package::read(file, &bo_opc::Limits::default()).unwrap();
        let p = (pkg.parts().iter()).find(|p| p.name.starts_with("/xl/theme/"))?;
        Some(String::from_utf8_lossy(&p.data).to_ascii_uppercase())
    }

    // §20.5.2.30 style: the look of a new shape is in the theme.
    #[test]
    fn shapes_are_drawn_and_saved_without_a_theme_in_the_file() {
        const ACCENT: &str = "2F6FB5";
        let drawn = |e: &mut SheetEngine| {
            let page = serde_json::to_string(&e.render(&VIEW).unwrap()).unwrap();
            page.contains("[47,111,181,255]")
        };
        let put = |e: &mut SheetEngine| {
            for (shape, x) in [("rect", 40), ("textBox", 160), ("lineArrow", 280)] {
                run(
                    e,
                    &json!({ "cmd": "putDrawing", "sheet": 0, "rect": [x, 40, 90, 40],
                        "shape": shape, "name": shape, "text": "" }),
                );
            }
        };
        // A new workbook has a theme of its own.
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("a.xlsx").unwrap();
        assert!(saved_theme(&e.save("xlsx", 0).unwrap()).is_some_and(|t| t.contains(ACCENT)));
        put(&mut e);
        assert!(drawn(&mut e));
        assert!(drawn(&mut open(&e.save("xlsx", 0).unwrap())));

        // A file of another program without one keeps being without, but for such shapes.
        let mut e = SheetEngine::with_bundled_fonts();
        e.load(bo_model::sheet::Workbook::new(), "b.xlsx").unwrap();
        assert_eq!(saved_theme(&e.save("xlsx", 0).unwrap()), None);
        put(&mut e);
        assert!(drawn(&mut e));
        for _ in 0..3 {
            assert!(e.undo().unwrap());
        }
        assert!(!drawn(&mut e));
        assert_eq!(saved_theme(&e.save("xlsx", 0).unwrap()), None);
        put(&mut e);
        let saved = e.save("xlsx", 0).unwrap();
        assert!(saved_theme(&saved).is_some_and(|t| t.contains(ACCENT)));
        assert!(drawn(&mut open(&saved)));
    }

    // source: black-box: 54 pt, no box, as large as its text, in the middle of the view.
    #[test]
    fn word_art_is_put_in_the_middle_with_its_shadow_in_one_step() {
        let mut e = open(&file());
        let before = list(&mut e);
        let view = json!({ "scrollX": 0, "scrollY": 0, "width": 800, "height": 500 });
        let put = json!({ "cmd": "putDrawing", "sheet": 0, "rect": [0, 0, 800, 500],
            "view": view, "name": "Rectangle", "text": "Your text here", "wordArt": 1 });
        let i = run(&mut e, &put)["index"].as_u64().unwrap() as usize;
        let all = list(&mut e);
        let [x, y, w, h] = rect(&all[i]);
        assert!((x + w / 2.0 - 400.0).abs() < 1.0 && (y + h / 2.0 - 250.0).abs() < 1.0);
        assert!(
            (w - 331.4).abs() < 10.0 && (h - 73.8).abs() < 1.5,
            "{w} {h}"
        );
        let xml = drawing_part(&e.save("xlsx", 0).unwrap());
        for want in [
            r#"sz="5400""#,
            "outerShdw",
            r#"wrap="none""#,
            "Your text here",
        ] {
            assert!(xml.contains(want), "{want}: {xml}");
        }
        // The text and its shadow, at 40 %.
        let page = serde_json::to_string(&e.render(&VIEW).unwrap()).unwrap();
        assert!(page.contains("[0,0,0,102]"), "{page}");
        // An outlined one has its shadow, too.
        let look = json!({ "cmd": "wordArtStyle", "style": 17 });
        run(
            &mut e,
            &json!({ "cmd": "formatShapes", "sheet": 0, "indexes": [i], "command": look }),
        );
        let page = serde_json::to_string(&e.render(&VIEW).unwrap()).unwrap();
        assert!(page.contains("[0,0,0,128]"), "{page}");
        assert!(e.undo().unwrap());
        let bad = json!({ "cmd": "putDrawing", "sheet": 0, "rect": [0, 0, 800, 500],
            "name": "Rectangle", "text": "x", "wordArt": 99 });
        assert!(e.exec_json(&bad.to_string()).is_err());
        assert_eq!(list(&mut e).len(), before.len() + 1);
        assert!(e.undo().unwrap());
        assert_eq!(list(&mut e), before);
    }

    #[test]
    fn new_objects_are_put_over_the_cells() {
        let mut e = open(&file());
        let mut put = |more: Value| {
            let mut c = json!({ "cmd": "putDrawing", "sheet": 0 });
            for (k, v) in more.as_object().unwrap() {
                c[k] = v.clone();
            }
            run(&mut e, &c)["index"].as_u64().unwrap()
        };
        let shape = json!({ "rect": [300, 40, 90, 60], "shape": "ellipse", "name": "Oval" });
        assert_eq!(put(shape), 6);
        let text = json!({ "rect": [300, 140, 90, 40], "shape": "textBox", "name": "TextBox",
            "text": "Hi" });
        assert_eq!(put(text), 7);
        // Drawn from the lower left to the upper right.
        let line = json!({ "rect": [100, 200, 50, -30], "shape": "lineArrow",
            "name": "Straight Arrow Connector" });
        assert_eq!(put(line), 8);
        let all = list(&mut e);
        let near = |v: &Value, r: [f64; 4]| {
            assert!(
                rect(v).iter().zip(r).all(|(a, b)| (a - b).abs() < 0.05),
                "{v}"
            );
        };
        // In the view the headings are to the left and above.
        near(&all[6], [330.0, 55.0, 90.0, 60.0]);
        near(&all[8], [130.0, 185.0, 50.0, 30.0]);
        assert_eq!(all[6]["name"], "Oval 9");
        assert_eq!(all[8]["object"], "line");
        assert_eq!(all[7]["takesText"], true);
        let changed = format(
            &mut e,
            &[6],
            &json!({ "cmd": "changeShape", "preset": "hexagon" }),
        );
        assert_eq!(changed["changed"], true);
        let xml = drawing_part(&e.save("xlsx", 0).unwrap());
        assert!(
            xml.contains("hexagon") && xml.contains(r#"txBox="1""#),
            "{xml}"
        );
        assert!(xml.contains("flipV"), "{xml}");
        // The connectors, each with its arrow heads (§20.1.10.56).
        for (shape, geom, heads) in [
            ("elbowArrow", "bentConnector3", 1),
            ("curve", "curvedConnector3", 0),
            ("curveDoubleArrow", "curvedConnector3", 2),
        ] {
            let mut e = open(&file());
            let put = json!({ "cmd": "putDrawing", "sheet": 0, "rect": [10, 10, 50, 30],
                "shape": shape, "name": "Line" });
            run(&mut e, &put);
            let xml = drawing_part(&e.save("xlsx", 0).unwrap());
            assert!(xml.contains(geom), "{shape}: {xml}");
            assert_eq!(xml.matches(r#"type="triangle""#).count(), heads, "{shape}");
        }
    }
}
