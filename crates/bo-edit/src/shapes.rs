//! Shapes and text boxes (ECMA-376 Part 1, §20.4 drawing objects with
//! [MS-ODRAWXML] `wps:wsp`; §17.17.1 txbxContent): insertion, move/resize of
//! anchored drawing objects, and replacing the content of a text box.
//!
//! A drawing object is addressed by its body paragraph id and the index-text offset
//! of its object character (the `at` of `bo_layout::LineSource::TextBox`).

use crate::{para, para_clone, path_of, EditError, Result, Selection, Session};
use bo_model::index::para_index;
use bo_model::{
    Alignment, Anchor, Block, Color, Emu, Image, ParaProps, Paragraph, Run, RunContent, RunProps,
    Shape, ShapeLine, TextAnchor, Wrap,
};

/// Kind of shape inserted by [`Session::insert_shape`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeSpec {
    /// §20.1.10.56 `ST_ShapeType` preset (`rect`, `ellipse`, `roundRect`, …).
    pub preset: String,
    /// Insert a text box (white, thin black outline, empty paragraph).
    #[serde(default)]
    pub text_box: bool,
}

/// Fill of new shapes (BlueOffice palette, not a theme colour).
const SHAPE_FILL: Color = Color {
    r: 0x2E,
    g: 0x75,
    b: 0xB6,
};
const SHAPE_LINE: Color = Color {
    r: 0x1F,
    g: 0x4E,
    b: 0x79,
};

fn shape_of(spec: &ShapeSpec) -> Shape {
    if spec.text_box {
        Shape {
            preset: "rect".into(),
            fill: Some(Color::WHITE),
            line: Some(ShapeLine {
                width: Emu(9525),
                color: Color::BLACK,
                dash: None,
            }),
            text: Some(vec![Block::Paragraph(Paragraph::default())]),
            insets: Shape::INSETS,
            anchor: TextAnchor::Top,
            ..Shape::default()
        }
    } else {
        Shape {
            preset: if bo_drawingml_known(&spec.preset) {
                spec.preset.clone()
            } else {
                "rect".into()
            },
            fill: Some(SHAPE_FILL),
            line: Some(ShapeLine {
                width: Emu(12_700),
                color: SHAPE_LINE,
                dash: None,
            }),
            insets: Shape::INSETS,
            anchor: TextAnchor::Center,
            ..Shape::default()
        }
    }
}

/// What of `s` a new object of its kind takes over: not where it is, its outline or its text; a
/// picture fill stays with the object.
fn look_of(s: &Shape) -> Shape {
    let mut style = s.style.clone();
    if let Some(st) = style.as_deref_mut() {
        st.cust_geom = None;
        st.warp = None;
        st.picture = None;
    }
    Shape {
        preset: "rect".into(),
        fill: s.fill,
        line: s.line.clone(),
        insets: s.insets,
        anchor: s.anchor,
        style: style.filter(|st| !st.is_empty()),
        ..Shape::default()
    }
}

/// A text box, as opposed to a shape text was added to.
#[must_use]
pub fn is_text_box(s: &Shape) -> bool {
    s.text.is_some() && s.preset == "rect" && s.anchor == TextAnchor::Top
}

/// First content of a shape that had no text: one centred paragraph, its letters white on a dark
/// fill (as measured in the reference application, whose shape styles say `lt1`).
#[must_use]
pub fn first_text(shape: &Shape) -> Vec<Block> {
    let dark = shape.fill.is_some_and(|c| {
        299 * u32::from(c.r) + 587 * u32::from(c.g) + 114 * u32::from(c.b) < 140_000
    });
    let mut run = RunProps::default();
    if dark {
        run.color = Some(Color::WHITE);
    }
    let props = ParaProps {
        align: Some(Alignment::Center),
        ..ParaProps::default()
    };
    vec![Block::Paragraph(Paragraph::new(
        props,
        vec![Run::text("", run)],
    ))]
}

/// A line or connector: it has no room for text.
#[must_use]
pub fn is_line(shape: &Shape) -> bool {
    shape.preset == "line" || shape.preset.contains("Connector")
}

/// Preset names accepted for new shapes (all defined by §20.1.10.56; drawn by the
/// preset geometry engine).
fn bo_drawingml_known(name: &str) -> bool {
    !name.is_empty() && name.len() < 40 && name.chars().all(|c| c.is_ascii_alphanumeric())
}

