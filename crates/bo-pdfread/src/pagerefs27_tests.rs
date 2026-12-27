//! Pages deleted, copied, moved, replaced, extracted and put into another file, on a file
//! whose links, form, tags, labels, threads and named destinations all point at pages.
//!
//! `BO_WRITE_R27=<folder>` writes the results for a second reader.
use super::*;
use crate::edit::object_map;
use crate::{standard_fonts, LinkTarget, SaveOptions};

const FILE: &[u8] = include_bytes!("../testdata/page-references.pdf");

fn open(bytes: Vec<u8>) -> PdfDocument {
    PdfDocument::open(bytes, standard_fonts()).expect("opens")
}

fn doc() -> PdfDocument {
    open(FILE.to_vec())
}

/// Save, keep a copy for another reader, open again.
fn again(d: &mut PdfDocument, name: &str) -> PdfDocument {
    let bytes = d.save().expect("saves");
    keep(&bytes, name);
    open(bytes)
}

fn keep(bytes: &[u8], name: &str) {
    if let Some(dir) = std::env::var_os("BO_WRITE_R27") {
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).expect("written");
    }
}

fn labels(d: &PdfDocument) -> Vec<String> {
    d.pages.iter().map(|p| p.label.clone()).collect()
}

fn fields(d: &PdfDocument) -> Vec<(String, String, usize)> {
    let mut v: Vec<_> = d
        .form_fields()
        .into_iter()
        .map(|f| (f.name, f.value, f.page))
        .collect();
    v.sort();
    v
}

fn row(name: &str, value: &str, page: usize) -> (String, String, usize) {
    (name.into(), value.into(), page)
}

/// Pages the links of page `i` open (`None`: nowhere).
fn links(d: &PdfDocument, i: usize) -> Vec<Option<usize>> {
    let p = Patch::new(&d.doc);
    p.annots(d.pages[i].id)
        .iter()
        .filter_map(|a| p.dict(*a))
        .filter(|a| is_name(a, b"Subtype", b"Link"))
        .map(
            |a| match crate::link_target(&d.doc, a, &crate::places39::Places::new(&d.pages)) {
                Some(LinkTarget::Page { index, .. }) => Some(index),
                _ => None,
            },
        )
        .collect()
}

/// Page index of every tag under the Document element, and that the parent tree leads back
/// to it from the page.
fn tags(d: &PdfDocument) -> Vec<Option<usize>> {
    let p = Patch::new(&d.doc);
    let cat = p.dict(p.root().expect("root")).expect("catalog");
    let tree = p
        .dict(reference(cat, b"StructTreeRoot").expect("tree"))
        .expect("tree");
    let mut pairs = Vec::new();
    p.number_pairs(
        tree.get(b"ParentTree").expect("parents"),
        &mut pairs,
        &mut HashSet::new(),
        0,
    );
    let top = p.kids(tree);
    assert_eq!(top.len(), 1);
    let whole = p.resolve(&top[0]).as_dict().expect("document");
    p.kids(whole)
        .iter()
        .map(|k| {
            let e = p.resolve(k).as_dict().expect("element");
            assert_eq!(e.get(b"P").ok(), Some(&top[0]));
            let page = reference(e, b"Pg")?;
            let key = p
                .dict(page)?
                .get(b"StructParents")
                .and_then(Object::as_i64)
                .ok()?;
            let list = &pairs
                .iter()
                .find(|p| p.0 == key)
                .expect("in the parent tree")
                .1;
            assert_eq!(items(Some(p.resolve(list))).first(), Some(k));
            PdfDocument::page_index(&d.pages, page)
        })
        .collect()
}

/// Pages of the beads of the article, following the ring both ways.
fn beads(d: &PdfDocument) -> Vec<usize> {
    let p = Patch::new(&d.doc);
    let cat = p.dict(p.root().expect("root")).expect("catalog");
    let Some(t) = p.entry(cat, b"Threads") else {
        return Vec::new();
    };
    let t = p
        .resolve(&items(Some(&t))[0])
        .as_dict()
        .expect("thread")
        .clone();
    let first = reference(&t, b"F").expect("bead");
    let (mut at, mut out) = (first, Vec::new());
    loop {
        let b = p.dict(at).expect("bead");
        out.push(
            PdfDocument::page_index(&d.pages, reference(b, b"P").expect("page")).expect("here"),
        );
        let next = reference(b, b"N").expect("next");
        assert_eq!(reference(p.dict(next).expect("bead"), b"V"), Some(at));
        at = next;
        if at == first {
            return out;
        }
    }
}

