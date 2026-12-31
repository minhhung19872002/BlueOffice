//! Presenter View's input (round 28 of the slide series): its buttons, the divider, the
//! wheel over the notes and the lists of the pen, Display Settings and More buttons.
//! Whatever is not Presenter View's own goes on to the show.
use super::{MenuKind, SlideWindow, TOOLTIP_TICKS};
use crate::popup::{Choice, MenuItem};
use crate::slide_view::presenter::{PresenterHit, PresenterTexts};
use crate::slide_view::show_tools::Pointer;
use crate::strings::Strings;
use crate::{Input, TextMeasure, TextStyle};

/// The pen button's list: (command, label key, fallback, a separator before it).
const PENS: [(&str, &str, &str, bool); 7] = [
    ("arrow", "slideR10.show.arrow", "Arrow", false),
    ("laser", "slideR10.show.laser", "Laser Pointer", false),
    ("pen", "slideR10.show.pen", "Pen", false),
    (
        "highlighter",
        "slideR10.show.highlighter",
        "Highlighter",
        false,
    ),
    ("eraser", "slideR10.show.eraser", "Eraser", true),
    (
        "eraseAll",
        "slideR10.show.eraseAll",
        "Erase All Ink on Slide",
        false,
    ),
    ("sub:ink", "slideR22.show.ink", "Ink Color", true),
];

/// Presenter View's texts in `locale`.
pub(super) fn texts(strings: &Strings, locale: &str) -> PresenterTexts {
    PresenterTexts {
        next: strings.get("presenterView.nextSlide").to_owned(),
        no_notes: strings.get("presenterView.noNotes").to_owned(),
        head: [
            strings.get("presenterView.showTaskbar").to_uppercase(),
            strings.get("presenterView.displaySettings").to_uppercase(),
            strings.get("presenterView.endShow").to_uppercase(),
        ],
        clock24: locale.starts_with("vi"),
    }
}

impl SlideWindow {
    /// How many displays the computer has (Use Presenter View needs a second one).
    pub fn set_displays(&mut self, count: usize) {
        self.displays = count;
    }

    /// Input of Presenter View; `None` lets the show handle it.
    pub(super) fn presenter_input(
        &mut self,
        input: &Input,
        text: &dyn TextMeasure,
    ) -> Option<bool> {
        if matches!(
            input,
            Input::Press { .. } | Input::Key(..) | Input::Text(_) | Input::Leave
        ) {
            self.tooltip = None;
            self.rest = 0;
        }
        if self.menu.is_some() || !self.view.presenter() || self.view.show_overview().is_some() {
            return None;
        }
        match *input {
            Input::Press { x, y, .. } => match self.view.presenter_hit(x, y) {
                PresenterHit::Slide => None,
                PresenterHit::Button(id) => Some(self.presenter_button(id, (x, y), text)),
                PresenterHit::Divider => {
                    self.view.presenter_hold(true);
                    Some(false)
                }
                PresenterHit::Notes | PresenterHit::Ground => Some(false),
            },
            Input::Drag { x, .. } => self.view.presenter_drag(x),
            Input::Release { .. } => self.view.presenter_hold(false).then_some(true),
            Input::Move { x, y } => {
                let hit = self.view.presenter_hit(x, y);
                if !self.view.presenter_hover(Some(hit)) {
                    return None;
                }
                self.tooltip = None;
                self.rest = 0;
                // The show follows the pointer too (laser, magnifier).
                self.view.handle(input.clone());
                Some(true)
            }
            Input::Wheel(dy) if self.view.presenter_over_notes() => {
                Some(self.view.presenter_scroll(dy))
            }
            Input::Leave => {
                self.view.presenter_hover(None);
                None
            }
            _ => None,
        }
    }