/// The drawing object at index offset `at` of `p`: (run index, item index).
fn locate(p: &Paragraph, at: usize) -> Option<(usize, usize)> {
    let (_, spans) = para_index(p);
    spans.into_iter().find_map(|s| {
        (s.start == at && matches!(p.runs[s.run].content[s.item], RunContent::Image(_)))
            .then_some((s.run, s.item))
    })
}

impl crate::Tx<'_> {
    /// Change the drawing object at (`para`, `at`), and the properties of its run, with `f`.
    pub(crate) fn with_drawing(
        &mut self,
        para: usize,
        at: usize,
        f: impl FnOnce(&mut Image, &mut RunProps),
    ) -> Result<()> {
        let paths = self.paths();
        let path = path_of(self.doc, &paths, para)?;
        let mut p = para_clone(self.doc, &path)?;
        let (r, i) = locate(&p, at)
            .ok_or_else(|| EditError::Unsupported(format!("no drawing at {para}:{at}")))?;
        let run = &mut p.runs[r];
        if let RunContent::Image(img) = &mut run.content[i] {
            f(img, &mut run.props);
        }
        self.replace_para(&path, p)
    }
}

impl Session {
    /// The drawing object at index offset `at` of body paragraph `para`.
    pub fn drawing(&self, para: usize, at: usize) -> Option<&Image> {
        let paths = bo_model::index::body_paragraphs(&self.doc);
        let path = paths.get(para)?;
        let p = bo_model::index::para_at(&self.doc, path)?;
        let (r, i) = locate(p, at)?;
        match &p.runs[r].content[i] {
            RunContent::Image(img) => Some(img),
            _ => None,
        }
    }

    /// Address of the editable text-box story represented by a drawing.  For a linked
    /// text-box follower this is the first shape in the chain; an ordinary text box
    /// returns its own address.
    pub fn text_box_story(&self, para: usize, at: usize) -> Option<(usize, usize)> {
        bo_model::index::text_box_story_root(&self.doc, para, at)
    }

    /// Selection covering the drawing object at (`para`, `at`) — the shape selected as a
    /// whole, like a click on its border (round 22).
    pub fn drawing_selection(&self, para: usize, at: usize) -> Option<Selection> {
        let paths = bo_model::index::body_paragraphs(&self.doc);
        let p = bo_model::index::para_at(&self.doc, paths.get(para)?)?;
        let (_, spans) = para_index(p);
        spans.into_iter().find_map(|s| {
            (s.start == at && matches!(p.runs[s.run].content[s.item], RunContent::Image(_))).then(
                || Selection {
                    anchor: crate::Pos::new(para, s.start),
                    focus: crate::Pos::new(para, s.end),
                },
            )
        })
    }

    /// The selection when it is exactly one drawing object.
    pub fn selected_object(&self) -> Option<Selection> {
        let (a, b) = self.selection.ordered();
        (a != b)
            .then(|| self.drawing_selection(a.para, a.offset))
            .flatten()
            .filter(|s| s.ordered() == (a, b))
    }

    /// What is inserted while a floating object is selected goes beside its anchor, never in its
    /// place.
    pub(crate) fn leave_floating_object(&mut self) {
        let Some(sel) = self.selected_object() else {
            return;
        };
        let (a, b) = sel.ordered();
        if self
            .drawing(a.para, a.offset)
            .is_some_and(|i| i.anchor.is_some())
        {
            self.selection = Selection::caret(b);
        }
    }

    /// Change the drawing object at (`para`, `at`) with `f` (one undo step).
    pub fn edit_drawing(
        &mut self,
        para: usize,
        at: usize,
        f: impl FnOnce(&mut Image),
    ) -> Result<()> {
        let sel = self.selection;
        self.edit(|tx, _| {
            tx.with_drawing(para, at, |img, _| f(img))?;
            Ok(sel)
        })?;
        Ok(())
    }

    /// Show `blocks` (`None`: no text at all) as the content of the text box at (`para`, `at`)
    /// without history (live display while it is edited; [`Session::set_text_box`] records it).
    pub fn preview_text_box(&mut self, para: usize, at: usize, blocks: Option<Vec<Block>>) {
        let paths = bo_model::index::body_paragraphs(&self.doc);
        let Some(path) = paths.get(para) else { return };
        let Some(p) = bo_model::index::para_at_mut(&mut self.doc, path) else {
            return;
        };
        let Some((r, i)) = locate(p, at) else { return };
        if let RunContent::Image(img) = &mut p.runs[r].content[i] {
            if let Some(s) = img.shape.as_mut() {
                s.text = blocks;
                self.version += 1;
                // Not an op: mark the top-level block for the incremental layout.
                if let [si, bi, ..] = path[..] {
                    self.changes.splice(si, bi, 1, 1);
                }
            }
        }
    }

