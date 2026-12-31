//! Presenter View (round 28 of the slide series), laid out as the reference's (measured
//! side by side at 1920 x 1080 and 125 %): commands above a thin rule, the timer with pause
//! and restart and the time of day over the current slide, the show's tools under it,
//! previous / next around the slide counter with its progress bar, and right of a divider
//! that can be dragged the next slide and the notes with their text size buttons.
//! Icons are our own drawings.
use super::{SlideView, R, SHOW_KEY};
use crate::slide_view::show_tools::{circle, Pointer};
use crate::{Painter, TextMeasure, TextStyle};
use bo_render::{PathSeg, Rgba};

const GROUND: Rgba = Rgba(0x1a, 0x1a, 0x1a, 255);
const RULE: Rgba = Rgba(0x44, 0x44, 0x44, 255);
const DIVIDER: Rgba = Rgba(0x77, 0x77, 0x77, 255);
const INK: Rgba = Rgba(0xa8, 0xa8, 0xa8, 255);
const NOTES: Rgba = Rgba(0xb1, 0xb1, 0xb1, 255);
const LIT: Rgba = Rgba(0xff, 0xff, 0xff, 255);
const PROGRESS: Rgba = Rgba(0xc4, 0xc4, 0xc4, 255);

/// Part of the window's width the current slide takes, and how far the divider may go.
const SPLIT: f32 = 0.625;
const SPLIT_RANGE: (f32, f32) = (0.3, 0.75);
/// Text sizes of the notes (logical px): at first, step, smallest and largest.
const NOTES_SIZE: (f32, f32, f32, f32) = (23.5, 2.7, 10.7, 64.0);

/// The commands above the rule and their icons' widths.
const HEAD: [&str; 3] = ["taskbar", "display", "end"];

/// Texts of Presenter View.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PresenterTexts {
    /// Heading of the next slide.
    pub next: String,
    /// Shown when a slide has no notes.
    pub no_notes: String,
    /// Show Taskbar, Display Settings, End Slide Show.
    pub head: [String; 3],
    /// The time of day as 14:05 (else 2:05 PM).
    pub clock24: bool,
}

/// What is under the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenterHit {
    /// The current slide: the show's own input.
    Slide,
    /// A button, by command.
    Button(&'static str),
    /// The divider between the slides.
    Divider,
    /// The notes.
    Notes,
    /// Nothing.
    Ground,
}

/// State of Presenter View.
#[derive(Debug, Clone, Default)]
pub(super) struct PresenterUi {
    pub texts: PresenterTexts,
    hover: Option<PresenterHit>,
    dragging: bool,
    split: Option<f32>,
    /// Clock the timer counts from, and where it was paused.
    since: f64,
    paused: Option<f64>,
    notes_size: Option<f32>,
    scroll: f32,
    /// Measured by [`SlideView::measure_presenter`]: what for, the notes' lines, widths of
    /// the head texts, the timer, the time of day and the slide counter.
    key: (Option<usize>, String, [u32; 2]),
    lines: Vec<String>,
    head_w: [f32; 3],
    timer_w: f32,
    clock_w: f32,
    counter_w: f32,
}

