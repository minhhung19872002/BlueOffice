//! Arrange › Group of BlueDoc: floating shapes, text boxes, pictures and groups become one group
//! ([MS-ODRAWXML] wordprocessingGroup), and a group comes apart again. Commands
//! `{"cmd":"groupDrawings","at":[[para, offset], …]}` and `{"cmd":"ungroupDrawing"}` (the group at
//! the selection), one undo step each.

use crate::edit::EditResult;
use crate::{EngineError, Result};
use bo_layout as style;
use bo_model::{Block, Document, Emu, HalfPoints, Image};
use std::sync::Arc;

/// EMU per point.
const EMU_PT: f64 = 12_700.0;

fn emu(pt: f32) -> i64 {
    (f64::from(pt) * EMU_PT).round() as i64
}

/// `img` with the styles of its text resolved: the text of a group knows none.
pub(crate) fn plain_text(doc: &Document, img: &Image) -> Image {
    let mut img = img.clone();
    let Some(blocks) = img.shape.as_mut().and_then(|s| s.text.as_mut()) else {
        return img;
    };
    for b in blocks {
        let Block::Paragraph(p) = b else { continue };
        let pp = style::para_props(doc, p);
        let base = style::para_style_run(doc, &pp);
        p.props.align = pp.align;
        for r in &mut p.runs {
            let e = style::run_props(doc, &base, &r.props);
            r.props.font = style::slot_families(doc, &e).into_iter().next();
            // §17.3.2.38 sz: 10 points when nothing gives a size.
            r.props.size = e.size.or(Some(HalfPoints(20)));
            r.props.bold = e.bold;
            r.props.italic = e.italic;
            r.props.underline = e.underline;
            r.props.color = doc.run_color(&e);
        }
    }
    img
}

impl crate::Engine {
    /// A media name for a new shape group.
    pub(crate) fn new_group_name(&self, taken: &[(String, Arc<Vec<u8>>)]) -> Option<String> {
        let s = self.session.as_ref()?;
        let mut n = s.part_number_start(1);
        loop {
            let cand = bo_model::diagram::group_name("/word", n);
            if !s.doc().media.contains_key(&cand) && taken.iter().all(|(t, _)| *t != cand) {
                return Some(cand);
            }
            n += 1;
        }
    }