    /// Replace the content of the text box at (`para`, `at`) (one undo step).
    pub fn set_text_box(&mut self, para: usize, at: usize, blocks: Vec<Block>) -> Result<()> {
        self.edit_drawing(para, at, |img| {
            if let Some(s) = img.shape.as_mut() {
                s.text = Some(blocks);
            }
        })
    }

    /// Create Link: the text of the box `from` continues in the empty box `to`, both (index
    /// paragraph, offset) addresses ([MS-ODRAWXML] §2.14.2 linkedTxbx). One undo step.
    pub fn link_text_boxes(&mut self, from: (usize, usize), to: (usize, usize)) -> Result<()> {
        let refuse = |why: &str| Err(EditError::Unsupported(why.to_owned()));
        let shape = |at: (usize, usize)| {
            self.drawing(at.0, at.1)
                .and_then(|i| i.shape.as_deref())
                .cloned()
        };
        let (Some(a), Some(b)) = (shape(from), shape(to)) else {
            return refuse("textLinkBox");
        };
        // Only an empty box that is in no other story can take the text.
        let empty = |s: &Shape| {
            s.text_link.is_none()
                && s.text.as_ref().is_some_and(|blocks| {
                    blocks.iter().all(|b| {
                        matches!(b, Block::Paragraph(p)
                            if bo_model::index::para_index(p).0.is_empty())
                    })
                })
        };
        if from == to || !empty(&b) {
            return refuse("textLinkEmpty");
        }
        if a.text.is_none() && a.text_link.is_none() {
            return refuse("textLinkBox");
        }
        let (id, seq) = match a.text_link.as_deref() {
            Some(l) => {
                let last = bo_model::index::linked_text_box_chain(&self.doc, l.id)
                    .and_then(|c| c.last().map(|e| e.2));
                if last != Some(l.seq) {
                    return refuse("textLinkUsed");
                }
                (l.id, l.seq + 1)
            }
            None => (self.free_text_link(), 1),
        };
        let since = self.history_len();
        self.edit_link(from, |s| {
            if s.text_link.is_none() {
                s.text_link = Some(Box::new(bo_model::TextBoxLink { id, seq: 0 }));
            }
        })?;
        self.edit_link(to, |s| {
            s.text = None;
            s.text_link = Some(Box::new(bo_model::TextBoxLink { id, seq }));
        })?;
        self.merge_history_since(since);
        Ok(())
    }

    /// Break Link: the text of the box at `at` no longer continues; the boxes after it are
    /// empty again, the whole text stays in the boxes up to this one. One undo step.
    pub fn break_text_link(&mut self, at: (usize, usize)) -> Result<()> {
        let link = self
            .drawing(at.0, at.1)
            .and_then(|i| i.shape.as_deref())
            .and_then(|s| s.text_link.as_deref())
            .copied();
        let chain = link.and_then(|l| bo_model::index::linked_text_box_chain(&self.doc, l.id));
        let (Some(link), Some(chain)) = (link, chain) else {
            return Err(EditError::Unsupported("textLinkNone".into()));
        };
        let since = self.history_len();
        for &(para, offset, _) in chain.iter().filter(|e| e.2 > link.seq) {
            self.edit_link((para, offset), |s| {
                s.text_link = None;
                s.text = Some(vec![Block::Paragraph(Paragraph::default())]);
            })?;
        }
        if link.seq == 0 {
            self.edit_link(at, |s| s.text_link = None)?;
        }
        self.merge_history_since(since);
        Ok(())
    }

    fn edit_link(&mut self, at: (usize, usize), f: impl FnOnce(&mut Shape)) -> Result<()> {
        self.edit_drawing(at.0, at.1, |img| {
            if let Some(s) = img.shape.as_deref_mut() {
                f(s);
            }
        })
    }

