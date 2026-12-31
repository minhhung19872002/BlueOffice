//! Shapes and text boxes in BlueDoc (ECMA-376 Part 1, §20.4 drawing objects,
//! [MS-ODRAWXML] `wps:wsp`, §17.17.1 txbxContent).
//!
//! A click on a shape reports it as the selected drawing object (the host shows its
//! frame and handles and sends [`Command::SetDrawingFrame`] to move or resize it).
//! A click on a text box also opens its content in a *story session* like a
//! footnote (`crate::notes`): a [`bo_edit::Session`] over a one-section document
//! holding the text box blocks. Its lines in the main layout carry
//! [`bo_layout::LineSource::TextBox`], so caret, selection and hit testing work on the
//! page; each change is mirrored into the main document without history and closing
//! the text box records one undoable change.

use crate::edit::{Command, EditResult};
use crate::nav::{self, Story};
use crate::story::{typed_command, StoryState};
use crate::{Engine, EngineError, Result};
use bo_edit::section::HfVariant;
use bo_edit::shapes::ShapeSpec;
use bo_edit::{Pos, Selection, Session};
use bo_layout::{LineSource, PageItem};
use bo_model::{Block, Document, Paragraph, Section};
use serde::Serialize;

/// EMU per point.
const EMU_PT: f32 = 12_700.0;

/// The open text box editor.
pub(crate) struct BoxEdit {
    /// Shape selected by the user.  This can be a linked-story follower, and remains
    /// distinct from the shape that owns the XML text below.
    pub para: usize,
    pub at: usize,
    /// First shape in the linked text-box story, which owns `txbxContent`.
    story_para: usize,
    story_at: usize,
    pub page: usize,
    pub sub: Session,
    /// The text before; `None`: the shape had none.
    original: Option<Vec<Block>>,
    version: u64,
}

impl BoxEdit {
    pub(crate) fn story(&self) -> Story {
        Story::TextBox {
            para: self.para as u32,
            at: self.at as u32,
        }
    }

    fn content_address(&self) -> (usize, usize) {
        (self.story_para, self.story_at)
    }
}

/// A drawing object on a page, reported to hosts.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawingInfo {
    /// Body paragraph id and index-text offset of the object (command address).
    pub para: usize,
    /// Index-text offset of the object in that paragraph.
    pub at: usize,
    /// 0-based page index the object is drawn on.
    pub page: usize,
    /// Frame on the page (points).
    pub x: f32,
    /// Top edge on the page, in points.
    pub y: f32,
    /// Width in points.
    pub w: f32,
    /// Height in points.
    pub h: f32,
    /// The shape holds a text box.
    pub text_box: bool,
    /// The box is in a linked story and another box follows it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub linked: bool,
    /// Floating (§20.4.2.3 anchor): it can be moved; inline objects only resize.
    pub anchored: bool,
    /// Turn in degrees clockwise (§20.1.7.6 xfrm rot): the frame is the object's box before the
    /// turn. Absent for a group, which cannot be turned.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f32>,
    /// Lock aspect ratio (pictures, unless unlocked): the corners keep the proportions while
    /// they are dragged.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub picture: bool,
}

/// Turn of `img` for its handles (`None`: it cannot be turned).
fn turn_of(img: &bo_model::Image) -> Option<f32> {
    let group = img.shape.is_none() && bo_model::diagram::is_group_name(&img.media);
    (!group).then(|| nav::turn_degrees(img))
}

/// Page point (`x`, `y`) in the object's own, unturned frame.
fn unturned(d: &DrawingInfo, x: f32, y: f32) -> (f32, f32) {
    nav::turned_back([d.x, d.y, d.w, d.h], d.rotation.unwrap_or(0.0), x, y)
}

/// `media` is the image item that shows picture `img` itself: with a picture style its id has the
/// effects baked in, and the shadow, glow and reflection around it are items of their own.
fn shows_picture(media: &str, img: &bo_model::Image) -> bool {
    let (base, fx) = media
        .split_once(bo_model::picture::FX_MARK)
        .unwrap_or((media, ""));
    let rendered = img
        .format
        .as_deref()
        .and_then(|f| f.artistic.as_ref())
        .and_then(|a| a.rendered.as_deref());
    (base == img.media || rendered == Some(base))
        && !["shadow=", "glow=", "refl="]
            .iter()
            .any(|t| fx.split(';').any(|tok| tok.starts_with(t)))
}

/// Commands that put new content at the selection.
pub(crate) fn puts_content(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::InsertText { .. }
            | Command::SplitParagraph
            | Command::Paste { .. }
            | Command::InsertTable { .. }
            | Command::InsertPageBreak
            | Command::InsertColumnBreak
            | Command::InsertSectionBreak { .. }
            | Command::InsertControl { .. }
            | Command::InsertEmptyField
            | Command::Enclose { .. }
            | Command::InsertFormField { .. }
            | Command::InsertToc(_)
            | Command::MarkTocEntry { .. }
            | Command::InsertReferenceTable { .. }
            | Command::InsertCrossReference(_)
            | Command::InsertEquation { .. }
    )
}

