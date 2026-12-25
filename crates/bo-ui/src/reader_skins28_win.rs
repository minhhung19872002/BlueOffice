//! BlueReader's Skins page (round 28, a child of `reader_window`): the mode (light, dark or as
//! Windows has it) from a list, and for the light mode a theme — the greys, white or one of our
//! own colours. Places measured on the reference at 125 %.
use super::dark9::{dark_ink, DARK};
use super::skins8::{skin_look, SKINS};
use super::{rounded, ReaderRequest, ReaderWindow};
use crate::editor_form8::circle;
use crate::{Painter, TextStyle};
use bo_render::{PathSeg, Rgba};

const TEXT: Rgba = Rgba(0x22, 0x22, 0x22, 255);
const MUTED: Rgba = Rgba(0x70, 0x70, 0x70, 255);
const FRAME: Rgba = Rgba(150, 156, 170, 255);
const WHITE: Rgba = Rgba(255, 255, 255, 255);

/// First of the skins offered as colours, and the colour of each one's dot.
const COLOURS: [(usize, Rgba); 8] = [
    (2, Rgba(74, 128, 196, 255)),
    (4, Rgba(43, 138, 138, 255)),
    (5, Rgba(74, 140, 82, 255)),
    (6, Rgba(178, 134, 40, 255)),
    (7, Rgba(196, 102, 74, 255)),
    (8, Rgba(186, 84, 122, 255)),
    (9, Rgba(128, 100, 180, 255)),
    (10, Rgba(98, 112, 132, 255)),
];

const MODES: [&str; 3] = [
    "pdfSkins.light",
    "pdfSkins.dark",
    "pdfRound28.systemSetting",
];

/// State of the page.
#[derive(Debug, Default)]
pub(crate) struct Skins28 {
    /// Windows shows apps dark.
    system_dark: bool,
    /// The list of modes is open.
    open: bool,
}

impl ReaderWindow {
    fn mode28(&self) -> usize {
        let p = &self.prefs6.prefs;
        if p.skin_system {
            2
        } else {
            usize::from(p.skin == DARK)
        }
    }

    /// Whether Windows shows apps dark (host); `true` when the window changes with it.
    pub fn set_system_dark(&mut self, dark: bool) -> bool {
        self.skins28.system_dark = dark;
        let before = self.prefs6.prefs.skin;
        self.follow_system28();
        before != self.prefs6.prefs.skin
    }

    /// With "Use system setting" the skin is Windows' choice.
    pub(super) fn follow_system28(&mut self) {
        let p = &mut self.prefs6.prefs;
        if p.skin_system && self.profile.is_none() {
            p.skin = if self.skins28.system_dark {
                DARK
            } else {
                p.skin_light
            };
            let k = p.skin;
            self.apply_skin(k);
        }
    }

    /// Commands of the page; `true` when handled.
    pub(super) fn skins28_command(&mut self, cmd: &str) -> bool {
        if cmd == "bs.skinMode" {
            self.skins28.open = !self.skins28.open;
            return true;
        }
        self.skins28.open = false;
        let number = |prefix: &str| cmd.strip_prefix(prefix)?.parse::<usize>().ok();
        let p = &mut self.prefs6.prefs;
        if let Some(k) = number("bs.skinMode.") {
            p.skin_system = k == 2;
            p.skin = if k == 1 { DARK } else { p.skin_light };
        } else if let Some(k) = number("bs.skin.").filter(|k| *k < SKINS.len()) {
            if k == DARK {
                p.skin_system = false;
            } else {
                p.skin_light = k;
            }
            p.skin = k;
        } else {
            return false;
        }
        let k = p.skin;
        self.follow_system28();
        if !self.prefs6.prefs.skin_system {
            self.apply_skin(k);
        }
        let text = self.prefs6.prefs.to_text();
        self.requests.push(ReaderRequest::SavePreferences(text));
        true
    }

