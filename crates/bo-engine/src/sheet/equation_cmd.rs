//! Equations over the cells: insert one, read the ones of an object back in the linear format and
//! change them. An equation is an Office Math zone (ECMA-376 Part 1, §22.1.2.77 oMath) in an
//! `a14:m` of a paragraph of a text box ([MS-ODRAWXML] 2.6); `bo_xlsx::equation` writes the
//! alternate content around the box.

use super::cmd::Recalc;
use super::shape_arrange::{frame_of, place_frame, set_frame, turn_of, Turn};
use super::shape_xml::{self, elements, local};
use super::shapes_copy::{last_id, new_key};
use super::SheetEngine;
use crate::equation as eq;
use crate::slide_edit::equation as slide;
use crate::{EngineError, Result};
use bo_model::sheet::{CellRef, ControlPlacement, SheetShapeGroup};
use bo_model::slide::{XmlElement, XmlNode};
use bo_sheet::geometry::Rect;
use serde_json::{json, Value};

/// Size of a new equation in points, as of new text boxes on a sheet.
const SIZE: f32 = 11.0;
/// Insets of a text box, both sides together (§21.1.2.1.1 bodyPr).
const INSETS: (f64, f64) = (14.4, 7.2);

fn bad(what: &str) -> EngineError {
    EngineError::Sheet(what.into())
}

fn is_zone(e: &XmlElement) -> bool {
    local(&e.name) == "m" && elements(e).any(|c| matches!(local(&c.name), "oMath" | "oMathPara"))
}

/// The `a14:m` elements of `e` in reading order.
fn zones<'a>(e: &'a XmlElement, out: &mut Vec<&'a XmlElement>) {
    for c in elements(e) {
        if is_zone(c) {
            out.push(c);
        } else {
            zones(c, out);
        }
    }
}

/// Equation `index` of `e`; `index` counts down on the way.
fn zone_mut<'a>(e: &'a mut XmlElement, index: &mut usize) -> Option<&'a mut XmlElement> {
    for c in &mut e.children {
        let XmlNode::Element(c) = c else { continue };
        if is_zone(c) {
            if *index == 0 {
                return Some(c);
            }
            *index -= 1;
        } else if let Some(found) = zone_mut(c, index) {
            return Some(found);
        }
    }
    None
}

/// `object` with `text` as its equation `index`, in the letters the equation has.
fn with_equation(object: &str, index: usize, text: &str, latex: bool) -> Option<XmlElement> {
    let mut e = shape_xml::parse(object)?;
    let m = zone_mut(&mut e, &mut { index })?;
    let display = slide::omml(m).is_some_and(|x| eq::is_display(&x));
    let new = slide::text_zone(text, latex, display, slide::props_of(m).as_ref()).ok()?;
    let old = m.children.iter_mut().find_map(|c| match c {
        XmlNode::Element(c) if matches!(local(&c.name), "oMath" | "oMathPara") => Some(c),
        _ => None,
    })?;
    *old = new;
    Some(e)
}

/// Font size of the only equation of a box that holds nothing else.
fn alone(object: &XmlElement) -> Option<f32> {
    let body = shape_xml::body(object)?;
    let mut list = Vec::new();
    zones(object, &mut list);
    let [m] = list.as_slice() else {
        return None;
    };
    let one = elements(body)
        .filter(|e| local(&e.name) == "p")
        .try_fold(0, |n, _| (n == 0).then_some(1))?;
    if one != 1 || !shape_xml::text_of(body).trim().is_empty() {
        return None;
    }
    let size = slide::props_of(m)
        .and_then(|p| shape_xml::attr(&p, "sz")?.parse::<f32>().ok())
        .map_or(SIZE, |v| v / 100.0);
    Some(size)
}

impl SheetEngine {
    /// Width and height of a box around the equation `text` in letters of `size` points.
    fn equation_box(&mut self, text: &str, latex: bool, size: f32) -> (f64, f64) {
        let (w, h) = slide::text_extent(text, latex, size, &mut self.fonts);
        ((w + INSETS.0).max(18.0), (h + INSETS.1).max(18.0))
    }

