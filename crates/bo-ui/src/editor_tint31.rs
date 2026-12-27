//! BlueEditor round 31: the colours above a selected highlight. Measured on the reference
//! editor at 125 %: a white box of 160 × 40 px framed #E0E0E0, 3 px above the highlight and
//! from its left edge, with four discs of 20 px at 31 px steps and a fifth with three dots
//! that opens More Colors. A highlight just made is selected and shows them too.
use crate::editor_window::{inside, EditorWindow};
use crate::{Input, Painter};
use bo_pdfread::AnnotKind;
use bo_render::Rgba;

const TINTS: [[u8; 3]; 4] = [[255, 255, 0], [84, 175, 255], [40, 223, 145], [228, 77, 10]];
const EDGE: Rgba = Rgba(224, 224, 224, 255);
const RING: Rgba = Rgba(209, 209, 209, 255);

impl EditorWindow {
    /// The box, while one highlight is selected and nothing lies over the page.
    pub(crate) fn tint_box31(&self) -> Option<[f32; 4]> {
        let [a] = &self.m17.sel[..] else { return None };
        if a.kind != AnnotKind::Highlight || self.dialog_open() || self.bs.open || !self.idle17() {
            return None;
        }
        let v = self.r.view()?;
        let (b, f) = (v.doc_rect_to_window(a.page, a.rect)?, v.frame());
        // Scrolled out of the view: none.
        if b[1] > f[1] + f[3] || b[1] + b[3] < f[1] {
            return None;
        }
        let q = |x: f32| (x * self.r.ui_scale()).round();
        let (w, h) = (q(128.0), q(32.0));
        let mut y = b[1].round() - q(2.4) - h;
        if y < f[1] {
            y = (b[1] + b[3]).round() + q(2.4);
        }
        let x = b[0].round().min(f[0] + f[2] - w).max(f[0]);
        Some([x, y, w, h])
    }

    fn disc31(&self, b: [f32; 4], k: usize) -> (f32, f32) {
        let s = self.r.ui_scale();
        (
            b[0] + (14.4 + 24.8 * k as f32) * s,
            (b[1] + b[3] / 2.0).round(),
        )
    }

    /// Select the comment made of the selected text: the last one of its page.
    pub(crate) fn select_added31(&mut self) {
        let Some(page) = self.r.take_marked31() else {
            return;
        };
        let new = self.r.view().and_then(|v| {
            let all = v.doc().annotations();
            all.into_iter().rev().find(|a| a.page == page)
        });
        self.m17.sel = new.into_iter().collect();
        let tab = self.r.key_base().unwrap_or_default();
        self.m17.key = self.r.view().map(|v| (tab, v.doc().edit_count()));
    }

    pub(crate) fn tint31_input(&mut self, input: &Input) -> bool {
        let (Input::Press { x, y, .. } | Input::Context { x, y }) = *input else {
            return false;
        };
        if self.r.modal_open() {
            return false;
        }
        let Some(b) = self.tint_box31().filter(|b| inside(*b, x, y)) else {
            return false;
        };
        if matches!(input, Input::Context { .. }) {
            return true;
        }
        let reach = 12.0 * self.r.ui_scale();
        match (0..=TINTS.len()).find(|k| (self.disc31(b, *k).0 - x).abs() <= reach) {
            Some(k) if k < TINTS.len() => self.pick_colour16(TINTS[k]),
            Some(_) => {
                let was = self.m17.sel.first().map_or(TINTS[0], |a| a.color);
                self.colors17 = Some(crate::editor_colors17::Colors17::new(was));
            }
            None => {}
        }
        true
    }

    pub(crate) fn paint_tint31(&self, p: &mut dyn Painter) {
        let Some(b) = self.tint_box31() else { return };
        let Some(f) = self.r.view().map(crate::ReaderView::frame) else {
            return;
        };
        let s = self.r.ui_scale();
        p.push_clip(f[0], f[1], f[2], f[3]);
        p.fill_rect(b[0], b[1], b[2], b[3], EDGE);
        let white = Rgba(255, 255, 255, 255);
        p.fill_rect(b[0] + 1.0, b[1] + 1.0, b[2] - 2.0, b[3] - 2.0, white);
        p.raw_colours(true);
        for k in 0..=TINTS.len() {
            let (cx, cy) = self.disc31(b, k);
            let fill = TINTS.get(k).map_or(white, |c| Rgba(c[0], c[1], c[2], 255));
            let disc = crate::editor_form8::circle(cx, cy, 7.6 * s);
            p.path(&disc, Some(fill), Some((RING, 1.0)));
            if k == TINTS.len() {
                for d in [-4.0, 0.0, 4.0] {
                    let dot = crate::editor_form8::circle(cx + d * s, cy, 1.1 * s);
                    p.path(&dot, Some(Rgba(61, 61, 61, 255)), None);
                }
            }
        }
        p.raw_colours(false);
        p.pop_clip();
        // An open menu stays over the box.
        self.r.paint_open_menu(p);
    }
}

#[cfg(test)]
mod tests {
    use crate::editor_tests::{window, Fixed, Rec};
    use crate::{EditorWindow, Input};

    fn press(w: &mut EditorWindow, x: f32, y: f32) {
        let (count, shift) = (1, false);
        w.handle(Input::Press { x, y, count, shift }, &Fixed);
        w.handle(Input::Release { x, y }, &Fixed);
    }

    fn marked(cmd: &str) -> EditorWindow {
        let mut w = window(2);
        w.paint(&mut Rec::default());
        let n = w.view_mut().expect("view").find("Page", false, false);
        assert!(n > 0);
        w.run(cmd, &Fixed);
        w.paint(&mut Rec::default());
        w
    }

    #[test]
    fn a_new_highlight_offers_its_colours() {
        let mut w = marked("tool.highlight");
        let b = w.tint_box31().expect("box");
        let (x, y) = w.disc31(b, 1);
        press(&mut w, x, y);
        let colour = |w: &EditorWindow| w.view().expect("view").doc().annotations()[0].color;
        assert_eq!(colour(&w), super::TINTS[1]);
        // Still selected; the last disc opens More Colors.
        let b = w.tint_box31().expect("box");
        let (x, y) = w.disc31(b, 4);
        press(&mut w, x, y);
        assert!(w.colors17.is_some());
        assert_eq!(w.tint_box31(), None);
        w.colors17 = None;
        // A click elsewhere on the page ends the selection.
        let f = w.view().expect("view").frame();
        press(&mut w, f[0] + f[2] / 2.0, f[1] + f[3] * 0.8);
        assert_eq!(w.tint_box31(), None);
    }

    #[test]
    fn other_marks_have_none() {
        let w = marked("tool.underline");
        assert_eq!(w.view().expect("view").doc().annotations().len(), 1);
        assert_eq!(w.tint_box31(), None);
    }
}
