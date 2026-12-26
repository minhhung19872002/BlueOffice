//! Text markup of BlueReader, round 31 (a child of `reader_popups10_win`). A highlight,
//! underline, strikeout or squiggly line just made stays selected and shows two handles, one
//! before its first character and one after its last (measured at 125 %: a 2 px stem over the
//! line's height, a ring of 10 px with a 2 px stroke 7 px above the first line and below the
//! last); dragging one marks more or less text. A markup tool chosen with text selected marks
//! that text at once and leaves the tool as it was.
use super::super::{inside, ReaderWindow, Tool};
use crate::{Input, Painter};
use bo_pdfread::{Annot, AnnotKind, TextLayer};
use bo_render::{PathSeg, Rgba};

const BLUE: Rgba = Rgba(0, 0, 255, 255);

/// A handle being dragged: which end, and the characters marked with it where it is now.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MarkDrag {
    a: Annot,
    /// The dragged end is the start of the text.
    start: bool,
    /// First and last character marked before, and now.
    was: (usize, usize),
    now: (usize, usize),
}

/// First and last character whose middle lies in one of `areas`.
fn covered(layer: &TextLayer, areas: &[[f32; 4]]) -> Option<(usize, usize)> {
    let mut found: Option<(usize, usize)> = None;
    for (i, c) in layer.chars().iter().enumerate() {
        let (x, y) = (
            f32::midpoint(c.rect[0], c.rect[2]),
            f32::midpoint(c.rect[1], c.rect[3]),
        );
        if areas
            .iter()
            .any(|r| x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3])
        {
            found = Some(found.map_or((i, i), |f| (f.0, i)));
        }
    }
    found
}

/// The characters marked when the end `start` (or the other one) of `was` is dragged to page
/// point (x, y): the boundary between characters nearest to it. At least one stays marked.
fn dragged(
    layer: &TextLayer,
    was: (usize, usize),
    start: bool,
    x: f32,
    y: f32,
) -> Option<(usize, usize)> {
    let i = layer.hit(x, y, f32::INFINITY)?;
    let r = layer.chars().get(i)?.rect;
    let right_half = x > f32::midpoint(r[0], r[2]);
    Some(if start {
        ((i + usize::from(right_half)).min(was.1), was.1)
    } else if right_half {
        (was.0, i.max(was.0))
    } else {
        (was.0, i.saturating_sub(1).max(was.0))
    })
}

impl ReaderWindow {
    /// Mark the selected text when a markup tool is chosen: `true` when there was some.
    pub(crate) fn mark_selected31(&mut self, kind: AnnotKind) -> bool {
        if self.tool != Tool::Select && self.tool != Tool::Hand {
            return false;
        }
        let Some(page) = self
            .view()
            .filter(|v| !v.selection_rects().is_empty())
            .and_then(crate::ReaderView::selection)
            .map(|s| s.page)
        else {
            return false;
        };
        self.markup_selection(kind, page);
        self.ten.marked31 = Some(page);
        true
    }

    /// The page selected text was just marked on (BlueEditor selects the new comment).
    pub(crate) fn take_marked31(&mut self) -> Option<usize> {
        self.ten.marked31.take()
    }

    /// A menu is open.
    pub(crate) fn menu_shown31(&self) -> bool {
        self.menu.is_some()
    }

    /// The selected comment when it is a text markup.
    fn mark31(&self) -> Option<&Annot> {
        self.extra.selected.as_ref().filter(|a| a.kind.marks_text())
    }

    /// The stems of the two handles in window pixels (x, top, bottom), the start first.
    fn stems31(&self, a: &Annot) -> Option<[[f32; 3]; 2]> {
        let t = self.tabs.get(self.active)?;
        let areas = match &self.ten.mark31 {
            Some(d) => t.view.text_if_ready(a.page)?.rects(d.now.0, d.now.1),
            None => t.view.doc().marked_areas(a),
        };
        let to = |r: &[f32; 4]| t.view.doc_rect_to_window(a.page, *r);
        let (first, last) = (to(areas.first()?)?, to(areas.last()?)?);
        Some([
            [
                first[0].round(),
                first[1].round(),
                (first[1] + first[3]).round(),
            ],
            [
                (last[0] + last[2]).round(),
                last[1].round(),
                (last[1] + last[3]).round(),
            ],
        ])
    }

    /// Ring centres: above the start's stem, below the end's.
    fn rings31(&self, stems: &[[f32; 3]; 2]) -> [(f32, f32); 2] {
        let off = self.px(5.6);
        [
            (stems[0][0], stems[0][1] - off),
            (stems[1][0], stems[1][2] + off),
        ]
    }