pub(crate) fn box_doc(main: &Document, blocks: Vec<Block>) -> Document {
    Document {
        sections: vec![Section::new(blocks)],
        default_run: main.default_run.clone(),
        default_para: main.default_para.clone(),
        styles: main.styles.clone(),
        numbering: main.numbering.clone(),
        media: main.media.clone(),
        default_tab_stop: main.default_tab_stop,
        theme_fonts: main.theme_fonts.clone(),
        ..Document::default()
    }
}

fn sub_blocks(s: &Session) -> Vec<Block> {
    s.doc()
        .sections
        .first()
        .map(|s| s.blocks.clone())
        .unwrap_or_default()
}

/// The drawing objects of a text as they are laid out: the main text, or an open header.
#[derive(Clone, Copy)]
pub(crate) struct Objects<'a> {
    pub session: &'a Session,
    pub layout: &'a bo_layout::LayoutDocument,
}

impl Objects<'_> {
    /// The topmost body drawing object whose frame contains (`x`, `y`) on page `pi`.
    pub fn hit(&self, pi: usize, x: f32, y: f32) -> Option<DrawingInfo> {
        let page = self.layout.pages.get(pi)?;
        page.items.iter().rev().find_map(|it| {
            self.info(pi, it).filter(|d| {
                let (x, y) = unturned(d, x, y);
                x >= d.x - 2.0 && x <= d.x + d.w + 2.0 && y >= d.y - 2.0 && y <= d.y + d.h + 2.0
            })
        })
    }

    /// The body drawing object `it` on page `pi` shows.
    fn info(&self, pi: usize, it: &PageItem) -> Option<DrawingInfo> {
        let PageItem::Shape {
            x,
            y,
            w,
            h,
            source: LineSource::TextBox { para, at, .. },
            ..
        } = it
        else {
            return None;
        };
        if *para == LineSource::NO_PARA {
            return None;
        }
        let s = self.session;
        let (para, at) = (*para as usize, *at as usize);
        let img = s.drawing(para, at)?;
        Some(DrawingInfo {
            para,
            at,
            page: pi,
            x: *x,
            y: *y,
            w: *w,
            h: *h,
            text_box: img.shape.as_ref().is_some_and(|sh| sh.text.is_some())
                || s.text_box_story(para, at).is_some(),
            linked: img
                .shape
                .as_deref()
                .and_then(|sh| sh.text_link.as_deref())
                .is_some_and(|l| {
                    bo_model::index::linked_text_box_chain(s.doc(), l.id)
                        .is_some_and(|c| c.iter().any(|e| e.2 > l.seq))
                }),
            anchored: img.anchor.is_some(),
            rotation: turn_of(img),
            picture: turn_of(img).is_some() && img.locks_aspect(),
        })
    }

    /// Frame of the drawing object (`para`, `at`) on its page: a shape, a picture or a group.
    pub fn frame(&self, para: usize, at: usize) -> Option<DrawingInfo> {
        let layout = self.layout;
        let shape = layout.pages.iter().enumerate().find_map(|(pi, page)| {
            page.items
                .iter()
                .find_map(|it| self.info(pi, it).filter(|d| d.para == para && d.at == at))
        });
        shape.or_else(|| {
            let img = self.session.drawing(para, at)?;
            if img.shape.is_some() {
                return None;
            }
            let (page, [x, y, w, h]) = self.place(para, at)?;
            Some(DrawingInfo {
                para,
                at,
                page,
                x,
                y,
                w,
                h,
                text_box: false,
                linked: false,
                anchored: img.anchor.is_some(),
                rotation: turn_of(img),
                picture: turn_of(img).is_some() && img.locks_aspect(),
            })
        })
    }

    /// Where the drawing object at (`para`, `at`) is shown: page and `[x, y, w, h]` in points.
    fn place(&self, para: usize, at: usize) -> Option<(usize, [f32; 4])> {
        let img = self.session.drawing(para, at)?;
        if img.shape.is_some() {
            // From the layout, not by a hit in the middle: another object may cover it.
            let pages = &self.layout.pages;
            return pages.iter().enumerate().find_map(|(pi, page)| {
                page.items.iter().find_map(|it| match it {
                    PageItem::Shape {
                        x,
                        y,
                        w,
                        h,
                        source: LineSource::TextBox { para: p, at: a, .. },
                        ..
                    } if *p as usize == para && *a as usize == at => Some((pi, [*x, *y, *w, *h])),
                    _ => None,
                })
            });
        }
        // A picture: its image on the page that holds its paragraph.
        let id = img.display_id();
        let layout = self.layout;
        layout.pages.iter().enumerate().find_map(|(pi, page)| {
            let here = page
                .lines
                .iter()
                .any(|l| matches!(l.source, LineSource::Body(p) if p as usize == para));
            if !here {
                return None;
            }
            let shown: Vec<[f32; 4]> = page
                .items
                .iter()
                .filter_map(|it| match it {
                    PageItem::Image {
                        x, y, w, h, media, ..
                    } if *media == id || shows_picture(media, img) => Some([*x, *y, *w, *h]),
                    _ => None,
                })
                .collect();
            // The same picture more than once: the one in the same place of the text.
            let n = if shown.len() > 1 {
                self.same_pictures_before(page, para, at, &id)
            } else {
                0
            };
            shown.get(n).or(shown.first()).map(|f| (pi, *f))
        })
    }

    /// How many pictures shown as `id` come before (`para`, `at`) in the text of `page`.
    fn same_pictures_before(
        &self,
        page: &bo_layout::Page,
        para: usize,
        at: usize,
        id: &str,
    ) -> usize {
        let s = self.session;
        let paras: std::collections::BTreeSet<usize> = page
            .lines
            .iter()
            .filter_map(|l| match l.source {
                LineSource::Body(p) if p as usize <= para => Some(p as usize),
                _ => None,
            })
            .collect();
        paras
            .into_iter()
            .filter_map(|p| Some((p, bo_model::index::para_by_id(s.doc(), p)?)))
            .flat_map(|(p, text)| {
                bo_model::index::para_index_text(text)
                    .char_indices()
                    .filter(|(_, c)| *c == bo_model::index::OBJECT)
                    .map(|(o, _)| (p, o))
                    .collect::<Vec<_>>()
            })
            .take_while(|p| *p != (para, at))
            .filter(|&(p, o)| s.drawing(p, o).is_some_and(|i| i.display_id() == id))
            .count()
    }
}

