//! Round 30 of the PDF windows (a child of `reader_window`): the list below the title bar's
//! search box (commands, the words in the document, Advanced Search, Search & Highlight), the
//! zoom buttons and slider of the status bar, and the bookmark followed last.
//!
//! Measured on the reference reader at 125 %: list 460 px wide below the box, commands 35 px
//! apart with 28 px high marks, bold headings; one press on the zoom buttons is one of 200
//! places of the slider (1 % below 100 %, 3.4 % to 200 %, 30 % to 800 %, 40 % to 1600 %,
//! 160 % to 6400 %) and keeps the top left corner of the view.
use super::{inside, ReaderWindow, MUTED, TEXT};
use crate::reader_icons::{self, Ink};
use crate::reader_view::ReaderView;
use crate::{Input, Key, Painter, TextMeasure};
use bo_render::Rgba;

const FACE: Rgba = Rgba(251, 251, 254, 255);
const EDGE: Rgba = Rgba(200, 206, 222, 255);
const MARK: Rgba = Rgba(215, 218, 229, 255);
const RULE: Rgba = Rgba(204, 208, 220, 255);
/// Commands listed at most.
const MOST: usize = 8;
const FIND: &str = "box30.find";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Line {
    Head(String),
    /// Icon, text and command.
    Item(&'static str, String, &'static str),
    None(String),
    Rule,
}

/// The open list.
#[derive(Debug, Default)]
pub(crate) struct Box30 {
    pub(super) rect: [f32; 4],
    lines: Vec<(Line, [f32; 4])>,
    /// The marked line.
    on: usize,
}

/// Zoom (per cent) at places of the slider.
const PLACES: [(f32, f32); 6] = [
    (0.0, 0.0),
    (100.0, 100.0),
    (100.0 + 100.0 / 3.4, 200.0),
    (120.0 + 100.0 / 3.4, 800.0),
    (140.0 + 100.0 / 3.4, 1600.0),
    (170.0 + 100.0 / 3.4, 6400.0),
];
const LAST: f32 = 170.0 + 100.0 / 3.4;

/// Place of the slider (0 … 1) for zoom `z` (1 is 100 %).
pub(crate) fn zoom_place(z: f32) -> f32 {
    let z = z * 100.0;
    let k = PLACES.windows(2).position(|w| z <= w[1].1).unwrap_or(4);
    let (a, b) = (PLACES[k], PLACES[k + 1]);
    ((a.0 + (z - a.1) / (b.1 - a.1) * (b.0 - a.0)) / LAST).clamp(0.0, 1.0)
}

/// Zoom at place `f` (0 … 1) of the slider.
pub(crate) fn zoom_at_place(f: f32) -> f32 {
    let p = f.clamp(0.0, 1.0) * LAST;
    let k = PLACES.windows(2).position(|w| p <= w[1].0).unwrap_or(4);
    let (a, b) = (PLACES[k], PLACES[k + 1]);
    (a.1 + (p - a.0) / (b.0 - a.0) * (b.1 - a.1)) / 100.0
}

/// One press on the zoom buttons.
pub(crate) fn zoom_press(v: &mut ReaderView, more: bool) {
    let step = if more { 1.0 } else { -1.0 } / LAST;
    v.set_zoom_corner(zoom_at_place(zoom_place(v.zoom()) + step));
}

