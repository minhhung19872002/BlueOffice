//! Keyboard access to the native ribbon (round 25).
use super::DocWindow;
use crate::ribbon::{KeyTipTarget, RibbonHit};
use crate::{Input, Key, Mods, Painter, TextMeasure, TextStyle};
use bo_render::Rgba;
use unicode_normalization::UnicodeNormalization;

#[path = "doc_keytips25.rs"]
mod measured;

#[cfg(test)]
#[path = "doc_r25_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Tabs,
    Items,
}

#[derive(Default)]
pub(super) struct R25 {
    level: Option<Level>,
    prefix: String,
    focus: usize,
    opened_auto: bool,
    opened_peek: bool,
}

/// Keys that can begin ribbon access before an outline view handles document input.
pub(super) fn is_trigger(input: &Input) -> bool {
    matches!(input, Input::Key(Key::F(10), m) if *m == Mods::default())
        || matches!(
            input,
            Input::Key(
                Key::Letter('h' | 'n' | 'g' | 'p' | 's' | 'm' | 'r' | 'w' | 'j' | 'u' | 'y'),
                Mods {
                    alt: true,
                    ctrl: false,
                    shift: false
                }
            )
        )
}

/// Stable, prefix-free codes. Y and Z start overflow codes; ZY and ZZ extend large scopes.
fn assign(scope: &str, targets: &[KeyTipTarget]) -> Vec<String> {
    fn take(code: &str, used: &mut std::collections::HashSet<String>) -> bool {
        if used
            .iter()
            .any(|existing| existing.starts_with(code) || code.starts_with(existing))
        {
            return false;
        }
        used.insert(code.to_owned())
    }
    let mut codes = vec![String::new(); targets.len()];
    let mut used = std::collections::HashSet::new();
    for (i, target) in targets.iter().enumerate() {
        let fixed = if scope == "tabs" {
            match target.id.as_str() {
                "file" => Some("F"),
                "ribbon.tabs.home" => Some("H"),
                "ribbon.tabs.insert" => Some("N"),
                "ribbon.tabs.design" => Some("G"),
                "ribbon.tabs.layout" => Some("P"),
                "ribbon.tabs.references" => Some("S"),
                "ribbon.tabs.mailings" => Some("M"),
                "ribbon.tabs.review" => Some("R"),
                "ribbon.tabs.view" => Some("W"),
                "ribbon.tabs.tableDesign" => Some("JT"),
                "ribbon.tabs.tableLayout" => Some("JL"),
                "ribbon.tabs.pictureFormat" => Some("JP"),
                "ribbon.tabs.shapeFormat" => Some("JD"),
                "ribbon.tabs.headerFooter" => Some("JH"),
                "ribbon.tabs.equation" => Some("JE"),
                "docR3.tabOutlining" => Some("U"),
                "doc17.tabImmersive" => Some("Y3"),
                _ => None,
            }
        } else {
            measured::fixed(scope, &target.id)
        };
        if let Some(code) = fixed.filter(|code| take(code, &mut used)) {
            codes[i] = code.to_owned();
        }
    }
    for (i, target) in targets.iter().enumerate() {
        if !codes[i].is_empty() {
            continue;
        }
        let normalized = target.label.replace(['đ', 'Đ'], "D");
        let candidates = normalized.nfkd().filter_map(|c| {
            let c = c.to_ascii_uppercase();
            (c.is_ascii_alphanumeric() && !matches!(c, 'Y' | 'Z')).then_some(c)
        });
        if let Some(c) = candidates
            .chain('A'..='X')
            .find(|c| take(&c.to_string(), &mut used))
        {
            codes[i] = c.to_string();
            continue;
        }
        let short = ('0'..='9')
            .chain('A'..='Z')
            .map(|c| format!("Y{c}"))
            .chain(('0'..='9').chain('A'..='X').map(|c| format!("Z{c}")));
        let long = ["ZY", "ZZ"].into_iter().flat_map(|prefix| {
            ('0'..='9')
                .chain('A'..='Z')
                .map(move |c| format!("{prefix}{c}"))
        });
        if let Some(code) = short.chain(long).find(|code| take(code, &mut used)) {
            codes[i] = code;
        }
    }
    codes
}

