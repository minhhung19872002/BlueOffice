//! The audience's screen of a slide show with Presenter View (round 28 of the slide series):
//! the slide alone, full screen, on a second display. Both screens draw the same stored
//! images, kept at the size of the larger of the two.
use super::{SlideView, BLACK, R};
use crate::Painter;
use std::cell::Cell;

/// The second screen.
#[derive(Debug, Clone, Default)]
pub(super) struct Audience {
    /// Presenter View was on in this show: the slide belongs on the other display, also
    /// after a change to the same picture on both.
    pub wanted: bool,
    /// Size (device px) of the host's window there.
    size: Option<(f32, f32)>,
    /// Painting it now, not the presenter's window.
    painting: Cell<bool>,
}

impl SlideView {
    /// Whether the host should show the slide on a second display.
    pub fn audience_wanted(&self) -> bool {
        self.show.is_some() && self.audience.wanted
    }

    /// The host's window on the second display (`None`: closed, or there is no display).
    pub fn set_audience(&mut self, size: Option<(f32, f32)>) {
        self.audience.size = size.filter(|(w, h)| *w >= 1.0 && *h >= 1.0);
    }

    /// Whether the slide shows on a second display.
    pub fn has_audience(&self) -> bool {
        self.audience.size.is_some()
    }

    /// The whole second screen while it is painted.
    pub(super) fn audience_area(&self) -> Option<R> {
        let (w, h) = self
            .audience
            .size
            .filter(|_| self.audience.painting.get())?;
        Some([0.0, 0.0, w, h])
    }

    /// Scale of the show's stored images: enough for the larger of the two screens.
    pub(super) fn show_image_scale(&self) -> f32 {
        let own = self.show_scale();
        self.audience.size.map_or(own, |(w, h)| {
            own.max((w / self.slide_size.0).min(h / self.slide_size.1))
        })
    }

    /// Paint the second screen (after [`SlideView::prepare`]).
    pub fn paint_audience(&self, p: &mut dyn Painter, text_size: f32) {
        p.clear(BLACK);
        if self.show.is_none() || self.audience.size.is_none() {
            return;
        }
        self.audience.painting.set(true);
        self.paint_show(p, text_size);
        self.paint_show_tools(p);
        self.paint_magnify(p);
        self.audience.painting.set(false);
    }

    /// A point of the presenter's window (laser) where the screen being painted has it;
    /// `None` beside the slide on the audience's.
    pub(super) fn on_painted_screen(&self, (x, y): (f32, f32)) -> Option<(f32, f32)> {
        if !self.audience.painting.get() {
            return Some((x, y));
        }
        self.audience.painting.set(false);
        let own = self.show_slide_rect();
        self.audience.painting.set(true);
        let (u, v) = (
            (x - own[0]) / own[2].max(1.0),
            (y - own[1]) / own[3].max(1.0),
        );
        let r = self.show_slide_rect();
        ((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v))
            .then_some((r[0] + u * r[2], r[1] + v * r[3]))
    }
}