fn holds(d: &PdfDocument, page: usize) -> bool {
    let words = format!("words of page {page}");
    d.doc.objects.values().any(|o| match o {
        Object::Stream(s) => crate::filters::stream_bytes(&d.doc, s)
            .is_ok_and(|b| String::from_utf8_lossy(&b).contains(&words)),
        _ => false,
    })
}

fn bookmarks(d: &PdfDocument) -> Vec<(String, Option<usize>)> {
    d.outline()
        .into_iter()
        .map(|i| {
            let p = match i.target {
                Some(LinkTarget::Page { index, .. }) => Some(index),
                _ => None,
            };
            (i.title, p)
        })
        .collect()
}

#[test]
fn deleting_a_page_takes_only_what_is_on_it() {
    let mut d = doc();
    let before = object_map(&d);
    d.delete_pages(&[2]).expect("deleted");
    let r = again(&mut d, "our-delete.pdf");
    assert_eq!(labels(&r), ["i", "ii", "1", "A-7", "A-8"]);
    assert_eq!(links(&r, 0), [None, Some(2), Some(3), Some(1)]);
    assert_eq!(
        fields(&r),
        [
            row("both", "shared", 1),
            row("group.four", "iv", 2),
            row("only_two", "second", 1)
        ]
    );
    assert_eq!(tags(&r), [Some(0), Some(1), Some(2), Some(3), Some(4)]);
    assert_eq!(beads(&r), [1, 2]);
    assert_eq!(r.attachments().len(), 1);
    assert_eq!(
        bookmarks(&r).iter().map(|b| b.1).collect::<Vec<_>>(),
        [Some(0), Some(1), None, Some(2), None, Some(3)]
    );
    assert!(!holds(&r, 3) && holds(&r, 4));
    d.undo();
    assert_eq!(object_map(&d), before);
    let r = again(&mut d, "our-delete-undone.pdf");
    assert_eq!(links(&r, 0), [Some(2), Some(3), Some(4), Some(1)]);
    assert!(holds(&r, 3));
}

#[test]
fn moving_and_turning_round_keep_everything() {
    let mut d = doc();
    d.move_pages(&[1], 6).expect("moved");
    let r = again(&mut d, "our-move.pdf");
    // Labels number places, as in the reference editor.
    assert_eq!(labels(&r), ["i", "ii", "1", "2", "A-7", "A-8"]);
    assert_eq!(links(&r, 0), [Some(1), Some(2), Some(3), Some(5)]);
    assert_eq!(fields(&r).len(), 5);
    assert_eq!(beads(&r), [5, 1, 2]);
    assert_eq!(
        tags(&r),
        [Some(0), Some(5), Some(1), Some(2), Some(3), Some(4)]
    );
    d.reverse_pages(&[]).expect("reversed");
    assert_eq!(links(&d, 5), [Some(4), Some(3), Some(2), Some(0)]);
}

#[test]
fn a_copied_page_has_its_own_fields_and_tags() {
    let mut d = doc();
    let before = object_map(&d);
    assert_eq!(d.duplicate_pages(&[1, 3]), Ok(vec![2, 5]));
    let r = again(&mut d, "our-duplicate.pdf");
    assert_eq!(labels(&r), ["i", "ii", "iii", "1", "2", "3", "A-7", "A-8"]);
    assert_eq!(
        fields(&r),
        [
            row("both", "shared", 1),
            row("both", "shared", 3),
            row("both_2", "shared", 2),
            row("group.four", "iv", 4),
            row("group.four_2", "iv", 5),
            row("group.three", "iii", 3),
            row("only_two", "second", 1),
            row("only_two_2", "second", 2),
        ]
    );
    assert_eq!(tags(&r), (0..8).map(Some).collect::<Vec<_>>());
    assert_eq!(links(&r, 0), [Some(3), Some(4), Some(6), Some(1)]);
    assert_eq!(beads(&r), [1, 3, 4]);
    // Filling the copy leaves the original as it is.
    d.undo();
    assert_eq!(object_map(&d), before);
}

