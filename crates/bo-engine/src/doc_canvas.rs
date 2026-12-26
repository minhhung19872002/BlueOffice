//! Draw › Drawing Canvas of BlueDoc (CORE-INK-001): an area in the text that holds ink and shapes
//! ([MS-ODRAWXML] wordprocessingCanvas, `bo_docx::edit_canvas`). What is drawn wholly inside a
//! canvas goes onto it and moves with it; the ink commands (`crate::doc_ink`) act on it there.

use crate::doc_ink::{emu, frame, page_of, At};
use bo_docx::{CanvasInk, CanvasItem};
use bo_edit::ink::DrawingChange;
use bo_model::{Document, Image};
use bo_render::{Command, PageList};
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Arc;

/// EMU per point.
const EMU_PT: f64 = 12_700.0;
/// Height of a new canvas for its width, and the tallest one (points).
const RATIO: f64 = 0.6;
const TALLEST: f64 = 324.0;
/// Width of a new canvas in a table cell (points).
const CELL: f64 = 144.0;

/// A canvas of the main text where it is shown.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocCanvas {
    /// The place it stands at in the text.
    pub at: At,
    /// Page, from 0.
    pub page: usize,
    /// Frame `[x, y, w, h]` (page points).
    pub rect: [f64; 4],
}

/// A media part: its name and bytes.
type Part = (String, Arc<Vec<u8>>);

/// A canvas found in the document.
#[derive(Clone)]
pub(crate) struct Canvas {
    pub(crate) img: Image,
    pub(crate) place: DocCanvas,
    tree: Arc<Vec<u8>>,
    /// EMU of the canvas's space per point of the page.
    k: (f64, f64),
}

impl Canvas {
    /// The canvas in frame `img` shown at `place`; `None` when it is another group, or turned.
    pub(crate) fn of(doc: &Document, img: &Image, place: DocCanvas) -> Option<Canvas> {
        if img.shape.is_some() || img.rotation != 0 || !bo_model::diagram::is_group_name(&img.media)
        {
            return None;
        }
        let tree = doc.media.get(&img.media)?;
        if !bo_docx::is_canvas(tree) {
            return None;
        }
        let (w, h) = bo_docx::canvas_space(tree)?;
        let k = (
            w as f64 / place.rect[2].max(0.01),
            h as f64 / place.rect[3].max(0.01),
        );
        Some(Canvas {
            img: img.clone(),
            place,
            tree: tree.clone(),
            k,
        })
    }

    pub(crate) fn ink(&self) -> Vec<CanvasInk> {
        bo_docx::canvas_ink(&self.tree)
    }

    /// The page frame of ink on the canvas.
    pub(crate) fn on_page(&self, r: [i64; 4]) -> [f64; 4] {
        [
            self.place.rect[0] + r[0] as f64 / self.k.0,
            self.place.rect[1] + r[1] as f64 / self.k.1,
            r[2] as f64 / self.k.0,
            r[3] as f64 / self.k.1,
        ]
    }

    /// A page frame in the space of the canvas.
    fn inside(&self, r: [f64; 4]) -> [i64; 4] {
        let u = |v: f64, k: f64| (v * k).round() as i64;
        [
            u(r[0] - self.place.rect[0], self.k.0),
            u(r[1] - self.place.rect[1], self.k.1),
            u(r[2], self.k.0),
            u(r[3], self.k.1),
        ]
    }

    /// Does the page frame `r` lie wholly on the canvas?
    pub(crate) fn holds(&self, page: usize, r: [f64; 4]) -> bool {
        let c = self.place.rect;
        page == self.place.page
            && r[0] >= c[0]
            && r[1] >= c[1]
            && r[0] + r[2] <= c[0] + c[2]
            && r[1] + r[3] <= c[1] + c[3]
    }

    /// (`dx`, `dy`) as far as the page frame `r` can go without leaving the canvas.
    pub(crate) fn keep(&self, r: [f64; 4], dx: f64, dy: f64) -> (f64, f64) {
        let c = self.place.rect;
        let one = |d: f64, at: f64, len: f64, from: f64, size: f64| {
            let (lo, hi) = (from - at, from + size - at - len);
            if lo > hi {
                d
            } else {
                d.clamp(lo.min(0.0), hi.max(0.0))
            }
        };
        (
            one(dx, r[0], r[2], c[0], c[2]),
            one(dy, r[1], r[3], c[1], c[3]),
        )
    }

    /// Ink of `part` in the page frame `r`, as an item of the canvas.
    pub(crate) fn ink_item(&self, part: String, r: [f64; 4], rotation: i32) -> CanvasItem {
        CanvasItem::Ink(CanvasInk {
            index: 0,
            part,
            rect: self.inside(r),
            rotation,
        })
    }

    /// The shape `img` in the page frame `r`, as an item of the canvas.
    pub(crate) fn object_item(&self, mut img: Image, r: [f64; 4]) -> CanvasItem {
        let [x, y, w, h] = self.inside(r);
        img.anchor = None;
        img.width = bo_model::Emu(w);
        img.height = bo_model::Emu(h);
        CanvasItem::Object(Box::new(img), (x, y))
    }
}

