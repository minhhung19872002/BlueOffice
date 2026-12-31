//! Pictures, shapes and text boxes of an open header or footer (ECMA-376 Part 1, §17.10 with
//! §20.4 drawing objects): they are selected, moved, formatted and typed into as those of the
//! main text. The commands of the main text run on the story session of the header, over the
//! page laid out with nothing but the header, and what they change is mirrored into the document
//! like everything else typed in a header.

use crate::edit::{Command, EditResult};
use crate::nav;
use crate::story::HfEdit;
use crate::textbox::{DrawingInfo, Objects};
use crate::{Engine, EngineError, Result};
use bo_edit::Session;
use bo_layout::{IncrementalLayout, LayoutDocument};
use bo_model::Document;
use serde_json::Value;

/// The document, put aside while a command runs on the open header or footer.
pub(crate) struct StoryHost {
    main: Session,
    layout: IncrementalLayout,
    hf: Box<HfEdit>,
}

/// What a command on the objects of a header left behind.
struct Done<R> {
    out: R,
    /// Pages to draw again.
    dirty: Vec<usize>,
}

/// Commands about drawing objects.
fn is_object_command(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::InsertShape { .. }
            | Command::SetDrawingFrame { .. }
            | Command::SelectDrawing { .. }
            | Command::SetDrawingLabel { .. }
            | Command::SetPicturePosition { .. }
            | Command::LinkTextBoxes { .. }
            | Command::BreakTextLink { .. }
            | Command::EditTextBox { .. }
            | Command::CloseTextBox
            // Several of them are one step.
            | Command::HistoryLen
            | Command::MergeHistory { .. }
    )
}

/// JSON commands about drawing objects that are no [`Command`].
fn is_object_name(name: &str) -> bool {
    ["picture", "shape", "drawing"]
        .iter()
        .any(|p| name.starts_with(p))
        || matches!(
            name,
            "setDrawingLayout"
                | "groupDrawings"
                | "ungroupDrawing"
                | "editDrawingPoint"
                | "docObjects"
                | "objectPicture"
                | "setShapeDefault"
        )
}

impl Engine {
    /// The page of the open header or footer with nothing else on it; the pages before are empty.
    pub(crate) fn story_layout(
        &mut self,
        main: &Document,
        story: &Document,
        pages: &LayoutDocument,
        (page, header): (usize, bool),
    ) -> Result<LayoutDocument> {
        let opts = bo_layout::LayoutOptions {
            view: self.view,
            field_codes: self.field_codes,
            marks: self.mark_filter(),
        };
        let shown = crate::views::view_document(main, self.view_layout());
        let only = bo_layout::story_page(
            shown.as_ref().unwrap_or(main),
            story,
            &pages.pages,
            page,
            header,
            &mut self.fonts,
            &mut self.cache,
            opts,
        )?;
        let Some(only) = only else {
            return Ok(LayoutDocument { pages: Vec::new() });
        };
        let blank = bo_layout::Page {
            lines: Vec::new(),
            items: Vec::new(),
            ..only.clone()
        };
        let mut out = vec![blank; page];
        out.push(only);
        Ok(LayoutDocument { pages: out })
    }

    /// The layout update of a command that runs on the open header; `None`: no such command runs.
    pub(crate) fn relayout_story(&mut self) -> Option<Result<Vec<usize>>> {
        let host = self.story_host.take()?;
        let session = self.session.take();
        let laid = match session.as_ref() {
            Some(s) => self.story_layout(
                host.main.doc(),
                s.doc(),
                host.layout.document(),
                (host.hf.page, host.hf.header),
            ),
            None => Err(EngineError::NoDocument),
        };
        self.session = session;
        self.story_host = Some(host);
        Some(laid.map(|l| {
            self.layout = IncrementalLayout::fixed(l);
            Vec::new()
        }))
    }

