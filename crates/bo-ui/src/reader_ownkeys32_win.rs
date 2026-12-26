//! The keyboard in the dialogs the window draws itself (round 32, a child of `reader_window`):
//! Preferences, Document Properties and the comment filter. Tab and Shift+Tab go round what can
//! be used (in Properties also through its pages), Space (and Enter on a button) does what a click does, the arrows walk the categories
//! or page tabs, which are one stop. A frame shows the place once the keys were used.
use super::access32::Own;
use super::{inside, ReaderWindow};
use crate::{AccessRole, Input, Key, Painter, TextMeasure};

const DIALOGS: [Own; 3] = [Own::Prefs, Own::Props, Own::Filter];
/// The place that stands for the categories or page tabs.
const TABS: &str = "tabs";

/// Where the keys are.
#[derive(Debug, Default)]
pub(crate) struct OwnKeys32 {
    at: Option<(Own, String)>,
    /// The keys were used: the frame shows.
    seen: bool,
}

/// A place of the Tab order.
struct Stop {
    key: String,
    rect: [f32; 4],
    check: bool,
    value: bool,
}

impl ReaderWindow {
    /// The stops of a dialog in order. The cross of the title bar is none (Escape does it).
    fn stops32(&self, what: Own) -> Vec<Stop> {
        let mut out: Vec<Stop> = Vec::new();
        for (key, s) in self.keyed_spots31(what) {
            let cross = s.id == "cancel" && key.ends_with(":cancel") && what != Own::Filter;
            let tab = s.role == AccessRole::Tab;
            if cross || (tab && !s.on) {
                continue;
            }
            out.push(Stop {
                key: if tab { TABS.to_owned() } else { key },
                rect: s.rect,
                check: s.check,
                value: s.value,
            });
        }
        out
    }

    /// The dialog that has the keys.
    fn own_dialog32(&self) -> Option<Own> {
        let over = self.menu.is_some() || self.extra.print.is_some() || self.dialog31().is_some();
        let what = DIALOGS.into_iter().find(|w| self.own_open31(*w));
        what.filter(|_| !over)
    }

    /// Input of these dialogs before their own; `Some` when used.
    pub(crate) fn route_own_keys32(&mut self, input: &Input, m: &dyn TextMeasure) -> Option<bool> {
        if !DIALOGS.into_iter().any(|w| self.own_open31(w)) {
            self.own_keys32 = OwnKeys32::default();
            return None;
        }
        let what = self.own_dialog32()?;
        if let Input::Press { x, y, .. } = *input {
            let spots = self.keyed_spots31(what);
            let hit = spots.into_iter().find(|s| inside(s.1.rect, x, y));
            // Any category stands for all of them.
            let at = hit.map(|(key, s)| match s.role {
                AccessRole::Tab => (what, TABS.to_owned()),
                _ => (what, key),
            });
            self.own_keys32 = OwnKeys32 { at, seen: false };
            return None;
        }
        let (key, mods) = match input {
            Input::Text(s) if s == " " => (None, crate::Mods::default()),
            Input::Key(k, mods) => (Some(*k), *mods),
            _ => return None,
        };
        let stops = self.stops32(what);
        let at = self.own_keys32.at.as_ref().filter(|a| a.0 == what);
        let at = at.and_then(|(_, k)| stops.iter().position(|s| s.key == *k));
        let on_tabs = at.is_none_or(|i| stops[i].key == TABS);
        match key {
            Some(Key::Tab) if mods.ctrl => self.next_tab32(what, !mods.shift, true, m),
            // In Properties Tab shows the pages one after the other, then goes on to OK.
            Some(Key::Tab) if what == Own::Props && on_tabs && self.page_left32(!mods.shift) => {
                self.next_tab32(what, !mods.shift, false, m);
            }
            Some(Key::Tab) => {
                let n = stops.len();
                let to = match (at, mods.shift) {
                    _ if n == 0 => return Some(true),
                    // The page shown was passed already.
                    (None, false) if what == Own::Props => 1 % n,
                    (None, false) => 0,
                    (None, true) => n - 1,
                    (Some(i), false) => (i + 1) % n,
                    (Some(i), true) => (i + n - 1) % n,
                };
                self.own_keys32.at = Some((what, stops[to].key.clone()));
                if what == Own::Props && stops[to].key == TABS {
                    // Round again: from the first page on, backwards from the last.
                    while self.page_left32(mods.shift) {
                        self.next_tab32(what, mods.shift, false, m);
                    }
                }
            }
            Some(Key::Down | Key::Right) if on_tabs => self.next_tab32(what, true, false, m),
            Some(Key::Up | Key::Left) if on_tabs => self.next_tab32(what, false, false, m),
            Some(Key::Down) if at.is_some_and(|i| stops[i].value) => {
                self.click_own32(what, stops[at?].rect, m);
            }
            // Enter on a box to tick says OK, like the dialog's own Enter.
            None | Some(Key::Enter) => {
                let s = at.map(|i| &stops[i]).filter(|s| s.key != TABS);
                let s = s.filter(|s| key.is_none() || !s.check);
                match s {
                    Some(s) => self.click_own32(what, s.rect, m),
                    None if key.is_none() => {}
                    None => return None,
                }
            }
            _ => return None,
        }
        self.own_keys32.seen = true;
        Some(true)
    }

