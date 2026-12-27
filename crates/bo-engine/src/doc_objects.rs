//! Drawing objects of a document: the list of the Selection pane (`{"cmd":"docObjects"}`,
//! ECMA-376 Part 1, §17.3.3.9 drawing) and Insert › 3D Models, whose glTF / OBJ / STL model
//! is drawn by `bo-model3d` and placed as a picture (the model itself is not kept).

use crate::edit::EditResult;
use crate::{EngineError, Result};
use bo_edit::Selection;
use bo_model3d::view::View3d;
use serde::Serialize;

/// EMU per point.
const EMU_PT: f64 = 12_700.0;
/// Resolution of the drawn model and its largest side in pixels.
const MODEL_DPI: f64 = 192.0;
const MODEL_MAX: u32 = 1_600;
/// Largest height of an inserted model (points).
const MODEL_HEIGHT: f64 = 288.0;

/// Kind of a drawing object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ObjectKind {
    /// A picture.
    Picture,
    /// A shape.
    Shape,
    /// A shape holding text.
    TextBox,
    /// An embedded or linked object (`w:object`).
    Embedded,
    /// A group of shapes.
    Group,
    /// Hand drawing.
    Ink,
    /// A drawing canvas.
    Canvas,
}

/// A drawing object of the main text, in reading order.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocObject {
    /// What it is.
    pub kind: ObjectKind,
    /// Number among the objects of its kind (from 1).
    pub number: usize,
    /// The name it was given (§20.4.2.5 docPr `name`), empty when it has none of its own.
    pub name: String,
    /// It is hidden (§20.4.2.5 docPr `hidden`).
    pub hidden: bool,
    /// Alternative text (§20.4.2.5 docPr `descr`).
    pub alt: String,
    /// Floating (`wp:anchor`), so its layer can change.
    pub floating: bool,
    /// The selection that covers it (`setSelection`).
    pub selection: Selection,
    /// It is what is selected now.
    pub selected: bool,
    /// Where it is shown; absent when it is not drawn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<ObjectFrame>,
    /// Drawing order (§20.4.2.3 anchor `relativeHeight`), negative behind the text.
    pub layer: i64,
}

/// Page and place (points) of a drawing object.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ObjectFrame {
    /// Page, from 0.
    pub page: usize,
    /// Left.
    pub x: f32,
    /// Top.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

/// Name and / or hide a drawing, in the model and in its kept source XML.
pub(crate) fn set_label(img: &mut bo_model::Image, name: Option<&str>, hidden: Option<bool>) {
    use crate::inspect::package::set_first_attr;
    let mut l = img.label.as_deref().cloned().unwrap_or_default();
    if let Some(n) = name {
        n.trim().clone_into(&mut l.name);
    }
    l.hidden = hidden.unwrap_or(l.hidden);
    if let Some(src) = img.src.as_mut() {
        let mut xml = src.xml.to_string();
        if name.is_some() {
            // The attribute is required: an object that lost its name is a plain "Object".
            let n = if l.name.is_empty() {
                "Object 1"
            } else {
                &l.name
            };
            xml = set_first_attr(&xml, "docPr", "name", n);
        }
        if hidden.is_some() {
            xml = set_first_attr(&xml, "docPr", "hidden", if l.hidden { "1" } else { "0" });
        }
        src.xml = xml.into();
    }
    img.label = bo_model::ObjectLabel::read(&l.name, l.hidden);
    img.set_lock_aspect(l.lock_aspect);
    img.set_link(l.link);
}

/// PNG of a 3D model with its size in points, at most `max_w` wide; `None` when the file is
/// not a model that can be read.
pub(crate) fn model_picture(bytes: &[u8], name: &str, max_w: f64) -> Option<(Vec<u8>, f64, f64)> {
    let (scene, _) = bo_model3d::load(bytes, name).ok()?;
    if scene.triangles() == 0 {
        return None;
    }
    let (lo, hi) = scene.bounds()?;
    let mut view = View3d::fit(lo, hi);
    let (w, h) = view.frame_for(&scene, max_w * EMU_PT, MODEL_HEIGHT * EMU_PT);
    let (pw, ph) = bo_model3d::raster::picture_size(w, h, MODEL_DPI, MODEL_MAX);
    let png = bo_model3d::raster::render_png(&scene, &view, w, h, pw, ph);
    Some((png, w / EMU_PT, h / EMU_PT))
}