    /// Paint the page right of the File column.
    #[allow(clippy::too_many_lines)]
    pub(super) fn paint_skins28(
        &mut self,
        p: &mut dyn Painter,
        mx: f32,
        top: f32,
        hits: &mut Vec<([f32; 4], String)>,
    ) {
        let sc = self.scale;
        let q = |v: f32| (v / 1.25 * sc).round();
        let style = |s: f32| TextStyle {
            size: s / 1.375 * sc,
            bold: false,
        };
        let (item, small) = (style(17.0), style(15.0));
        let mid = |st: TextStyle, yc: f32| (yc - st.size * 1.33 / 2.0).round();
        let y = |v: f32| top + q(v - 94.0);
        let x = mx + q(27.0);
        let accent = self.theme.accent;
        let title = style(26.0);
        let head = self.t("pdfSkins.title");
        p.text(&head, mx - q(1.0), mid(title, y(134.0)), title, MUTED);
        for (key, yc) in [
            ("pdfRound28.currentMode", 190.0),
            ("pdfRound28.selectMode", 470.0),
        ] {
            p.text(&self.t(key), x, mid(item, y(yc)), item, TEXT);
        }
        self.preview28(p, [x, y(223.0), q(288.0), q(164.0)]);
        let mode = self.mode28();
        // Themes of the light mode.
        if mode != 1 {
            let label = self.t("pdfRound28.lightTheme");
            p.text(&label, x, mid(item, y(615.0)), item, TEXT);
            let light = self.prefs6.prefs.skin_light;
            let first = COLOURS[0].0;
            for (cx, cy, k, key) in [
                (x, y(660.0), 0, "pdfRound28.lightGrey"),
                (x + q(153.0), y(660.0), 1, "pdfRound28.white"),
                (x, y(718.0), first, "pdfRound28.colourful"),
            ] {
                let on = if k == first { light >= 2 } else { light == k };
                let (rx, r) = (cx + q(8.0), q(8.0));
                let edge = if on { accent } else { FRAME };
                p.path(&circle(rx, cy, r), Some(WHITE), Some((edge, 1.0)));
                if on {
                    p.path(&circle(rx, cy, r * 0.5), Some(accent), None);
                }
                p.text(&self.t(key), cx + q(20.0), mid(small, cy), small, TEXT);
                let hit = [cx, cy - q(16.0), q(120.0), q(32.0)];
                // "Colorful" keeps the colour it has.
                let to = if k == first { light.max(first) } else { k };
                hits.push((hit, format!("bs.skin.{to}")));
            }
            for (i, (k, c)) in COLOURS.iter().enumerate() {
                let (cx, cy, r) = (x + q(174.0 + 73.0 * i as f32), y(717.0), q(21.0));
                p.raw_colours(true);
                p.path(&circle(cx, cy, r), Some(*c), None);
                if light == *k {
                    p.path(
                        &[
                            PathSeg::M(cx - q(9.0), cy),
                            PathSeg::L(cx - q(3.0), cy + q(6.0)),
                            PathSeg::L(cx + q(9.0), cy - q(6.0)),
                        ],
                        None,
                        Some((WHITE, q(2.0).max(1.5))),
                    );
                }
                p.raw_colours(false);
                hits.push(([cx - r, cy - r, 2.0 * r, 2.0 * r], format!("bs.skin.{k}")));
            }
        }
        // The list of modes, open over the rest.
        let r = [x, y(503.0), q(288.0), q(29.0)];
        p.path(
            &rounded(r[0], r[1], r[2], r[3], q(3.0)),
            Some(WHITE),
            Some((FRAME, 1.0)),
        );
        let ty = mid(small, r[1] + r[3] / 2.0);
        p.text(&self.t(MODES[mode]), r[0] + q(5.0), ty, small, TEXT);
        let (ax, ay, a) = (r[0] + r[2] - q(13.0), r[1] + r[3] / 2.0, q(4.5));
        p.path(
            &[
                PathSeg::M(ax - a, ay - a / 2.0),
                PathSeg::L(ax + a, ay - a / 2.0),
                PathSeg::L(ax, ay + a / 2.0),
                PathSeg::Z,
            ],
            Some(TEXT),
            None,
        );
        hits.push((r, "bs.skinMode".into()));
        if self.skins28.open {
            let h = q(28.0);
            let list = [r[0], r[1] + r[3] + 1.0, r[2], 3.0 * h + 2.0];
            p.fill_rect(list[0], list[1], list[2], list[3], FRAME);
            p.fill_rect(
                list[0] + 1.0,
                list[1] + 1.0,
                list[2] - 2.0,
                list[3] - 2.0,
                WHITE,
            );
            for (k, key) in MODES.iter().enumerate() {
                let row = [r[0] + 1.0, list[1] + 1.0 + h * k as f32, r[2] - 2.0, h];
                if k == mode {
                    let band = Rgba(228, 231, 240, 255);
                    p.fill_rect(row[0], row[1], row[2], row[3], band);
                }
                let ty = mid(small, row[1] + h / 2.0);
                p.text(&self.t(key), row[0] + q(5.0), ty, small, TEXT);
                // Before what lies under the list.
                hits.insert(0, (row, format!("bs.skinMode.{k}")));
            }
        }
    }

