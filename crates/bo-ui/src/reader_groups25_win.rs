//! Round 25: document tab groups. The tabs of a window can stand in two or more groups, one
//! above the other ("horizontal") or next to each other ("vertical"), each with its own tab
//! row, panel column and page area. One group has the focus: the ribbon, the status bar and
//! the keyboard belong to its document, which is the window's active tab.
//!
//! Measured on the reference at 125 %: a 12 px gap between groups, the focused group's tab in
//! the accent colour with white text, the others' shown tab as an ordinary active tab.

use super::extra::Mode;
use super::{inside, Control, Kind, Panel, ReaderWindow};
use crate::{Input, Painter, TextMeasure};

/// Gap between two groups at 100 %.
const GAP: f32 = 9.6;
/// A group is at least this wide or high at 100 %.
const MIN: f32 = 160.0;

/// One group of document tabs (tabs by their key base, in tab order).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Group {
    pub(crate) tabs: Vec<usize>,
    pub(crate) shown: usize,
    /// Part of the window's height or width.
    share: f32,
}

/// The groups of a window; none: all tabs in one row.
#[derive(Debug, Default)]
pub(crate) struct Groups25 {
    pub(crate) list: Vec<Group>,
    /// Groups stand one above the other.
    pub(crate) stacked: bool,
    pub(crate) focus: usize,
    /// The gap being dragged.
    gap: Option<usize>,
    /// The group painted while it does not have the focus.
    painting: Option<usize>,
}

impl ReaderWindow {
    /// The groups show now (not in Read Mode or full screen).
    pub(crate) fn grouped25(&self) -> bool {
        self.groups25.list.len() > 1 && self.extra.mode == Mode::Normal
    }

    /// The group whose part of the window the window's own layout fills: the one with the
    /// focus, or the first one while it shows the Start page (round 26).
    pub(crate) fn lead26(&self) -> usize {
        if self.show_start {
            0
        } else {
            self.groups25.focus
        }
    }

    /// Everything under the ribbon: tab rows, panels and pages (x, y, w, h).
    fn whole25(&self) -> [f32; 4] {
        let (w, h) = self.size;
        let y = self.ribbon_bottom() + 1.0;
        let right = w - self.px(self.right_pane) - self.frame18();
        [0.0, y, right.max(1.0), (h - self.status_h() - y).max(1.0)]
    }

    /// The part of the window group `g` has.
    pub(crate) fn zone_of25(&self, g: usize) -> [f32; 4] {
        let a = self.whole25();
        if !self.grouped25() {
            return a;
        }
        let list = &self.groups25.list;
        let gap = self.px(GAP).round();
        let along = if self.groups25.stacked { a[3] } else { a[2] };
        let room = (along - gap * (list.len() - 1) as f32).max(1.0);
        let total: f32 = list.iter().map(|g| g.share).sum::<f32>().max(0.01);
        let mut at = 0.0;
        for (i, group) in list.iter().enumerate() {
            let last = i + 1 == list.len();
            let len = if last {
                along - at
            } else {
                (room * group.share / total).floor()
            }
            .max(1.0);
            if i == g || last {
                return if self.groups25.stacked {
                    [a[0], a[1] + at, a[2], len]
                } else {
                    [a[0] + at, a[1], len, a[3]]
                };
            }
            at += len + gap;
        }
        a
    }

    /// The part of the window the active document has.
    pub(crate) fn zone25(&self) -> [f32; 4] {
        self.zone_of25(self.groups25.painting.unwrap_or(self.lead26()))
    }

    /// The key of document tab `i`, and the tab with a key.
    pub(crate) fn tab_key25(&self, i: usize) -> Option<usize> {
        self.tabs.get(i).map(|t| t.key_base)
    }

    pub(crate) fn key_of25(&self, key: usize) -> Option<usize> {
        self.tabs.iter().position(|t| t.key_base == key)
    }

    /// The group of document tab `i`.
    fn group_of25(&self, i: usize) -> Option<usize> {
        let key = self.tabs.get(i)?.key_base;
        self.groups25
            .list
            .iter()
            .position(|g| g.tabs.contains(&key))
    }