    /// The equations of object `index` (`null`: one the linear format cannot hold) and the
    /// ready-made ones: `{ items, templates }`.
    pub(super) fn equations(&mut self, sheet: usize, index: Option<usize>) -> Result<Value> {
        let object = match index {
            Some(i) => {
                let g = self.sheet(sheet)?.shape_groups.get(i);
                shape_xml::parse(&g.ok_or_else(|| bad("no such object"))?.grp_sp)
            }
            None => None,
        };
        let mut list = Vec::new();
        if let Some(e) = &object {
            zones(e, &mut list);
        }
        let items: Vec<Value> = list
            .into_iter()
            .map(|m| {
                slide::omml(m)
                    .and_then(|x| eq::info(&x, false))
                    .map_or(Value::Null, |i| json!(i))
            })
            .collect();
        Ok(json!({ "items": items, "templates": eq::templates(&mut self.fonts) }))
    }

    /// A text box with the equation `text`, or an empty one, at the corner of `cell`: `{ index }`.
    pub(super) fn insert_equation(
        &mut self,
        sheet: usize,
        [row, col]: [u32; 2],
        text: &str,
        latex: bool,
        blank: bool,
        name: &str,
    ) -> Result<Value> {
        let zone = if blank {
            slide::blank_zone(true)
        } else {
            slide::text_zone(text, latex, true, slide::new_props(SIZE).as_ref())
        };
        let zone = zone.map_err(|_| bad("not an equation"))?;
        let (w, h) = self.equation_box(if blank { "x" } else { text }, latex, SIZE);
        let geom = self.geometry(sheet)?.clone();
        let at = Rect {
            x: geom.col_x(col),
            y: geom.row_y(row),
            w,
            h,
        };
        let zone = shape_xml::to_text(&zone);
        self.edit(sheet, Recalc::No, |wb, _| {
            let id = last_id(&wb.sheets[sheet].shape_groups) + 1;
            let name = bo_opc::xml::escape(&format!("{name} {}", id - 1));
            let xml = format!(
                concat!(
                    r#"<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="{id}" name="{name}"/><xdr:cNvSpPr txBox="1"/></xdr:nvSpPr>"#,
                    r#"<xdr:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></xdr:spPr>"#,
                    r#"<xdr:txBody><a:bodyPr vertOverflow="clip" horzOverflow="clip" wrap="none" rtlCol="0" anchor="t"><a:spAutoFit/></a:bodyPr><a:lstStyle/>"#,
                    r#"<a:p><a14:m xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main">{zone}</a14:m><a:endParaRPr sz="1100"/></a:p></xdr:txBody></xdr:sp>"#
                ),
                id = id,
                name = name,
                zone = zone,
            );
            let mut e = shape_xml::parse(&xml).ok_or_else(|| bad("not an equation"))?;
            set_frame(&mut e, at, Turn::default());
            let mut g = SheetShapeGroup {
                to: Some(CellRef::default()),
                placement: ControlPlacement::MoveAndSize,
                key: new_key(wb),
                grp_sp: shape_xml::to_text(&e),
                ..SheetShapeGroup::default()
            };
            place_frame(&mut g, 0, &geom, at);
            let list = &mut wb.sheets[sheet].shape_groups;
            list.push(g);
            Ok(json!({ "index": list.len() - 1 }))
        })
    }