impl crate::Engine {
    /// The drawing objects of the document (`docObjects`).
    pub fn doc_objects(&self) -> Result<Vec<DocObject>> {
        let s = self.session.as_ref().ok_or(EngineError::NoDocument)?;
        let current = s.selection().ordered();
        let mut counts = [0_usize; 7];
        let mut out = Vec::new();
        for para in 0..s.paragraph_count() {
            let Some(p) = bo_model::index::para_by_id(s.doc(), para) else {
                continue;
            };
            let text = bo_model::index::para_index_text(p);
            for (at, _) in text
                .char_indices()
                .filter(|(_, ch)| *ch == bo_model::index::OBJECT)
            {
                let (Some(img), Some(selection)) =
                    (s.drawing(para, at), s.drawing_selection(para, at))
                else {
                    continue;
                };
                let kind = match &img.shape {
                    _ if img.ole.is_some() => ObjectKind::Embedded,
                    Some(sh) if sh.text.is_some() => ObjectKind::TextBox,
                    Some(_) => ObjectKind::Shape,
                    None if bo_model::diagram::is_group_name(&img.media) => {
                        let tree = s.doc().media.get(&img.media);
                        if tree.is_some_and(|t| bo_docx::is_canvas(t)) {
                            ObjectKind::Canvas
                        } else {
                            ObjectKind::Group
                        }
                    }
                    None if bo_model::ink::is_ink_name(&img.media) => ObjectKind::Ink,
                    None => ObjectKind::Picture,
                };
                let n = &mut counts[kind as usize];
                *n += 1;
                out.push(DocObject {
                    kind,
                    number: *n,
                    name: img
                        .label
                        .as_ref()
                        .map(|l| l.name.clone())
                        .unwrap_or_default(),
                    hidden: img.is_hidden(),
                    alt: img.description.clone(),
                    floating: img.anchor.is_some(),
                    selection,
                    selected: selection.ordered() == current,
                    frame: self
                        .object_frame(para, at)
                        .map(|(page, [x, y, w, h])| ObjectFrame { page, x, y, w, h }),
                    layer: img.anchor.as_ref().map_or(0, |a| {
                        let h = i64::from(a.relative_height);
                        if a.behind {
                            h - i64::from(u32::MAX) - 1
                        } else {
                            h
                        }
                    }),
                });
            }
        }
        Ok(out)
    }