    /// Run `f` with the open header or footer in place of the document, then mirror its changes.
    fn in_story<R>(&mut self, f: impl FnOnce(&mut Engine) -> Result<R>) -> Result<Done<R>> {
        let (Some(mut hf), Some(main)) = (self.hf.take(), self.session.take()) else {
            return Err(EngineError::NoDocument);
        };
        crate::story::sync_tracking(&mut hf.sub, &main);
        let sub = std::mem::replace(&mut hf.sub, Session::new(Document::default()));
        self.session = Some(sub);
        let shown = IncrementalLayout::fixed(std::mem::take(&mut hf.layout));
        let layout = std::mem::replace(&mut self.layout, shown);
        self.story_host = Some(Box::new(StoryHost { main, layout, hf }));
        let hold = std::mem::replace(&mut self.collab_hold, true);
        let out = f(self);
        self.collab_hold = hold;
        let Some(host) = self.story_host.take() else {
            return Err(EngineError::NoDocument);
        };
        let StoryHost {
            main,
            layout,
            mut hf,
        } = *host;
        let sub = self.session.replace(main);
        let shown = std::mem::replace(&mut self.layout, layout);
        hf.layout = shown.document().clone();
        if let Some(sub) = sub {
            hf.sub = sub;
        }
        let dirty = self.mirror_header(&mut hf);
        self.hf = Some(hf);
        Ok(Done {
            out: out?,
            dirty: dirty?,
        })
    }

    /// Close the text box open in the header or footer; `false`: none is.
    pub(crate) fn close_story_box(&mut self) -> Result<bool> {
        if self.hf.is_none() || self.textbox.is_none() {
            return Ok(false);
        }
        self.in_story(Engine::close_text_box).map(|d| d.out)
    }

    /// The object of the open header or footer at (`x`, `y`) on page `page`.
    pub(crate) fn story_object_at(&self, page: usize, x: f32, y: f32) -> Option<DrawingInfo> {
        let hf = self.hf.as_ref()?;
        let of = Objects {
            session: &hf.sub,
            layout: &hf.layout,
        };
        of.hit(page, x, y).or_else(|| {
            let (at, _) = nav::picture_at(&hf.layout, &hf.sub, page, x, y)?.ordered();
            of.frame(at.para, at.offset)
        })
    }

    /// The object that is the whole selection of the open header or footer.
    pub(crate) fn story_selected_object(&self) -> Option<DrawingInfo> {
        let hf = self.hf.as_ref()?;
        let (at, _) = hf.sub.selected_object()?.ordered();
        let of = Objects {
            session: &hf.sub,
            layout: &hf.layout,
        };
        of.frame(at.para, at.offset)
    }

    /// Run `cmd` when it is about an object of the open header or footer, or goes to the text of
    /// one. `None`: a command of the header's own text.
    pub(crate) fn story_object_command(&mut self, cmd: &Command) -> Result<Option<EditResult>> {
        let Some(hf) = self.hf.as_ref() else {
            return Ok(None);
        };
        let picks = match cmd {
            Command::Click {
                page, x, y, count, ..
            } => *count == 1 && self.story_object_at(*page, *x, *y).is_some(),
            _ => false,
        };
        let on_object = hf.sub.selected_object().is_some() && crate::textbox::puts_content(cmd);
        let about = is_object_command(cmd);
        if !(picks || on_object || about || self.textbox.is_some()) {
            return Ok(None);
        }
        let done = self.in_story(|e| match e.drawing_command(cmd)? {
            Some(r) => Ok(Some(r)),
            None if picks || about => e.command_inner(cmd.clone(), None).map(Some),
            None => Ok(None),
        })?;
        let Some(inner) = done.out else {
            return Ok(None);
        };
        let mut r = self.story_result(done.dirty, inner.error)?;
        if r.drawing.is_none() {
            r.drawing = inner.drawing;
        }
        r.count = inner.count;
        r.clip = inner.clip;
        r.corrected = inner.corrected;
        r.pasted_other = inner.pasted_other;
        r.left_out = inner.left_out;
        Ok(Some(r))
    }

    /// Insert a picture into the open header or footer.
    pub(crate) fn insert_story_image(&mut self, bytes: Vec<u8>, name: &str) -> Result<EditResult> {
        self.close_story_box()?;
        let done = self.in_story(|e| e.insert_image(bytes, name))?;
        let mut r = self.story_result(done.dirty, done.out.error)?;
        r.collab = self.collab_after_edit();
        Ok(r)
    }