    fn group(&mut self, at: &[(usize, usize)]) -> std::result::Result<(), String> {
        const NO: &str = "cannotGroup";
        let mut at = at.to_vec();
        at.sort_unstable();
        at.dedup();
        if at.len() < 2 {
            return Err(NO.into());
        }
        let s = self.session.as_ref().ok_or(NO)?;
        // (object, its frame on the page in EMU, page)
        let mut items: Vec<(Image, [i64; 4])> = Vec::new();
        let mut page = None;
        for &(para, o) in &at {
            let img = s.drawing(para, o).ok_or(NO)?;
            // Ink stays ink: a group keeps shapes, pictures and charts only.
            if img.anchor.is_none() || img.is_hidden() || bo_model::ink::is_ink_name(&img.media) {
                return Err(NO.into());
            }
            let (pi, f) = self.object_frame(para, o).ok_or(NO)?;
            if *page.get_or_insert(pi) != pi {
                return Err("groupPages".into());
            }
            let place = [
                emu(f[0]),
                emu(f[1]),
                img.width.0.max(1),
                img.height.0.max(1),
            ];
            items.push((plain_text(s.doc(), img), place));
        }
        let left = items.iter().map(|i| i.1[0]).min().ok_or(NO)?;
        let top = items.iter().map(|i| i.1[1]).min().ok_or(NO)?;
        let right = items.iter().map(|i| i.1[0] + i.1[2]).max().ok_or(NO)?;
        let bottom = items.iter().map(|i| i.1[1] + i.1[3]).max().ok_or(NO)?;
        let size = (right - left, bottom - top);
        // The group takes the place of the first object, and the layer of the top one.
        let (first, f) = items.first().cloned().ok_or(NO)?;
        let mut anchor = first.anchor.ok_or(NO)?;
        if anchor.h_align.take().is_some() {
            anchor.h_relative = "page".into();
            anchor.x = Emu(left);
        } else {
            anchor.x = Emu(anchor.x.0 + left - f[0]);
        }
        if anchor.v_align.take().is_some() {
            anchor.v_relative = "page".into();
            anchor.y = Emu(top);
        } else {
            anchor.y = Emu(anchor.y.0 + top - f[1]);
        }
        anchor.polygon = None;
        anchor.polygon_points.clear();
        let layer = |i: &Image| i.anchor.as_ref().map_or(0, |a| a.relative_height);
        items.sort_by_key(|i| layer(&i.0));
        anchor.relative_height = items.last().map_or(0, |i| layer(&i.0));
        anchor.behind = items
            .iter()
            .all(|i| i.0.anchor.as_ref().is_some_and(|a| a.behind));
        let parts: Vec<(Image, (i64, i64))> = items
            .into_iter()
            .map(|(img, p)| (img, (p[0] - left, p[1] - top)))
            .collect();
        let media = |name: &str| s.doc().media.get(name).map(|b| b.to_vec());
        let tree = bo_docx::group_shapes(&parts, size, &media).ok_or(NO)?;
        let name = self.new_group_name(&[]).ok_or(NO)?;
        let img = Image {
            media: name.clone(),
            width: Emu(size.0),
            height: Emu(size.1),
            anchor: Some(anchor),
            crop: None,
            rotation: 0,
            description: String::new(),
            shape: None,
            format: None,
            ole: None,
            label: None,
            src: None,
        };
        let s = self.session.as_mut().ok_or(NO)?;
        s.replace_drawings(&at, vec![img], vec![(name, Arc::new(tree))])
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn ungroup(&mut self) -> std::result::Result<(), String> {
        const NO: &str = "noGroup";
        let s = self.session.as_ref().ok_or(NO)?;
        let (para, at) = s.group_position().ok_or(NO)?;
        let img = s.drawing(para, at).cloned().ok_or(NO)?;
        let tree = s.doc().media.get(&img.media).cloned().ok_or(NO)?;
        let theme = crate::doc_chart::drawing_theme(s.doc());
        let shapes = bo_docx::ungroup_shapes(&tree, (img.width.0, img.height.0), Some(&theme))
            .filter(|s| !s.is_empty())
            .ok_or(NO)?;
        // An inline group stands in the text: its shapes float where it was.
        let mut anchor = match img.anchor {
            Some(a) => a,
            None => crate::doc_chart::anchor_for("inFront", None)?.ok_or(NO)?,
        };
        if anchor.h_align.is_some() || anchor.v_align.is_some() {
            let (_, f) = self.object_frame(para, at).ok_or(NO)?;
            if anchor.h_align.take().is_some() {
                anchor.h_relative = "page".into();
                anchor.x = Emu(emu(f[0]));
            }
            if anchor.v_align.take().is_some() {
                anchor.v_relative = "page".into();
                anchor.y = Emu(emu(f[1]));
            }
        }
        let mut parts: Vec<(String, Arc<Vec<u8>>)> = Vec::new();
        let mut images = Vec::new();
        for (i, u) in (0_u32..).zip(shapes) {
            let mut image = u.image;
            let mut a = anchor.clone();
            a.x = Emu(a.x.0 + u.at.0);
            a.y = Emu(a.y.0 + u.at.1);
            a.relative_height += i;
            image.anchor = Some(a);
            if let Some(tree) = u.group {
                let name = self.new_group_name(&parts).ok_or(NO)?;
                image.media.clone_from(&name);
                parts.push((name, Arc::new(tree)));
            }
            images.push(image);
        }
        let s = self.session.as_mut().ok_or(NO)?;
        s.replace_drawings(&[(para, at)], images, parts)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Run a group command; `None` when `v` is not one.
    pub(crate) fn doc_group_command(
        &mut self,
        v: &serde_json::Value,
    ) -> Result<Option<EditResult>> {
        let ungroup = match v.get("cmd").and_then(serde_json::Value::as_str) {
            Some("groupDrawings") => false,
            Some("ungroupDrawing") => true,
            _ => return Ok(None),
        };
        self.close_text_box()?;
        let error = if self.sec.read_only {
            Some(crate::security::READ_ONLY.to_owned())
        } else if ungroup {
            self.ungroup().err()
        } else {
            let at: Vec<(usize, usize)> = v
                .get("at")
                .cloned()
                .and_then(|a| serde_json::from_value(a).ok())
                .ok_or_else(|| EngineError::BadCommand("groupDrawings: at".into()))?;
            self.group(&at).err()
        };
        let dirty = self.relayout()?;
        let mut r = self.edit_result(dirty, (None, None, None), error)?;
        r.collab = self.collab_after_edit();
        Ok(Some(r))
    }
}

#[cfg(test)]
mod tests {
    use crate::Engine;
    use bo_model::Image;

    fn run(e: &mut Engine, json: &str) -> serde_json::Value {
        let r: serde_json::Value =
            serde_json::from_str(&e.command_json(json).expect("command")).expect("json");
        assert!(r["error"].is_null(), "{json}: {}", r["error"]);
        r
    }

    /// (offset, object) of the drawings of the first paragraph.
    fn objects(e: &Engine) -> Vec<(usize, Image)> {
        let s = e.session().expect("session");
        e.doc_objects()
            .expect("objects")
            .into_iter()
            .map(|o| {
                let at = o.selection.anchor;
                (
                    at.offset,
                    s.drawing(at.para, at.offset).cloned().expect("img"),
                )
            })
            .collect()
    }

    fn two_shapes() -> Engine {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("g.docx").expect("doc");
        run(&mut e, r#"{"cmd":"insertText","text":"Some text"}"#);
        run(
            &mut e,
            r#"{"cmd":"insertShape","preset":"ellipse","width":100,"height":50}"#,
        );
        run(
            &mut e,
            r#"{"cmd":"insertShape","preset":"rect","width":80,"height":60}"#,
        );
        let at = objects(&e)[1].0;
        run(
            &mut e,
            &format!(r#"{{"cmd":"setDrawingFrame","para":0,"at":{at},"dx":150,"dy":40}}"#),
        );
        e
    }

    fn places(e: &Engine) -> Vec<[f32; 4]> {
        objects(e)
            .iter()
            .map(|(at, _)| e.object_frame(0, *at).expect("frame").1)
            .collect()
    }

    fn near(a: &[f32; 4], b: &[f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.2)
    }

    #[test]
    fn shapes_are_grouped_saved_and_ungrouped_where_they_were() {
        let mut e = two_shapes();
        let before = objects(&e);
        let shown = places(&e);
        run(
            &mut e,
            &format!(
                r#"{{"cmd":"groupDrawings","at":[[0,{}],[0,{}]]}}"#,
                before[0].0, before[1].0
            ),
        );
        let group = objects(&e);
        assert_eq!(group.len(), 1);
        assert!(bo_model::diagram::is_group_name(&group[0].1.media));
        let f = places(&e)[0];
        assert!(
            near(
                &[f[0], f[1], 0.0, 0.0],
                &[
                    shown[0][0].min(shown[1][0]),
                    shown[0][1].min(shown[1][1]),
                    0.0,
                    0.0
                ]
            ),
            "{f:?} {shown:?}"
        );
        let r = run(&mut e, r#"{"cmd":"docObjects"}"#);
        assert_eq!(r["format"]["groupTools"], true);
        // The file holds a group, and it is one again when opened.
        let bytes = e.save_docx().expect("save");
        let mut again = Engine::with_bundled_fonts();
        again.open(&bytes, "g.docx").expect("open");
        assert_eq!(objects(&again).len(), 1);
        assert!(bo_model::diagram::is_group_name(
            &objects(&again)[0].1.media
        ));
        // Apart again: the shapes are where they were.
        run(&mut e, r#"{"cmd":"ungroupDrawing"}"#);
        let after = objects(&e);
        assert_eq!(after.len(), 2);
        for (a, b) in after.iter().zip(&before) {
            let (a, b) = (a.1.shape.as_ref(), b.1.shape.as_ref());
            assert_eq!(a.map(|s| &s.preset), b.map(|s| &s.preset));
            assert_eq!(a.map(|s| s.fill), b.map(|s| s.fill));
            assert_eq!(a.map(|s| &s.line), b.map(|s| &s.line));
        }
        for (a, b) in places(&e).iter().zip(&shown) {
            assert!(near(a, b), "{a:?} {b:?}");
        }
        assert!(e.session().is_some_and(|s| !s
            .doc()
            .media
            .keys()
            .any(|k| bo_model::diagram::is_group_name(k))));
        // One undo step each.
        run(&mut e, r#"{"cmd":"undo"}"#);
        assert_eq!(objects(&e).len(), 1);
        run(&mut e, r#"{"cmd":"undo"}"#);
        assert_eq!(objects(&e), before);
    }

    #[test]
    fn text_keeps_its_look_and_a_group_can_be_grouped_again() {
        let mut e = two_shapes();
        for json in [
            r#"{"cmd":"insertShape","textBox":true,"width":120,"height":40}"#,
            r#"{"cmd":"insertText","text":"Label"}"#,
            r#"{"cmd":"closeTextBox"}"#,
        ] {
            run(&mut e, json);
        }
        let at: Vec<usize> = objects(&e).iter().map(|o| o.0).collect();
        assert_eq!(at.len(), 3);
        run(
            &mut e,
            &format!(
                r#"{{"cmd":"groupDrawings","at":[[0,{}],[0,{}]]}}"#,
                at[0], at[1]
            ),
        );
        let at: Vec<usize> = objects(&e).iter().map(|o| o.0).collect();
        run(
            &mut e,
            &format!(
                r#"{{"cmd":"groupDrawings","at":[[0,{}],[0,{}]]}}"#,
                at[0], at[1]
            ),
        );
        assert_eq!(objects(&e).len(), 1);
        run(&mut e, r#"{"cmd":"ungroupDrawing"}"#);
        let parts = objects(&e);
        assert_eq!(parts.len(), 2, "a group and the text box");
        let groups = parts
            .iter()
            .filter(|p| bo_model::diagram::is_group_name(&p.1.media))
            .count();
        assert_eq!(groups, 1);
        let text = parts
            .iter()
            .find_map(|p| p.1.shape.as_ref().and_then(|s| s.text.clone()))
            .expect("text box");
        let bo_model::Block::Paragraph(p) = &text[0] else {
            panic!("paragraph")
        };
        assert_eq!(p.plain_text(), "Label");
        assert!(p.runs[0].props.font.is_some() && p.runs[0].props.size.is_some());
    }

    #[test]
    fn a_shape_takes_a_place_of_the_page_turns_flips_and_resizes() {
        let mut e = two_shapes();
        let at = objects(&e)[1].0;
        run(
            &mut e,
            &format!(
                r#"{{"cmd":"selectDrawing","selection":{{"anchor":{{"p":0,"o":{at}}},"focus":{{"p":0,"o":{}}}}}}}"#,
                at + 3
            ),
        );
        for json in [
            r#"{"cmd":"picturePosition","position":"br"}"#,
            r#"{"cmd":"pictureRotate","degrees":90}"#,
            r#"{"cmd":"pictureFlip","axis":"horizontal"}"#,
            r#"{"cmd":"pictureSize","width":90,"height":30}"#,
        ] {
            run(&mut e, json);
        }
        let img = &objects(&e)[1].1;
        let a = img.anchor.as_ref().expect("floating");
        assert_eq!(a.h_align.as_deref(), Some("right"));
        assert_eq!(a.v_align.as_deref(), Some("bottom"));
        assert_eq!(img.rotation, 5_400_000);
        assert!(img
            .shape
            .as_ref()
            .is_some_and(|s| s.flip_h && s.preset == "rect"));
        let r = run(&mut e, r#"{"cmd":"docObjects"}"#);
        let d = &r["format"]["drawing"];
        assert_eq!(d["width"], 90.0);
        assert_eq!(d["rotation"], 90.0);
        assert_eq!(d["floating"], true);
        assert_eq!(r["format"]["shapeTools"], true);
        run(&mut e, r#"{"cmd":"picturePosition","position":"inline"}"#);
        assert!(objects(&e)[1].1.anchor.is_none());
    }

    #[test]
    fn one_object_cannot_be_grouped() {
        let mut e = two_shapes();
        let at = objects(&e)[0].0;
        let r = e
            .command_json(&format!(r#"{{"cmd":"groupDrawings","at":[[0,{at}]]}}"#))
            .expect("command");
        assert!(r.contains("cannotGroup"));
        assert_eq!(objects(&e).len(), 2);
    }

    #[test]
    fn two_copies_of_a_picture_and_a_shape_are_grouped_where_they_are() {
        let mut e = two_shapes();
        let glb = bo_model3d::glb::write(&bo_model3d::sample::cube());
        e.insert_image(glb, "cube.glb").expect("picture");
        // Floating, and once more with the same image further down.
        run(&mut e, r#"{"cmd":"picturePosition","position":"mc"}"#);
        let (at, img) = objects(&e)
            .into_iter()
            .find(|o| !o.1.media.is_empty())
            .expect("picture");
        let mut copy = img.clone();
        let a = copy.anchor.as_mut().expect("floating");
        a.h_align = None;
        a.v_align = None;
        a.h_relative = "page".into();
        a.v_relative = "page".into();
        a.x = super::Emu(914_400);
        a.y = super::Emu(6_000_000);
        e.session
            .as_mut()
            .expect("session")
            .replace_drawings(&[(0, at)], vec![img.clone(), copy], Vec::new())
            .expect("copy");
        e.relayout().expect("layout");
        let before = objects(&e);
        assert_eq!(before.len(), 4);
        let shown = places(&e);
        let two: Vec<usize> = (0..4).filter(|i| before[*i].1.media == img.media).collect();
        assert!(!near(&shown[two[0]], &shown[two[1]]), "{shown:?}");
        let all: Vec<String> = before.iter().map(|o| format!("[0,{}]", o.0)).collect();
        run(
            &mut e,
            &format!(r#"{{"cmd":"groupDrawings","at":[{}]}}"#, all.join(",")),
        );
        assert_eq!(objects(&e).len(), 1);
        // Written as a group that holds the pictures, and one group again when opened.
        let bytes = e.save_docx().expect("save");
        let mut again = Engine::with_bundled_fonts();
        again.open(&bytes, "g.docx").expect("open");
        let group = objects(&again);
        assert_eq!(group.len(), 1);
        assert!(bo_model::diagram::is_group_name(&group[0].1.media));
        run(&mut e, r#"{"cmd":"ungroupDrawing"}"#);
        let after = places(&e);
        assert_eq!(after.len(), 4);
        for b in &shown {
            assert!(
                after.iter().any(|a| near(a, b)),
                "{b:?} is not in {after:?}"
            );
        }
        let pictures = objects(&e)
            .into_iter()
            .filter(|o| o.1.media == img.media)
            .count();
        assert_eq!(pictures, 2);
    }

    #[test]
    fn a_chart_in_a_group_is_drawn_saved_and_comes_out_as_a_chart() {
        let mut e = two_shapes();
        run(
            &mut e,
            r#"{"cmd":"insertChart","kind":"column","title":"Sales","wrap":"inFront"}"#,
        );
        let before = objects(&e);
        assert_eq!(before.len(), 3, "a selected shape is not replaced");
        let is_chart = |i: &Image| bo_model::chart_part::is_chart_name(&i.media);
        assert_eq!(before.iter().filter(|o| is_chart(&o.1)).count(), 1);
        let shown = places(&e);
        let all: Vec<String> = before.iter().map(|o| format!("[0,{}]", o.0)).collect();
        run(
            &mut e,
            &format!(r#"{{"cmd":"groupDrawings","at":[{}]}}"#, all.join(",")),
        );
        let group = objects(&e);
        assert_eq!(group.len(), 1);
        // Drawn with the chart: another picture than without it.
        let name = group[0].1.media.clone();
        let with = e.media(&name).expect("group").to_vec();
        let bytes = e.save_docx().expect("save");
        let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).expect("package");
        let xml = String::from_utf8_lossy(&pkg.part("/word/document.xml").expect("main").data)
            .into_owned();
        assert!(xml.contains("<wpg:graphicFrame>") && xml.contains("<c:chart "));
        assert_eq!(
            pkg.parts()
                .iter()
                .filter(|p| p.name.contains("/charts/chart"))
                .count(),
            1
        );
        let mut again = Engine::with_bundled_fonts();
        again.open(&bytes, "g.docx").expect("open");
        assert_eq!(objects(&again).len(), 1);
        let name = objects(&again)[0].1.media.clone();
        assert_eq!(again.media(&name).expect("group"), with);
        // Out of the group it is the same chart, where it was.
        for e in [&mut e, &mut again] {
            let at = objects(e)[0].0;
            let s = e.session.as_mut().expect("session");
            let sel = s.drawing_selection(0, at).expect("group");
            s.set_selection(sel);
            run(e, r#"{"cmd":"ungroupDrawing"}"#);
            let after = objects(e);
            assert_eq!(after.len(), 3);
            assert_eq!(after.iter().filter(|o| is_chart(&o.1)).count(), 1);
            for b in &shown {
                assert!(places(e).iter().any(|a| near(a, b)), "{b:?}");
            }
        }
    }
}
