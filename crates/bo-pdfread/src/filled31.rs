//! Where the last edit changed form fields, so that a window draws only those places again.
use crate::{page_matrix, rect_of, resolve, PdfDocument};
use lopdf::{Object, ObjectId};
use std::collections::HashSet;

impl PdfDocument {
    /// Page and box (page points, from the top left) of every widget the newest edit changed;
    /// `None` when it changed the page tree. Only the changed objects are read, not the form.
    #[must_use]
    pub fn filled_places(&self) -> Option<Vec<(usize, [f32; 4])>> {
        let mut ids: HashSet<ObjectId> = self.last_step31()?.into_iter().collect();
        // A field's value shows in all its widgets (ISO 32000-2 §12.7.4.1 `/Kids`).
        let mut open: Vec<ObjectId> = ids.iter().copied().collect();
        while let Some(id) = open.pop() {
            let kids = self.doc.get_dictionary(id).and_then(|d| d.get(b"Kids"));
            let kids = kids
                .map(|k| resolve(&self.doc, k))
                .and_then(Object::as_array);
            for k in kids.into_iter().flatten() {
                if let Ok(k) = k.as_reference() {
                    if ids.insert(k) {
                        open.push(k);
                    }
                }
            }
        }
        let mut out = Vec::new();
        for (i, page) in self.pages.iter().enumerate() {
            let annots = self
                .doc
                .get_dictionary(page.id)
                .and_then(|d| d.get(b"Annots"));
            let annots = annots
                .map(|a| resolve(&self.doc, a))
                .and_then(Object::as_array);
            for id in annots
                .into_iter()
                .flatten()
                .filter_map(|o| o.as_reference().ok())
            {
                let widget = self
                    .doc
                    .get_dictionary(id)
                    .ok()
                    .filter(|_| ids.contains(&id));
                if let Some(r) = widget.and_then(|d| rect_of(&self.doc, d.get(b"Rect").ok())) {
                    let m = page_matrix(page.crop, page.rotate);
                    out.push((i, crate::device_rect(m, r)));
                }
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::build_pdf;
    use crate::{standard_fonts, PdfDocument};

    #[test]
    fn every_box_of_the_changed_fields_is_told_and_no_other() {
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [5 0 R 8 0 R 9 0 R] /CO [9 0 R] >> >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [6 0 R 8 0 R] >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [10 20 310 220] /Rotate 90 /Annots [7 0 R 9 0 R] >>",
            "<< /FT /Tx /T (twice) /Kids [6 0 R 7 0 R] >>",
            "<< /Subtype /Widget /Parent 5 0 R /Rect [20 20 120 40] >>",
            "<< /Subtype /Widget /Parent 5 0 R /Rect [20 60 120 80] >>",
            "<< /Subtype /Widget /FT /Tx /T (other) /Rect [20 100 120 120] >>",
            "<< /Subtype /Widget /FT /Tx /T (sum) /Rect [20 140 120 160] /AA << /C << /S /JavaScript \
             /JS (AFSimple_Calculate\\(\"SUM\", new Array\\(\"twice\"\\)\\);) >> >> >>",
        ];
        let mut d = PdfDocument::open(build_pdf(&objs), standard_fonts()).expect("opens");
        let all = d.form_fields();
        let f = all.iter().find(|f| f.name == "twice").expect("field");
        d.begin_group("fill field");
        d.fill_text(f, "7").expect("fills");
        d.recalculate().expect("adds");
        d.end_group();
        let mut told = d.filled_places().expect("places");
        let changed = all.iter().filter(|f| f.name != "other");
        let mut real: Vec<(usize, [f32; 4])> = changed.map(|f| (f.page, f.rect)).collect();
        let key = |p: &(usize, [f32; 4])| (p.0, p.1.map(|v| v as i32));
        told.sort_by_key(key);
        real.sort_by_key(key);
        assert_eq!(real.len(), 3);
        assert_eq!(told, real);
    }
}
