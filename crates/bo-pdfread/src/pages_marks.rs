//! Organize › Rearrange: put the pages in the order of the bookmarks (ISO 32000-1 §12.3.3
//! document outline, §7.7.3 page tree). Measured on the reference editor: each bookmarked page
//! takes the pages up to the next bookmarked one with it, bookmarks are read top to bottom with
//! their children, a page named again stays at its first place, and the pages before the first
//! bookmarked one go last.
use crate::{LinkTarget, OutlineItem, PdfDocument};
use std::collections::HashSet;

/// Pages the bookmarks point to, in outline order, each once.
fn marked(items: &[OutlineItem], n: usize, seen: &mut HashSet<usize>, out: &mut Vec<usize>) {
    for it in items {
        if let Some(LinkTarget::Page { index, .. }) = it.target {
            if index < n && seen.insert(index) {
                out.push(index);
            }
        }
        marked(&it.children, n, seen, out);
    }
}

/// The new order of `n` pages for `items` (indices of the present order).
fn bookmark_order(items: &[OutlineItem], n: usize) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut seen = HashSet::new();
    marked(items, n, &mut seen, &mut starts);
    let mut order = Vec::with_capacity(n);
    for &s in &starts {
        order.push(s);
        order.extend((s + 1..n).take_while(|p| !seen.contains(p)));
    }
    order.extend((0..n).take_while(|p| !seen.contains(p)));
    order
}

impl PdfDocument {
    /// Whether a bookmark points to a page (Rearrange has something to go by).
    #[must_use]
    pub fn has_page_bookmarks(&self) -> bool {
        let mut out = Vec::new();
        marked(
            &self.outline(),
            self.page_count(),
            &mut HashSet::new(),
            &mut out,
        );
        !out.is_empty()
    }

    /// Put the pages in the order of the bookmarks, as one undo step; false when they already
    /// are (nothing changes).
    pub fn rearrange_by_bookmarks(&mut self) -> Result<bool, String> {
        let ids = self.page_ids();
        let order = bookmark_order(&self.outline(), ids.len());
        if order.iter().enumerate().all(|(i, &p)| i == p) {
            return Ok(false);
        }
        let order: Vec<_> = order.into_iter().map(|p| ids[p]).collect();
        self.begin("rearrange");
        let r = self.set_page_order(&order);
        self.commit();
        r.map(|()| true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(page: Option<usize>, children: Vec<OutlineItem>) -> OutlineItem {
        OutlineItem {
            title: "m".into(),
            target: page.map(|index| LinkTarget::Page { index, top: None }),
            open: true,
            children,
            ..OutlineItem::default()
        }
    }

    /// The outline measured on the reference editor (nine pages, 0-based here).
    fn measured() -> Vec<OutlineItem> {
        vec![
            mark(Some(4), vec![]),
            mark(Some(1), vec![mark(Some(6), vec![]), mark(Some(1), vec![])]),
            mark(Some(3), vec![]),
            mark(Some(4), vec![]),
            mark(None, vec![]),
        ]
    }

    #[test]
    fn sections_follow_their_bookmarks() {
        assert_eq!(bookmark_order(&measured(), 9), [4, 5, 1, 2, 6, 7, 8, 3, 0]);
        // No bookmark, or one past the end: the order stays.
        assert_eq!(bookmark_order(&[], 3), [0, 1, 2]);
        assert_eq!(bookmark_order(&[mark(Some(9), vec![])], 3), [0, 1, 2]);
    }

    #[test]
    fn rearranging_is_one_undo_step_and_bookmarks_keep_their_pages() {
        let mut doc = PdfDocument::open(crate::edit_tests::pages_pdf(9), crate::standard_fonts())
            .expect("pdf");
        assert!(!doc.has_page_bookmarks());
        assert_eq!(doc.rearrange_by_bookmarks(), Ok(false));
        doc.set_outline(&measured()).expect("bookmarks");
        assert!(doc.has_page_bookmarks());
        let first = doc.page_ids();
        assert_eq!(doc.rearrange_by_bookmarks(), Ok(true));
        assert_eq!(doc.page_ids()[0], first[4]);
        assert_eq!(doc.page_ids()[8], first[0]);
        // The first bookmark still opens the same page, now the first one.
        assert!(matches!(
            doc.outline()[0].target,
            Some(LinkTarget::Page { index: 0, .. })
        ));
        let again = doc.page_ids();
        doc.undo();
        assert_eq!(doc.page_ids(), first);
        doc.redo();
        assert_eq!(doc.page_ids(), again);
    }
}