    /// A story id no text box of the document has.
    fn free_text_link(&self) -> u16 {
        let mut used = std::collections::BTreeSet::new();
        for path in bo_model::index::body_paragraphs(&self.doc) {
            let Some(p) = bo_model::index::para_at(&self.doc, &path) else {
                continue;
            };
            for c in p.runs.iter().flat_map(|r| &r.content) {
                if let RunContent::Image(i) = c {
                    if let Some(l) = i.shape.as_deref().and_then(|s| s.text_link.as_deref()) {
                        used.insert(l.id);
                    }
                }
            }
        }
        (1..u16::MAX).find(|i| !used.contains(i)).unwrap_or(1)
    }

    /// Move an anchored drawing object by (`dx`, `dy`) EMU and give it the size
    /// `width` × `height` EMU (`None`: unchanged). Inline objects are only resized.
    pub fn set_drawing_frame(
        &mut self,
        para: usize,
        at: usize,
        delta: (i64, i64),
        size: Option<(i64, i64)>,
    ) -> Result<()> {
        self.edit_drawing(para, at, |img| {
            if let Some(a) = img.anchor.as_mut() {
                // §20.4.2.12 posOffset replaces an alignment once the object is moved.
                if delta.0 != 0 {
                    a.h_align = None;
                    a.x = Emu(a.x.0 + delta.0);
                }
                if delta.1 != 0 {
                    a.v_align = None;
                    a.y = Emu(a.y.0 + delta.1);
                }
            }
            if let Some((w, h)) = size {
                img.width = Emu(w.max(12_700));
                img.height = Emu(h.max(12_700));
            }
        })
    }

    /// Set as Default Shape: new objects of the kind of the selected one start with its look
    /// (§20.1.6.7 objectDefaults of the theme).
    pub fn set_shape_default(&mut self) -> Result<()> {
        let at = self.selected_object().map(|s| s.ordered().0);
        let shape = at
            .and_then(|a| self.drawing(a.para, a.offset))
            .and_then(|i| i.shape.as_deref())
            .filter(|s| s.art.is_none())
            .ok_or_else(|| EditError::Unsupported("noShape".into()))?;
        let look = Some(Box::new(look_of(shape)));
        let mut set = self.doc.design.shape_defaults.clone();
        if is_line(shape) {
            set.line = look;
        } else if is_text_box(shape) {
            set.text_box = look;
        } else {
            set.shape = look;
        }
        self.apply_shape_defaults(set)
    }

