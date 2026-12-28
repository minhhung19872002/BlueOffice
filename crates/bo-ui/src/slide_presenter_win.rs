//! Presenter View's input (round 28 of the slide series): its buttons, the divider, the
//! wheel over the notes and the lists of the pen, Display Settings and More buttons.
//! Whatever is not Presenter View's own goes on to the show.
use super::{MenuKind, SlideWindow};
use crate::popup::{Choice, MenuItem};
use crate::slide_view::presenter::{PresenterHit, PresenterTexts};
use crate::slide_view::show_tools::Pointer;
use crate::strings::Strings;
use crate::{Input, TextMeasure};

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
    /// Input of Presenter View; `None` lets the show handle it.
    pub(super) fn presenter_input(
        &mut self,
        input: &Input,
        text: &dyn TextMeasure,
    ) -> Option<bool> {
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
                let lit = self.view.presenter_hover(Some(hit));
                // The show follows the pointer too (laser, magnifier).
                (lit && hit != PresenterHit::Slide).then_some(true)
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
                let items = vec![MenuItem {
                    label: self.t("presenterView.duplicate", "Duplicate Slide Show"),
                    choice: Choice::Command("shw:presenter".to_owned()),
                    checked: false,
                    dim: false,
                }];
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