    /// Answer of `{"cmd":"docObjects"}`.
    pub(crate) fn doc_objects_result(&mut self) -> Result<EditResult> {
        let objects = self.doc_objects()?;
        let mut r = self.query_result()?;
        r.objects = Some(objects);
        Ok(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;

    fn doc() -> Engine {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("a.docx").expect("doc");
        e
    }

    #[test]
    fn a_model_is_inserted_as_a_picture_and_listed() {
        let mut e = doc();
        let glb = bo_model3d::glb::write(&bo_model3d::sample::cube());
        let r = e.insert_image(glb, "cube.glb").expect("insert");
        assert_eq!(r.error, None);
        let objects = e.doc_objects().expect("objects");
        assert_eq!(objects.len(), 1);
        assert_eq!(objects[0].kind, ObjectKind::Picture);
        assert_eq!(objects[0].number, 1);
        assert!(!objects[0].floating);
        // Not taller than the limit, and drawn (not an empty picture).
        let img = e
            .session()
            .and_then(|s| {
                let at = objects[0].selection.anchor;
                s.drawing(at.para, at.offset).cloned()
            })
            .expect("picture");
        assert!(img.height.0 as f64 <= MODEL_HEIGHT * EMU_PT + 1.0);
        let media = e.session().and_then(|s| s.doc().media.get(&img.media));
        assert!(media.is_some_and(|b| b.starts_with(b"\x89PNG") && b.len() > 1_000));
    }

    #[test]
    fn a_broken_model_is_refused() {
        let mut e = doc();
        assert!(e.insert_image(b"glTF broken".to_vec(), "x.glb").is_err());
        assert_eq!(e.doc_objects().expect("objects").len(), 0);
    }

    #[test]
    fn the_command_answers_with_the_selected_object() {
        let mut e = doc();
        let glb = bo_model3d::glb::write(&bo_model3d::sample::cube());
        e.insert_image(glb, "cube.glb").expect("insert");
        let sel = e.doc_objects().expect("objects")[0].selection;
        let set = serde_json::json!({ "cmd": "setSelection", "selection": sel });
        e.command_json(&set.to_string()).expect("select");
        let out = e.command_json(r#"{"cmd":"docObjects"}"#).expect("list");
        let v: serde_json::Value = serde_json::from_str(&out).expect("json");
        assert_eq!(v["objects"][0]["kind"], "picture");
        assert_eq!(v["objects"][0]["selected"], true);
        assert_eq!(v["objects"][0]["selection"]["anchor"]["p"], 0);
    }

    fn run(e: &mut Engine, cmd: &serde_json::Value) -> serde_json::Value {
        serde_json::from_str(&e.command_json(&cmd.to_string()).expect("command")).expect("json")
    }

    /// Two text boxes over a text of several lines.
    fn boxes() -> Engine {
        let mut e = doc();
        let text = "The quick brown fox jumps over the lazy dog. ".repeat(30);
        run(
            &mut e,
            &serde_json::json!({ "cmd": "insertText", "text": text }),
        );
        for _ in 0..2 {
            let r = run(
                &mut e,
                &serde_json::json!({ "cmd": "insertShape", "textBox": true, "width": 200, "height": 60 }),
            );
            assert!(r["error"].is_null(), "{r}");
        }
        e
    }

    fn label(o: &DocObject, more: &serde_json::Value) -> serde_json::Value {
        let at = o.selection.anchor;
        let mut c =
            serde_json::json!({ "cmd": "setDrawingLabel", "para": at.para, "at": at.offset });
        for (k, v) in more.as_object().into_iter().flatten() {
            c[k] = v.clone();
        }
        c
    }

    /// Where the body text ends (selecting an object closes the text box being edited).
    fn text_end(e: &mut Engine) -> f64 {
        let sel = e.doc_objects().expect("objects")[0].selection;
        run(
            e,
            &serde_json::json!({ "cmd": "selectDrawing", "selection": sel }),
        );
        let r = run(e, &serde_json::json!({ "cmd": "move", "motion": "docEnd" }));
        r["caret"]["y"].as_f64().expect("caret")
    }

    #[test]
    fn a_hidden_object_leaves_its_place_to_the_text_and_is_kept_in_the_file() {
        let mut e = boxes();
        let shown = text_end(&mut e);
        for o in e.doc_objects().expect("objects") {
            let r = run(&mut e, &label(&o, &serde_json::json!({ "hidden": true })));
            assert!(r["error"].is_null(), "{r}");
        }
        assert!(text_end(&mut e) < shown, "the text no longer wraps");
        let first = e.doc_objects().expect("objects")[0].clone();
        run(
            &mut e,
            &label(&first, &serde_json::json!({ "name": "Logo & sign" })),
        );

        let bytes = e.save_docx().expect("save");
        let mut again = Engine::with_bundled_fonts();
        again.open(&bytes, "b.docx").expect("open");
        let o = again.doc_objects().expect("objects");
        assert_eq!((o[0].name.as_str(), o[0].hidden), ("Logo & sign", true));
        assert_eq!((o[1].name.as_str(), o[1].hidden), ("", true));
        // Shown again and renamed in a file that keeps its source markup.
        for x in &o {
            run(
                &mut again,
                &label(x, &serde_json::json!({ "hidden": false, "name": "Second" })),
            );
        }
        assert!((text_end(&mut again) - shown).abs() < 0.5);
        let bytes = again.save_docx().expect("save");
        let mut last = Engine::with_bundled_fonts();
        last.open(&bytes, "c.docx").expect("open");
        let o = last.doc_objects().expect("objects");
        assert_eq!((o[1].name.as_str(), o[1].hidden), ("Second", false));
        // One undo step each.
        run(&mut e, &serde_json::json!({ "cmd": "undo" }));
        assert_eq!(e.doc_objects().expect("objects")[0].name, "");
    }

    #[test]
    fn an_inline_picture_cannot_be_hidden() {
        let mut e = doc();
        let glb = bo_model3d::glb::write(&bo_model3d::sample::cube());
        e.insert_image(glb, "cube.glb").expect("insert");
        let o = e.doc_objects().expect("objects")[0].clone();
        let r = run(&mut e, &label(&o, &serde_json::json!({ "hidden": true })));
        assert_eq!(r["error"], "inlinePicture");
        run(&mut e, &label(&o, &serde_json::json!({ "name": "Cube" })));
        assert_eq!(e.doc_objects().expect("objects")[0].name, "Cube");
    }

    #[test]
    fn text_boxes_change_layer() {
        let mut e = boxes();
        let heights = |e: &Engine| -> Vec<u32> {
            let s = e.session().expect("session");
            e.doc_objects()
                .expect("objects")
                .iter()
                .filter_map(|o| s.drawing(o.selection.anchor.para, o.selection.anchor.offset))
                .filter_map(|i| i.anchor.as_ref().map(|a| a.relative_height))
                .collect()
        };
        let first = e.doc_objects().expect("objects")[0].selection;
        run(
            &mut e,
            &serde_json::json!({ "cmd": "selectDrawing", "selection": first }),
        );
        assert!(e.doc_objects().expect("objects")[0].selected);
        let r = run(
            &mut e,
            &serde_json::json!({ "cmd": "pictureOrder", "order": "forward" }),
        );
        assert!(r["error"].is_null(), "{r}");
        let h = heights(&e);
        assert!(h[0] > h[1], "{h:?}");
    }
}