    /// Tab `i` stands in the row of group `g` (every tab without groups).
    pub(crate) fn in_group25(&self, i: usize, g: usize) -> bool {
        !self.grouped25() || self.group_of25(i) == Some(g)
    }

    /// Tab `i` is the one its group shows.
    pub(crate) fn shown25(&self, i: usize) -> bool {
        if !self.grouped25() {
            return i == self.active;
        }
        let key = self.tabs.get(i).map(|t| t.key_base);
        self.group_of25(i)
            .and_then(|g| self.groups25.list.get(g))
            .is_some_and(|g| Some(g.shown) == key)
    }

    /// The number of tab rows.
    pub(crate) fn rows25(&self) -> usize {
        if self.grouped25() {
            self.groups25.list.len()
        } else {
            1
        }
    }

    /// Keep the groups in step with the open tabs: closed ones leave, new ones join the group
    /// with the focus, an empty group goes, and the focus follows the active tab.
    pub(crate) fn sync_groups25(&mut self) {
        if self.groups25.list.is_empty() {
            return;
        }
        let keys: Vec<usize> = self.tabs.iter().map(|t| t.key_base).collect();
        let g = &mut self.groups25;
        for k in &keys {
            if !g.list.iter().any(|x| x.tabs.contains(k)) {
                let at = g.focus.min(g.list.len() - 1);
                g.list[at].tabs.push(*k);
            }
        }
        for x in &mut g.list {
            x.tabs.retain(|k| keys.contains(k));
        }
        g.list.retain(|x| !x.tabs.is_empty());
        if g.list.len() < 2 {
            g.list.clear();
            g.focus = 0;
            return;
        }
        for x in &mut g.list {
            if !x.tabs.contains(&x.shown) {
                x.shown = x.tabs.last().copied().unwrap_or_default();
            }
        }
        g.focus = g.focus.min(g.list.len() - 1);
        if let Some(key) = keys.get(self.active) {
            if let Some(at) = g.list.iter().position(|x| x.tabs.contains(key)) {
                g.focus = at;
                g.list[at].shown = *key;
            }
        }
    }

    /// The tab to show after tab `i` closes: its neighbour in the same group.
    pub(crate) fn heir25(&self, i: usize) -> Option<usize> {
        if i != self.active {
            return self.tabs.get(self.active).map(|t| t.key_base);
        }
        let g = self.groups25.list.get(self.group_of25(i)?)?;
        let key = self.tabs.get(i)?.key_base;
        let at = g.tabs.iter().position(|k| *k == key)?;
        g.tabs
            .get(at + 1)
            .or_else(|| at.checked_sub(1).and_then(|k| g.tabs.get(k)))
            .copied()
    }

    /// Document tabs in the row tab `i` stands in.
    pub(crate) fn mates25(&self, i: usize) -> Vec<usize> {
        let g = self.group_of25(i);
        (0..self.tabs.len())
            .filter(|&k| self.groups25.list.is_empty() || self.group_of25(k) == g)
            .collect()
    }

    /// The tab menu's commands for groups with "can be used" (the last part of the menu).
    pub(crate) fn group_rows25(&self, i: usize) -> Vec<(&'static str, &'static str, bool)> {
        let n = self.mates25(i).len();
        let list = &self.groups25.list;
        let split = !list.is_empty();
        let mut rows = Vec::new();
        if !split || self.groups25.stacked {
            rows.push(("tab25.horizontal", "pdfTabs25.newHorizontal", n > 1));
        }
        if !split || !self.groups25.stacked {
            rows.push(("tab25.vertical", "pdfTabs25.newVertical", n > 1));
        }
        if let (true, Some(g)) = (split, self.group_of25(i)) {
            // As the reference: a tab alone in its group has no "New" row.
            if n < 2 {
                rows.clear();
            }
            if g > 0 {
                rows.push(("tab25.previous", "pdfTabs25.movePrevious", true));
            }
            if g + 1 < list.len() {
                rows.push(("tab25.next", "pdfTabs25.moveNext", true));
                rows.push(("tab25.allNext", "pdfTabs25.moveAllNext", true));
            }
        }
        rows
    }