    /// Answer of the JSON command `v` when it is about objects and a header or footer is open.
    pub(crate) fn story_object_json(
        &mut self,
        v: &Value,
        now: Option<f64>,
    ) -> Result<Option<String>> {
        let name = v.get("cmd").and_then(Value::as_str).unwrap_or_default();
        // Commands of the main bridge come through [`Self::story_object_command`], but for those
        // that change the shape whose text is open.
        let on_box = self.textbox.is_some() && crate::doc_drawing_steps::changes_drawing(v);
        if self.hf.is_none() || !(is_object_name(name) || on_box) {
            return Ok(None);
        }
        let mut v = v.clone();
        if let (Some(ms), Some(o)) = (now, v.as_object_mut()) {
            o.insert("now".into(), serde_json::json!(ms));
        }
        let done = self.in_story(|e| e.command_json_free(&v.to_string()))?;
        let bad = |e: serde_json::Error| EngineError::BadCommand(e.to_string());
        let inner: Value = serde_json::from_str(&done.out).map_err(bad)?;
        // An answer without the state of the document.
        if inner.get("selection").is_none() {
            return Ok(Some(done.out));
        }
        let mut r = self.story_result(done.dirty, None)?;
        r.collab = self.collab_after_edit();
        let mut out = serde_json::to_value(&r).map_err(bad)?;
        if let (Some(to), Value::Object(from)) = (out.as_object_mut(), inner) {
            for (k, v) in from {
                if k == "error" || (k != "review" && !to.contains_key(&k)) {
                    to.insert(k, v);
                }
            }
        }
        Ok(Some(out.to_string()))
    }

