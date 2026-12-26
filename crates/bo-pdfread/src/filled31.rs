//! Where the last edit changed form fields, so that a window draws only those places again.
use crate::PdfDocument;
use std::collections::HashSet;

impl PdfDocument {
    /// Page and box (page points, from the top left) of every widget the newest edit changed;
    /// `None` when it changed the page tree.
    #[must_use]
    pub fn filled_places(&self) -> Option<Vec<(usize, [f32; 4])>> {
        let ids: HashSet<_> = self.last_step31()?.into_iter().collect();
        Some(
            self.form_fields()
                .into_iter()
                .filter(|f| ids.contains(&f.widget) || ids.contains(&f.field))
                .map(|f| (f.page, f.rect))
                .collect(),
        )
    }
}