    /// Commands of this module; true when `cmd` was one.
    pub(crate) fn command_groups25(&mut self, cmd: &str, m: &dyn TextMeasure) -> bool {
        match cmd {
            "tab25.horizontal" => self.new_group25(true),
            "tab25.vertical" => self.new_group25(false),
            "tab25.previous" => self.move_group25(false, false),
            "tab25.next" => self.move_group25(true, false),
            "tab25.allNext" => self.move_group25(true, true),
            "tab25.printAll" => {
                // Every document of this tab row, with one set of print settings.
                self.prefs6.batch = self.mates25(self.active);
                self.requests.push(super::ReaderRequest::Print);
                return true;
            }
            _ => return false,
        }
        self.relayout(m);
        true
    }

    /// The active tab in a new group after its own.
    fn new_group25(&mut self, stacked: bool) {
        self.end_typed20();
        let Some(key) = self.tabs.get(self.active).map(|t| t.key_base) else {
            return;
        };
        let g = &mut self.groups25;
        if g.list.is_empty() {
            g.list.push(Group {
                tabs: self.tabs.iter().map(|t| t.key_base).collect(),
                shown: key,
                share: 1.0,
            });
            g.stacked = stacked;
            g.focus = 0;
        }
        let Some(at) = g.list.iter().position(|x| x.tabs.contains(&key)) else {
            return;
        };
        if g.stacked != stacked || g.list[at].tabs.len() < 2 {
            return;
        }
        let half = g.list[at].share / 2.0;
        let from = &mut g.list[at];
        let pos = from.tabs.iter().position(|k| *k == key).unwrap_or(0);
        from.tabs.remove(pos);
        from.share = half;
        // The neighbour comes to the front where the tab was.
        from.shown = from.tabs[pos.saturating_sub(1).min(from.tabs.len() - 1)];
        g.list.insert(
            at + 1,
            Group {
                tabs: vec![key],
                shown: key,
                share: half,
            },
        );
        g.focus = at + 1;
    }

    /// Move the active tab (`all`: every tab of its group) to the next or previous group.
    fn move_group25(&mut self, next: bool, all: bool) {
        self.end_typed20();
        let Some(key) = self.tabs.get(self.active).map(|t| t.key_base) else {
            return;
        };
        let g = &mut self.groups25;
        let Some(at) = g.list.iter().position(|x| x.tabs.contains(&key)) else {
            return;
        };
        let to = if next { at + 1 } else { at.wrapping_sub(1) };
        if to >= g.list.len() {
            return;
        }
        let moved: Vec<usize> = if all {
            std::mem::take(&mut g.list[at].tabs)
        } else {
            g.list[at].tabs.retain(|k| *k != key);
            vec![key]
        };
        g.list[to].tabs.extend(moved);
        if g.list[at].tabs.is_empty() {
            // Its room goes to the group the tabs went to.
            g.list[to].share += g.list[at].share;
        }
        self.sync_groups25();
    }

    /// The gap under a point.
    fn gap_at25(&self, x: f32, y: f32) -> Option<usize> {
        if !self.grouped25() || !inside(self.whole25(), x, y) {
            return None;
        }
        (0..self.groups25.list.len() - 1).find(|&g| {
            let z = self.zone_of25(g);
            let (end, at) = if self.groups25.stacked {
                (z[1] + z[3], y)
            } else {
                (z[0] + z[2], x)
            };
            at >= end && at < end + self.px(GAP).round()
        })
    }

    /// Input before everything on the page: the gaps, and the focus going to the group under
    /// the pointer. `Some(redraw)` when it ends here.
    pub(crate) fn route_groups25(&mut self, input: &Input, m: &dyn TextMeasure) -> Option<bool> {
        if !self.grouped25() || self.menu.is_some() || self.behind24() {
            self.groups25.gap = None;
            return None;
        }
        match *input {
            Input::Press { x, y, .. } => {
                if let Some(g) = self.gap_at25(x, y) {
                    self.groups25.gap = Some(g);
                    return Some(true);
                }
            }
            Input::Drag { x, y } => {
                let g = self.groups25.gap?;
                self.drag_gap25(g, x, y);
                self.relayout(m);
                return Some(true);
            }
            Input::Release { .. } => return self.groups25.gap.take().map(|_| true),
            _ => {}
        }
        if let Some(i) = self.moves25(input) {
            self.select_tab(i);
            self.relayout(m);
        }
        None
    }

