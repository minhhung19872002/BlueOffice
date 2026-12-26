//! Dragging a page in the Pages panel to another place (round 31, BlueEditor only; a child of
//! `reader_window`). The page tools of the panel and Organize › Move Pages do the same without
//! a drag.
use super::{Panel, PanelRow, ReaderWindow};
use crate::{Input, Key, Painter};

/// A page being dragged in the panel.
#[derive(Debug, Default)]
pub(crate) struct Thumbs31 {
    /// Page under the press and where that was.
    press: Option<(usize, f32, f32)>,
    /// The page goes before this one, once the pointer moved far enough.
    to: Option<usize>,
}

/// What [`ReaderWindow::thumb_drag31`] made of an input.
pub(crate) enum Drag31 {
    /// Not a drag of a page.
    No,
    /// Used.
    Used,
    /// Dropped: move the page before the other one.
    Move(usize, usize),
}

impl ReaderWindow {
    /// Follow a drag of a page in the Pages panel.
    pub(crate) fn thumb_drag31(&mut self, input: &Input) -> Drag31 {
        match *input {
            Input::Press { x, y, .. } => {
                let on = self.panel_open() == Some(Panel::Pages) && self.idle_panel31();
                let page = if on { self.thumb_at26(x, y) } else { None };
                self.thumbs31 = Thumbs31 {
                    press: page.map(|p| (p, x, y)),
                    to: None,
                };
                Drag31::No
            }
            Input::Drag { x, y } => {
                let Some((_, x0, y0)) = self.thumbs31.press else {
                    return Drag31::No;
                };
                let far = (x - x0).abs().max((y - y0).abs()) >= self.px(4.0);
                if self.thumbs31.to.is_none() && !far {
                    return Drag31::No;
                }
                // At an end of the list it moves on under the pointer.
                let r = self.panel_rect;
                let (top, end) = (r[1] + self.px(super::marks9::THUMB_TOP), r[1] + r[3]);
                let by = if y < top + self.px(16.0) {
                    -self.px(24.0)
                } else if y > end - self.px(16.0) {
                    self.px(24.0)
                } else {
                    0.0
                };
                if by != 0.0 {
                    if let Some(t) = self.tabs.get_mut(self.active) {
                        t.panel_scroll = (t.panel_scroll + by).max(0.0);
                    }
                }
                self.thumbs31.to = self.drop_at31(y);
                Drag31::Used
            }
            Input::Release { .. } => {
                let was = std::mem::take(&mut self.thumbs31);
                match (was.press, was.to) {
                    (Some((from, ..)), Some(to)) if to == from || to == from + 1 => Drag31::Used,
                    (Some((from, ..)), Some(to)) => Drag31::Move(from, to),
                    _ => Drag31::No,
                }
            }
            Input::Key(Key::Escape, _) if self.thumbs31.to.is_some() => {
                self.thumbs31 = Thumbs31::default();
                Drag31::Used
            }
            _ => Drag31::No,
        }
    }

    fn idle_panel31(&self) -> bool {
        !self.modal_open() && self.menu.is_none()
    }

    /// The page a drop at height `y` goes before.
    fn drop_at31(&self, y: f32) -> Option<usize> {
        let mut last = None;
        for (ry, rh, row) in &self.panel_rows {
            let PanelRow::Page(i) = row else { continue };
            if y < ry + rh / 2.0 {
                return Some(*i);
            }
            last = Some(i + 1);
        }
        last
    }

    /// The line where the dragged page goes.
    pub(crate) fn paint_drop31(&self, p: &mut dyn Painter, r: [f32; 4]) {
        let Some(to) = self.thumbs31.to else { return };
        let gap = self.px(super::THUMB_GAP) - self.px(24.0);
        let place = self.panel_rows.iter().find_map(|(ry, rh, row)| match row {
            PanelRow::Page(i) if *i == to => Some(ry - gap / 2.0),
            PanelRow::Page(i) if i + 1 == to => Some(ry + rh + gap / 2.0),
            _ => None,
        });
        let Some(y) = place else { return };
        let top = r[1] + self.px(super::marks9::THUMB_TOP);
        let w = self.px(2.0).max(2.0);
        p.push_clip(r[0], top, r[2], r[1] + r[3] - top);
        p.fill_rect(
            r[0] + self.px(8.0),
            (y - w / 2.0).round(),
            r[2] - self.px(16.0),
            w,
            self.theme.accent,
        );
        p.pop_clip();
    }
}
