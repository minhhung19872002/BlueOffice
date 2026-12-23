//! Pictures, shapes and groups over the cells: where they are on the drawn grid, what of them
//! the mouse hits, moving and sizing them (ECMA-376 Part 1, §20.5.2 anchors).

use super::cmd::Recalc;
use super::{drawing_cells, SheetEngine, ViewRequest};
use crate::{EngineError, Result};
use bo_model::sheet::{DrawingKind, SheetShapeGroup};
use bo_sheet::geometry::{Rect, SheetGeometry};
use bo_sheet::shapes::{place_shape, shape_box};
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

fn outline(xml: &str) -> Outline {
    let line = xml.starts_with("<xdr:cxnSp");
    if !line && !xml.starts_with("<xdr:sp") {
        return Outline::Box;
    }
    let preset = tag(xml, "a:prstGeom ").unwrap_or_default();
    if preset.contains("\"line\"") || preset.contains("\"straightConnector1\"") {
        let x = tag(xml, "a:xfrm").unwrap_or_default();
        if x.contains(" rot=\"") {
            return Outline::Box;
        }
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
    if props.contains("<a:noFill") && !xml.contains("<a:t>") {
        Outline::Edge
    } else {
        Outline::Box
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
            outline: outline(&g.grp_sp),
        }
    }

    /// Whether point (`x`, `y`) of the sheet is on the object.
    pub(super) fn contains(&self, geom: &SheetGeometry, x: f64, y: f64) -> bool {
        let r = shape_box(&self.shape, geom);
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
                v["hidden"] = json!(g.hidden);
                // §20.1.2.2.31 picLocks, §20.1.2.2.34 spLocks: noChangeAspect.
                let own = g.grp_sp.split("<xdr:spPr").next().unwrap_or_default();
                v["lockAspect"] = json!(own.contains(" noChangeAspect=\"1\""));
            }
            list.push((v, from, to));
            shapes.push(shape.map(HitArea::new));
        }
        let Some(view) = view else {
            return Ok(list.into_iter().map(|(v, _, _)| v).collect());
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
            .map(|((mut v, from, to), shape)| {
                let b = if let Some(s) = &shape {
                    shape_box(&s.shape, geom)
                } else {
                    let (x, y) = (geom.col_x(from.col), geom.row_y(from.row));
                    Rect {
                        x,
                        y,
                        w: (geom.col_x(to.col) - x).max(0.0),
                        h: (geom.row_y(to.row) - y).max(0.0),
                    }
                };
                v["rect"] = json!(layout.cell_screen_rect(geom, from.row, from.col).map(|at| {
                    json!({ "x": at.x + b.x - geom.col_x(from.col),
                        "y": at.y + b.y - geom.row_y(from.row), "w": b.w, "h": b.h })
                }));
                v
            })
            .collect())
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
        let geom = self.geometry(sheet)?;
        let b = shape_box(&g, geom);
        // A line may be flat; anything else keeps a point to hold.
        let least = |was: f64| was.min(1.0);
        let to = Rect {
            x: (b.x + by[0]).max(0.0),
            y: (b.y + by[1]).max(0.0),
            w: (b.w + size[0]).max(least(b.w)),
            h: (b.h + size[1]).max(least(b.h)),
        };
        if to == b {
            return Ok(json!({ "changed": false }));
        }
        place_shape(&mut g, geom, to);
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
                r#"<xdr:twoCellAnchor{edit}><xdr:from><xdr:col>1</xdr:col><xdr:colOff>63500</xdr:colOff><xdr:row>{r0}</xdr:row><xdr:rowOff>25400</xdr:rowOff></xdr:from><xdr:to><xdr:col>3</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{r1}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>{object}<xdr:clientData/></xdr:twoCellAnchor>"#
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
}