    /// The text box open in the header or footer takes the place of its text in `r`.
    pub(crate) fn add_story_box(&self, r: &mut EditResult) {
        let (Some(hf), Some(be)) = (self.hf.as_ref(), self.textbox.as_ref()) else {
            return;
        };
        let sel = be.sub.selection();
        r.selection = sel;
        nav::with_story(be.story(), || {
            r.caret = nav::caret_rect(&hf.layout, sel.focus);
            r.rects = nav::shown_rects(&hf.layout, &be.sub, sel);
        });
        let shape = std::mem::replace(&mut *r.format, be.sub.format_state());
        // Shape Format stays while the text of the shape is edited.
        r.format.shape_tools = shape.shape_tools;
        r.format.drawing = shape.drawing;
        r.format.section = shape.section;
        r.format.can_undo |= shape.can_undo;
        r.format.can_redo |= shape.can_redo;
        r.format.table = None;
        let of = Objects {
            session: &hf.sub,
            layout: &hf.layout,
        };
        r.drawing = of.frame(be.para, be.at);
        if let Some(s) = r.story.as_mut() {
            s.text_box = true;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::edit::{Command, EditResult};
    use crate::Engine;

    fn run(e: &mut Engine, json: &str) -> EditResult {
        e.command(serde_json::from_str::<Command>(json).unwrap())
            .unwrap()
    }

    fn json(e: &mut Engine, json: &str) -> serde_json::Value {
        serde_json::from_str(&e.command_json(json).unwrap()).unwrap()
    }

    fn click(e: &mut Engine, x: f32, y: f32) -> EditResult {
        run(
            e,
            &format!(r#"{{"cmd":"click","page":0,"x":{x},"y":{y},"extend":false,"count":1}}"#),
        )
    }

    /// A header with a shape drawn into it, and the header still open.
    fn with_shape(text_box: bool) -> (Engine, EditResult) {
        let mut e = Engine::with_bundled_fonts();
        e.load(crate::plain_text_document("one"), "t.docx").unwrap();
        run(
            &mut e,
            r#"{"cmd":"editHeaderFooter","page":0,"header":true}"#,
        );
        let r = run(
            &mut e,
            &format!(
                r#"{{"cmd":"insertShape","preset":"rect","textBox":{text_box},"width":120,"height":90}}"#
            ),
        );
        (e, r)
    }

    fn header_objects(e: &Engine) -> usize {
        let d = e.session.as_ref().unwrap().doc();
        (d.sections[0].headers.default.iter().flatten())
            .map(|b| match b {
                bo_model::Block::Paragraph(p) => p
                    .runs
                    .iter()
                    .flat_map(|r| &r.content)
                    .filter(|c| matches!(c, bo_model::RunContent::Image(_)))
                    .count(),
                _ => 0,
            })
            .sum()
    }

    #[test]
    fn a_shape_drawn_with_the_header_open_belongs_to_the_header() {
        let (mut e, r) = with_shape(false);
        assert_eq!(r.story.as_ref().unwrap().kind, "header");
        assert!(r.drawing.is_some() && r.format.shape_tools);
        assert_eq!(header_objects(&e), 1);
        assert_eq!(e.doc_objects().unwrap().len(), 0);
        // Undone with the header open.
        let r = run(&mut e, r#"{"cmd":"undo"}"#);
        assert!(r.story.is_some() && r.drawing.is_none());
        assert_eq!(header_objects(&e), 0);
    }

    // Selected by a click wherever it stands, moved and formatted like one of the main text.
    #[test]
    fn an_object_of_the_header_is_picked_moved_and_formatted() {
        let (mut e, r) = with_shape(false);
        let d = r.drawing.unwrap();
        let r = run(
            &mut e,
            &format!(
                r#"{{"cmd":"setDrawingFrame","para":{},"at":{},"dx":40,"dy":200}}"#,
                d.para, d.at
            ),
        );
        let m = r.drawing.unwrap();
        assert!((m.x - d.x - 40.0).abs() < 0.1 && (m.y - d.y - 200.0).abs() < 0.1);
        // The text of the header, then the object in the middle of the page.
        let r = click(&mut e, 80.0, 40.0);
        assert!(r.story.is_some() && r.drawing.is_none());
        let r = click(&mut e, m.x + 60.0, m.y + 45.0);
        let picked = r.drawing.unwrap();
        assert_eq!((picked.para, picked.at), (m.para, m.at));
        assert!(r.story.is_some() && r.format.shape_tools);
        let v = json(&mut e, r#"{"cmd":"pictureShapeFill","color":"FF0000"}"#);
        assert!(v["error"].is_null(), "{}", v["error"]);
        assert!(v["story"].is_object() && v["drawing"].is_object());
        let listed = json(&mut e, r#"{"cmd":"docObjects"}"#);
        assert!(listed.to_string().contains("\"para\""));
        // Beside it, in the body: the header closes and the shape stays.
        let r = click(&mut e, 80.0, 700.0);
        assert!(r.story.is_none() && r.drawing.is_none());
        assert_eq!(header_objects(&e), 1);
        run(&mut e, r#"{"cmd":"undo"}"#);
        run(&mut e, r#"{"cmd":"undo"}"#);
        run(&mut e, r#"{"cmd":"undo"}"#);
        assert_eq!(header_objects(&e), 0);
    }

    #[test]
    fn a_text_box_in_the_header_is_typed_into() {
        let (mut e, r) = with_shape(true);
        let s = r.story.unwrap();
        assert!(s.text_box && s.kind == "header");
        let r = run(&mut e, r#"{"cmd":"insertText","text":"ab"}"#);
        assert_eq!(r.selection.focus.offset, 2);
        assert!(r.story.as_ref().unwrap().text_box && r.caret.is_some());
        // A question asked at rest leaves the caret where it is.
        let r = run(&mut e, r#"{"cmd":"spelling"}"#);
        assert_eq!(r.selection.focus.offset, 2);
        let r = run(&mut e, r#"{"cmd":"closeTextBox"}"#);
        assert!(!r.story.as_ref().unwrap().text_box && r.drawing.is_some());
        run(&mut e, r#"{"cmd":"closeHeaderFooter"}"#);
        let d = e.session.as_ref().unwrap().doc();
        assert!(format!("{:?}", d.sections[0].headers).contains("\"ab\""));
    }

    #[test]
    fn the_area_of_a_tall_header_reaches_down_to_the_text() {
        let mut e = Engine::with_bundled_fonts();
        e.load(crate::plain_text_document("one"), "t.docx").unwrap();
        run(
            &mut e,
            r#"{"cmd":"editHeaderFooter","page":0,"header":true}"#,
        );
        for _ in 0..8 {
            run(&mut e, r#"{"cmd":"insertText","text":"head"}"#);
            run(&mut e, r#"{"cmd":"splitParagraph"}"#);
        }
        // Known while it is edited, wherever the caret is.
        let r = run(
            &mut e,
            r#"{"cmd":"move","motion":"docStart","extend":false}"#,
        );
        let (top, bottom) = r.story.unwrap().areas.unwrap();
        let margins = e.session.as_ref().unwrap().doc().sections[0].page;
        assert!(top > margins.margin_top.to_pt() + 20.0, "{top}");
        assert!((bottom - margins.margin_bottom.to_pt()).abs() < 0.1);
        run(&mut e, r#"{"cmd":"closeHeaderFooter"}"#);
        // A double click below the margin, still on the header, opens it again.
        let y = top - 5.0;
        let double =
            format!(r#"{{"cmd":"click","page":0,"x":200,"y":{y},"extend":false,"count":2}}"#);
        assert_eq!(run(&mut e, &double).story.unwrap().kind, "header");
        run(&mut e, r#"{"cmd":"closeHeaderFooter"}"#);
        let y = top + 5.0;
        let double =
            format!(r#"{{"cmd":"click","page":0,"x":200,"y":{y},"extend":false,"count":2}}"#);
        assert!(run(&mut e, &double).story.is_none());
    }
}
