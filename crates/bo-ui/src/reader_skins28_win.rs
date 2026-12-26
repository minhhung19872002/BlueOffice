//! BlueReader's Skins page (round 28, a child of `reader_window`): the mode (light, dark or as
//! Windows has it) from a list, and for the light mode a theme — the greys, white or one of our
//! own colours. Places measured on the reference at 125 %.
use super::dark9::{dark_ink, DARK};
use super::skins8::{OWN_SKIN, SKINS};
use super::{rounded, ReaderRequest, ReaderWindow};
use crate::editor_colors17::{Colors17, Picked};
use crate::editor_form8::circle;
use crate::{Input, Key, Painter, TextStyle};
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

/// The wheel of the free colour.
const WHEEL: [Rgba; 8] = [
    Rgba(236, 112, 99, 255),
    Rgba(240, 168, 84, 255),
    Rgba(236, 214, 92, 255),
    Rgba(150, 204, 100, 255),
    Rgba(90, 196, 176, 255),
    Rgba(92, 158, 226, 255),
    Rgba(140, 122, 222, 255),
    Rgba(214, 112, 190, 255),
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
    /// Round 29: the colour dialog, and it waits for a colour of the window ("Select…").
    colours: Option<Colors17>,
    picking: bool,
}

impl Skins28 {
    /// Whether the dialog of one's own colour is open.
    pub(super) fn colours_open31(&self) -> bool {
        self.colours.is_some()
    }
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
        if cmd == "bs.skin.own" {
            self.skins28.colours = Some(Colors17::new(self.prefs6.prefs.skin_own));
            return true;
        }
        let number = |prefix: &str| cmd.strip_prefix(prefix)?.parse::<usize>().ok();
        let light_only = self.profile.is_some();
        let p = &mut self.prefs6.prefs;
        if let Some(k) = number("bs.skinMode.").filter(|_| !light_only) {
            p.skin_system = k == 2;
            p.skin = if k == 1 { DARK } else { p.skin_light };
        } else if let Some(k) =
            number("bs.skin.").filter(|k| *k < SKINS.len() && !(light_only && *k == DARK))
        {
            if k == DARK {
                p.skin_system = false;
            } else {
                p.skin_light = k;
            }
            p.skin = k;
        } else {
            return false;
        }
        self.keep_skin29();
        true
    }

    /// Use the skin of the preferences and store them.
    fn keep_skin29(&mut self) {
        let k = self.prefs6.prefs.skin;
        self.follow_system28();
        if !self.prefs6.prefs.skin_system || self.profile.is_some() {
            self.apply_skin(k);
        }
        let text = self.prefs6.prefs.to_text();
        self.requests.push(ReaderRequest::SavePreferences(text));
    }

    /// Input while the colour dialog of the page is open; true when it is (round 29).
    pub(crate) fn skins29_input(&mut self, input: &Input) -> bool {
        let s = &mut self.skins28;
        let Some(d) = s.colours.as_mut() else {
            s.picking = false;
            return false;
        };
        if matches!(
            input,
            Input::Resize { .. } | Input::Scale(_) | Input::Maximized(_) | Input::Tick
        ) {
            return false;
        }
        if s.picking {
            match *input {
                Input::Press { x, y, .. } => {
                    self.requests.push(ReaderRequest::PickColour { x, y });
                }
                Input::Key(Key::Escape, _) => s.picking = false,
                _ => {}
            }
            return true;
        }
        match d.input(input) {
            Picked::Kept => {}
            Picked::Cancel => s.colours = None,
            Picked::Select => s.picking = true,
            Picked::Ok(c) => {
                s.colours = None;
                let p = &mut self.prefs6.prefs;
                p.skin_own = c;
                p.skin_light = OWN_SKIN;
                p.skin = OWN_SKIN;
                self.keep_skin29();
            }
        }
        true
    }

    /// The colour under the pointer the host read; false when the page did not ask.
    pub(crate) fn skins29_picked(&mut self, c: Option<[u8; 3]>) -> bool {
        let s = &mut self.skins28;
        let asked = std::mem::take(&mut s.picking);
        if let (true, Some(d), Some(c)) = (asked, s.colours.as_mut(), c) {
            d.pick(c);
        }
        asked
    }

    /// The colour dialog, over the File page.
    pub(crate) fn paint_skins29(&mut self, p: &mut dyn Painter) {
        if self.skins28.picking {
            return;
        }
        if let Some(mut d) = self.skins28.colours.take() {
            let (scale, accent) = (self.scale, self.theme.accent);
            d.paint(p, &|k| self.t(k), scale, accent, self.size);
            self.skins28.colours = Some(d);
        }
    }

    /// The colour dialog of Skins.
    pub(crate) fn skin_dialog31(&self) -> Option<&Colors17> {
        self.skins28.colours.as_ref()
    }

    /// The colour theme `k` of `bs.skin.` stands for, where it is one, and whether it is on.
    pub(crate) fn skin_colour31(&self, k: &str) -> (Option<[u8; 3]>, bool) {
        let now = self.prefs6.prefs.skin_light;
        let k = k.parse().unwrap_or(OWN_SKIN);
        let c = COLOURS.iter().find(|c| c.0 == k);
        (c.map(|c| [c.1 .0, c.1 .1, c.1 .2]), now == k)
    }

    /// Paint the page right of the File column.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn paint_skins28(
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
        // BlueEditor has the light mode only: its themes stand where the modes do.
        let modes = self.profile.is_none();
        let up = if modes { 0.0 } else { 145.0 };
        let y = |v: f32| top + q(v - 94.0 - if v > 600.0 { up } else { 0.0 });
        let x = mx + q(27.0);
        let accent = self.theme.accent;
        let title = style(26.0);
        let head = self.t("pdfSkins.title");
        p.text(&head, mx - q(1.0), mid(title, y(134.0)), title, MUTED);
        for (key, yc) in [
            ("pdfRound28.currentMode", 190.0),
            ("pdfRound28.selectMode", 470.0),
        ] {
            if !modes && yc > 400.0 {
                continue;
            }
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
            // Any colour: a wheel, or the colour picked with the wheel round it.
            #[allow(clippy::cast_precision_loss)]
            let (cx, cy, r) = (
                x + q(174.0 + 73.0 * COLOURS.len() as f32),
                y(717.0),
                q(21.0),
            );
            p.raw_colours(true);
            for (i, c) in WHEEL.iter().enumerate() {
                #[allow(clippy::cast_precision_loss)]
                let turn = |n: usize| std::f32::consts::TAU * n as f32 / WHEEL.len() as f32;
                let at = |n: usize, r: f32| (cx + r * turn(n).sin(), cy - r * turn(n).cos());
                let ((ax, ay), (bx, by)) = (at(i, r), at(i + 1, r));
                // The arc between them (an eighth of a turn) as one curve.
                let k = 0.265_2 * r;
                let (s0, c0) = turn(i).sin_cos();
                let (s1, c1) = turn(i + 1).sin_cos();
                let wedge = [
                    PathSeg::M(cx, cy),
                    PathSeg::L(ax, ay),
                    PathSeg::C(ax + k * c0, ay + k * s0, bx - k * c1, by - k * s1, bx, by),
                    PathSeg::Z,
                ];
                p.path(&wedge, Some(*c), None);
            }
            let own = self.prefs6.prefs.skin_own;
            let mine = light == OWN_SKIN;
            let core = if mine {
                Rgba(own[0], own[1], own[2], 255)
            } else {
                WHITE
            };
            p.path(
                &circle(cx, cy, r * if mine { 0.72 } else { 0.38 }),
                Some(core),
                None,
            );
            p.raw_colours(false);
            hits.push(([cx - r, cy - r, 2.0 * r, 2.0 * r], "bs.skin.own".into()));
        }
        if !modes {
            return;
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
        let look = self.look;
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
    fn a_colour_of_ones_own_is_picked_used_and_kept() {
        let mut w = window();
        assert!(w.skins28_command("bs.skin.own"));
        assert!(w.skins29_input(&Input::Text('x'.to_string())));
        if let Some(d) = w.skins28.colours.as_mut() {
            d.new = [200, 0, 0];
        }
        w.skins29_input(&Input::Key(Key::Enter, crate::Mods::default()));
        assert!(w.skins28.colours.is_none());
        assert_eq!(w.prefs6.prefs.skin_own, [200, 0, 0]);
        assert_eq!(w.look.chrome, Rgba(252, 238, 238, 255));
        let mut other = window();
        other.set_preferences(&w.preferences());
        assert_eq!(other.look.chrome, w.look.chrome);
        // The dark mode keeps it for later.
        w.skins28_command("bs.skinMode.1");
        w.skins28_command("bs.skinMode.0");
        assert_eq!(w.prefs6.prefs.skin, OWN_SKIN);
    }

    #[test]
    fn every_colour_dot_is_a_skin_of_its_own() {
        for (k, _) in COLOURS {
            assert!(SKINS[k].1.is_some(), "{k}");
        }
        assert_eq!(SKINS.len(), 11);
    }
}