#[test]
fn pasted_pages_leave_the_labels_of_the_others() {
    let mut d = doc();
    let before = object_map(&d);
    // Between the pages 1 and 2: the copies join that range, nothing before them changes.
    assert_eq!(d.copy_pages(&[0, 1], Some(3)), Ok(vec![3, 4]));
    assert_eq!(labels(&d), ["i", "ii", "1", "2", "3", "4", "A-7", "A-8"]);
    assert!(fields(&d).contains(&row("only_two_2", "second", 4)));
    d.undo();
    assert_eq!(object_map(&d), before);
    // Before the pages and behind the last one.
    assert_eq!(d.copy_pages(&[4], Some(0)), Ok(vec![0]));
    assert_eq!(labels(&d), ["i", "ii", "iii", "1", "2", "A-7", "A-8"]);
    d.undo();
    assert_eq!(d.copy_pages(&[1, 2], Some(99)), Ok(vec![6, 7]));
    assert_eq!(
        labels(&d),
        ["i", "ii", "1", "2", "A-7", "A-8", "A-9", "A-10"]
    );
}

#[test]
fn replacing_a_page_keeps_the_links_to_it() {
    let mut d = doc();
    let new = crate::edit_tests::pages_pdf(2);
    assert_eq!(d.replace_pages(&[2], &new, Some(&[0])), Ok(1));
    let r = again(&mut d, "our-replace.pdf");
    assert_eq!(labels(&r), ["i", "ii", "1", "2", "A-7", "A-8"]);
    assert_eq!(links(&r, 0), [Some(2), Some(3), Some(4), Some(1)]);
    assert_eq!(bookmarks(&r)[2].1, Some(2));
    assert!(!holds(&r, 3));
    assert_eq!(fields(&r).len(), 3);
    d.undo();
    assert!(holds(&again(&mut d, "our-replace-undone.pdf"), 3));
}

#[test]
fn extracted_pages_carry_nothing_of_the_others() {
    let d = doc();
    let bytes = d
        .extract_pages(&[0, 3], SaveOptions::default())
        .expect("extracted");
    keep(&bytes, "our-extract.pdf");
    let r = open(bytes);
    assert_eq!(links(&r, 0), [None, Some(1), None, None]);
    assert_eq!(fields(&r), [row("group.four", "iv", 1)]);
    assert_eq!(tags(&r), [Some(0), Some(1)]);
    assert_eq!(
        (1..=6).filter(|p| holds(&r, *p)).collect::<Vec<_>>(),
        [1, 4]
    );
    assert_eq!(r.attachments().len(), 0);
}

#[test]
fn pages_of_another_file_bring_their_fields_names_and_tags() {
    let mut d = doc();
    let before = object_map(&d);
    assert_eq!(d.insert_pdf(2, FILE, Some(&[0, 1, 3])), Ok(3));
    let r = again(&mut d, "our-insert.pdf");
    assert_eq!(
        labels(&r),
        ["i", "ii", "iii", "iv", "v", "1", "2", "A-7", "A-8"]
    );
    // The links of the page that came in open the pages that came with it.
    assert_eq!(links(&r, 2), [None, Some(4), None, Some(3)]);
    assert_eq!(links(&r, 0), [Some(5), Some(6), Some(7), Some(1)]);
    assert_eq!(
        fields(&r)
            .into_iter()
            .map(|f| (f.0, f.2))
            .collect::<Vec<_>>(),
        [
            ("both".to_owned(), 1),
            ("both".to_owned(), 5),
            ("both_2".to_owned(), 3),
            ("group.four".to_owned(), 6),
            ("group.three".to_owned(), 5),
            ("group_2.four".to_owned(), 4),
            ("only_two".to_owned(), 1),
            ("only_two_2".to_owned(), 3),
        ]
    );
    assert_eq!(tags(&r), (0..9).map(Some).collect::<Vec<_>>());
    d.undo();
    assert_eq!(object_map(&d), before);
    // Into a plain file: the form comes with the pages.
    let mut d = open(crate::edit_tests::pages_pdf(1));
    assert_eq!(d.append_pdf(FILE), Ok(6));
    let r = again(&mut d, "our-append.pdf");
    assert_eq!(fields(&r).len(), 5);
    assert_eq!(links(&r, 1), [Some(3), Some(4), Some(5), Some(2)]);
}
