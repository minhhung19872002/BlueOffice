//! Dragging a page in the Pages panel (round 31): the page moves in the document.
use crate::editor_window::EditorWindow;
use crate::reader_window::thumbs31::Drag31;
use crate::Input;

impl EditorWindow {
    /// Whether `input` was a drag of a page in the Pages panel.
    pub(crate) fn thumbs31_input(&mut self, input: &Input) -> bool {
        match self.r.thumb_drag31(input) {
            Drag31::No => false,
            Drag31::Used => true,
            Drag31::Move(from, to) => {
                let r = self.doc_edit(|d| d.move_pages(&[from], to));
                let moved = r.is_ok();
                self.edit_result(r);
                if let Some(v) = self.r.view_mut().filter(|_| moved) {
                    v.go_to(if from < to { to - 1 } else { to }, None);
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
}