    /// Gives equation `item` of object `index` the content `text`; a box with nothing else takes
    /// the size of the new one.
    pub(super) fn set_equation(
        &mut self,
        sheet: usize,
        index: usize,
        item: usize,
        text: &str,
        latex: bool,
    ) -> Result<Value> {
        let missing = || bad("no such equation");
        let g = (self.sheet(sheet)?.shape_groups.get(index)).ok_or_else(missing)?;
        let (own, turn) = {
            let e = with_equation(&g.grp_sp, item, text, latex).ok_or_else(missing)?;
            (alone(&e), turn_of(&e))
        };
        let g = g.clone();
        let size = own.map(|s| self.equation_box(text, latex, s));
        let geom = self.geometry(sheet)?.clone();
        let mut at = frame_of(&g, turn.rot, &geom);
        if let Some((w, h)) = size {
            (at.w, at.h) = (w, h);
        }
        self.edit(sheet, Recalc::No, |wb, _| {
            let done = bo_xlsx::group::edit_object(wb, sheet, index, &|xml| {
                let mut e = with_equation(xml, item, text, latex)?;
                set_frame(&mut e, at, turn);
                Some(shape_xml::to_text(&e))
            });
            let g = wb.sheets[sheet].shape_groups.get_mut(index);
            let (true, Some(g)) = (done, g) else {
                return Err(missing());
            };
            if size.is_some() {
                place_frame(g, turn.rot, &geom, at);
            }
            Ok(json!({ "index": index }))
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn run(e: &mut SheetEngine, cmd: &Value) -> Value {
        serde_json::from_str(&e.exec_json(&cmd.to_string()).unwrap()).unwrap()
    }

    fn linear(e: &mut SheetEngine) -> Vec<String> {
        let v = run(e, &json!({ "cmd": "equation", "sheet": 0, "index": 0 }));
        v["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["linear"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn an_equation_is_kept_in_the_file_and_changes() {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("a.xlsx").unwrap();
        let r = run(
            &mut e,
            &json!({ "cmd": "insertEquation", "sheet": 0, "cell": [2, 1], "text": "a/b=c^2", "name": "TextBox" }),
        );
        assert_eq!(r["index"], 0);
        assert_eq!(linear(&mut e), ["a/b=c^2"]);

        let file = e.save("xlsx", 0).unwrap();
        let mut again = SheetEngine::with_bundled_fonts();
        again.open(&file, "a.xlsx").unwrap();
        assert_eq!(linear(&mut again), ["a/b=c^2"]);
        let o = run(&mut again, &json!({ "cmd": "drawings", "sheet": 0 }));
        let one = &o[0];
        assert_eq!(one["equation"], true, "{o}");
        assert_eq!(one["takesText"], false);
        assert_eq!(one["from"], json!([2, 1]));

        run(
            &mut again,
            &json!({ "cmd": "setEquation", "sheet": 0, "index": 0, "item": 0, "text": "x+y" }),
        );
        assert_eq!(linear(&mut again), ["x+y"]);
        let changed = again.save("xlsx", 0).unwrap();
        let pkg = bo_opc::Package::read(&changed, &bo_opc::Limits::default()).unwrap();
        let drawing = pkg.part("/xl/drawings/drawing1.xml").unwrap();
        let xml = String::from_utf8(drawing.data.clone()).unwrap();
        assert_eq!(xml.matches("Requires=\"a14\"").count(), 1, "{xml}");
        assert!(
            xml.contains("<a:t>x+y</a:t>"),
            "the fallback follows: {xml}"
        );
        let mut third = SheetEngine::with_bundled_fonts();
        third.open(&changed, "a.xlsx").unwrap();
        assert_eq!(linear(&mut third), ["x+y"]);

        again.undo().unwrap();
        assert_eq!(linear(&mut again), ["a/b=c^2"]);
    }

    #[test]
    fn an_empty_equation_is_refused() {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("a.xlsx").unwrap();
        let cmd = json!({ "cmd": "insertEquation", "sheet": 0, "cell": [0, 0], "text": " ", "name": "TextBox" });
        assert!(e.exec_json(&cmd.to_string()).is_err());
        let q = run(&mut e, &json!({ "cmd": "equation", "sheet": 0 }));
        assert_eq!(q["items"], json!([]));
        assert!(q["templates"].as_array().unwrap().len() > 1);
    }
}