impl ReaderWindow {
    /// Show the list for the words typed, or close it.
    fn show_box30(&mut self) {
        self.r15.box30 = None;
        let words = self.search_text.trim().to_owned();
        let anchor = self.search;
        if words.is_empty() || !self.showing_doc() || anchor[2] <= 0.0 {
            return;
        }
        let q = words.to_lowercase();
        let mut lines = vec![Line::Head(self.t("pdfRound30.boxActions"))];
        let found = self.all_commands28().into_iter().filter(|c| {
            let l = c.name.to_lowercase();
            !c.menu && q.split_whitespace().all(|w| l.contains(w)) && self.enabled(c.id)
        });
        let mut names: Vec<String> = Vec::new();
        for c in found {
            let name = c
                .name
                .trim_end_matches(['.', '…'])
                .replace(['\n', '\u{a0}'], " ");
            if names.len() < MOST && !names.contains(&name) {
                names.push(name.clone());
                lines.push(Line::Item(c.icon, name, c.id));
            }
        }
        if names.is_empty() {
            lines.push(Line::None(self.t("pdfRound30.boxNone")));
        }
        lines.push(Line::Head(self.t("pdfRound30.boxFind")));
        lines.push(Line::Item(
            "search",
            format!("\u{201c}{words}\u{201d}"),
            FIND,
        ));
        lines.push(Line::Rule);
        lines.push(Line::Item(
            "findKinds",
            self.t("pdfRound30.boxAdvanced"),
            "search.advanced",
        ));
        lines.push(Line::Item(
            "searchHighlight",
            self.t("pdfComment.searchHighlight").replace('\n', " "),
            "comment.searchHighlight",
        ));
        let px = |v: f32| (v / 1.25 * self.scale).round();
        let (x, w) = (anchor[0], anchor[2]);
        let top = anchor[1] + anchor[3] + px(2.0);
        let mut y = top + px(9.0);
        let mut out = Vec::new();
        for l in lines {
            let h = px(match l {
                Line::Head(_) => 33.0,
                Line::Rule => 9.0,
                _ => 35.0,
            });
            out.push((l, [x + px(12.0), y, w - px(24.0), h]));
            y += h;
        }
        let on = out.iter().position(|l| matches!(l.0, Line::Item(..)));
        self.r15.box30 = Some(Box30 {
            rect: [x, top, w, y + px(9.0) - top],
            lines: out,
            on: on.unwrap_or(0),
        });
    }

    fn run_box30(&mut self, cmd: &str, m: &dyn TextMeasure) {
        self.r15.box30 = None;
        let words = self.search_text.trim().to_owned();
        self.search_focus = false;
        if cmd == FIND {
            self.find_words30(&words);
            return;
        }
        self.search_text.clear();
        self.run_command(cmd, m);
        if cmd == "search.advanced" {
            self.search9_words30(&words);
        }
    }

    /// Input of the title bar's search box and its list; `Some(redraw)` when taken.
    pub(crate) fn route_box30(&mut self, input: &Input, m: &dyn TextMeasure) -> Option<bool> {
        // A click into the box lists what its words found before.
        let enters = matches!(input, Input::Press { x, y, .. }
            if inside(self.search, *x, *y) && !self.modal_open());
        let open = self.search_focus || self.r15.box30.is_some() || enters;
        if self.profile.is_some() || !open || self.dialog_over34() {
            return None;
        }
        match input {
            Input::Text(s) if self.search_focus && self.showing_doc() => {
                self.search_text.push_str(s);
                self.show_box30();
                Some(true)
            }
            Input::Key(Key::Backspace, _) if self.search_focus && self.showing_doc() => {
                self.search_text.pop();
                self.show_box30();
                Some(true)
            }
            Input::Press { x, y, .. } if inside(self.box_clear30(), *x, *y) => {
                self.search_text.clear();
                self.r15.box30 = None;
                Some(true)
            }
            Input::Press { x, y, .. } if inside(self.search, *x, *y) => {
                self.show_box30();
                None
            }
            Input::Resize { .. } | Input::Scale(_) => {
                self.r15.box30 = None;
                None
            }
            _ => self.route_list30(input, m),
        }
    }

    fn route_list30(&mut self, input: &Input, m: &dyn TextMeasure) -> Option<bool> {
        let b = self.r15.box30.as_mut()?;
        let at = |x: f32, y: f32| {
            b.lines
                .iter()
                .position(|l| matches!(l.0, Line::Item(..)) && inside(l.1, x, y))
        };
        match input {
            Input::Key(k @ (Key::Up | Key::Down), _) => {
                let items: Vec<usize> = (0..b.lines.len())
                    .filter(|&i| matches!(b.lines[i].0, Line::Item(..)))
                    .collect();
                let n = items.len();
                let i = items.iter().position(|&i| i == b.on).unwrap_or(0);
                let next = if *k == Key::Down { i + 1 } else { i + n - 1 };
                b.on = items[next % n];
                Some(true)
            }
            Input::Key(Key::Enter, _) => {
                let cmd = match b.lines.get(b.on) {
                    Some((Line::Item(_, _, c), _)) => *c,
                    _ => FIND,
                };
                self.run_box30(cmd, m);
                Some(true)
            }
            Input::Key(Key::Escape, _) => {
                self.r15.box30 = None;
                self.search_focus = false;
                self.search_text.clear();
                Some(true)
            }
            Input::Move { x, y } => {
                if !inside(b.rect, *x, *y) {
                    return None;
                }
                let on = at(*x, *y).unwrap_or(b.on);
                let changed = on != b.on;
                b.on = on;
                Some(changed)
            }
            Input::Press { x, y, .. } => {
                if !inside(b.rect, *x, *y) {
                    // A click elsewhere closes the list and goes on as usual.
                    self.r15.box30 = None;
                    return None;
                }
                let cmd = at(*x, *y).and_then(|i| match b.lines[i].0 {
                    Line::Item(_, _, c) => Some(c),
                    _ => None,
                });
                if let Some(cmd) = cmd {
                    self.run_box30(cmd, m);
                }
                Some(true)
            }
            Input::Release { x, y } | Input::Drag { x, y } if inside(b.rect, *x, *y) => Some(false),
            _ => None,
        }
    }

