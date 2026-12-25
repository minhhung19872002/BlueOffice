//! BlueReader round 20: undo and redo in the reader, the thin strip a closed Format pane
//! leaves at the right edge (shared with BlueEditor), and a selection that stays with its
//! document. Measured on the reference reader and editor at 125 %: the strip is 18 device px
//! wide from the document tab row to the status bar, with a small "◂" in the middle; it stays
//! whatever tool is picked, and a click on it brings the pane back.
use super::{extra, ReaderWindow};
use crate::{Painter, TextMeasure};
use bo_render::{PathSeg, Rgba};

/// Width of the strip (logical px).
pub(crate) const STRIP_W: f32 = 14.4;
/// From the left end of BlueEditor's Commands box to its Find box (logical px).
const COMMANDS_BEFORE_FIND: f32 = 150.0;
const ARROW: Rgba = Rgba(0x21, 0x21, 0x21, 255);

/// The strip in `r`: `face` with an `edge` line on one side, "◂" in the middle; `k` is the
/// size of a device pixel at 125 %.
pub(crate) fn paint_strip20(
    p: &mut dyn Painter,
    r: [f32; 4],
    k: f32,
    face: Rgba,
    edge: Rgba,
    edge_right: bool,
) {
    p.fill_rect(r[0], r[1], r[2], r[3], face);
    let x = if edge_right { r[0] + r[2] - 1.0 } else { r[0] };
    p.fill_rect(x, r[1], 1.0, r[3], edge);
    let (cx, cy) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    let (a, b) = ((2.5 * k).round(), (3.5 * k).round());
    p.path(
        &[
            PathSeg::M(cx + a, cy - b),
            PathSeg::L(cx - a, cy),
            PathSeg::L(cx + a, cy + b),
            PathSeg::Z,
        ],
        Some(ARROW),
        None,
    );
}

impl ReaderWindow {
    // ---- Ribbon tabs in a narrow window -------------------------------------------------------

    /// Tabs that do not fit before the Commands box (BlueEditor) or the window's edge
    /// (BlueReader) are left out, with "◂" and "▸" to scroll them, as the reference does; the
    /// selected tab always shows.
    pub(crate) fn fit_tabs20(&mut self) {
        let arrow = self.px(16.0);
        let end = match self.look.search_in_tabs {
            // The Commands box is left of the Find box.
            Some(_) => self.search[0] - self.px(COMMANDS_BEFORE_FIND),
            None => self.size.0 - self.px(8.0),
        };
        let n = self.tab_rects.len();
        if n < 3 || self.tab_rects[n - 1][0] + self.tab_rects[n - 1][2] <= end {
            self.r16.first_tab20 = 1;
            return;
        }
        // "File" stays; the others start at tab `first`.
        let chosen = self.tab_place28().clamp(1, n - 1);
        let file = self.tab_rects[0];
        let left = file[0] + file[2] + arrow;
        let room = end - arrow - left;
        let shown = |first: usize, rects: &[[f32; 4]]| {
            let x0 = rects[first][0];
            (first..n)
                .take_while(|&i| rects[i][0] + rects[i][2] - x0 <= room)
                .last()
                .unwrap_or(first)
        };
        let mut first = self.r16.first_tab20.clamp(1, n - 1);
        if self.r16.tab_seen20 != Some(self.ribbon_tab) {
            // A newly selected tab scrolls into view.
            first = first.min(chosen);
            while shown(first, &self.tab_rects) < chosen {
                first += 1;
            }
            self.r16.tab_seen20 = Some(self.ribbon_tab);
        }
        // Not further than the last tab needs.
        while first > 1 && shown(first - 1, &self.tab_rects) == n - 1 {
            first -= 1;
        }
        self.r16.first_tab20 = first;
        let last = shown(first, &self.tab_rects);
        // Without tabs scrolled out the row starts where it always does.
        let from = if first == 1 {
            self.tab_rects[1][0]
        } else {
            left
        };
        let dx = from - self.tab_rects[first][0];
        let (y, h) = (file[1], file[3]);
        for (i, r) in self.tab_rects.iter_mut().enumerate().skip(1) {
            if i < first || i > last {
                *r = [-1.0, y, 0.0, 0.0];
            } else {
                r[0] += dx;
            }
        }
        let mut add = |id: &'static str, icon: &'static str, x: f32| {
            self.controls.push(super::Control {
                id,
                kind: super::Kind::Small(icon),
                r: [x, y + (h - arrow * 1.4) / 2.0, arrow, arrow * 1.4],
            });
        };
        if first > 1 {
            add("tabs20.back", "prev", left - arrow);
        }
        if last + 1 < n {
            add("tabs20.on", "next", end - arrow);
        }
    }

    // ---- Undo, the strip ----------------------------------------------------------------------

    /// Whether a strip can show: a document in its normal window.
    pub(crate) fn strip_room20(&self) -> bool {
        self.showing_doc() && self.extra.mode != extra::Mode::Full
    }

    /// Undo and Redo of BlueReader (BlueEditor has its own): on with something to undo.
    pub(crate) fn enabled20(&self, id: &str) -> Option<bool> {
        if matches!(id, "tabs20.back" | "tabs20.on") {
            return Some(true);
        }
        if self.profile.is_some() {
            return None;
        }
        let doc = || {
            self.view()
                .filter(|_| self.showing_doc())
                .map(crate::ReaderView::doc)
        };
        match id {
            "edit.undo" => Some(doc().is_some_and(bo_pdfread::PdfDocument::can_undo)),
            "edit.redo" => Some(doc().is_some_and(bo_pdfread::PdfDocument::can_redo)),
            _ => None,
        }
    }

    /// Round 20's commands: `true` when handled.
    pub(crate) fn command20(&mut self, cmd: &str, m: &dyn TextMeasure) -> bool {
        if matches!(cmd, "tabs20.back" | "tabs20.on") {
            let f = self.r16.first_tab20;
            self.r16.first_tab20 = if cmd == "tabs20.on" {
                f + 1
            } else {
                f.saturating_sub(1).max(1)
            };
            self.relayout(m);
            return true;
        }
        if self.profile.is_some() || !matches!(cmd, "edit.undo" | "edit.redo") {
            return false;
        }
        let Some(v) = self.view_mut() else {
            return true;
        };
        let done = if cmd == "edit.undo" {
            v.doc_mut().undo()
        } else {
            v.doc_mut().redo()
        };
        if done {
            // The selected comment may be gone or changed.
            self.extra.selected = None;
            self.document_changed();
        }
        true
    }

    /// The shown document and its edit count, before an input.
    pub(crate) fn edits20(&self) -> Option<(usize, u32)> {
        let t = self.tabs.get(self.active)?;
        Some((t.key_base, t.view.doc().edit_count()))
    }

    /// After every input: what it changed in the document is one undo step (a note and its
    /// icon are two edits); when another document is shown, the comment selected in the one
    /// before is no longer selected.
    pub(crate) fn after20(&mut self, before: Option<(usize, u32)>) {
        let now = self.edits20();
        if let (Some((a, from)), Some((b, to))) = (before, now) {
            let n = to.wrapping_sub(from) as usize;
            if a == b && n > 1 && self.profile.is_none() {
                if let Some(t) = self.tabs.get_mut(self.active) {
                    t.view.doc_mut().merge_last_steps(n);
                }
            }
        }
        let shown = now.map(|(key, _)| key);
        if shown != self.r16.shown20 {
            if self.r16.shown20.is_some() {
                self.extra.selected = None;
            }
            self.r16.shown20 = shown;
        }
    }
}

#[cfg(test)]
#[path = "reader_r20_tests.rs"]
mod tests;
