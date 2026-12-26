//! Pages taken out of a document with the bookmarks that open them (round 31), for putting
//! them into another file. [`PdfDocument::extract_pages`] alone leaves the bookmarks behind.
use crate::{standard_fonts, LinkTarget, OutlineItem, PdfDocument, SaveOptions};

/// The entries of `items` (ISO 32000-2 §12.3.3) that open a page of `pages`, with that page's
/// new number. An entry around such a one stays as its heading, without a target when its own
/// page is not taken; with `all` pages taken nothing is left out.
fn taken(items: &[OutlineItem], pages: &[usize], all: bool) -> Vec<OutlineItem> {
    items
        .iter()
        .filter_map(|i| {
            let children = taken(&i.children, pages, all);
            let target = match &i.target {
                Some(LinkTarget::Page { index, top }) => pages
                    .iter()
                    .position(|p| p == index)
                    .map(|index| LinkTarget::Page { index, top: *top }),
                Some(t @ LinkTarget::Uri(_)) if all || !children.is_empty() => Some(t.clone()),
                _ => None,
            };
            (all || target.is_some() || !children.is_empty()).then(|| OutlineItem {
                target,
                children,
                id: None,
                ..i.clone()
            })
        })
        .collect()
}

impl PdfDocument {
    /// [`PdfDocument::extract_pages`] with the bookmarks of those pages.
    ///
    /// # Errors
    /// No page is given, or the pages cannot be written.
    pub fn extract_pages_marked(&self, pages: &[usize]) -> Result<Vec<u8>, String> {
        let bytes = self.extract_pages(pages, SaveOptions::default())?;
        let n = self.page_count();
        let pages: Vec<usize> = pages.iter().copied().filter(|p| *p < n).collect();
        let all = (0..n).all(|p| pages.contains(&p));
        let marks = taken(&self.outline(), &pages, all);
        if marks.is_empty() {
            return Ok(bytes);
        }
        let mut part = PdfDocument::open(bytes, standard_fonts())?;
        part.set_outline(&marks)?;
        part.save_full(SaveOptions::default())
    }
}

#[cfg(test)]
mod tests {
    use crate::{standard_fonts, LinkTarget, OutlineItem, PdfDocument};

    const FILE: &[u8] = include_bytes!("../testdata/page-references.pdf");

    fn open(bytes: Vec<u8>) -> PdfDocument {
        PdfDocument::open(bytes, standard_fonts()).expect("opens")
    }

    fn mark(title: &str, page: usize, children: Vec<OutlineItem>) -> OutlineItem {
        OutlineItem {
            title: title.into(),
            target: Some(LinkTarget::Page {
                index: page,
                top: None,
            }),
            open: true,
            children,
            ..OutlineItem::default()
        }
    }

    fn list(items: &[OutlineItem], depth: usize) -> Vec<String> {
        let mut out = Vec::new();
        for i in items {
            let to = match i.target {
                Some(LinkTarget::Page { index, .. }) => index.to_string(),
                _ => "-".into(),
            };
            out.push(format!("{depth} {} {to}", i.title));
            out.extend(list(&i.children, depth + 1));
        }
        out
    }

    #[test]
    fn picked_pages_bring_the_bookmarks_that_open_them() {
        let mut d = open(FILE.to_vec());
        assert!(d.page_count() >= 3);
        d.set_outline(&[
            mark(
                "A",
                0,
                vec![mark("A1", 1, Vec::new()), mark("A2", 0, Vec::new())],
            ),
            mark("B", 2, Vec::new()),
            mark("C", 0, Vec::new()),
        ])
        .expect("bookmarks");
        let part = open(d.extract_pages_marked(&[1, 2]).expect("pages"));
        assert_eq!(list(&part.outline(), 0), ["0 A -", "1 A1 0", "0 B 1"]);
        // Under one bookmark with the file's name, after the other file's own.
        let mut to = open(FILE.to_vec());
        to.set_outline(&[mark("Own", 0, Vec::new())]).expect("own");
        let n = to.page_count();
        let bytes = d.extract_pages_marked(&[1, 2]).expect("pages");
        to.insert_file(1, &bytes, "report").expect("inserts");
        let bytes = to.save_full(crate::SaveOptions::default());
        let bytes = bytes.expect("saves");
        crate::outside31_tests::keep("into-file.pdf", &bytes);
        let to = open(bytes);
        assert_eq!(to.page_count(), n + 2);
        let got = list(&to.outline(), 0);
        assert_eq!(got[0], "0 Own 0");
        assert!(got[1].starts_with("0 report"), "{got:?}");
        assert_eq!(got[2..], ["1 A -", "2 A1 1", "1 B 2"]);
        // Pages no bookmark opens bring none.
        d.set_outline(&[mark("C", 0, Vec::new())]).expect("one");
        let part = open(d.extract_pages_marked(&[2]).expect("pages"));
        assert_eq!(part.outline(), []);
    }
}