    /// Insert a shape or text box anchored to the caret's paragraph (§20.4.2.3
    /// anchor: column/paragraph relative, in front of text, square wrapping for a
    /// text box), `width` × `height` EMU. Returns the paragraph id and offset of the
    /// new object.
    pub fn insert_shape(
        &mut self,
        spec: &ShapeSpec,
        width: i64,
        height: i64,
    ) -> Result<(usize, usize)> {
        let mut shape = shape_of(spec);
        let set = &self.doc.design.shape_defaults;
        let look = if spec.text_box {
            &set.text_box
        } else if is_line(&shape) {
            &set.line
        } else {
            &set.shape
        };
        if let Some(l) = look.as_deref() {
            shape = Shape {
                preset: shape.preset,
                text: shape.text,
                ..l.clone()
            };
        }
        let wrap = if spec.text_box {
            Wrap::Square
        } else {
            Wrap::None
        };
        let mut placed = (0, 0);
        // A new shape is put beside a selected object, never in its place.
        if let Some(end) = self.selected_object().map(|s| s.ordered().1) {
            self.selection = Selection::caret(end);
        }
        // The anchor stands before the word it is drawn over: it would cut the word in two for
        // the spelling check and for a search.
        if self.selection.is_collapsed() {
            let word = self.word_at(self.selection.focus);
            let text = self.para_text(word.anchor.para).unwrap_or_default();
            let inside = text.get(word.anchor.offset..word.focus.offset);
            if inside.is_some_and(|w| w.chars().any(char::is_alphanumeric))
                && self.selection.focus.offset < word.focus.offset
            {
                self.selection = Selection::caret(word.anchor);
            }
        }
        self.edit(|tx, sel| {
            let (a, b) = sel.ordered();
            let at = tx.delete_range(a, b)?;
            let (_, _, atoms) = tx.atoms(at.para)?;
            let props = para::props_at(&atoms, at.offset);
            let img = Image {
                label: None,
                media: String::new(),
                width: Emu(width.max(12_700)),
                height: Emu(height.max(12_700)),
                anchor: Some(Anchor {
                    h_relative: "column".into(),
                    v_relative: "paragraph".into(),
                    wrap,
                    dist: [Emu(0), Emu(0), Emu(114_300), Emu(114_300)],
                    ..Anchor::default()
                }),
                crop: None,
                rotation: 0,
                description: String::new(),
                shape: Some(Box::new(shape)),
                format: None,
                src: None,
                ole: None,
            };
            placed = (at.para, at.offset);
            let caret = tx.insert_atoms(at, vec![(props, RunContent::Image(Box::new(img)))])?;
            Ok(Selection::caret(caret))
        })?;
        Ok(placed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pos;
    use bo_model::{Document, Section};

    fn session(text: &str) -> Session {
        let doc = Document {
            sections: vec![Section::new(vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run::text(text, RunProps::default())],
            ))])],
            ..Document::default()
        };
        Session::new(doc)
    }

    #[test]
    fn new_shapes_take_the_default_look_of_their_kind() {
        let mut s = session("ab");
        s.set_selection(Selection::caret(Pos::new(0, 1)));
        let spec = |preset: &str, text_box| ShapeSpec {
            preset: preset.into(),
            text_box,
        };
        let red = Color { r: 200, g: 0, b: 0 };
        let (p, at) = s
            .insert_shape(&spec("ellipse", false), 635_000, 635_000)
            .unwrap();
        s.edit_drawing(p, at, |i| i.shape.as_mut().unwrap().fill = Some(red))
            .unwrap();
        let sel = s.drawing_selection(p, at).unwrap();
        s.set_selection(sel);
        s.set_shape_default().unwrap();
        let fill = |s: &mut Session, preset, text_box| {
            let (p, at) = s
                .insert_shape(&spec(preset, text_box), 635_000, 635_000)
                .unwrap();
            let shape = s.drawing(p, at).unwrap().shape.clone().unwrap();
            assert_eq!(shape.preset, if text_box { "rect" } else { preset });
            s.undo();
            shape.fill
        };
        assert_eq!(fill(&mut s, "star5", false), Some(red));
        assert_ne!(fill(&mut s, "rect", true), Some(red));
        assert_ne!(fill(&mut s, "line", false), Some(red));
        // Setting it was one step.
        s.undo();
        assert_ne!(fill(&mut s, "star5", false), Some(red));
    }

    #[test]
    fn a_shape_is_anchored_before_the_word_not_in_it() {
        for (caret, anchor) in [(6, 4), (4, 4), (8, 4), (9, 9), (3, 3), (0, 0)] {
            let mut s = session("Xin chào");
            s.set_selection(Selection::caret(Pos::new(0, caret)));
            let spec = ShapeSpec {
                preset: "rect".into(),
                text_box: false,
            };
            let placed = s.insert_shape(&spec, 635_000, 635_000).unwrap();
            assert_eq!(placed, (0, anchor), "caret {caret}");
        }
    }

    #[test]
    fn insert_move_resize_and_fill_a_text_box() {
        let mut s = session("Xin chào");
        s.set_selection(Selection::caret(Pos::new(0, 3)));
        let spec = ShapeSpec {
            preset: "rect".into(),
            text_box: true,
        };
        let (para, at) = s.insert_shape(&spec, 1_270_000, 635_000).unwrap();
        assert_eq!((para, at), (0, 3));
        let img = s.drawing(0, 3).unwrap();
        assert!(img.shape.as_ref().unwrap().text.is_some());
        assert_eq!(img.anchor.as_ref().unwrap().wrap, Wrap::Square);

        s.set_drawing_frame(0, 3, (12_700, -12_700), Some((2_540_000, 1_270_000)))
            .unwrap();
        let img = s.drawing(0, 3).unwrap();
        let a = img.anchor.as_ref().unwrap();
        assert_eq!((a.x.0, a.y.0, img.width.0), (12_700, -12_700, 2_540_000));

        let blocks = vec![Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![Run::text("Nội dung", RunProps::default())],
        ))];
        s.set_text_box(0, 3, blocks.clone()).unwrap();
        let t = s
            .drawing(0, 3)
            .unwrap()
            .shape
            .as_ref()
            .unwrap()
            .text
            .clone();
        assert_eq!(t, Some(blocks));
        // Text, frame and insertion are three undo steps.
        assert!(s.undo());
        assert!(s.undo());
        assert!(s.undo());
        assert!(s.drawing(0, 3).is_none());
        assert!(s.set_text_box(0, 3, Vec::new()).is_err());
    }
}