/// The ink of canvas `tree` drawn on a page of the frame's size (EMU); `None` when it holds none.
pub(crate) fn ink_page(doc: &Document, tree: &[u8], (w, h): (i64, i64)) -> Option<PageList> {
    let (cw, ch) = bo_docx::canvas_space(tree)?;
    let k = (w as f64 / cw as f64, h as f64 / ch as f64);
    let mut commands = Vec::new();
    for i in bo_docx::canvas_ink(tree) {
        let size = (
            (i.rect[2] as f64 * k.0).round() as i64,
            (i.rect[3] as f64 * k.1).round() as i64,
        );
        let Some(page) = doc.media.get(&i.part).and_then(|b| page_of(b, size)) else {
            continue;
        };
        let (x, y) = (
            (i.rect[0] as f64 * k.0 / EMU_PT) as f32,
            (i.rect[1] as f64 * k.1 / EMU_PT) as f32,
        );
        let rotation = (f64::from(i.rotation) / 60_000.0) as f32;
        commands.push(crate::smartart::placed(
            &page,
            [x, y, page.width, page.height],
            rotation,
        ));
        commands.extend(page.commands);
        commands.push(Command::PopTransform);
    }
    (!commands.is_empty()).then_some(PageList {
        width: (w as f64 / EMU_PT) as f32,
        height: (h as f64 / EMU_PT) as f32,
        commands,
    })
}

impl crate::Engine {
    /// Drawing objects of the main text that are canvases, from the bottom up.
    pub(crate) fn canvases(&self) -> Vec<Canvas> {
        let Some(s) = self.session.as_ref() else {
            return Vec::new();
        };
        if !s
            .doc()
            .media
            .iter()
            .any(|(n, b)| bo_model::diagram::is_group_name(n) && bo_docx::is_canvas(b))
        {
            return Vec::new();
        }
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
                let Some(img) = s
                    .drawing(para, at)
                    .filter(|i| !i.is_hidden() && bo_model::diagram::is_group_name(&i.media))
                else {
                    continue;
                };
                let Some((page, f)) = self.object_frame(para, at) else {
                    continue;
                };
                let place = DocCanvas {
                    at: (para, at),
                    page,
                    rect: f.map(f64::from),
                };
                out.extend(Canvas::of(s.doc(), img, place));
            }
        }
        out.sort_by_key(|c| c.img.anchor.as_ref().map_or(0, |a| a.relative_height));
        out
    }

    /// The top canvas the page frame `r` lies wholly on.
    pub(crate) fn canvas_under(&self, page: usize, r: [f64; 4]) -> Option<Canvas> {
        self.canvases().into_iter().rev().find(|c| c.holds(page, r))
    }

    /// The change that gives `canvas` other things in the place of some of its ink and `add` on
    /// top, and its new media part (a name not in `taken`).
    pub(crate) fn canvas_change(
        &self,
        canvas: &Canvas,
        replace: &BTreeMap<usize, Vec<CanvasItem>>,
        add: &[CanvasItem],
        taken: &[Part],
    ) -> Option<(DrawingChange, Part)> {
        let tree = bo_docx::edit_canvas(&canvas.tree, replace, add)?;
        let name = self.new_group_name(taken)?;
        let mut img = canvas.img.clone();
        img.media.clone_from(&name);
        img.src = None;
        let change = DrawingChange {
            at: canvas.place.at,
            to: vec![img],
        };
        Some((change, (name, Arc::new(tree))))
    }

    /// Put `item` (with its media `part`) on `canvas`, one undo step. Returns the changed pages.
    pub(crate) fn draw_on_canvas(
        &mut self,
        canvas: &Canvas,
        item: CanvasItem,
        part: Option<Part>,
    ) -> Result<Vec<usize>, String> {
        let mut parts: Vec<_> = part.into_iter().collect();
        let (change, tree) = self
            .canvas_change(canvas, &BTreeMap::new(), &[item], &parts)
            .ok_or("inkPlace")?;
        parts.push(tree);
        let s = self.session.as_mut().ok_or("inkPlace")?;
        s.change_drawings(vec![change], parts)
            .map_err(|e| e.to_string())?;
        self.relayout().map_err(|e| e.to_string())
    }

    /// Put an empty canvas as wide as the text at the caret, which goes behind it: selected, it
    /// would be covered by the selection while it is drawn on.
    pub(crate) fn insert_canvas(&mut self) -> Result<(), String> {
        let s = self.session.as_ref().ok_or("inkPlace")?;
        let para = s.selection().ordered().0.para;
        let path = bo_model::index::para_path(s.doc(), para);
        let width = path
            .as_ref()
            .and_then(|p| s.doc().sections.get(*p.first()?))
            .map_or(432.0, |sec| {
                let p = &sec.page;
                let text = p.width.to_pt() - p.margin_left.to_pt() - p.margin_right.to_pt();
                let n = sec.columns.count.max(1) as f32;
                let gap = sec.columns.space.to_pt() * (n - 1.0);
                f64::from((text - gap) / n)
            })
            .clamp(36.0, 1_584.0);
        // In a table cell: what a cell of a usual table has room for.
        let width = if path.is_some_and(|p| p.len() > 2) {
            width.min(CELL)
        } else {
            width
        };
        let rect = [0.0, 0.0, width, (width * RATIO).min(TALLEST)];
        let name = self.new_group_name(&[]).ok_or("inkPlace")?;
        let tree = bo_docx::empty_canvas((emu(rect[2]), emu(rect[3])));
        let s = self.session.as_mut().ok_or("inkPlace")?;
        let new = s
            .insert_chart(vec![(name.clone(), Arc::new(tree))], frame(name, rect))
            .map_err(|e| e.to_string())?;
        s.set_selection(bo_edit::Selection::caret(new.ordered().1));
        Ok(())
    }
}
