//! Dragging pages in the Pages panel (round 31): they move in the document.
use crate::editor_window::EditorWindow;
use crate::reader_window::thumbs31::Drag31;
use crate::Input;

impl EditorWindow {
    /// Whether `input` was a drag of pages in the Pages panel.
    pub(crate) fn thumbs31_input(&mut self, input: &Input) -> bool {
        match self.r.thumb_drag31(input, self.edit.mods.ctrl) {
            Drag31::No => false,
            Drag31::Used => true,
            Drag31::Move(from, pages, to) => {
                let r = self.doc_edit(|d| d.move_pages(&pages, to));
                let moved = r.is_ok();
                self.edit_result(r);
                if moved {
                    // They stand together now, still chosen.
                    let start = to - pages.iter().filter(|&&p| p < to).count();
                    let at = pages.iter().position(|&p| p == from).unwrap_or(0);
                    if let Some(v) = self.r.view_mut() {
                        v.go_to(start + at, None);
                    }
                    self.r.choose_thumbs31(start..start + pages.len());
                }
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::editor_tests::{window, Fixed, Rec};
    use crate::{EditorWindow, Input, Key, Mods};

    /// Order of the pages by the text printed on each.
    fn order(w: &mut EditorWindow) -> Vec<String> {
        let v = w.r.view_mut().expect("view");
        let mut text = |i: usize| v.text(i).expect("text").text().trim().to_owned();
        (0..3).map(&mut text).collect()
    }

    /// Press on thumbnail `from` and drag to `dy` past the middle of thumbnail `to`.
    fn drag(w: &mut EditorWindow, from: usize, to: usize, dy: f32) {
        w.r.show_pages26();
        w.paint(&mut Rec::default());
        let (x, y) = w.r.thumb_point26(from).expect("thumbnail");
        let (count, shift) = (1, false);
        w.handle(Input::Press { x, y, count, shift }, &Fixed);
        w.paint(&mut Rec::default());
        let (x, y) = w.r.thumb_point26(to).expect("thumbnail");
        w.handle(Input::Drag { x, y: y + dy }, &Fixed);
        w.paint(&mut Rec::default());
    }

    fn drop(w: &mut EditorWindow) {
        let (x, y) = (1.0, 1.0);
        w.handle(Input::Release { x, y }, &Fixed);
        w.paint(&mut Rec::default());
    }

    #[test]
    fn a_page_is_dragged_to_another_place() {
        let mut w = window(3);
        let was = order(&mut w);
        drag(&mut w, 0, 1, 8.0);
        drop(&mut w);
        assert_eq!(order(&mut w), [&was[1], &was[0], &was[2]].map(Clone::clone));
        assert_eq!(w.view().expect("view").current_page(), 1);
        drag(&mut w, 1, 0, -8.0);
        drop(&mut w);
        assert_eq!(order(&mut w), was);
        w.run("edit.undo", &Fixed);
        assert_eq!(order(&mut w), [&was[1], &was[0], &was[2]].map(Clone::clone));
    }

    #[test]
    fn a_click_or_escape_moves_nothing() {
        let mut w = window(3);
        let was = order(&mut w);
        drag(&mut w, 0, 0, 2.0);
        drop(&mut w);
        drag(&mut w, 0, 1, 8.0);
        w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
        drop(&mut w);
        // Beside itself: the same place.
        drag(&mut w, 1, 1, 12.0);
        drop(&mut w);
        assert_eq!(order(&mut w), was);
        assert!(!w.view().expect("view").doc().can_undo());
    }

    /// Click thumbnail `i` with Ctrl or Shift held, or neither.
    fn click(w: &mut EditorWindow, i: usize, ctrl: bool, shift: bool) {
        w.r.show_pages26();
        w.paint(&mut Rec::default());
        let (x, y) = w.r.thumb_point26(i).expect("thumbnail");
        w.edit.mods.ctrl = ctrl;
        let count = 1;
        w.handle(Input::Press { x, y, count, shift }, &Fixed);
        w.handle(Input::Release { x, y }, &Fixed);
        w.edit.mods.ctrl = false;
        w.paint(&mut Rec::default());
    }

    #[test]
    fn several_pages_are_chosen_and_dragged_together() {
        let mut w = window(4);
        let texts = |w: &mut EditorWindow| -> Vec<String> {
            let v = w.r.view_mut().expect("view");
            (0..4)
                .map(|i| v.text(i).expect("text").text().trim().to_owned())
                .collect()
        };
        let was = texts(&mut w);
        let of = |o: [usize; 4]| o.map(|i| was[i].clone());
        click(&mut w, 0, false, false);
        assert_eq!(w.r.thumbs_chosen31(), [0usize; 0]);
        click(&mut w, 2, true, false);
        assert_eq!(w.r.thumbs_chosen31(), [0, 2]);
        // Pressing on one of them takes both along.
        drag(&mut w, 2, 3, 8.0);
        assert_eq!(w.r.thumbs_chosen31(), [0, 2]);
        drop(&mut w);
        assert_eq!(texts(&mut w), of([1, 3, 0, 2]));
        assert_eq!(w.r.thumbs_chosen31(), [2, 3]);
        assert_eq!(w.view().expect("view").current_page(), 3);
        // One step back.
        w.run("edit.undo", &Fixed);
        assert_eq!(texts(&mut w), was);
        // Shift takes all up to the page; dropped among themselves they stay.
        click(&mut w, 1, false, false);
        assert_eq!(w.r.thumbs_chosen31(), [0usize; 0]);
        click(&mut w, 3, false, true);
        assert_eq!(w.r.thumbs_chosen31(), [1, 2, 3]);
        drag(&mut w, 1, 2, 8.0);
        drop(&mut w);
        assert_eq!(texts(&mut w), was);
        // Ctrl takes one away; a plain click keeps only its page.
        click(&mut w, 2, true, false);
        assert_eq!(w.r.thumbs_chosen31(), [1, 3]);
        click(&mut w, 3, false, false);
        assert_eq!(w.r.thumbs_chosen31(), [0usize; 0]);
        assert_eq!(w.target_pages(), [3]);
        // Another page is dragged alone.
        click(&mut w, 2, true, false);
        drag(&mut w, 0, 1, 8.0);
        drop(&mut w);
        assert_eq!(texts(&mut w), of([1, 0, 2, 3]));
    }

    #[test]
    fn the_panels_tools_and_menu_take_the_chosen_pages() {
        let mut w = window(4);
        click(&mut w, 1, false, false);
        click(&mut w, 2, true, false);
        w.run("org.rotateRight", &Fixed);
        let turned = |w: &EditorWindow| -> Vec<bool> {
            let d = w.view().expect("view").doc();
            (0..4)
                .map(|i| d.page_info(i).is_some_and(|p| p.width > p.height))
                .collect()
        };
        assert_eq!(turned(&w), [false, true, true, false]);
        let all = crate::PdfWindow::accessibility(&w);
        let on = all.iter().filter(|i| i.key.starts_with("thumb:"));
        let on: Vec<&str> = on.filter(|i| i.selected).map(|i| i.key.as_str()).collect();
        assert_eq!(on, ["thumb:1", "thumb:2"]);
        // The menu of one of them is for both, that of another page for it alone.
        for (page, want) in [(2, vec![1, 2]), (3, vec![3])] {
            w.paint(&mut Rec::default());
            let (x, y) = w.r.thumb_point26(page).expect("thumbnail");
            w.r.thumb_menu26(x, y, &Fixed);
            w.r.close_menu();
            w.run("thumb26.org.swap", &Fixed);
            assert_eq!(w.target_pages(), want);
            assert_eq!(w.selected_pages(), want);
            w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
        }
        // Other pages than before: nothing is chosen.
        click(&mut w, 1, false, false);
        click(&mut w, 2, false, true);
        assert_eq!(w.r.thumbs_chosen31(), [1, 2]);
        w.run("org.duplicate", &Fixed);
        assert_eq!(w.view().expect("view").page_count(), 6);
        assert_eq!(w.r.thumbs_chosen31(), [0usize; 0]);
    }
}