/// `h:mm:ss`.
pub(super) fn hms(seconds: f64) -> String {
    let s = seconds.max(0.0).floor() as u64;
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// Minute `m` of the day as the clock shows it.
fn time_of_day(m: u32, clock24: bool) -> String {
    let (h, min) = (m / 60 % 24, m % 60);
    if clock24 {
        return format!("{h:02}:{min:02}");
    }
    let half = if h < 12 { "AM" } else { "PM" };
    format!("{}:{min:02} {half}", (h + 11) % 12 + 1)
}

/// `text` in lines no wider than `width`, broken at spaces (inside a word only when it is
/// wider than a line by itself).
fn wrap(text: &str, width: f32, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.lines() {
        let mut line = String::new();
        for word in para.split(' ') {
            let longer = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if measure(&longer) <= width {
                line = longer;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            for c in word.chars() {
                line.push(c);
                if line.chars().count() > 1 && measure(&line) > width {
                    line.pop();
                    out.push(std::mem::take(&mut line));
                    line.push(c);
                }
            }
        }
        out.push(line);
    }
    out
}

fn inside(r: R, x: f32, y: f32) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

fn plain(size: f32) -> TextStyle {
    TextStyle { size, bold: false }
}

impl SlideView {
    /// Texts of Presenter View.
    pub fn set_presenter_texts(&mut self, texts: PresenterTexts) {
        self.presenter_ui.texts = texts;
    }

    /// A show begins: the timer runs from now, the notes start at their top.
    pub(super) fn reset_presenter(&mut self) {
        let ui = &mut self.presenter_ui;
        ui.since = self.clock;
        ui.paused = None;
        ui.scroll = 0.0;
        ui.hover = None;
        ui.dragging = false;
    }

    /// Milliseconds on the timer (it can be paused and set back without touching the show).
    pub(crate) fn presenter_elapsed(&self) -> f64 {
        let ui = &self.presenter_ui;
        (ui.paused.unwrap_or(self.clock) - ui.since).max(0.0)
    }

    /// Pause the timer or let it go on (`restart`: from zero).
    pub fn presenter_timer(&mut self, restart: bool) {
        let now = self.clock;
        let ui = &mut self.presenter_ui;
        if restart {
            ui.since = now;
            ui.paused = ui.paused.map(|_| now);
        } else {
            match ui.paused.take() {
                Some(at) => ui.since += now - at,
                None => ui.paused = Some(now),
            }
        }
    }

    /// Larger (`1`) or smaller (`-1`) notes; `false` at the end of the range.
    pub fn presenter_notes_size(&mut self, step: i8) -> bool {
        let (first, by, min, max) = NOTES_SIZE;
        let old = self.presenter_ui.notes_size.unwrap_or(first);
        let new = (old + f32::from(step) * by).clamp(min, max);
        self.presenter_ui.notes_size = Some(new);
        (new - old).abs() > f32::EPSILON
    }

    fn notes_px(&self) -> f32 {
        self.px(self.presenter_ui.notes_size.unwrap_or(NOTES_SIZE.0))
    }

    /// Scroll the notes by `dy` px; `false` when they do not move.
    pub fn presenter_scroll(&mut self, dy: f32) -> bool {
        let room = self.presenter_notes_area()[3];
        let all = self.presenter_ui.lines.len() as f32 * self.notes_px() * 1.33;
        let ui = &mut self.presenter_ui;
        let to = (ui.scroll + dy).clamp(0.0, (all - room).max(0.0));
        let moved = (to - ui.scroll).abs() > 0.1;
        ui.scroll = to;
        moved
    }

    /// Room for the current slide.
    pub(super) fn presenter_slide_area(&self) -> R {
        let (w, h) = self.window;
        let x = self.px(48.0);
        let y = self.px(123.2);
        let width = (w * self.presenter_ui.split.unwrap_or(SPLIT)).max(1.0);
        let height = (h - y - self.px(200.8)).max(1.0);
        let k = (width / self.slide_size.0).min(height / self.slide_size.1);
        [x, y, width, (self.slide_size.1 * k).max(1.0)]
    }

    fn divider_x(&self) -> f32 {
        let [x, _, w, _] = self.presenter_slide_area();
        x + w + self.px(15.6)
    }

    /// The next slide's picture.
    fn presenter_next_area(&self) -> R {
        let (w, h) = self.window;
        let x = self.divider_x() + self.px(16.4);
        let y = self.px(124.0);
        let room = (w - x - self.px(48.0)).max(1.0);
        // On a narrow slide the notes keep at least half of the column.
        let k = (room / self.slide_size.0).min((h * 0.45).max(1.0) / self.slide_size.1);
        [x, y, self.slide_size.0 * k, self.slide_size.1 * k]
    }

    fn presenter_notes_area(&self) -> R {
        let (w, h) = self.window;
        let [x, y, _, nh] = self.presenter_next_area();
        let top = y + nh + self.px(33.3);
        [
            x,
            top,
            (w - x - self.px(48.0)).max(1.0),
            (h - top - self.px(68.0)).max(0.0),
        ]
    }

    /// Left edges of the commands above the rule.
    fn head_x(&self) -> [f32; 3] {
        let w = self.presenter_ui.head_w;
        let gap = self.px(86.0);
        let a = self.px(48.0);
        let b = a + w[0] + gap;
        // Display Settings opens a list: its arrow takes some more room.
        [a, b, b + w[1] + gap + self.px(13.0)]
    }

    /// The buttons and where they are.
    pub(crate) fn presenter_buttons(&self) -> Vec<(&'static str, R)> {
        let (_, h) = self.window;
        let [sx, sy, sw, sh] = self.presenter_slide_area();
        let ui = &self.presenter_ui;
        let square = |cx: f32, cy: f32, side: f32| {
            let d = self.px(side);
            [cx - d / 2.0, cy - d / 2.0, d, d]
        };
        let mut out: Vec<(&'static str, R)> = HEAD
            .iter()
            .zip(self.head_x())
            .zip(ui.head_w)
            .map(|((id, x), w)| {
                let more = if *id == "display" { 13.0 } else { 0.0 };
                let r = [x, self.px(18.0), w + self.px(40.0 + more), self.px(30.0)];
                (*id, r)
            })
            .collect();
        let ty = self.px(102.4);
        out.push(("pause", square(sx + ui.timer_w + self.px(28.0), ty, 28.0)));
        out.push(("restart", square(sx + ui.timer_w + self.px(62.0), ty, 28.0)));
        let under = sy + sh + self.px(34.4);
        for (i, id) in ["pen", "all", "magnify", "black", "more"]
            .iter()
            .enumerate()
        {
            let cx = sx + self.px(20.8 + 69.4 * i as f32);
            out.push((id, square(cx, under, 48.0)));
        }
        let (mid, off) = (sx + sw / 2.0, ui.counter_w / 2.0 + self.px(53.2));
        let ny = h - self.px(55.2);
        out.push(("prev", square(mid - off, ny, 50.0)));
        out.push(("next", square(mid + off, ny, 50.0)));
        let nx = self.presenter_next_area()[0];
        let fy = h - self.px(43.0);
        out.push(("larger", square(nx + self.px(12.0), fy, 36.0)));
        out.push(("smaller", square(nx + self.px(57.0), fy, 36.0)));
        out
    }

    /// What Presenter View has at (`x`, `y`).
    pub fn presenter_hit(&self, x: f32, y: f32) -> PresenterHit {
        if inside(self.show_slide_rect(), x, y) {
            return PresenterHit::Slide;
        }
        if let Some((id, _)) = self
            .presenter_buttons()
            .into_iter()
            .find(|(_, r)| inside(*r, x, y))
        {
            return PresenterHit::Button(id);
        }
        let grip = self.px(6.0);
        if (x - self.divider_x()).abs() <= grip && y > self.px(93.0) {
            return PresenterHit::Divider;
        }
        if inside(self.presenter_next_area(), x, y) {
            // A click on the next slide goes on, like the Next button.
            return PresenterHit::Button("next");
        }
        if inside(self.presenter_notes_area(), x, y) {
            return PresenterHit::Notes;
        }
        PresenterHit::Ground
    }

    /// The pointer is over `hit`; `true` when a button lights up or goes dark.
    pub(crate) fn presenter_hover(&mut self, hit: Option<PresenterHit>) -> bool {
        let old = std::mem::replace(&mut self.presenter_ui.hover, hit);
        let button = |h: Option<PresenterHit>| matches!(h, Some(PresenterHit::Button(_)));
        old != hit && (button(old) || button(hit))
    }

    /// The button under the pointer and where it is.
    pub(crate) fn presenter_hovered(&self) -> Option<(&'static str, R)> {
        let Some(PresenterHit::Button(id)) = self.presenter_ui.hover else {
            return None;
        };
        self.presenter()
            .then(|| self.presenter_buttons())?
            .into_iter()
            .find(|(b, _)| *b == id)
    }

    /// Whether the timer stands.
    pub(crate) fn presenter_paused(&self) -> bool {
        self.presenter_ui.paused.is_some()
    }

    /// Whether the pointer was last over the notes (the wheel scrolls them).
    pub(crate) fn presenter_over_notes(&self) -> bool {
        self.presenter_ui.hover == Some(PresenterHit::Notes)
    }

    /// Take hold of the divider or let it go; `true` when it was held.
    pub(crate) fn presenter_hold(&mut self, on: bool) -> bool {
        std::mem::replace(&mut self.presenter_ui.dragging, on)
    }

    /// Drag the held divider to `x`; `None` when it is not held.
    pub(crate) fn presenter_drag(&mut self, x: f32) -> Option<bool> {
        if !self.presenter_ui.dragging {
            return None;
        }
        let part = (x - self.px(15.6 + 48.0)) / self.window.0.max(1.0);
        self.presenter_ui.split = Some(part.clamp(SPLIT_RANGE.0, SPLIT_RANGE.1));
        Some(true)
    }

    fn counter(&self, slide: usize) -> String {
        self.slide_counter
            .replace("{{n}}", &(slide + 1).to_string())
            .replace("{{total}}", &self.ids.len().to_string())
    }

    fn time_text(&self) -> String {
        bo_engine::slide_edit::page_master::local_minute()
            .map(|m| time_of_day(m, self.presenter_ui.texts.clock24))
            .unwrap_or_default()
    }

    /// Measure the texts Presenter View centres or breaks into lines. Cheap when nothing
    /// changed since the last call.
    pub fn measure_presenter(&mut self, text: &dyn TextMeasure) {
        if !self.presenter() {
            return;
        }
        let slide = self.show_slide();
        let notes = slide
            .and_then(|i| self.engine.slide_notes(i).ok())
            .unwrap_or_default();
        let size = self.notes_px();
        let width = self.presenter_notes_area()[2];
        let wide = |t: &str, s: f32, bold: bool| text.measure(t, TextStyle { size: s, bold }).0;
        let time = self.time_text();
        let counter = slide.map(|i| self.counter(i)).unwrap_or_default();
        let head: [f32; 3] =
            std::array::from_fn(|i| wide(&self.presenter_ui.texts.head[i], self.px(13.6), true));
        let timer_w = wide("0:00:00", self.px(21.6), false);
        let clock_w = wide(&time, self.px(21.6), false);
        let counter_w = wide(&counter, self.px(27.4), false);
        let ui = &mut self.presenter_ui;
        ui.head_w = head;
        ui.timer_w = timer_w;
        ui.clock_w = clock_w;
        ui.counter_w = counter_w;
        let key = (slide, notes, [size.to_bits(), width.to_bits()]);
        if ui.key != key {
            if ui.key.0 != key.0 {
                ui.scroll = 0.0;
            }
            ui.lines = wrap(&key.1, width, &|t| wide(t, size, false));
            ui.key = key;
            // Larger text or a wider column may leave less to scroll.
            self.presenter_scroll(0.0);
        }
    }

    /// Presenter View around the current slide (drawn before it).
    pub(super) fn paint_presenter(&self, p: &mut dyn Painter) {
        let (w, h) = self.window;
        let ui = &self.presenter_ui;
        let [sx, _, sw, _] = self.presenter_slide_area();
        p.fill_rect(0.0, 0.0, w, h, GROUND);
        let line = self.px(1.0).max(1.0).floor();
        p.fill_rect(sx, self.px(56.0), w - 2.0 * sx, line, RULE);
        // Timer, time of day.
        let head = plain(self.px(21.6));
        let top = self.px(101.6) - head.size * 0.73;
        p.text(&hms(self.presenter_elapsed() / 1000.0), sx, top, head, INK);
        if let Some(here) = self.rehearsed_here() {
            let x = sx + ui.timer_w + self.px(92.0);
            p.text(&hms(here), x, top, head, DIVIDER);
        }
        p.text(&self.time_text(), sx + sw - ui.clock_w, top, head, INK);
        // The next slide.
        let cur = self.show_slide();
        let area = self.presenter_next_area();
        let [nx, ny, nw, nh] = area;
        p.text(&ui.texts.next, nx, top, head, INK);
        if let Some(j) = cur.and_then(|i| self.next_in_show(i)) {
            let key = SHOW_KEY + self.ids[j];
            match self.image_size(key) {
                Some((iw, ih)) => p.page_part(key, [0.0, 0.0, iw, ih], area, 1.0),
                None => p.fill_rect(nx, ny, nw, nh, RULE),
            }
        } else {
            p.fill_rect(nx, ny, nw, nh, super::BLACK);
            let small = plain(self.px(12.0));
            let (x, y) = (nx + self.px(8.0), ny + self.px(8.0));
            p.push_clip(nx, ny, nw, nh);
            p.text(&self.labels.1, x, y, small, LIT);
            p.pop_clip();
        }
        let column = (w - nx - self.px(48.0)).max(1.0);
        p.fill_rect(nx, ny + nh + self.px(16.8), column, line, DIVIDER);
        let dx = self.divider_x();
        p.fill_rect(dx, self.px(92.8), line, h - self.px(122.4), DIVIDER);
        self.paint_presenter_notes(p);
        // Slide counter with the progress through the deck.
        if let Some(i) = cur {
            let style = plain(self.px(27.4));
            let x = sx + (sw - ui.counter_w) / 2.0;
            let y = h - self.px(57.6) - style.size * 0.73;
            p.text(&self.counter(i), x, y, style, INK);
            let (by, bh) = (h - self.px(38.4), self.px(8.0));
            p.fill_rect(x, by, ui.counter_w, bh, super::BLACK);
            let done = (i + 1) as f32 / self.ids.len().max(1) as f32;
            p.fill_rect(x, by, ui.counter_w * done, bh, PROGRESS);
        }
        for (id, r) in self.presenter_buttons() {
            self.paint_presenter_button(p, id, r);
        }
    }

    fn paint_presenter_notes(&self, p: &mut dyn Painter) {
        let ui = &self.presenter_ui;
        let [x, y, w, h] = self.presenter_notes_area();
        let style = plain(self.notes_px());
        let step = style.size * 1.33;
        p.push_clip(x, y, w, h);
        if ui.key.1.trim().is_empty() {
            if self.show_slide().is_some() {
                p.text(&ui.texts.no_notes, x, y, style, DIVIDER);
            }
        } else {
            for (i, text) in ui.lines.iter().enumerate() {
                let ly = y + i as f32 * step - ui.scroll;
                if ly + step > y && ly < y + h {
                    p.text(text, x, ly, style, NOTES);
                }
            }
        }
        p.pop_clip();
    }

    fn paint_presenter_button(&self, p: &mut dyn Painter, id: &'static str, r: R) {
        let ui = &self.presenter_ui;
        let on = match id {
            "pen" => self.show_tools.pointer != Pointer::Arrow,
            "black" => self.show_tools.screen.is_some(),
            "magnify" => self.magnify.is_some(),
            _ => false,
        };
        let color = if on || ui.hover == Some(PresenterHit::Button(id)) {
            LIT
        } else {
            INK
        };
        if let Some(i) = HEAD.iter().position(|h| *h == id) {
            let style = TextStyle {
                size: self.px(13.6),
                bold: true,
            };
            let x = r[0] + self.px(40.0);
            let y = self.px(32.8) - style.size * 0.73;
            p.text(&ui.texts.head[i], x, y, style, color);
            if id == "display" {
                let (ax, ay) = (x + ui.head_w[1] + self.px(9.0), self.px(33.0));
                let a = self.px(5.5);
                let arrow = [
                    PathSeg::M(ax - a, ay - a * 0.8),
                    PathSeg::L(ax + a, ay - a * 0.8),
                    PathSeg::L(ax, ay + a),
                    PathSeg::Z,
                ];
                p.path(&arrow, Some(color), None);
            }
        }
        // Icons are drawn in a box of 40 units about the button's centre (the head's: 16
        // units at its left end).
        let (cx, cy, u) = if HEAD.contains(&id) {
            (r[0] + self.px(12.5), self.px(32.8), self.px(1.0))
        } else {
            (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0, self.px(1.0))
        };
        let icon = if id == "pause" && ui.paused.is_some() {
            "resume"
        } else {
            id
        };
        paint_icon(p, icon, (cx, cy), u, color);
    }
}

/// Our own drawing of button `id` about (`cx`, `cy`), `u` px per unit.
fn paint_icon(p: &mut dyn Painter, id: &str, (cx, cy): (f32, f32), u: f32, c: Rgba) {
    let at = |x: f32, y: f32| (cx + x * u, cy + y * u);
    let poly = |pts: &[(f32, f32)], close: bool| {
        let mut v: Vec<PathSeg> = pts
            .iter()
            .enumerate()
            .map(|(i, &(x, y))| {
                let (x, y) = at(x, y);
                if i == 0 {
                    PathSeg::M(x, y)
                } else {
                    PathSeg::L(x, y)
                }
            })
            .collect();
        if close {
            v.push(PathSeg::Z);
        }
        v
    };
    let frame = |l: f32, t: f32, r: f32, b: f32| poly(&[(l, t), (r, t), (r, b), (l, b)], true);
    let ring = |x: f32, y: f32, r: f32| {
        let (x, y) = at(x, y);
        circle(x, y, r * u)
    };
    let thin = Some((c, 1.4 * u));
    let thick = Some((c, 2.4 * u));
    match id {
        "taskbar" => {
            p.path(&frame(-7.5, -6.0, 7.5, 6.0), None, thin);
            p.path(&frame(-7.5, 2.5, 7.5, 6.0), Some(c), None);
        }
        "display" => {
            p.path(&frame(-7.5, -6.5, 3.0, 1.5), None, thin);
            p.path(&frame(-2.0, -1.5, 7.5, 6.0), Some(c), None);
        }
        "end" => {
            p.path(&frame(-7.5, -6.0, 7.5, 6.0), None, thin);
            p.path(&poly(&[(-2.8, -2.8), (2.8, 2.8)], false), None, thin);
            p.path(&poly(&[(2.8, -2.8), (-2.8, 2.8)], false), None, thin);
        }
        "pause" => {
            p.path(&frame(-4.0, -6.0, -1.2, 6.0), Some(c), None);
            p.path(&frame(1.2, -6.0, 4.0, 6.0), Some(c), None);
        }
        "resume" => {
            let t = poly(&[(-4.0, -6.0), (5.5, 0.0), (-4.0, 6.0)], true);
            p.path(&t, Some(c), None);
        }
        "restart" => {
            // Three quarters of a turn, an arrow head at its start.
            let arc: Vec<(f32, f32)> = (0..=18)
                .map(|i| {
                    let t = (-60.0 + 16.0 * i as f32).to_radians();
                    (5.2 * t.cos(), 5.2 * t.sin())
                })
                .collect();
            p.path(&poly(&arc, false), None, Some((c, 1.8 * u)));
            let head = poly(&[(2.0, -8.2), (2.0, -1.2), (-2.4, -4.8)], true);
            p.path(&head, Some(c), None);
        }
        "pen" => {
            let body = [(-10.0, 5.0), (11.0, -16.0), (16.0, -11.0), (-5.0, 10.0)];
            p.path(&poly(&body, true), Some(c), None);
            let tip = [(-12.5, 7.5), (-7.5, 12.5), (-17.0, 17.0)];
            p.path(&poly(&tip, true), Some(c), None);
        }
        "all" => {
            for (x, y) in [(-17.0, -17.0), (2.0, -17.0), (-17.0, 2.0), (2.0, 2.0)] {
                p.path(&frame(x, y, x + 15.0, y + 15.0), Some(c), None);
            }
        }
        "magnify" => {
            p.path(&ring(-3.5, -3.5, 12.0), None, thick);
            p.path(
                &poly(&[(6.0, 6.0), (16.0, 16.0)], false),
                None,
                Some((c, 4.0 * u)),
            );
            p.path(&poly(&[(-9.0, -3.5), (2.0, -3.5)], false), None, thick);
            p.path(&poly(&[(-3.5, -9.0), (-3.5, 2.0)], false), None, thick);
        }
        "black" => {
            p.path(&frame(-18.0, -16.0, 18.0, 9.0), None, thick);
            let half = poly(&[(18.0, -16.0), (18.0, 9.0), (-18.0, 9.0)], true);
            p.path(&half, Some(c), None);
            p.path(&frame(-9.0, 14.0, 9.0, 17.0), Some(c), None);
        }
        "more" => {
            p.path(&ring(0.0, 0.0, 18.5), None, thick);
            for x in [-8.0, 0.0, 8.0] {
                p.path(&ring(x, 0.0, 2.4), Some(c), None);
            }
        }
        "prev" | "next" => {
            p.path(&ring(0.0, 0.0, 23.8), None, Some((c, 2.0 * u)));
            let s = if id == "prev" { -1.0 } else { 1.0 };
            let t = [(-5.0 * s, -9.0), (7.5 * s, 0.0), (-5.0 * s, 9.0)];
            p.path(&poly(&t, true), Some(c), None);
        }
        "larger" | "smaller" => {
            let k = if id == "larger" { 1.0 } else { 0.85 };
            let base = 8.5;
            let leg = [
                (-9.5, base),
                (-9.5 + 6.5 * k, base - 16.5 * k),
                (-9.5 + 13.0 * k, base),
            ];
            p.path(&poly(&leg, false), None, Some((c, 1.6 * u)));
            let (l, r, y) = (-9.5 + 2.6 * k, -9.5 + 10.4 * k, base - 6.0 * k);
            p.path(&poly(&[(l, y), (r, y)], false), None, Some((c, 1.6 * u)));
            let (from, to) = if id == "larger" {
                (-5.0, -8.0)
            } else {
                (-8.0, -5.0)
            };
            let mark = poly(&[(5.5, from), (8.5, to), (11.5, from)], false);
            p.path(&mark, None, Some((c, 1.6 * u)));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_break_at_spaces_and_inside_long_words() {
        let wide = |t: &str| t.chars().count() as f32;
        assert_eq!(wrap("aa bb cc", 5.0, &wide), ["aa bb", "cc"]);
        assert_eq!(wrap("a\n\nb", 5.0, &wide), ["a", "", "b"]);
        assert_eq!(wrap("abcdefg hi", 3.0, &wide), ["abc", "def", "g", "hi"]);
    }

    #[test]
    fn the_time_of_day_in_both_ways() {
        assert_eq!(time_of_day(0, false), "12:00 AM");
        assert_eq!(time_of_day(9 * 60 + 48, false), "9:48 AM");
        assert_eq!(time_of_day(12 * 60 + 5, false), "12:05 PM");
        assert_eq!(time_of_day(23 * 60 + 59, false), "11:59 PM");
        assert_eq!(time_of_day(9 * 60 + 8, true), "09:08");
        assert_eq!(hms(3725.9), "1:02:05");
    }
}
