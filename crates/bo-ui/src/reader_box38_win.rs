//! Round 38 (a child of `reader_window`): the buttons at the right of BlueEditor's Find box
//! while there are words in it, as in the reference: back, on, and a cross that empties it.
//!
//! Measured at 125 %, from the right end of the box: arrows 53 and 33 px, cross 13 px in a disc
//! 17 px wide; the arrows are grey until something was found.
use super::{inside, ReaderWindow, TEXT};
use crate::{Input, Painter};
use bo_render::{PathSeg, Rgba};

/// Places of the buttons, from the right end of the box (100 % px).
const AT: [f32; 3] = [42.4, 26.4, 11.2];
const GREY: Rgba = Rgba(188, 188, 190, 255);
const DISC: Rgba = Rgba(150, 150, 152, 255);

impl ReaderWindow {
    /// Back, on, empty.
    pub(crate) fn box_buttons38(&self) -> Option<[[f32; 4]; 3]> {
        let s = self.search;
        if self.profile.is_none() || self.search_text.is_empty() || s[2] <= 0.0 {
            return None;
        }
        let w = self.px(15.6);
        Some(AT.map(|x| [s[0] + s[2] - self.px(x) - w / 2.0, s[1], w, s[3]]))
    }

    /// How much wider the box is while there are words in it: 200 instead of 113 px at 125 %.
    pub(crate) fn box_more38(&self) -> f32 {
        if self.profile.is_none() || self.search_text.is_empty() {
            return 0.0;
        }
        self.px(69.6)
    }

    /// Whether the box is not as wide as its words want it.
    pub(super) fn box_stale38(&self) -> bool {
        let Some([_, _, w, _]) = self.look.search_in_tabs else {
            return false;
        };
        self.search[2] > 0.0 && (self.search[2] - self.px(w) - self.box_more38()).abs() > 0.5
    }

    /// Width of the box its words may take.
    pub(super) fn box_room38(&self) -> f32 {
        let s = self.search;
        self.box_buttons38().map_or(s[2], |b| b[0][0] - s[0])
    }

    /// A press on the buttons; true when used.
    pub(super) fn route_box38(&mut self, input: &Input) -> bool {
        let Input::Press { x, y, .. } = *input else {
            return false;
        };
        let Some(b) = self.box_buttons38().filter(|_| !self.modal_open()) else {
            return false;
        };
        match b.iter().position(|r| inside(*r, x, y)) {
            Some(2) => {
                self.search_text.clear();
                self.status.clear();
                if let Some(t) = self.tabs.get_mut(self.active) {
                    t.view.clear_hits();
                    t.view.set_selection(None);
                }
                true
            }
            Some(i) => {
                self.run_search(i == 1);
                true
            }
            None => false,
        }
    }

    pub(super) fn paint_box38(&self, p: &mut dyn Painter) {
        let Some(b) = self.box_buttons38() else {
            return;
        };
        let found = self.view().is_some_and(|v| !v.hits().is_empty());
        let ink = if found { TEXT } else { GREY };
        let mid = |r: [f32; 4]| ((r[0] + r[2] / 2.0).round(), (r[1] + r[3] / 2.0).round());
        let (a, h) = (self.px(5.2), self.px(2.8));
        for (r, h) in [(b[0], h), (b[1], -h)] {
            let (x, y) = mid(r);
            let arrow = [
                PathSeg::M(x - a, y + h),
                PathSeg::L(x, y - h),
                PathSeg::L(x + a, y + h),
            ];
            p.path(&arrow, None, Some((ink, 1.0)));
        }
        let (x, y) = mid(b[2]);
        let r = self.px(6.8);
        let disc = super::rounded(x - r, y - r, 2.0 * r, 2.0 * r, r);
        p.path(&disc, Some(if found { DISC } else { GREY }), None);
        let a = self.px(2.6);
        let cross = [
            PathSeg::M(x - a, y - a),
            PathSeg::L(x + a, y + a),
            PathSeg::M(x + a, y - a),
            PathSeg::L(x - a, y + a),
        ];
        p.path(&cross, None, Some((Rgba(255, 255, 255, 255), 1.2)));
    }
}
