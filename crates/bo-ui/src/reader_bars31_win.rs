//! The bar below the Bookmarks panel's titles, round 31 (a child of `reader_bars30_win`): the
//! reference scrolls titles wider than the panel sideways; ours were cut. No bar while Wrap
//! Long Bookmarks breaks them into lines.
use super::super::{Drag, Panel, ReaderWindow, THUMB, TRACK, WHITE};
use super::{place, thumb};
use crate::{Painter, TextStyle};

/// Titles measured at a time: the longest by their number of characters.
const MEASURED: usize = 4;

/// The bar on show, how wide the titles are together and how far they are scrolled.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Sideways31 {
    pub(crate) bar: Option<[f32; 4]>,
    all: f32,
    at: f32,
}

impl ReaderWindow {
    /// How far the titles are moved left. `titles`: each title, its style and where it starts
    /// from the panel's left edge.
    pub(crate) fn sideways31(&mut self, titles: &[(&str, TextStyle, f32)]) -> f32 {
        let mut by_length: Vec<usize> = (0..titles.len()).collect();
        by_length.sort_by_key(|i| std::cmp::Reverse(titles[*i].0.len()));
        let mut all = 0.0_f32;
        if !self.wraps31() {
            for (n, i) in by_length.into_iter().enumerate() {
                let (title, style, x) = titles[i];
                let w = if n < MEASURED {
                    self.title_w31(title, style)
                } else if n < 400 {
                    // A longer start may outweigh a shorter title; estimated until drawn.
                    self.width_of(title, style)
                        .min(title.chars().count() as f32 * style.size * 0.5)
                } else {
                    break;
                };
                all = all.max(x + w + self.px(8.0));
            }
        }
        let seen = self.sideways_room31();
        let s = &mut self.r15.side31;
        s.all = all;
        s.at = s.at.clamp(0.0, (all - seen).max(0.0));
        s.at.round()
    }

    /// Width the titles show in: beside the bar at the right, when there is one.
    fn sideways_room31(&self) -> f32 {
        let bar = self.r15.panel_bar30.map_or(0.0, |b| b.0[2]);
        (self.panel_rect[2] - bar).max(1.0)
    }

    /// Height of the bar, 0 when the titles fit.
    pub(crate) fn sideways_h31(&self) -> f32 {
        if self.r15.side31.all > self.sideways_room31() + 0.5 {
            self.px(13.6)
        } else {
            0.0
        }
    }

    /// Draw the bar at the panel's foot.
    pub(crate) fn paint_sideways31(&mut self, p: &mut dyn Painter, panel: Panel) {
        let h = if panel == Panel::Bookmarks {
            self.sideways_h31()
        } else {
            0.0
        };
        self.r15.side31.bar = None;
        if h <= 0.0 {
            return;
        }
        let r = self.panel_rect;
        let b = [r[0], r[1] + r[3] - h, self.sideways_room31(), h];
        p.fill_rect(b[0], b[1] - 1.0, r[2], 1.0, WHITE);
        p.fill_rect(b[0], b[1], r[2], b[3], TRACK);
        let s = self.r15.side31;
        let (x, w) = thumb(self.sideways_track31(b), b[2], s.all, s.at, self.px(20.0));
        let th = 3.0_f32.max((2.4 * self.scale).round());
        p.fill_rect(x.round(), (b[1] + (h - th) / 2.0).round(), w, th, THUMB);
        self.r15.side31.bar = Some(b);
    }

    fn sideways_track31(&self, b: [f32; 4]) -> (f32, f32) {
        let a = self.px(16.8);
        (b[0] + a, b[2] - 2.0 * a)
    }

    fn sideways_to31(&mut self, x: f32, offset: f32) {
        let s = self.r15.side31;
        let Some(b) = s.bar else { return };
        let at = place(
            self.sideways_track31(b),
            b[2],
            s.all,
            x - offset,
            self.px(20.0),
        );
        self.r15.side31.at = at;
    }

    /// A press on the bar: grabs the thumb, or brings it under the pointer.
    pub(crate) fn press_sideways31(&mut self, x: f32, y: f32) -> bool {
        let s = self.r15.side31;
        let open = self.panel_open() == Some(Panel::Bookmarks);
        let Some(b) = s.bar.filter(|b| open && super::inside(*b, x, y)) else {
            return false;
        };
        let (start, len) = thumb(self.sideways_track31(b), b[2], s.all, s.at, self.px(20.0));
        let offset = if x >= start && x < start + len {
            x - start
        } else {
            len / 2.0
        };
        self.drag = Some(Drag::PanelSide { offset });
        self.sideways_to31(x, offset);
        true
    }

    /// The pointer with the thumb held.
    pub(crate) fn drag_sideways31(&mut self, x: f32) -> bool {
        let Some(Drag::PanelSide { offset }) = self.drag else {
            return false;
        };
        self.sideways_to31(x, offset);
        true
    }
}

#[cfg(test)]
#[path = "reader_bars31_tests.rs"]
mod tests;