impl DocWindow {
    fn r25_targets(&self) -> Vec<KeyTipTarget> {
        self.ribbon.keytip_targets(
            self.r25.level == Some(Level::Tabs),
            &self.strings,
            self.view.format(),
            &self.styles,
        )
    }

    fn r25_codes(&self, targets: &[KeyTipTarget]) -> Vec<String> {
        let scope = if self.r25.level == Some(Level::Tabs) {
            "tabs"
        } else {
            self.ribbon.active_label()
        };
        assign(scope, targets)
    }

    pub(super) fn r25_active(&self) -> bool {
        self.r25.level.is_some()
    }

    /// Round 28: F6 into the ribbon puts the keyboard focus on the active tab (the
    /// reference frames the tab it shows, not File).
    pub(super) fn r25_focus_active_tab(&mut self) {
        if self.r25.level != Some(Level::Tabs) {
            return;
        }
        let active = self.ribbon.active();
        if let Some(i) = self
            .r25_targets()
            .iter()
            .position(|t| t.hit == RibbonHit::Tab(active))
        {
            self.r25.focus = i;
        }
    }

    /// Round 28: the target the keyboard focus is on (tests).
    #[cfg(test)]
    pub(super) fn r25_focused_hit(&self) -> Option<RibbonHit> {
        self.r25_targets().get(self.r25.focus).map(|t| t.hit)
    }

    fn r25_finish(&mut self) {
        if self.r25.opened_auto {
            self.r24.auto_shown = false;
        }
        if self.r25.opened_peek {
            self.ribbon.set_peek(false);
        }
        *self.r25 = R25::default();
    }

    fn r25_start(&mut self) -> bool {
        if self.read_mode.is_some() || self.r4.focus {
            return false;
        }
        self.r25.opened_auto = self.r24.auto_hide && !self.r24.auto_shown;
        if self.r25.opened_auto {
            self.r24.auto_shown = true;
        }
        self.r25.opened_peek = self.ribbon.collapsed() && !self.ribbon.peek();
        self.r25.level = Some(Level::Tabs);
        self.r25.focus = 0;
        true
    }

    pub(super) fn r25_input(&mut self, input: &Input, measure: &dyn TextMeasure) -> Option<bool> {
        let plain = Mods::default();
        if matches!(input, Input::Key(Key::F(10), m) if *m == plain) {
            if self.r25_active() {
                self.r25_finish();
            } else if !self.r25_start() {
                return None;
            }
            return Some(true);
        }
        if !self.r25_active() && is_trigger(input) {
            if let Input::Key(Key::Letter(c), _) = input {
                if self.r25_start() {
                    self.r25_type(*c, measure);
                    return Some(true);
                }
            }
        }
        let level = self.r25.level?;
        match input {
            Input::Key(Key::Escape, _) => {
                if !self.r25.prefix.is_empty() {
                    self.r25.prefix.clear();
                } else if level == Level::Items {
                    if self.r25.opened_peek {
                        self.ribbon.set_peek(false);
                    }
                    self.r25.level = Some(Level::Tabs);
                    self.r25.focus = 0;
                } else {
                    self.r25_finish();
                }
                Some(true)
            }
            Input::Key(Key::Backspace, _) => {
                self.r25.prefix.pop();
                Some(true)
            }
            Input::Key(k @ (Key::Left | Key::Up | Key::Right | Key::Down | Key::Tab), mods) => {
                let n = self.r25_targets().len();
                if n > 0 {
                    let back = matches!(k, Key::Left | Key::Up) || (*k == Key::Tab && mods.shift);
                    self.r25.focus = if back {
                        (self.r25.focus + n - 1) % n
                    } else {
                        (self.r25.focus + 1) % n
                    };
                    self.r25.prefix.clear();
                }
                Some(true)
            }
            Input::Key(Key::Enter, _) => {
                if let Some(target) = self.r25_targets().get(self.r25.focus) {
                    self.r25_activate(target.hit, level, measure);
                }
                Some(true)
            }
            Input::Text(text) => {
                for c in text.chars().filter(char::is_ascii_alphanumeric) {
                    self.r25_type(c, measure);
                }
                Some(true)
            }
            Input::Key(Key::Letter(c), mods) if !mods.ctrl => {
                self.r25_type(*c, measure);
                Some(true)
            }
            Input::Press { x, y, .. }
                if *y >= self.ribbon.top()
                    && *y < self.ribbon.bottom()
                    && *x >= 0.0
                    && *x < self.size.0 =>
            {
                // A pointer click on the revealed ribbon should still reach its control.
                self.r25.opened_auto = false;
                self.r25.opened_peek = false;
                self.r25_finish();
                None
            }
            Input::Press { .. } | Input::Wheel(_) | Input::Context { .. } | Input::Leave => {
                self.r25_finish();
                None
            }
            Input::Key(..) => Some(false),
            _ => None,
        }
    }