    /// The handle under (x, y): `Some(true)` the start.
    fn handle_at31(&self, x: f32, y: f32) -> Option<bool> {
        if !inside(self.doc_rect, x, y) {
            return None;
        }
        let stems = self.stems31(self.mark31()?)?;
        let rings = self.rings31(&stems);
        let reach = self.px(6.4);
        let on = |k: usize| {
            let (cx, cy) = rings[k];
            let s = stems[k];
            let (top, bottom) = (s[1].min(cy - reach), s[2].max(cy + reach));
            ((x - cx).abs() <= reach && (y - cy).abs() <= reach)
                || ((x - s[0]).abs() <= self.px(2.4) && y >= top && y <= bottom)
        };
        // A single short word: its end is nearer below, its start above.
        if on(1) {
            Some(false)
        } else if on(0) {
            Some(true)
        } else {
            None
        }
    }

    /// Input of the handles: `Some(redraw)` when handled.
    pub(crate) fn route_marks31(&mut self, input: &Input) -> Option<bool> {
        if !self.handles10_on() || self.draw.tool.is_some() {
            return None;
        }
        match *input {
            Input::Press { x, y, .. } => {
                let start = self.handle_at31(x, y)?;
                let a = self.mark31()?.clone();
                self.view_mut()?.text(a.page);
                let v = self.view()?;
                let was = covered(v.text_if_ready(a.page)?, &v.doc().marked_areas(&a))?;
                self.ten.mark31 = Some(MarkDrag {
                    a,
                    start,
                    was,
                    now: was,
                });
                Some(true)
            }
            Input::Drag { x, y } => {
                let d = self.ten.mark31.as_ref()?;
                let v = self.view()?;
                let pr = v.page_rect(d.a.page)?;
                let s = v.px_per_pt().max(0.01);
                // The pointer holds the ring: the text meant is the line beside it.
                let off = if d.start { 5.6 } else { -5.6 };
                let (px, py) = ((x - pr[0]) / s, (y + self.px(off) - pr[1]) / s);
                let layer = v.text_if_ready(d.a.page)?;
                let now = dragged(layer, d.was, d.start, px, py)?;
                let now = layer.without_spaces(now.0, now.1).unwrap_or(d.was);
                let d = self.ten.mark31.as_mut()?;
                let changed = d.now != now;
                d.now = now;
                Some(changed)
            }
            Input::Release { .. } => {
                let d = self.ten.mark31.take()?;
                if d.now != d.was {
                    self.remark31(&d);
                }
                Some(true)
            }
            Input::Key(crate::Key::Escape, _) if self.ten.mark31.is_some() => {
                self.ten.mark31 = None;
                Some(true)
            }
            Input::Move { x, y } if self.handle_at31(x, y).is_some() => {
                self.cursor = 6;
                Some(true)
            }
            _ => None,
        }
    }

    fn remark31(&mut self, d: &MarkDrag) {
        let page = d.a.page;
        let Some(t) = self.tabs.get_mut(self.active) else {
            return;
        };
        let Some(layer) = t.view.text(page) else {
            return;
        };
        let areas = layer.rects(d.now.0, d.now.1);
        // A comment of the user's own words keeps them.
        let text =
            (layer.slice(d.was.0, d.was.1) == d.a.contents).then(|| layer.slice(d.now.0, d.now.1));
        let r = t
            .view
            .doc_mut()
            .set_marked_areas(&d.a, &areas, text.as_deref());
        match r {
            Ok(()) => {
                let same = |b: &Annot| b.is_same(&d.a);
                self.extra.selected = t.view.doc().annotations().into_iter().find(same);
                self.document_changed();
            }
            Err(e) => self.status = e,
        }
    }

    /// The handles of the selected markup (`false`: another kind of comment is selected).
    pub(crate) fn paint_marks31(&self, p: &mut dyn Painter, a: &Annot) -> bool {
        if !a.kind.marks_text() {
            return false;
        }
        let Some(stems) = self.stems31(a) else {
            return true;
        };
        p.raw_colours(true);
        if let (Some(d), Some(v)) = (&self.ten.mark31, self.view()) {
            // What will be marked, while the handle is held.
            let rects = v.text_if_ready(a.page).map(|l| l.rects(d.now.0, d.now.1));
            let [r, g, b] = a.color;
            for r1 in rects.unwrap_or_default() {
                if let Some(w) = v.doc_rect_to_window(a.page, r1) {
                    p.fill_rect(w[0], w[1], w[2], w[3], Rgba(r, g, b, 90));
                }
            }
        }
        let w = self.px(1.6).round().max(1.0);
        let radius = self.px(3.2);
        for (s, (cx, cy)) in stems.iter().zip(self.rings31(&stems)) {
            p.fill_rect((s[0] - w / 2.0).round(), s[1], w, s[2] - s[1], BLUE);
            let segs: Vec<PathSeg> = super::handles::circle(cx, cy, radius);
            p.path(&segs, None, Some((BLUE, w)));
        }
        p.raw_colours(false);
        true
    }
}

#[cfg(test)]
#[path = "reader_marks31_tests.rs"]
mod tests;