impl Engine {
    fn objects(&self) -> Option<Objects<'_>> {
        Some(Objects {
            session: self.session.as_ref()?,
            layout: self.layout()?,
        })
    }

    /// The topmost body drawing object whose frame contains (`x`, `y`) on page `pi`.
    pub(crate) fn drawing_hit(&self, pi: usize, x: f32, y: f32) -> Option<DrawingInfo> {
        self.objects()?.hit(pi, x, y)
    }

    fn text_link_result(
        &mut self,
        done: bo_edit::Result<()>,
        at: (usize, usize),
    ) -> Result<EditResult> {
        let error = done.err().map(|e| match e {
            bo_edit::EditError::Unsupported(key) => key,
            e => e.to_string(),
        });
        let dirty = self.relayout()?;
        let mut r = self.edit_result(dirty, (None, None, None), error)?;
        r.drawing = self.drawing_frame(at.0, at.1);
        r.collab = self.collab_after_edit();
        Ok(r)
    }

    /// Frame of the drawing object that is the whole selection.
    pub(crate) fn selected_drawing(&self) -> Option<DrawingInfo> {
        let (a, _) = self.session.as_ref()?.selected_object()?.ordered();
        self.drawing_frame(a.para, a.offset)
    }

    /// Frame of the drawing object (`para`, `at`) on its page: a shape, a picture or a group.
    pub(crate) fn drawing_frame(&self, para: usize, at: usize) -> Option<DrawingInfo> {
        self.objects()?.frame(para, at)
    }

    /// The selected drawing object for the host to frame with sizing handles (round 22):
    /// (page, `[x, y, w, h]` points, `true` while its text is edited). A shape or picture is
    /// selected when the selection covers exactly its anchor; an open text box counts too.
    pub fn selected_frame(&self) -> Option<(usize, [f32; 4], bool)> {
        if let Some(be) = self.textbox.as_ref() {
            let d = self.drawing_frame(be.para, be.at)?;
            return Some((d.page, [d.x, d.y, d.w, d.h], true));
        }
        let s = self.session.as_ref()?;
        let (a, b) = s.selection().ordered();
        if a == b {
            return None;
        }
        let sel = s.drawing_selection(a.para, a.offset)?;
        if sel.ordered() != (a, b) {
            return None;
        }
        let (page, frame) = self.object_frame(a.para, a.offset)?;
        Some((page, frame, false))
    }

    /// Where the drawing object at (`para`, `at`) is shown: page and `[x, y, w, h]` in points.
    pub(crate) fn object_frame(&self, para: usize, at: usize) -> Option<(usize, [f32; 4])> {
        self.objects()?.place(para, at)
    }

    /// Open the text box at (`para`, `at`) for editing on page `page`.
    pub fn open_text_box(&mut self, para: usize, at: usize, page: usize) -> Result<()> {
        self.close_header_footer()?;
        self.close_note()?;
        self.close_text_box()?;
        self.open_shape_text(para, at, page, None)
    }

    /// Open the text of the shape at (`para`, `at`), `added` when it has none yet. The shape is
    /// the selected object of the document meanwhile and after (Esc).
    fn open_shape_text(
        &mut self,
        para: usize,
        at: usize,
        page: usize,
        added: Option<Vec<Block>>,
    ) -> Result<()> {
        let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
        let fresh = added.is_some();
        if fresh {
            s.preview_text_box(para, at, added);
        }
        let (story_para, story_at) = s
            .text_box_story(para, at)
            .ok_or_else(|| EngineError::BadCommand(format!("no text box at {para}:{at}")))?;
        let original = s
            .drawing(story_para, story_at)
            .and_then(|i| i.shape.as_ref())
            .and_then(|sh| sh.text.clone())
            .ok_or_else(|| EngineError::BadCommand(format!("no text box at {para}:{at}")))?;
        let mut blocks = original.clone();
        if !blocks.iter().any(|b| matches!(b, Block::Paragraph(_))) {
            blocks.push(Block::Paragraph(Paragraph::default()));
        }
        let mut sub = Session::new(box_doc(s.doc(), blocks));
        sub.set_story_of(s);
        crate::story::sync_tracking(&mut sub, s);
        if let Some(sel) = s.drawing_selection(para, at) {
            s.set_selection(sel);
        }
        let version = sub.version();
        self.textbox = Some(Box::new(BoxEdit {
            para,
            at,
            story_para,
            story_at,
            page,
            sub,
            original: (!fresh).then_some(original),
            version,
        }));
        Ok(())
    }

    /// Close the text box editor, recording its change (one undo step).
    pub fn close_text_box(&mut self) -> Result<bool> {
        if self.hf.is_some() && self.textbox.is_some() {
            return self.close_story_box();
        }
        let Some(be) = self.textbox.take() else {
            return Ok(false);
        };
        let blocks = sub_blocks(&be.sub);
        let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
        let (story_para, story_at) = be.content_address();
        let changed = match &be.original {
            Some(o) => blocks != *o,
            None => {
                blocks.len() != 1
                    || !matches!(&blocks[0], Block::Paragraph(p) if p.plain_text().is_empty())
            }
        };
        s.preview_text_box(story_para, story_at, be.original.clone());
        if changed {
            s.set_text_box(story_para, story_at, blocks)
                .map_err(|e| EngineError::BadCommand(e.to_string()))?;
        }
        s.end_story(changed);
        self.relayout()?;
        Ok(true)
    }

    /// The open text box and the selection in it.
    pub(crate) fn open_box_place(&self) -> Option<(usize, usize, usize, Selection)> {
        let b = self.textbox.as_ref()?;
        Some((b.para, b.at, b.page, b.sub.selection()))
    }

    /// Open the text box of [`Self::open_box_place`] again after a command on its shape; `None`:
    /// the shape is no more, or has no text now.
    pub(crate) fn open_box_again(
        &mut self,
        (para, at, page, selection): (usize, usize, usize, Selection),
    ) -> Result<Option<EditResult>> {
        let s = self.session.as_ref().ok_or(EngineError::NoDocument)?;
        if s.text_box_story(para, at).is_none() {
            return Ok(None);
        }
        let page = self.drawing_frame(para, at).map_or(page, |d| d.page);
        self.open_shape_text(para, at, page, None)?;
        if let Some(b) = self.textbox.as_mut() {
            b.sub.set_selection(selection);
        }
        self.box_result(Vec::new(), None).map(Some)
    }

    /// Text typed while exactly one drawing object is selected. Measured in the reference
    /// application: it goes into a shape, in place of the text the shape has; beside a line, a
    /// picture or a group it goes to the anchor. The object itself is never replaced.
    fn type_on_object(&mut self, cmd: &Command) -> Result<Option<EditResult>> {
        let closed = self.stories_closed();
        let Some(s) = self.session.as_mut() else {
            return Ok(None);
        };
        let Some(sel) = s.selected_object() else {
            return Ok(None);
        };
        let (a, _) = sel.ordered();
        let has_text = s.text_box_story(a.para, a.offset).is_some();
        let added = match s.drawing(a.para, a.offset).and_then(|i| i.shape.as_deref()) {
            Some(_) if has_text => None,
            Some(sh) if sh.text_link.is_none() && !bo_edit::shapes::is_line(sh) => {
                Some(bo_edit::shapes::first_text(sh))
            }
            _ => {
                s.set_selection(Selection::caret(a));
                return Ok(None);
            }
        };
        let typing = matches!(cmd, Command::InsertText { .. } | Command::SplitParagraph);
        if !typing || closed {
            s.set_selection(Selection::caret(a));
            return Ok(None);
        }
        let page = self.object_frame(a.para, a.offset).map_or(0, |f| f.0);
        self.open_shape_text(a.para, a.offset, page, added)?;
        if let Some(be) = self.textbox.as_mut() {
            be.sub.select_all();
        }
        self.text_box_command(cmd)
    }

    /// Commands about drawing objects, and commands sent to an open text box.
    pub(crate) fn drawing_command(&mut self, cmd: &Command) -> Result<Option<EditResult>> {
        if self.textbox.is_none() && puts_content(cmd) {
            return self.type_on_object(cmd);
        }
        match cmd {
            Command::InsertShape {
                preset,
                text_box,
                width,
                height,
            } => {
                self.close_text_box()?;
                let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
                let spec = ShapeSpec {
                    preset: preset.clone(),
                    text_box: *text_box,
                };
                let w = (width.clamp(4.0, 2000.0) * EMU_PT) as i64;
                let h = (height.clamp(4.0, 2000.0) * EMU_PT) as i64;
                let res = s.insert_shape(&spec, w, h);
                let dirty = self.relayout()?;
                let mut error = None;
                let mut placed = None;
                match res {
                    Ok(p) => placed = Some(p),
                    Err(e) => error = Some(e.to_string()),
                }
                if let (Some((para, at)), true) = (placed, *text_box) {
                    let page = self.drawing_frame(para, at).map_or(0, |d| d.page);
                    self.open_text_box(para, at, page)?;
                    let mut r = self.box_result(dirty, error)?;
                    r.drawing = self.drawing_frame(para, at);
                    r.collab = self.collab_after_edit();
                    return Ok(Some(r));
                }
                // The new shape is the selected object: typing goes into it.
                if let (Some((p, a)), Some(s)) = (placed, self.session.as_mut()) {
                    if let Some(sel) = s.drawing_selection(p, a) {
                        s.set_selection(sel);
                    }
                }
                let mut r = self.edit_result(dirty, (None, None, None), error)?;
                r.drawing = placed.and_then(|(p, a)| self.drawing_frame(p, a));
                r.collab = self.collab_after_edit();
                Ok(Some(r))
            }
            Command::SetDrawingFrame {
                para,
                at,
                dx,
                dy,
                width,
                height,
            } => {
                self.close_text_box()?;
                let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
                let size = match (width, height, s.drawing(*para, *at)) {
                    (None, None, _) | (_, _, None) => None,
                    (w, h, Some(img)) => Some((
                        w.map_or(img.width.0, |w| (w.max(1.0) * EMU_PT) as i64),
                        h.map_or(img.height.0, |h| (h.max(1.0) * EMU_PT) as i64),
                    )),
                };
                let delta = ((dx * EMU_PT) as i64, (dy * EMU_PT) as i64);
                let error = s
                    .set_drawing_frame(*para, *at, delta, size)
                    .err()
                    .map(|e| e.to_string());
                let dirty = self.relayout()?;
                let mut r = self.edit_result(dirty, (None, None, None), error)?;
                r.drawing = self.drawing_frame(*para, *at);
                r.collab = self.collab_after_edit();
                Ok(Some(r))
            }
            Command::SelectDrawing { selection } => {
                self.close_text_box()?;
                let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
                s.set_selection(*selection);
                let mut r = self.edit_result(Vec::new(), (None, None, None), None)?;
                r.drawing = self.drawing_frame(selection.anchor.para, selection.anchor.offset);
                Ok(Some(r))
            }
            Command::SetDrawingLabel {
                para,
                at,
                name,
                hidden,
            } => {
                self.close_text_box()?;
                let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
                let floating = s.drawing(*para, *at).is_some_and(|i| i.anchor.is_some());
                let error = if *hidden == Some(true) && !floating {
                    Some("inlinePicture".to_owned())
                } else {
                    s.edit_drawing(*para, *at, |img| {
                        crate::doc_objects::set_label(img, name.as_deref(), *hidden);
                    })
                    .err()
                    .map(|e| e.to_string())
                };
                let dirty = self.relayout()?;
                let mut r = self.edit_result(dirty, (None, None, None), error)?;
                r.collab = self.collab_after_edit();
                Ok(Some(r))
            }
            Command::LinkTextBoxes {
                para,
                at,
                to_para,
                to_at,
            } => {
                self.close_text_box()?;
                let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
                let done = s.link_text_boxes((*para, *at), (*to_para, *to_at));
                self.text_link_result(done, (*para, *at)).map(Some)
            }
            Command::BreakTextLink { para, at } => {
                self.close_text_box()?;
                let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
                let done = s.break_text_link((*para, *at));
                self.text_link_result(done, (*para, *at)).map(Some)
            }
            Command::EditTextBox { para, at } => {
                let page = self.drawing_frame(*para, *at).map_or(0, |d| d.page);
                if let Err(e) = self.open_text_box(*para, *at, page) {
                    let r =
                        self.edit_result(Vec::new(), (None, None, None), Some(e.to_string()))?;
                    return Ok(Some(r));
                }
                if let Some(be) = self.textbox.as_mut() {
                    let last = be.sub.paragraph_count().saturating_sub(1);
                    let end = be.sub.para_text(last).map_or(0, |t| t.len());
                    be.sub.set_selection(Selection::caret(Pos::new(last, end)));
                }
                let mut r = self.box_result(Vec::new(), None)?;
                r.drawing = self.drawing_frame(*para, *at);
                Ok(Some(r))
            }
            Command::CloseTextBox => {
                self.close_text_box()?;
                Ok(Some(self.edit_result(
                    Vec::new(),
                    (None, None, None),
                    None,
                )?))
            }
            Command::Click {
                page, x, y, count, ..
            } => {
                let hit = self.drawing_hit(*page, *x, *y);
                let current = self.textbox.as_ref().map(|b| (b.para, b.at));
                // A click on the frame's border selects the shape itself (round 22).
                let border = hit.as_ref().is_some_and(|d| {
                    let (x, y) = unturned(d, *x, *y);
                    nav::on_frame_border(d.x, d.y, d.w, d.h, x, y)
                });
                match &hit {
                    Some(d) if d.text_box && *count == 1 && !border && !self.stories_closed() => {
                        if current != Some((d.para, d.at)) {
                            self.open_text_box(d.para, d.at, *page)?;
                        }
                        let mut r = self.text_box_command(cmd)?;
                        if let Some(r) = r.as_mut() {
                            r.drawing = hit;
                        }
                        Ok(r)
                    }
                    Some(_) if current.is_none() => {
                        // A shape without text: the body caret moves, the shape is reported.
                        Ok(None)
                    }
                    _ => {
                        self.close_text_box()?;
                        Ok(None)
                    }
                }
            }
            // Nothing of the open box left to undo: the document's last step goes, as when an
            // inserted box is taken back at once.
            Command::Undo
                if self.textbox.as_ref().is_some_and(|b| !b.sub.can_undo())
                    && self.session.as_ref().is_some_and(Session::can_undo) =>
            {
                self.close_text_box()?;
                Ok(None)
            }
            _ if self.textbox.is_some() => self.text_box_command(cmd),
            _ => Ok(None),
        }
    }

    /// What palettes and dialogs ask when they open (the theme, the table of contents, captions,
    /// notes): the header, note or text box being edited stays open. `None`: another command.
    pub(crate) fn dialog_question(&mut self, cmd: &Command) -> Result<Option<EditResult>> {
        if !matches!(
            cmd,
            Command::Design | Command::TocState | Command::CaptionState | Command::NoteSetup
        ) {
            return Ok(None);
        }
        let mut r = if self.textbox.is_some() && self.hf.is_none() {
            self.box_result(Vec::new(), None)?
        } else {
            self.query_result()?
        };
        let s = self.session.as_ref().ok_or(EngineError::NoDocument)?;
        match cmd {
            Command::Design => r.design = self.design_state().map(Box::new),
            Command::TocState => r.toc = Some(Box::new(s.toc_state())),
            Command::CaptionState => r.captions = Some(s.caption_seqs()),
            _ => r.note_setup = Some(Box::new(s.note_setup())),
        }
        Ok(Some(r))
    }

    /// Run `cmd` in the open text box (`None`: not a story command; the box is closed).
    fn text_box_command(&mut self, cmd: &Command) -> Result<Option<EditResult>> {
        let Some(mut be) = self.textbox.take() else {
            return Ok(None);
        };
        if let Some(s) = self.session.as_ref() {
            crate::story::sync_tracking(&mut be.sub, s);
        }
        let mut error = None;
        let mut clip = None;
        let mut page = be.page;
        let mut corrected = None;
        let res = {
            let layout = self.layout.document();
            let ac = self.autocorrect.as_ref();
            nav::with_story(be.story(), || {
                typed_command(
                    ac,
                    &mut corrected,
                    &mut be.sub,
                    layout,
                    (0.0, None),
                    cmd,
                    &mut clip,
                    &mut page,
                )
            })
        };
        be.page = page;
        let handled = match res {
            Ok(h) => h,
            Err(e) => {
                error = Some(e.to_string());
                true
            }
        };
        if !handled {
            let (para, at) = (be.para, be.at);
            self.textbox = Some(be);
            self.close_text_box()?;
            // The command goes on beside the shape, not in its place.
            if let Some(s) = self.session.as_mut() {
                if let Some(sel) = s.drawing_selection(para, at) {
                    s.set_selection(Selection::caret(sel.ordered().1));
                }
            }
            return Ok(None);
        }
        let mut dirty = Vec::new();
        if be.sub.version() != be.version {
            be.version = be.sub.version();
            let blocks = sub_blocks(&be.sub);
            if let Some(s) = self.session.as_mut() {
                let (story_para, story_at) = be.content_address();
                crate::story::take_story(s, &be.sub)?;
                s.preview_text_box(story_para, story_at, Some(blocks));
            }
            dirty = self.relayout()?;
        }
        self.textbox = Some(be);
        let mut r = self.box_result(dirty, error)?;
        r.corrected = corrected;
        r.clip = clip;
        r.pasted_other = self
            .textbox
            .as_ref()
            .is_some_and(|o| o.sub.take_pasted_other());
        r.left_out = (self.textbox.as_ref()).and_then(|o| crate::edit::left_out(&o.sub));
        Ok(Some(r))
    }

    /// Edit result while a text box is open: its selection on the page.
    fn box_result(&self, dirty: Vec<usize>, error: Option<String>) -> Result<EditResult> {
        let mut r = self.edit_result(dirty, (None, None, None), error)?;
        if let Some(be) = self.textbox.as_ref() {
            let layout = self.layout.document();
            let sel = be.sub.selection();
            r.selection = sel;
            nav::with_story(be.story(), || {
                r.caret = nav::caret_rect(layout, sel.focus);
                r.rects = nav::selection_rects(layout, sel);
            });
            let section = r.format.section;
            let can_undo = r.format.can_undo;
            let (shape_tools, drawing) = (r.format.shape_tools, r.format.drawing);
            *r.format = be.sub.format_state();
            // Shape Format stays while the text of the shape is edited.
            r.format.shape_tools = shape_tools;
            r.format.drawing = drawing;
            r.format.section = section;
            r.format.can_undo |= can_undo;
            r.format.table = None;
            r.story = Some(StoryState {
                areas: None,
                kind: "textBox",
                section: 0,
                variant: HfVariant::Default,
                page: r.caret.map_or(be.page, |c| c.page),
                title_page: false,
                even_and_odd: false,
                linked: false,
                can_link: false,
                note: None,
                objects: Vec::new(),
                text_box: false,
            });
            if r.drawing.is_none() {
                r.drawing = self.drawing_frame(be.para, be.at);
            }
        }
        Ok(r)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn draw(e: &mut Engine, preset: &str) -> EditResult {
        e.command(Command::InsertShape {
            preset: preset.into(),
            text_box: false,
            width: 100.0,
            height: 60.0,
        })
        .unwrap()
    }

    fn typed(e: &mut Engine, t: &str) -> EditResult {
        e.command(Command::InsertText { text: t.into() }).unwrap()
    }

    fn shape_text(e: &Engine, at: usize) -> Option<String> {
        let img = e.session().unwrap().drawing(0, at).unwrap();
        let blocks = img.shape.as_ref().unwrap().text.as_ref()?;
        let [Block::Paragraph(p)] = blocks.as_slice() else {
            panic!("one paragraph")
        };
        Some(p.plain_text())
    }

    // Measured in the reference application: a drawn shape is selected and takes what is typed,
    // white and centred; selected again, typing replaces its text and never the shape.
    #[test]
    fn typing_goes_into_the_selected_shape() {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("a.docx").unwrap();
        typed(&mut e, "Body");
        let r = draw(&mut e, "rect");
        assert!(r.format.shape_tools && r.drawing.is_some());
        assert_eq!(e.session().unwrap().selected_object(), Some(r.selection));
        let r = typed(&mut e, "ab");
        assert!(r.story.is_some() && r.format.shape_tools);
        assert_eq!(r.format.align, bo_model::Alignment::Center);
        typed(&mut e, "c");
        assert_eq!(shape_text(&e, 4).as_deref(), Some("abc"));
        // Esc: the shape is selected, not its text.
        let r = e.command(Command::CloseTextBox).unwrap();
        assert!(r.format.shape_tools && r.story.is_none() && r.drawing.is_some());
        typed(&mut e, "new");
        assert_eq!(shape_text(&e, 4).as_deref(), Some("new"));
        e.command(Command::CloseTextBox).unwrap();
        assert_eq!(e.doc_objects().unwrap().len(), 1);
        e.command(Command::Undo).unwrap();
        assert_eq!(shape_text(&e, 4).as_deref(), Some("abc"));
        e.command(Command::Undo).unwrap();
        assert_eq!(shape_text(&e, 4), None);
    }

    // A colour palette asks for the theme when it opens: the text of the shape stays open.
    #[test]
    fn questions_of_dialogs_leave_the_open_text_alone() {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("a.docx").unwrap();
        draw(&mut e, "rect");
        typed(&mut e, "ab");
        let r = e.command(Command::Design).unwrap();
        assert!(r.design.is_some() && r.story.is_some() && r.format.shape_tools);
        let r = e.command(Command::TocState).unwrap();
        assert!(r.toc.is_some() && r.story.is_some());
        let r = e.command(Command::CaptionState).unwrap();
        assert!(r.captions.is_some() && r.story.is_some());
        let r = e.command(Command::NoteSetup).unwrap();
        assert!(r.note_setup.is_some() && r.story.is_some());
        typed(&mut e, "c");
        assert_eq!(shape_text(&e, 0).as_deref(), Some("abc"));
        e.command(Command::CloseTextBox).unwrap();
        e.command(Command::EditHeaderFooter {
            page: 0,
            header: true,
        })
        .unwrap();
        let r = e.command(Command::Design).unwrap();
        assert!(r.design.is_some() && r.story.is_some());
    }

    #[test]
    fn a_selected_line_or_shape_stays_when_something_is_inserted() {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("a.docx").unwrap();
        typed(&mut e, "Body");
        draw(&mut e, "line");
        typed(&mut e, "x");
        assert_eq!(e.doc_objects().unwrap().len(), 1);
        assert_eq!(
            e.session()
                .unwrap()
                .para_text(0)
                .unwrap()
                .replace('\u{fffc}', "#"),
            "Bodyx#"
        );
        draw(&mut e, "rect");
        draw(&mut e, "ellipse");
        assert_eq!(e.doc_objects().unwrap().len(), 3);
        e.command(Command::InsertPageBreak).unwrap();
        assert_eq!(e.doc_objects().unwrap().len(), 3);
        // An opened but empty text leaves the shape as it was.
        draw(&mut e, "rect");
        typed(&mut e, "q");
        e.command(Command::Undo).unwrap();
        e.command(Command::CloseTextBox).unwrap();
        assert_eq!(e.doc_objects().unwrap().len(), 4);
    }

    #[test]
    fn undo_in_an_open_box_goes_on_with_the_document() {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("a.docx").unwrap();
        let r = e
            .command(Command::InsertShape {
                preset: "rect".into(),
                text_box: true,
                width: 200.0,
                height: 60.0,
            })
            .unwrap();
        assert!(r.story.is_some() && r.format.can_undo);
        e.command(Command::InsertText { text: "abc".into() })
            .unwrap();
        // First what was typed in the box, which stays open; then the box itself.
        let r = e.command(Command::Undo).unwrap();
        assert!(r.story.is_some() && r.format.can_undo);
        assert_eq!(e.doc_objects().unwrap().len(), 1);
        let r = e.command(Command::Undo).unwrap();
        assert!(r.story.is_none() && !r.format.can_undo && r.format.can_redo);
        assert_eq!(e.doc_objects().unwrap().len(), 0);
    }
    use bo_model::{
        Anchor, Color, Emu, Image, ParaProps, Run, RunContent, RunProps, Shape, ShapeLine,
        TextAnchor, TextBoxLink, Wrap,
    };

    fn linked_box(seq: u16, y: i64) -> RunContent {
        RunContent::Image(Box::new(Image {
            label: None,
            media: String::new(),
            width: Emu(1_270_000),
            height: Emu(508_000),
            anchor: Some(Anchor {
                h_relative: "page".into(),
                v_relative: "page".into(),
                x: Emu(1_270_000),
                y: Emu(y),
                wrap: Wrap::None,
                ..Anchor::default()
            }),
            crop: None,
            rotation: 0,
            description: String::new(),
            shape: Some(Box::new(Shape {
                preset: "rect".into(),
                fill: Some(Color::WHITE),
                line: Some(ShapeLine {
                    width: Emu(12_700),
                    color: Color::BLACK,
                    dash: None,
                }),
                text: (seq == 0).then(|| {
                    vec![Block::Paragraph(Paragraph::new(
                        ParaProps::default(),
                        vec![Run::text("Story root", RunProps::default())],
                    ))]
                }),
                text_link: Some(Box::new(TextBoxLink { id: 19, seq })),
                insets: Shape::INSETS,
                anchor: TextAnchor::Top,
                ..Shape::default()
            })),
            format: None,
            src: None,
            ole: None,
        }))
    }

    #[test]
    fn opening_a_linked_follower_keeps_its_frame_but_edits_the_root_story() {
        let document = Document {
            sections: vec![Section::new(vec![
                Block::Paragraph(Paragraph::new(
                    ParaProps::default(),
                    vec![Run {
                        props: RunProps::default(),
                        content: vec![linked_box(0, 1_270_000)],
                    }],
                )),
                Block::Paragraph(Paragraph::new(
                    ParaProps::default(),
                    vec![Run {
                        props: RunProps::default(),
                        content: vec![linked_box(1, 3_810_000)],
                    }],
                )),
            ])],
            ..Document::default()
        };
        let mut engine = Engine::with_bundled_fonts();
        engine.load(document, "linked.docx").unwrap();
        let hit = engine.drawing_hit(0, 110.0, 310.0).unwrap();
        assert_eq!((hit.para, hit.at), (1, 0));
        assert!(hit.text_box);
        engine.open_text_box(1, 0, 0).unwrap();
        {
            let edit = engine.textbox.as_mut().unwrap();
            assert_eq!((edit.para, edit.at), (1, 0));
            assert_eq!(edit.content_address(), (0, 0));
            let end = edit.sub.para_text(0).unwrap().len();
            edit.sub
                .set_selection(bo_edit::Selection::caret(bo_edit::Pos::new(0, end)));
        }
        engine
            .command(Command::InsertText {
                text: " edited through follower".into(),
            })
            .unwrap();
        engine.close_text_box().unwrap();
        let session = engine.session().unwrap();
        let root = session.drawing(0, 0).unwrap().shape.as_deref().unwrap();
        let follower = session.drawing(1, 0).unwrap().shape.as_deref().unwrap();
        let Some([Block::Paragraph(paragraph)]) = root.text.as_deref() else {
            panic!("root text box")
        };
        assert_eq!(paragraph.plain_text(), "Story root edited through follower");
        assert!(follower.text.is_none());
    }
}
