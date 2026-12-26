//! The touch mode menu with a picture and a line of description per mode (round 31, a child
//! of `reader_window`).
use super::ReaderWindow;
use crate::popup::{Menu, MenuItem, MenuLook};

impl ReaderWindow {
    /// Mouse Mode and Touch Mode, each with its picture and what it changes.
    pub(crate) fn touch_menu31(&self, items: Vec<MenuItem>, anchor: [f32; 4]) -> Menu {
        let notes: Vec<String> = ["pdfRound31.mouseNote", "pdfRound31.touchNote"]
            .iter()
            .map(|k| self.t(k))
            .collect();
        let base = self.menu_look26();
        let longest = notes.iter().map(|n| n.chars().count()).max().unwrap_or(0);
        let text = longest as f32 * base.char_w * base.text / 13.0;
        let look = MenuLook {
            item_h: 40.0 + self.touch19(10.0) / self.scale,
            icon: 24.0,
            icon_x: 10.0,
            text_x: (44.0, 44.0),
            min_w: 60.0 + text,
            ..base
        };
        Menu::open_with(items, anchor, self.size, self.scale, look)
            .with_decor(vec![Some("mouse31"), Some("touch")], Vec::new())
            .with_icon_fn(self.icon_fn26())
            .with_check_fill(self.look.hover)
            .with_notes(notes)
    }
}

#[cfg(test)]
#[path = "reader_touch31_tests.rs"]
mod tests;
