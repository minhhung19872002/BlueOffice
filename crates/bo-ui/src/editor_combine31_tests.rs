//! Combine Files brings what belongs to each file.
use crate::editor_combine9::{combine, CombineItem};
use bo_pdfread::{LinkTarget, OutlineItem, PdfDocument};

/// Six pages with bookmarks, fields, tags, page labels, named destinations and a file.
const FILE: &[u8] = include_bytes!("../../bo-pdfread/testdata/page-references.pdf");

fn open(bytes: Vec<u8>) -> PdfDocument {
    PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("opens")
}

fn item(name: &str, bytes: &[u8], range: &str) -> CombineItem {
    CombineItem {
        name: name.into(),
        pages: open(bytes.to_vec()).page_count(),
        bytes: bytes.to_vec(),
        range: range.into(),
        from_tab: false,
    }
}

/// Every bookmark as (depth, title, page).
fn flat(items: &[OutlineItem], depth: usize, out: &mut Vec<(usize, String, Option<usize>)>) {
    for i in items {
        let page = match i.target {
            Some(LinkTarget::Page { index, .. }) => Some(index),
            _ => None,
        };
        out.push((depth, i.title.clone(), page));
        flat(&i.children, depth + 1, out);
    }
}

fn marks(d: &PdfDocument) -> Vec<(usize, String, Option<usize>)> {
    let mut v = Vec::new();
    flat(&d.outline(), 0, &mut v);
    v
}

#[test]
fn each_file_has_a_bookmark_over_its_own() {
    let own = marks(&open(FILE.to_vec()));
    assert!(own.len() > 2);
    let plain = crate::editor_tests::pdf(2);
    let out = combine(&[
        item("plain.pdf", &plain, ""),
        item("Refs v1.2.pdf", FILE, ""),
        item("again.pdf", FILE, "2-3"),
        item("Report.docx", &plain, ""),
    ])
    .expect("combines");
    let d = open(out);
    assert_eq!(d.page_count(), 2 + 6 + 2 + 2);
    let mut want = vec![
        (0, "plain".to_owned(), Some(0)),
        (0, "Refs v1.2".into(), Some(2)),
    ];
    want.extend(
        own.iter()
            .map(|(k, t, p)| (k + 1, t.clone(), p.map(|p| p + 2))),
    );
    // Picked pages bring no bookmarks of their own.
    want.push((0, "again".into(), Some(8)));
    want.push((0, "Report".into(), Some(10)));
    assert_eq!(marks(&d), want);
}

#[test]
fn the_first_file_is_treated_like_the_others() {
    let own = marks(&open(FILE.to_vec()));
    let out =
        combine(&[item("first.pdf", FILE, ""), item("second.pdf", FILE, "")]).expect("combines");
    let d = open(out);
    let mut want = vec![(0, "first".to_owned(), Some(0))];
    want.extend(own.iter().map(|(k, t, p)| (k + 1, t.clone(), *p)));
    want.push((0, "second".into(), Some(6)));
    want.extend(
        own.iter()
            .map(|(k, t, p)| (k + 1, t.clone(), p.map(|p| p + 6))),
    );
    assert_eq!(marks(&d), want);
}

#[test]
fn attached_files_and_fields_of_every_file_come_along() {
    let (one, plain) = (open(FILE.to_vec()), crate::editor_tests::pdf(1));
    let (files, fields) = (one.attachments().len(), one.form_fields().len());
    assert!(files > 0 && fields > 0);
    let out = combine(&[
        item("plain.pdf", &plain, ""),
        item("a.pdf", FILE, ""),
        item("b.pdf", FILE, ""),
    ])
    .expect("combines");
    let d = open(out);
    assert_eq!(d.attachments().len(), 2 * files);
    assert_eq!(d.form_fields().len(), 2 * fields);
    let mut names: Vec<String> = d.form_fields().into_iter().map(|f| f.name).collect();
    let all = names.len();
    names.sort();
    names.dedup();
    // Fields shown by several widgets share a name; those of the two files do not.
    let mut own: Vec<String> = one.form_fields().into_iter().map(|f| f.name).collect();
    own.sort();
    own.dedup();
    assert_eq!(names.len(), 2 * own.len(), "{all} fields: {names:?}");
}

#[test]
fn appending_a_file_brings_its_bookmarks_and_files() {
    let mut w = crate::editor_tests::window(2);
    w.file_picked("merge", std::path::Path::new("refs.pdf"), FILE);
    // Fields with names the document has not: nothing to ask.
    let d = w.view().expect("view").doc();
    assert_eq!(d.page_count(), 8);
    let (own, now) = (marks(&open(FILE.to_vec())), marks(d));
    assert_eq!(now.len(), own.len() + 1, "{now:?}");
    assert_eq!(
        now.last().and_then(|m| m.2),
        own.last().and_then(|m| m.2).map(|p| p + 2)
    );
    let files = open(FILE.to_vec()).attachments().len();
    assert_eq!(d.attachments().len(), files);
}