    /// Time passes: a button the pointer rests on shows what it does.
    pub(super) fn presenter_tick(&mut self, text: &dyn TextMeasure) -> bool {
        let Some((id, r)) = self
            .view
            .presenter_hovered()
            .filter(|_| self.menu.is_none())
        else {
            return false;
        };
        self.rest += 1;
        if self.rest != TOOLTIP_TICKS {
            return false;
        }
        let key = match id {
            "pause" if self.view.presenter_paused() => "resume",
            // These say it on the button.
            "taskbar" | "display" | "end" => return false,
            _ => id,
        };
        let label = self
            .strings
            .get(&format!("presenterView.tip.{key}"))
            .to_owned();
        let size = (12.0 * self.scale).round();
        let (w, _) = text.measure(&label, TextStyle { size, bold: false });
        // Under the button, or over it at the bottom of the screen.
        let mut anchor = r;
        if r[1] + r[3] + 40.0 * self.scale > self.size.1 {
            anchor[1] = r[1] - 40.0 * self.scale;
            anchor[3] = 0.0;
        }
        self.tooltip = Some((label, w, anchor));
        true
    }

    fn presenter_button(
        &mut self,
        id: &'static str,
        (x, y): (f32, f32),
        text: &dyn TextMeasure,
    ) -> bool {
        match id {
            "taskbar" => {
                self.show_windowed = !self.show_windowed;
                let full = !self.show_windowed;
                self.requests.push(crate::Request::FullScreen(full));
                true
            }
            "pause" | "restart" => {
                self.view.presenter_timer(id == "restart");
                true
            }
            "larger" => self.view.presenter_notes_size(1),
            "smaller" => self.view.presenter_notes_size(-1),
            "magnify" if self.view.show_magnify().is_some() => self.view.cancel_magnify(),
            "black" if self.view.show_tools().screen.is_some() => self.view.show_unblank(),
            "more" => self.open_show_menu(x, y, text),
            "pen" => self.open_pens((x, y), text),
            "display" => {
                let item = |label: String, command: &str, dim: bool| MenuItem {
                    label,
                    choice: Choice::Command(command.to_owned()),
                    checked: false,
                    dim,
                };
                let swap = self.t("presenterView.swap", "Swap Presenter View and Slide Show");
                let same = self.t("presenterView.duplicate", "Duplicate Slide Show");
                // One display has nothing to swap with (dimmed, as the reference).
                let items = vec![
                    item(swap, "shw:swap", !self.view.has_audience()),
                    item(same, "shw:presenter", false),
                ];
                self.open_show_list(items, Vec::new(), (x, y), text)
            }
            // previous, next, all, magnify, black, end
            _ => self.choose(Choice::Command(format!("shw:{id}"))),
        }
    }

    fn open_pens(&mut self, at: (f32, f32), text: &dyn TextMeasure) -> bool {
        let tools = self.view.show_tools();
        let pointer = tools.pointer;
        let has_ink = self
            .view
            .show_slide()
            .and_then(|i| tools.strokes.get(&i))
            .is_some_and(|s| !s.is_empty());
        let mut separators = Vec::new();
        let items = PENS
            .iter()
            .enumerate()
            .map(|(i, (id, key, fallback, sep))| {
                if *sep {
                    separators.push(i);
                }
                MenuItem {
                    label: self.t(key, fallback).replace('&', "&&"),
                    choice: Choice::Command(match id.strip_prefix("sub:") {
                        Some(s) => format!("shwsub:{s}"),
                        None => format!("shw:{id}"),
                    }),
                    checked: match *id {
                        "arrow" => pointer == Pointer::Arrow,
                        "laser" => pointer == Pointer::Laser,
                        "pen" => pointer == Pointer::Pen,
                        "highlighter" => pointer == Pointer::Highlighter,
                        "eraser" => pointer == Pointer::Eraser,
                        _ => false,
                    },
                    dim: *id == "eraseAll" && !has_ink,
                }
            })
            .collect();
        self.open_show_list(items, separators, at, text)
    }

    fn open_show_list(
        &mut self,
        items: Vec<MenuItem>,
        separators: Vec<usize>,
        (x, y): (f32, f32),
        text: &dyn TextMeasure,
    ) -> bool {
        let icons = vec![None; items.len()];
        self.menu_kind = MenuKind::Duration;
        self.show_sub = None;
        self.show_sub2 = None;
        let menu = self.show_menu_box(items, [x, y, 1.0, 1.0], icons, separators, text);
        self.menu = Some(menu);
        true
    }
}