    fn r25_type(&mut self, c: char, measure: &dyn TextMeasure) {
        let Some(level) = self.r25.level else {
            return;
        };
        if !c.is_ascii_alphanumeric() {
            return;
        }
        self.r25.prefix.push(c.to_ascii_uppercase());
        let targets = self.r25_targets();
        let codes = self.r25_codes(&targets);
        if let Some(i) = codes.iter().position(|code| *code == self.r25.prefix) {
            self.r25_activate(targets[i].hit, level, measure);
        } else if !codes.iter().any(|code| code.starts_with(&self.r25.prefix)) {
            self.r25.prefix.clear();
        }
    }

    fn r25_activate(&mut self, hit: RibbonHit, level: Level, measure: &dyn TextMeasure) {
        let Some([x, y, w, h]) = self.ribbon.rect_of(hit) else {
            return;
        };
        // Use the regular pointer route so split buttons, galleries and menus behave alike.
        self.r25.level = None;
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        self.handle(
            Input::Press {
                x,
                y,
                count: 1,
                shift: false,
            },
            measure,
        );
        self.handle(Input::Release { x, y }, measure);
        match hit {
            RibbonHit::Tab(_) => {
                self.r25.level = Some(Level::Items);
                self.r25.prefix.clear();
                self.r25.focus = 0;
            }
            RibbonHit::ScrollLeft
            | RibbonHit::ScrollRight
            | RibbonHit::TabScrollLeft
            | RibbonHit::TabScrollRight => {
                self.r25.level = Some(level);
                self.r25.prefix.clear();
                self.r25.focus = 0;
            }
            _ => {
                // Ribbon commands with a popup keep the overlay visible until the popup closes.
                if self.menu.is_some() || self.r22.gallery.is_some() {
                    self.r24_close_after_popup();
                    self.r25.opened_auto = false;
                    self.r25.opened_peek = false;
                }
                self.r25_finish();
            }
        }
    }

    pub(super) fn r25_paint(&self, p: &mut dyn Painter) {
        if !self.r25_active() {
            return;
        }
        let targets = self.r25_targets();
        let codes = self.r25_codes(&targets);
        let style = TextStyle {
            size: (11.0 * self.scale).round(),
            bold: false,
        };
        for (i, (target, code)) in targets.iter().zip(codes).enumerate() {
            if !code.starts_with(&self.r25.prefix) {
                continue;
            }
            let [x, y, w, h] = target.rect;
            if i == self.r25.focus {
                let k = (2.0 * self.scale).max(1.0);
                let c = self.theme.accent_strong;
                p.fill_rect(x, y, w, k, c);
                p.fill_rect(x, y + h - k, w, k, c);
                p.fill_rect(x, y, k, h, c);
                p.fill_rect(x + w - k, y, k, h, c);
            }
            let bw = ((8.0 + 7.0 * code.len() as f32) * self.scale).round();
            let bh = (16.0 * self.scale).round();
            let bx = (x + w / 2.0 - bw / 2.0)
                .round()
                .clamp(0.0, (self.size.0 - bw).max(0.0));
            let by = (y + h - bh / 2.0).round();
            p.fill_rect(bx, by, bw, bh, Rgba(64, 64, 64, 255));
            p.text(
                &code,
                bx + (4.0 * self.scale).round(),
                by + (bh - style.size * 1.33) / 2.0,
                style,
                Rgba(255, 255, 255, 255),
            );
        }
    }
}