    /// A small window in the colours of the skin in use.
    fn preview28(&self, p: &mut dyn Painter, r: [f32; 4]) {
        let sc = self.scale;
        let q = |v: f32| (v / 1.25 * sc).round();
        let k = self.prefs6.prefs.skin;
        let look = skin_look(k);
        let ink = |c: Rgba| if k == DARK { dark_ink(c) } else { c };
        let (edge, chrome, nav, canvas) = (
            ink(look.edge),
            ink(look.chrome),
            ink(look.nav_bg),
            ink(look.canvas),
        );
        let bar = ink(look.pressed);
        // The colours are the skin's own whatever skin paints the page.
        p.raw_colours(true);
        p.fill_rect(r[0], r[1], r[2], r[3], edge);
        let (x, y, w) = (r[0] + 1.0, r[1] + 1.0, r[2] - 2.0);
        p.fill_rect(x, y, w, q(58.0), chrome);
        p.fill_rect(x + q(10.0), y + q(9.0), q(14.0), q(14.0), self.theme.accent);
        for i in 0..4 {
            let i = i as f32;
            p.fill_rect(x + q(38.0 + 24.0 * i), y + q(9.0), q(14.0), q(14.0), bar);
            p.fill_rect(x + q(12.0 + 62.0 * i), y + q(38.0), q(44.0), q(7.0), bar);
        }
        let below = y + q(58.0) + 1.0;
        let h = r[1] + r[3] - 1.0 - below;
        p.fill_rect(x, below, q(26.0), h, nav);
        p.fill_rect(x + q(26.0), below, w - q(26.0), h, canvas);
        p.fill_rect(x + q(80.0), below + q(12.0), q(150.0), h - q(12.0), WHITE);
        for i in 0..5 {
            let ly = below + q(26.0 + 14.0 * i as f32);
            p.fill_rect(x + q(96.0), ly, q(118.0), q(4.0), Rgba(205, 209, 218, 255));
        }
        p.raw_colours(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader_tests::Fixed;
    use crate::Input;

    fn window() -> ReaderWindow {
        let mut w = ReaderWindow::new("en-US");
        w.handle(Input::Scale(1.25), &Fixed);
        let (width, height) = (1500.0, 1102.0);
        w.handle(Input::Resize { width, height }, &Fixed);
        w
    }

    #[test]
    fn the_mode_and_the_light_theme_are_chosen_apart() {
        let mut w = window();
        assert!(w.skins28_command("bs.skin.5"));
        assert_eq!((w.mode28(), w.prefs6.prefs.skin), (0, 5));
        w.skins28_command("bs.skinMode.1");
        assert!(w.dark_skin());
        // Back to light: the colour it had.
        w.skins28_command("bs.skinMode.0");
        assert_eq!(w.prefs6.prefs.skin, 5);
        assert!(!w.skins28_command("bs.shareMail"));
    }

    #[test]
    fn the_system_setting_is_followed_and_kept() {
        let mut w = window();
        w.skins28_command("bs.skin.1");
        w.skins28_command("bs.skinMode.2");
        assert!(!w.dark_skin());
        assert!(w.set_system_dark(true));
        assert!(w.dark_skin());
        assert!(!w.set_system_dark(true), "nothing new");
        let mut other = window();
        other.set_system_dark(false);
        other.set_preferences(&w.preferences());
        assert_eq!((other.mode28(), other.prefs6.prefs.skin), (2, 1));
        // Preferences of earlier versions name the skin only.
        other.set_preferences("skin=2\n");
        assert_eq!((other.mode28(), other.prefs6.prefs.skin_light), (0, 2));
        other.set_preferences("skin=3\n");
        assert_eq!((other.mode28(), other.prefs6.prefs.skin_light), (1, 0));
    }

    #[test]
    fn every_colour_dot_is_a_skin_of_its_own() {
        for (k, _) in COLOURS {
            assert!(SKINS[k].1.is_some(), "{k}");
        }
        assert_eq!(SKINS.len(), 11);
    }
}