    /// Properties has a page after (`on`) or before the one shown.
    fn page_left32(&self, on: bool) -> bool {
        let spots = self.keyed_spots31(Own::Props).into_iter().map(|s| s.1);
        let mut tabs = spots.filter(|s| s.role == AccessRole::Tab);
        let end = if on { tabs.next_back() } else { tabs.next() };
        end.is_some_and(|s| !s.on)
    }

    /// Show the category or page beside the one shown; `round` goes on from the other end.
    fn next_tab32(&mut self, what: Own, on: bool, round: bool, m: &dyn TextMeasure) {
        let spots = self.keyed_spots31(what).into_iter().map(|s| s.1);
        let tabs: Vec<_> = spots.filter(|s| s.role == AccessRole::Tab).collect();
        let n = tabs.len();
        let Some(i) = tabs.iter().position(|s| s.on) else {
            return;
        };
        let to = match (on, round) {
            (true, true) => (i + 1) % n,
            (false, true) => (i + n - 1) % n,
            (true, false) => (i + 1).min(n - 1),
            (false, false) => i.saturating_sub(1),
        };
        self.click_own32(what, tabs[to].rect, m);
        self.own_keys32.at = Some((what, TABS.to_owned()));
    }

    fn click_own32(&mut self, what: Own, r: [f32; 4], m: &dyn TextMeasure) {
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        let (count, shift) = (1, false);
        let press = Input::Press { x, y, count, shift };
        match what {
            Own::Prefs => drop(self.route_prefs6(&press, m)),
            Own::Props => drop(self.route_props(&press)),
            _ => drop(self.route_panels8(&press, m)),
        }
    }

    /// Key of the element the keys are on, for assistive technology.
    pub(super) fn own_key32(&self, what: Own) -> Option<String> {
        let (_, k) = self.own_keys32.at.as_ref().filter(|a| a.0 == what)?;
        let mut spots = self.keyed_spots31(what).into_iter();
        spots
            .find(|(key, s)| key == k || (k == TABS && s.on && s.role == AccessRole::Tab))
            .map(|s| s.0)
    }

    /// The frame round the place the keys are on.
    pub(super) fn paint_own_keys32(&self, p: &mut dyn Painter, what: Own) {
        let keys = &self.own_keys32;
        let Some((_, k)) = keys.at.as_ref().filter(|a| a.0 == what && keys.seen) else {
            return;
        };
        let stops = self.stops32(what);
        let Some(s) = stops.iter().find(|s| s.key == *k) else {
            return;
        };
        let t = self.scale.max(1.0).round() * 2.0;
        let [x, y, w, h] = s.rect.map(f32::round);
        for r in [
            [x, y, w, t],
            [x, y + h - t, w, t],
            [x, y, t, h],
            [x + w - t, y, t, h],
        ] {
            p.fill_rect(r[0], r[1], r[2], r[3], super::keys7::FOCUS);
        }
    }
}

#[cfg(test)]
#[path = "reader_ownkeys32_tests.rs"]
mod tests;