    /// The document tab that comes to the front with `input`, when that is over a group
    /// without the focus.
    pub(crate) fn moves25(&self, input: &Input) -> Option<usize> {
        if !self.grouped25() || self.menu.is_some() || self.behind24() {
            return None;
        }
        let (x, y) = match *input {
            Input::Press { x, y, .. } | Input::Context { x, y } => (x, y),
            Input::Wheel(_) => self.pointer,
            _ => return None,
        };
        let g = (0..self.groups25.list.len()).find(|&g| inside(self.zone_of25(g), x, y))?;
        if g == self.lead26() || self.gap_at25(x, y).is_some() {
            return None;
        }
        self.key_of25(self.groups25.list[g].shown)
    }

    fn drag_gap25(&mut self, g: usize, x: f32, y: f32) {
        let (a, b) = (self.zone_of25(g), self.zone_of25(g + 1));
        let stacked = self.groups25.stacked;
        let (start, end, at) = if stacked {
            (a[1], b[1] + b[3], y)
        } else {
            (a[0], b[0] + b[2], x)
        };
        let gap = self.px(GAP).round();
        let room = end - start - gap;
        let min = self.px(MIN).min(room / 2.0);
        let first = (at - gap / 2.0 - start).clamp(min, (room - min).max(min));
        let list = &mut self.groups25.list;
        let both = list[g].share + list[g + 1].share;
        list[g].share = both * first / room.max(1.0);
        list[g + 1].share = both - list[g].share;
    }

    // ---- Layout and painting --------------------------------------------------------------------

    /// The panel column has moved with the focus: the window has to be laid out again.
    pub(crate) fn stale25(&self) -> bool {
        self.groups25.list.len() > 1
            && self.extra.mode == Mode::Normal
            && self.nav_rect[2] > 0.0
            && {
                let z = self.zone25();
                (self.nav_rect[0] - self.nav_x25(z)).abs() > 0.5
                    || (self.nav_rect[1] - z[1] - self.doc_tabs_h()).abs() > 0.5
            }
    }

    /// Left edge of the panel column in a zone (the window's frame counts at its left edge).
    pub(crate) fn nav_x25(&self, zone: [f32; 4]) -> f32 {
        if zone[0] > 0.0 {
            zone[0]
        } else {
            self.frame18()
        }
    }

    /// The groups without the focus: tab row (painted with all the others), panel column,
    /// open panel, pages and scroll bar.
    pub(crate) fn paint_idle25(&mut self, p: &mut dyn Painter) {
        if !self.grouped25() {
            return;
        }
        let home = self.active;
        let lead = self.lead26();
        // The documents beside the Start page show as they are.
        let start = std::mem::take(&mut self.show_start);
        for g in 0..self.groups25.list.len() {
            if g == lead {
                continue;
            }
            let key = self.groups25.list[g].shown;
            let Some(i) = self.tabs.iter().position(|t| t.key_base == key) else {
                continue;
            };
            let kept = (
                self.nav_rect,
                self.panel_rect,
                self.strip_rect,
                self.doc_rect,
                self.vbar,
            );
            self.active = i;
            self.groups25.painting = Some(g);
            let nav = self.nav_rect;
            self.place_zone25();
            p.fill_rect(
                self.nav_rect[0],
                self.nav_rect[1],
                self.nav_rect[2],
                self.nav_rect[3],
                self.look.nav_bg,
            );
            let (dx, dy) = (self.nav_rect[0] - nav[0], self.nav_rect[1] - nav[1]);
            // This document's own signatures, for as long as its group is painted.
            let front = self.extra_panel.take();
            self.sync_signatures25();
            let mut icons: Vec<Control> = self
                .controls
                .iter()
                .filter(
                    |c| matches!(c.kind, Kind::Nav(k) if k != Panel::Extra && k != Panel::Report),
                )
                .map(|c| Control {
                    r: [c.r[0] + dx, c.r[1] + dy, c.r[2], c.r[3]],
                    ..*c
                })
                .collect();
            if let (Some(e), Some(last)) = (&self.extra_panel, icons.last().copied()) {
                let step = self.px(44.0 + self.touch19(10.0));
                icons.push(Control {
                    id: e.nav_id,
                    kind: Kind::Nav(Panel::Extra),
                    r: [last.r[0], last.r[1] + step, last.r[2], last.r[3]],
                });
            }
            self.paint_controls(p, &icons);
            if self.panel_open() == Some(Panel::Report) {
                let r = self.panel_rect;
                p.fill_rect(r[0], r[1], r[2], r[3], self.look.chrome);
            } else {
                self.paint_panel(p);
            }
            self.paint_strip25(p);
            let d = self.doc_rect;
            p.fill_rect(d[0], d[1], d[2], d[3], self.doc_canvas());
            self.paint_pages25(p);
            self.paint_vbar(p);
            self.groups25.painting = None;
            self.extra_panel = front;
            self.active = home;
            (
                self.nav_rect,
                self.panel_rect,
                self.strip_rect,
                self.doc_rect,
                self.vbar,
            ) = kept;
        }
        self.show_start = start;
    }