    /// The cross at the right of the box while there are words in it.
    fn box_clear30(&self) -> [f32; 4] {
        let s = self.search;
        if self.search_text.is_empty() || !self.search_focus || self.profile.is_some() {
            return [0.0; 4];
        }
        [s[0] + s[2] - s[3], s[1], s[3], s[3]]
    }

    pub(crate) fn paint_box30(&self, p: &mut dyn Painter) {
        let c = self.box_clear30();
        if c[2] > 0.0 {
            let (cx, cy, a) = (c[0] + c[2] / 2.0, c[1] + c[3] / 2.0, self.px(4.4));
            let cross = [
                bo_render::PathSeg::M(cx - a, cy - a),
                bo_render::PathSeg::L(cx + a, cy + a),
                bo_render::PathSeg::M(cx + a, cy - a),
                bo_render::PathSeg::L(cx - a, cy + a),
            ];
            p.path(&cross, None, Some((MUTED, 1.0)));
        }
        let Some(b) = &self.r15.box30 else { return };
        let px = |v: f32| (v / 1.25 * self.scale).round();
        let r = b.rect;
        for k in (1..=8).rev() {
            let e = k as f32;
            p.fill_rect(r[0] - e, r[1] + e, r[2] + 2.0 * e, r[3], Rgba(0, 0, 0, 5));
        }
        p.fill_rect(r[0], r[1], r[2], r[3], EDGE);
        p.fill_rect(r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0, FACE);
        let st = self.style(12.8, false);
        let head = self.style(14.4, true);
        for (i, (l, q)) in b.lines.iter().enumerate() {
            let mid = q[1] + q[3] / 2.0;
            let ty = |size: f32| (mid - size * 0.665).round();
            match l {
                Line::Head(t) => p.text(t, r[0] + px(15.0), ty(head.size), head, TEXT),
                Line::None(t) => p.text(t, r[0] + px(25.0), ty(st.size), st, MUTED),
                Line::Rule => p.fill_rect(q[0], mid.round(), q[2], 1.0, RULE),
                Line::Item(icon, t, _) => {
                    if i == b.on {
                        let h = px(28.0);
                        let m = super::rounded(q[0], (mid - h / 2.0).round(), q[2], h, px(4.0));
                        p.path(&m, Some(MARK), None);
                    }
                    let is = px(22.0);
                    let ink = Ink {
                        ink: TEXT,
                        accent: TEXT,
                    };
                    let y = (mid - is / 2.0).round();
                    reader_icons::draw(p, icon, r[0] + px(25.0), y, is, ink);
                    p.text(t, r[0] + px(59.0), ty(st.size), st, TEXT);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{zoom_at_place, zoom_place, LAST};

    #[test]
    fn zoom_steps_are_those_of_the_reference() {
        let step = |z: f32, n: f32| zoom_at_place(zoom_place(z / 100.0) + n / LAST) * 100.0;
        // (from, presses, to), read off the reference's zoom box.
        for (z, n, to) in [
            (96.97, 3.0, 99.97),
            (99.97, 1.0, 103.30),
            (110.10, 6.0, 130.50),
            (231.8, 3.0, 321.8),
            (771.8, 1.0, 802.4),
            (802.4, 5.0, 1002.4),
            (100.2, -1.0, 99.06),
            (99.06, -10.0, 89.06),
        ] {
            assert!((step(z, n) - to).abs() < 0.2, "{z} {n}: {}", step(z, n));
        }
        assert!((zoom_at_place(1.0) - 64.0).abs() < 0.01);
    }
}

#[cfg(test)]
#[path = "reader_box30_tests.rs"]
mod window_tests;
