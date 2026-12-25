//! Changing the text a markup comment covers (round 31): the same comment — author, colour,
//! opacity, replies, name — over other text (ISO 32000-1 §12.5.6.10 `/QuadPoints`).
use crate::annot::{markup_content, nums, pdf_date, quads_of, text_obj, AnnotKind};
use crate::interp::invert;
use crate::{Annot, PdfDocument};
use lopdf::{Dictionary, Object, Stream};

impl AnnotKind {
    /// A highlight, underline, strikeout or squiggly line: it belongs to the text below it.
    #[must_use]
    pub fn marks_text(self) -> bool {
        matches!(
            self,
            Self::Highlight | Self::Underline | Self::StrikeOut | Self::Squiggly
        )
    }
}

impl Annot {
    /// Whether `other` is this comment, however it has changed since.
    #[must_use]
    pub fn is_same(&self, other: &Self) -> bool {
        self.id.is_some() && self.id == other.id
    }
}

impl PdfDocument {
    /// Let text markup `a` cover `areas` (page points, a rectangle a line) instead. `text` is
    /// what they hold: it replaces the comment's words when those were the marked text.
    ///
    /// # Errors
    /// When `a` is no text markup, cannot be changed, or `areas` is empty.
    pub fn set_marked_areas(
        &mut self,
        a: &Annot,
        areas: &[[f32; 4]],
        text: Option<&str>,
    ) -> Result<(), String> {
        let id = a.id.ok_or("the comment cannot be changed")?;
        if !a.kind.marks_text() {
            return Err("not a text markup".into());
        }
        let info = self.pages.get(a.page).ok_or("no such page")?;
        let inv = invert(crate::page_matrix(info.crop, info.rotate)).ok_or("page matrix")?;
        let (quads, rect) = quads_of(inv, areas).ok_or("no area")?;
        let opacity = self
            .doc
            .get_dictionary(id)
            .map_err(|e| e.to_string())?
            .get(b"CA")
            .ok()
            .and_then(|o| crate::resolve(&self.doc, o).as_float().ok())
            .map_or(1.0, |v| v.clamp(0.0, 1.0));
        let rgb = a.color.map(|c| f32::from(c) / 255.0);
        let mut res = Dictionary::new();
        let content = markup_content(a.kind, &quads, rgb, opacity, &mut res);
        let mut form = Dictionary::new();
        form.set("Type", Object::Name(b"XObject".to_vec()));
        form.set("Subtype", Object::Name(b"Form".to_vec()));
        form.set("BBox", nums(&rect));
        form.set("Resources", res);
        self.begin("marked text");
        let look = self.add(Object::Stream(Stream::new(form, content.into_bytes())));
        self.touch(id);
        if let Ok(d) = self.doc.get_dictionary_mut(id) {
            let mut ap = Dictionary::new();
            ap.set("N", Object::Reference(look));
            d.set("AP", ap);
            d.set("Rect", nums(&rect));
            d.set("QuadPoints", nums(&quads));
            d.set("M", text_obj(&pdf_date()));
            if let Some(t) = text {
                d.set("Contents", text_obj(t));
            }
        }
        self.commit();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NewAnnot;

    #[test]
    fn a_highlight_moves_to_other_text_and_stays_the_same_comment() {
        let mut d = PdfDocument::open(crate::edit_tests::pages_pdf(1), crate::standard_fonts())
            .expect("pdf");
        let new = NewAnnot {
            kind: AnnotKind::Highlight,
            page: 0,
            rects: vec![[72.0, 60.0, 200.0, 74.0]],
            color: [255, 220, 0],
            author: "me".into(),
            contents: "old words".into(),
        };
        d.add_annotation_with(&new, 0.5).expect("adds");
        let a = d.annotations()[0].clone();
        let to = [[72.0, 60.0, 260.0, 74.0], [72.0, 76.0, 120.0, 90.0]];
        d.set_marked_areas(&a, &to, Some("new words"))
            .expect("changes");
        let all = d.annotations();
        assert_eq!(all.len(), 1);
        let b = &all[0];
        assert_eq!((b.id, b.color, b.author.as_str()), (a.id, a.color, "me"));
        assert_eq!(b.contents, "new words");
        let got = d.marked_areas(b);
        assert_eq!(got.len(), 2);
        for (g, w) in got.iter().zip(to) {
            assert!(g.iter().zip(w).all(|(x, y)| (x - y).abs() < 0.01), "{g:?}");
        }
        // The opacity stays in the new appearance; the change is one step.
        let look = d.save().expect("saves");
        assert!(look.windows(7).any(|w| w == b"/ca 0.5"));
        assert!(d.undo());
        assert_eq!(d.marked_areas(&d.annotations()[0]).len(), 1);
        // Not for other comments, nor without text.
        assert!(d.set_marked_areas(&a, &[], None).is_err());
        let mut note = a;
        note.kind = AnnotKind::Note;
        assert!(d.set_marked_areas(&note, &to, None).is_err());
    }
}
