//! Arranging several comments at once (BlueEditor's Format pane, round 17): new places and
//! sizes, look and deletion of a selection, each as one undo step.
use crate::{Annot, AnnotKind, PdfDocument, NOTE_ICONS_DRAWN};

impl PdfDocument {
    /// Run `f` and join the undo steps it made into one.
    pub(crate) fn as_one_step(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let before = self.edit_count();
        let r = f(self);
        let n = self.edit_count().saturating_sub(before);
        self.merge_last_steps(usize::try_from(n).unwrap_or(0));
        r
    }

    /// Comment `a` as it is now (after an edit or an undo); `None` when it is gone.
    #[must_use]
    pub fn annotation_now(&self, a: &Annot) -> Option<Annot> {
        a.id?;
        self.annotations().into_iter().find(|b| b.id == a.id)
    }

    /// Put each comment at its rectangle (page points: left, top, right, bottom), moving it
    /// when the size stays and resizing it otherwise; one undo step.
    pub fn place_annotations(&mut self, list: &[(Annot, [f32; 4])]) -> Result<(), String> {
        self.as_one_step(|d| {
            for (a, r) in list {
                let was = a.rect;
                let (dx, dy) = (r[0] - was[0], r[1] - was[1]);
                let grown = (r[2] - was[2] - dx).abs() + (r[3] - was[3] - dy).abs();
                if grown < 0.02 {
                    if dx.abs() + dy.abs() > 0.005 {
                        d.move_annotation(a, dx, dy)?;
                    }
                } else if a.kind == AnnotKind::Stamp {
                    // A stamp keeps its picture, whoever drew it.
                    d.set_annotation_rect(a, *r)?;
                } else {
                    d.resize_annotation(a, *r)?;
                }
            }
            Ok(())
        })
    }

    /// Delete the comments; one undo step.
    pub fn delete_annotations(&mut self, list: &[Annot]) -> Result<(), String> {
        self.as_one_step(|d| list.iter().try_for_each(|a| d.delete_annotation(a)))
    }

    /// Opacity of a comment (`/CA`, ISO 32000-1 §12.5.6.2), 0–1.
    #[must_use]
    pub fn annotation_opacity(&self, a: &Annot) -> f32 {
        a.id.and_then(|id| self.doc.get_dictionary(id).ok())
            .and_then(|d| d.get(b"CA").ok())
            .and_then(|o| crate::resolve(&self.doc, o).as_float().ok())
            .map_or(1.0, |v| v.clamp(0.0, 1.0))
    }

    /// Change the colour, opacity (0–1) and line width of comments, `None` keeping what each
    /// has; stamps keep their picture. One undo step.
    pub fn restyle_annotations(
        &mut self,
        list: &[Annot],
        color: Option<[u8; 3]>,
        opacity: Option<f32>,
        width: Option<f32>,
    ) -> Result<(), String> {
        self.as_one_step(|d| d.restyle_each(list, color, opacity, width))
    }

    /// [`Self::restyle_annotations`] as steps of its own, to be part of a larger one (steps
    /// are counted by edits, so [`Self::as_one_step`] does not nest).
    pub(crate) fn restyle_each(
        &mut self,
        list: &[Annot],
        color: Option<[u8; 3]>,
        opacity: Option<f32>,
        width: Option<f32>,
    ) -> Result<(), String> {
        for a in list {
            if a.kind == AnnotKind::Stamp {
                continue;
            }
            if let Some((shape, mut style, text)) = self.drawing(a) {
                style.color = color.unwrap_or(style.color);
                style.opacity = opacity.unwrap_or(style.opacity).clamp(0.0, 1.0);
                style.width = width.unwrap_or(style.width).clamp(0.0, 100.0);
                self.update_drawing(a, &shape, &style, &text)?;
                continue;
            }
            let mut now = a.clone();
            now.color = color.unwrap_or(a.color);
            let note = self.note_style(a);
            if let Some((icon, was)) = note.filter(|n| NOTE_ICONS_DRAWN.contains(&n.0.as_str())) {
                if color.is_some() {
                    self.set_annotation_color(a, now.color)?;
                }
                self.set_note_style(&now, &icon, opacity.unwrap_or(was))?;
                continue;
            }
            if let Some(o) = opacity {
                self.set_annotation_ca(a, o)?;
            }
            self.set_annotation_color(a, now.color)?;
        }
        Ok(())
    }

    fn set_annotation_ca(&mut self, a: &Annot, opacity: f32) -> Result<(), String> {
        let id = a.id.ok_or("the comment cannot be changed")?;
        self.begin("comment opacity");
        self.touch(id);
        if let Ok(d) = self.doc.get_dictionary_mut(id) {
            d.set("CA", lopdf::Object::Real(opacity.clamp(0.0, 1.0)));
        }
        self.commit();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DrawStyle as Style, NewAnnot, Shape};

