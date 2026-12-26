//! Scroll bars of round 30 (a child of `reader_window`): the one below pages wider than the
//! window and the one of the panels, both missing until then. Measured on the reference at
//! 125 %: 17 px high with a 10 px split box at the left, 19 px wide in the panels, thumbs 3 px.
#[path = "reader_bars31_win.rs"]
pub(crate) mod bars31;
use super::{inside, Drag, ReaderWindow, THUMB, TRACK, WHITE};
use crate::Painter;
use bo_render::Rgba;

const BOX_EDGE: Rgba = Rgba(145, 151, 168, 255);

/// Start and length of a thumb on `track` (start, length) for `seen` of `all` at `at`.
fn thumb(track: (f32, f32), seen: f32, all: f32, at: f32, least: f32) -> (f32, f32) {
    let len = track.1.max(least);
    let t = (len * seen / all.max(1.0)).clamp(least, len);
    let reach = (all - seen).max(1.0);
    (track.0 + (at / reach).clamp(0.0, 1.0) * (len - t), t)
}

/// Scroll position when the thumb starts at `start`.
fn place(track: (f32, f32), seen: f32, all: f32, start: f32, least: f32) -> f32 {
    let len = track.1.max(least);
    let t = (len * seen / all.max(1.0)).clamp(least, len);
    ((start - track.0) / (len - t).max(1.0)).clamp(0.0, 1.0) * (all - seen).max(0.0)
}

impl ReaderWindow {
    /// The bar below the pages, when they are wider than the view.
    pub(crate) fn hbar30(&self) -> Option<[f32; 4]> {
        let v = self.view()?;
        let h = v.under_bar();
        let d = self.doc_rect;
        (h > 0.0 && !self.show_start).then(|| [d[0], d[1] + d[3] - h, d[2], h])
    }

    /// Track of the bar below the pages, and (shown, all, scrolled).
    fn hbar_state30(&self, b: [f32; 4]) -> ((f32, f32), [f32; 3]) {
        let lead = self.px(24.8);
        let track = (b[0] + lead, b[2] - lead - self.px(16.8));
        let state = self.view().map_or([1.0, 1.0, 0.0], |v| {
            let ((x, _), (w, _)) = v.scroll_state();
            [v.frame()[2], w, x]
        });
        (track, state)
    }

    pub(crate) fn paint_hbar30(&self, p: &mut dyn Painter) {
        let Some(b) = self.hbar30() else { return };
        p.fill_rect(b[0], b[1], b[2], b[3], TRACK);
        let sb = self.px(8.8);
        p.fill_rect(b[0], b[1] - 1.0, sb, b[3] + 1.0, BOX_EDGE);
        p.fill_rect(b[0] + 1.0, b[1], sb - 2.0, b[3], self.look.strip);
        let (track, [seen, all, at]) = self.hbar_state30(b);
        let (x, w) = thumb(track, seen, all, at, self.px(20.0));
        let th = 3.0_f32.max((2.4 * self.scale).round());
        p.fill_rect(x.round(), (b[1] + (b[3] - th) / 2.0).round(), w, th, THUMB);
    }

    fn hbar_to30(&mut self, x: f32, offset: f32) {
        let Some(b) = self.hbar30() else { return };
        let (track, [seen, all, _]) = self.hbar_state30(b);
        let at = place(track, seen, all, x - offset, self.px(20.0));
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.view.set_scroll_x(at);
        }
    }

    /// The open panel's lines go from `top` and are `tall` high: keep the scroll position
    /// inside, and show the bar when they do not fit.
    pub(crate) fn paint_panel_bar30(&mut self, p: &mut dyn Painter, top: f32, tall: f32) {
        let r = self.panel_rect;
        let seen = (r[1] + r[3] - top).max(1.0);
        self.r15.panel_bar30 = None;
        let Some(t) = self.tabs.get_mut(self.active) else {
            return;
        };
        t.panel_scroll = t.panel_scroll.clamp(0.0, (tall - seen).max(0.0));
        let at = t.panel_scroll;
        if tall <= seen {
            return;
        }
        let w = self.px(15.2);
        let b = [r[0] + r[2] - w, top, w, seen];
        p.fill_rect(b[0] - 1.0, b[1], 1.0, b[3], WHITE);
        p.fill_rect(b[0], b[1], b[2], b[3], TRACK);
        let track = self.panel_track30(b);
        let (y, h) = thumb(track, seen, tall, at, self.px(20.0));
        let tw = 3.0_f32.max((2.4 * self.scale).round());
        p.fill_rect((b[0] + (w - tw) / 2.0).round(), y.round(), tw, h, THUMB);
        self.r15.panel_bar30 = Some((b, tall));
    }

    fn panel_track30(&self, b: [f32; 4]) -> (f32, f32) {
        let a = self.px(16.8);
        (b[1] + a, b[3] - 2.0 * a)
    }

    fn panel_to30(&mut self, y: f32, offset: f32) {
        let Some((b, tall)) = self.r15.panel_bar30 else {
            return;
        };
        let track = self.panel_track30(b);
        let at = place(track, b[3], tall, y - offset, self.px(20.0));
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.panel_scroll = at;
        }
    }

    /// A press on one of the bars: grabs the thumb, or brings it under the pointer.
    pub(crate) fn press_bars30(&mut self, x: f32, y: f32) -> bool {
        let grab = |pos: f32, (start, len): (f32, f32)| {
            if pos >= start && pos < start + len {
                pos - start
            } else {
                len / 2.0
            }
        };
        let least = self.px(20.0);
        if let Some(b) = self.hbar30().filter(|b| inside(*b, x, y)) {
            let (track, [seen, all, at]) = self.hbar_state30(b);
            let offset = grab(x, thumb(track, seen, all, at, least));
            self.drag = Some(Drag::HBar { offset });
            self.hbar_to30(x, offset);
            return true;
        }
        if self.press_sideways31(x, y) {
            return true;
        }
        let open = self.panel_open().is_some();
        if let Some((b, tall)) = self.r15.panel_bar30.filter(|b| open && inside(b.0, x, y)) {
            let at = self.tabs.get(self.active).map_or(0.0, |t| t.panel_scroll);
            let offset = grab(y, thumb(self.panel_track30(b), b[3], tall, at, least));
            self.drag = Some(Drag::PanelBar { offset });
            self.panel_to30(y, offset);
            return true;
        }
        false
    }

    /// The pointer with a thumb held.
    pub(crate) fn drag_bars30(&mut self, x: f32, y: f32) -> bool {
        match self.drag {
            Some(Drag::HBar { offset }) => self.hbar_to30(x, offset),
            Some(Drag::PanelBar { offset }) => self.panel_to30(y, offset),
            _ => return self.drag_sideways31(x),
        }
        true
    }
}