    /// Places of the panel column, the open panel, its edge, the pages and the scroll bar of
    /// the active document in its zone.
    pub(crate) fn place_zone25(&mut self) {
        let z = self.zone25();
        let top = z[1] + self.doc_tabs_h();
        let high = z[1] + z[3] - top;
        let nav = self.nav_x25(z);
        if self.groups25.painting.is_some() {
            self.nav_rect = [nav, top, self.nav_rect[2], high];
        }
        let nav_end = self.nav_rect[0] + self.nav_rect[2];
        let strip_w = self.px(13.6);
        let panel_w = if self.panel_open().is_some() {
            self.px(242.4)
        } else {
            0.0
        };
        self.panel_rect = [nav_end, top, panel_w, high];
        self.strip_rect = [nav_end + panel_w, top, strip_w, high];
        let dx = nav_end + panel_w + strip_w;
        let sbw = self.px(16.8);
        let right = z[0] + z[2];
        self.vbar = [right - sbw, top, sbw, high];
        self.doc_rect = [dx, top, (right - sbw - dx).max(1.0), high.max(1.0)];
        if self.groups25.painting.is_some() {
            self.layout15();
            self.edge25();
        }
    }

    /// The pane at the right edge narrows the margin of the pages next to it only.
    pub(crate) fn edge25(&mut self) {
        let (z, a) = (self.zone25(), self.whole25());
        if (z[0] + z[2] - a[0] - a[2]).abs() < 0.5 {
            self.layout16();
        }
    }

    /// Page areas of the groups without the focus (their pages scroll and zoom there).
    pub(crate) fn frames25(&mut self) {
        if !self.grouped25() {
            return;
        }
        let home = (self.active, self.nav_rect);
        let kept = (self.panel_rect, self.strip_rect, self.doc_rect, self.vbar);
        let lead = self.lead26();
        let start = std::mem::take(&mut self.show_start);
        for g in 0..self.groups25.list.len() {
            let key = self.groups25.list[g].shown;
            let Some(i) = self.tabs.iter().position(|t| t.key_base == key) else {
                continue;
            };
            if g == lead {
                continue;
            }
            self.active = i;
            self.groups25.painting = Some(g);
            self.place_zone25();
            let (rect, scale) = (self.doc_rect, self.scale);
            if let Some(t) = self.tabs.get_mut(i) {
                t.view.set_frame(rect, scale);
            }
            self.groups25.painting = None;
            (self.active, self.nav_rect) = home;
        }
        (self.panel_rect, self.strip_rect, self.doc_rect, self.vbar) = kept;
        self.show_start = start;
    }

    /// Tabs shown by the other groups than [`Self::lead26`].
    pub(crate) fn idle_tabs25(&self) -> Vec<usize> {
        if !self.grouped25() {
            return Vec::new();
        }
        (0..self.tabs.len())
            .filter(|&i| self.shown25(i) && !self.in_group25(i, self.lead26()))
            .collect()
    }
}

#[cfg(test)]
#[path = "reader_groups25_tests.rs"]
mod tests;