    fn blank() -> PdfDocument {
        PdfDocument::open(crate::edit_tests::pages_pdf(1), crate::standard_fonts()).expect("pdf")
    }

    fn two_boxes() -> PdfDocument {
        let mut d = blank();
        for r in [[10.0, 10.0, 40.0, 30.0], [80.0, 50.0, 120.0, 80.0]] {
            d.add_drawing(0, &Shape::Rect(r), &Style::default(), "", "me")
                .expect("draws");
        }
        d
    }

    fn near(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.1)
    }

    #[test]
    fn placing_two_comments_is_one_undo_step() {
        let mut d = two_boxes();
        let a = d.annotations();
        let to = [[20.0, 15.0, 50.0, 35.0], [80.0, 50.0, 110.0, 70.0]];
        d.place_annotations(&[(a[0].clone(), to[0]), (a[1].clone(), to[1])])
            .expect("places");
        let now = d.annotations();
        assert!(
            near(now[0].rect, to[0]) && near(now[1].rect, to[1]),
            "{now:?}"
        );
        assert_eq!(d.annotation_now(&a[1]).map(|b| b.rect), Some(now[1].rect));
        d.undo();
        let back = d.annotations();
        assert!(near(back[0].rect, a[0].rect) && near(back[1].rect, a[1].rect));
        // Deleting both is one step too.
        d.delete_annotations(&back).expect("deletes");
        assert!(d.annotations().is_empty() && d.annotation_now(&a[0]).is_none());
        d.undo();
        assert_eq!(d.annotations().len(), 2);
    }

    #[test]
    fn restyling_keeps_what_is_not_named() {
        let mut d = two_boxes();
        d.add_annotation(&NewAnnot {
            kind: AnnotKind::Highlight,
            page: 0,
            rects: vec![[10.0, 85.0, 60.0, 95.0]],
            color: [255, 255, 0],
            author: "me".into(),
            contents: String::new(),
        })
        .expect("marks");
        let all = d.annotations();
        d.restyle_annotations(&all, Some([0, 0, 255]), None, None)
            .expect("colours");
        d.restyle_annotations(&d.annotations(), None, Some(0.5), None)
            .expect("fades");
        let now = d.annotations();
        assert!(now.iter().all(|a| a.color == [0, 0, 255]));
        assert!(now
            .iter()
            .all(|a| (d.annotation_opacity(a) - 0.5).abs() < 1e-3));
        d.restyle_annotations(&now[..1], None, None, Some(4.0))
            .expect("thickens");
        let w = |d: &PdfDocument, i: usize| d.drawing(&d.annotations()[i]).map(|s| s.1.width);
        assert_eq!((w(&d, 0), w(&d, 1)), (Some(4.0), Some(1.0)));
        for _ in 0..3 {
            d.undo();
        }
        assert_eq!(d.annotations(), all);
    }

    #[test]
    fn a_filled_dashed_square_from_elsewhere_keeps_fill_and_dash() {
        let mut d = two_boxes();
        let a = d.annotations().remove(0);
        let id = a.id.expect("id");
        let dict = d.doc.get_dictionary_mut(id).expect("dict");
        dict.set("IC", vec![0.0.into(), 1.0.into(), 0.0.into()]);
        let mut bs = lopdf::Dictionary::new();
        bs.set("W", 2);
        bs.set("S", lopdf::Object::Name(b"D".to_vec()));
        bs.set("D", vec![5.into(), 2.into()]);
        dict.set("BS", bs);
        d.restyle_annotations(std::slice::from_ref(&a), Some([255, 0, 0]), None, None)
            .expect("colours");
        let dict = d.doc.get_dictionary(id).expect("dict");
        assert!(dict.has(b"IC"));
        assert!(dict
            .get(b"BS")
            .and_then(|b| b.as_dict())
            .expect("BS")
            .has(b"D"));
        let ap = dict
            .get(b"AP")
            .and_then(|o| o.as_dict())
            .and_then(|o| o.get(b"N"))
            .and_then(lopdf::Object::as_reference)
            .expect("appearance");
        let s = d
            .doc
            .get_object(ap)
            .and_then(|o| o.as_stream())
            .expect("stream");
        let s = String::from_utf8_lossy(&s.content).into_owned();
        assert!(
            s.contains("0 1 0 rg") && s.contains("[5 2] 0 d") && s.contains("B\n"),
            "{s}"
        );
    }
}
