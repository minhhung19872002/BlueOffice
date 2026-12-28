//! The bar under the ribbon about an opened `.ppt`: what the file has and is not read, and
//! that the slides of a damaged file were found by searching it. The same words as the web
//! editor's bar (`packages/slide-editor/src/lostNotice.ts`), the look of BlueDoc's (`doc_r21`).

use super::SlideWindow;
use crate::slide_view::ViewMode;
use crate::{Input, Painter, Strings, TextMeasure, TextStyle};
use bo_render::Rgba;

/// The bar's state: closed by the user, and where it was laid out.
#[derive(Debug, Default)]
pub(super) struct LostBar {
    closed: bool,
    lines: Vec<String>,
    /// x, y, width, height (height 0: no bar).
    rect: [f32; 4],
    button: [f32; 4],
}

fn inside(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

/// What the bar says of `lost` (keys of `legacy.lost`).
fn lost_text(lost: &[&'static str], strings: &Strings) -> String {
    const RECOVERED: &str = "pptRecovered";
    let mut out = Vec::new();
    // The file is damaged: first, as it is about all slides.
    if lost.contains(&RECOVERED) {
        out.push(strings.get("legacy.lost.pptRecovered").to_owned());
    }
    let parts: Vec<String> = lost
        .iter()
        .filter(|k| **k != RECOVERED)
        .map(|k| strings.get(&format!("legacy.lost.{k}")).to_owned())
        .collect();
    if !parts.is_empty() {
        out.push(strings.fmt("legacy.lost.pptNotice", &[("parts", &parts.join(", "))]));
    }
    out.join(" ")
}

/// `text` in lines at most `room` wide.
fn wrap(text: &str, room: f32, width: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        if let Some(last) = lines.last_mut() {
            let longer = format!("{last} {word}");
            if width(&longer) <= room {
                *last = longer;
                continue;
            }
        }
        lines.push(word.to_owned());
    }
    lines
}

impl SlideWindow {
    /// Lay the bar out below `top`; its height, 0 when there is nothing to say.
    pub(super) fn layout_lost(&mut self, text: &dyn TextMeasure, top: f32) -> f32 {
        let lost = self.view.engine().lost();
        if self.lost.closed || lost.is_empty() || self.view.mode() == ViewMode::Reading {
            self.lost.rect = [0.0; 4];
            return 0.0;
        }
        let style = self.control_style();
        let label = text.measure(self.strings.get("security.dismiss"), style);
        let (bw, bh) = (label.0 + self.px(24.0), self.px(26.0));
        let w = self.size.0;
        let x = w - bw - self.px(12.0);
        let room = (x - self.px(28.0)).max(self.px(80.0));
        let say = lost_text(lost, &self.strings);
        self.lost.lines = wrap(&say, room, |s| text.measure(s, style).0);
        let h = (self.lost.lines.len() as f32 * label.1 + self.px(16.0))
            .max(self.px(40.0))
            .round();
        self.lost.rect = [0.0, top, w, h];
        self.lost.button = [x.round(), (top + (h - bh) / 2.0).round(), bw, bh];
        h
    }

    /// Presses on the bar: its button closes it, the rest of it does nothing.
    pub(super) fn lost_input(&mut self, input: &Input, text: &dyn TextMeasure) -> Option<bool> {
        let Input::Press { x, y, .. } = input else {
            return None;
        };
        if self.menu.is_some() || self.backstage.is_some() || !inside(self.lost.rect, *x, *y) {
            return None;
        }
        if !inside(self.lost.button, *x, *y) {
            return Some(false);
        }
        self.lost.closed = true;
        self.relayout(text);
        Some(true)
    }

    /// Paint the bar.
    pub(super) fn paint_lost(&self, p: &mut dyn Painter) {
        let [x, y, w, h] = self.lost.rect;
        if h <= 0.0 {
            return;
        }
        p.fill_rect(x, y, w, h, Rgba(0xFF, 0xF4, 0xCE, 255));
        p.fill_rect(x, y + h - 1.0, w, 1.0, Rgba(0xE1, 0xC8, 0x7A, 255));
        let ink = Rgba(0x26, 0x26, 0x26, 255);
        let style: TextStyle = self.control_style();
        let step = (h - self.px(16.0)) / self.lost.lines.len().max(1) as f32;
        let line = step.min(style.size * 1.5);
        let mut ty = y + (h - line * self.lost.lines.len() as f32) / 2.0;
        for l in &self.lost.lines {
            p.text(l, self.px(16.0), ty.round(), style, ink);
            ty += line;
        }
        let [bx, by, bw, bh] = self.lost.button;
        p.fill_rect(bx, by, bw, bh, Rgba(0x8A, 0x8A, 0x8A, 255));
        let face = Rgba(0xFD, 0xFD, 0xFD, 255);
        p.fill_rect(bx + 1.0, by + 1.0, bw - 2.0, bh - 2.0, face);
        let label = self.strings.get("security.dismiss");
        let lx = (bx + self.px(12.0)).round();
        let ly = (by + (bh - style.size * 1.33) / 2.0).round();
        p.text(label, lx, ly, style, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slide_view::SlideView;

    struct Em;
    impl TextMeasure for Em {
        fn measure(&self, text: &str, style: TextStyle) -> (f32, f32) {
            (
                text.chars().count() as f32 * style.size * 0.5,
                style.size * 1.33,
            )
        }
    }

    fn window(bytes: &[u8], name: &str) -> SlideWindow {
        let mut engine = bo_engine::Engine::with_bundled_fonts();
        engine.open(bytes, name).unwrap();
        let mut w = SlideWindow::new(SlideView::new(engine).unwrap(), "en-US", name);
        let (width, height) = (1600.0, 900.0);
        w.handle(Input::Resize { width, height }, &Em);
        w
    }

    /// A `.ppt` of the corpus; `damaged`: without its list of edits ([MS-PPT] §2.3.3
    /// UserEditAtom, type 0x0FF5, 28 bytes), so its slides can only be searched for.
    fn ppt(damaged: bool) -> Vec<u8> {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/corpus/slide/binary-ppt-01-shapes.ppt"
        );
        let mut bytes = std::fs::read(path).unwrap();
        if damaged {
            let head = [0xF5, 0x0F, 28, 0, 0, 0];
            let at = bytes.windows(6).position(|w| w == head).unwrap();
            bytes[at] = 0;
        }
        bytes
    }

    #[test]
    fn the_words_are_those_of_the_web_editor() {
        let s = Strings::load("en-US");
        let text = lost_text(&["media", "pptRecovered"], &s);
        assert!(text.starts_with("This file is damaged."), "{text}");
        assert!(text.contains("sound and video files"), "{text}");
        assert!(!lost_text(&["media"], &s).contains("damaged"));
        let lines = wrap("aa bb cc dd", 5.0, |s| s.len() as f32);
        assert_eq!(lines, ["aa bb", "cc dd"]);
    }

    #[test]
    fn a_whole_file_has_no_bar_and_a_closed_one_gives_the_room_back() {
        assert_eq!(window(&ppt(false), "a.ppt").lost.rect[3], 0.0);
        let mut w = window(&ppt(true), "a.ppt");
        assert!(w.view.engine().lost().contains(&"pptRecovered"));
        let [_, y, _, h] = w.lost.rect;
        assert!(y == w.ribbon.bottom() && h >= 40.0);
        let press = |x: f32, y: f32| Input::Press {
            x,
            y,
            count: 1,
            shift: false,
        };
        assert_eq!(w.lost_input(&press(20.0, y + 5.0), &Em), Some(false));
        assert_eq!(w.lost_input(&press(20.0, y + h + 5.0), &Em), None);
        let b = w.lost.button;
        assert_eq!(
            w.lost_input(&press(b[0] + 3.0, b[1] + 3.0), &Em),
            Some(true)
        );
        assert_eq!(w.lost.rect[3], 0.0);
    }
}
