//! A whole file put into another one.
use crate::edit::object_map;
use crate::{standard_fonts, LinkTarget, OutlineItem, PdfDocument};

const FILE: &[u8] = include_bytes!("../testdata/page-references.pdf");

fn open(bytes: Vec<u8>) -> PdfDocument {
    PdfDocument::open(bytes, standard_fonts()).expect("opens")
}

/// Save, keep a copy for another reader, open again.
fn again(d: &mut PdfDocument, name: &str) -> PdfDocument {
    let bytes = d.save().expect("saves");
    if let Some(dir) = std::env::var_os("BO_WRITE_R27") {
        std::fs::write(std::path::Path::new(&dir).join(name), &bytes).expect("written");
    }
    open(bytes)
}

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

fn list(d: &PdfDocument) -> Vec<(usize, String, Option<usize>)> {
    let mut v = Vec::new();
    flat(&d.outline(), 0, &mut v);
    v
}

fn top_tags(d: &PdfDocument) -> Vec<String> {
    let cat = d.doc.catalog().expect("catalog");
    let get = |o: &lopdf::Object| {
        let o = o
            .as_reference()
            .map_or(o, |r| d.doc.get_object(r).expect("there"));
        o.as_dict().expect("dictionary").clone()
    };
    let tree = get(cat.get(b"StructTreeRoot").expect("a tree"));
    let list = |d: &lopdf::Dictionary| match d.get(b"K") {
        Ok(lopdf::Object::Array(a)) => a.clone(),
        Ok(o) => vec![o.clone()],
        Err(_) => Vec::new(),
    };
    let kids = list(&tree);
    let name = |k: &lopdf::Object| {
        let d = get(k);
        let s = d.get(b"S").and_then(lopdf::Object::as_name).expect("type");
        let n = list(&d).len();
        format!("{} {n}", String::from_utf8_lossy(s))
    };
    kids.iter().map(name).collect()
}

#[test]
fn a_whole_file_brings_its_bookmarks_files_and_tags() {
    let mut d = open(crate::edit_tests::pages_pdf(3));
    let before = object_map(&d);
    let theirs = list(&open(FILE.to_vec()));
    assert_eq!(d.insert_file(1, FILE, "other.pdf"), Ok(6));
    let r = again(&mut d, "our-insert28.pdf");
    let mut want = vec![(0, "other.pdf".to_owned(), None)];
    want.extend(
        theirs
            .iter()
            .map(|(k, t, p)| (k + 1, t.clone(), p.map(|p| p + 1))),
    );
    assert_eq!(list(&r), want);
    assert!(r.outline()[0].open);
    assert_eq!(r.attachments().len(), 1);
    // The untagged document has one Document element with the tags of the pages that came.
    assert_eq!(top_tags(&r), ["Document 6"]);
    d.undo();
    assert_eq!(object_map(&d), before);
}

#[test]
fn a_second_file_goes_after_the_first_and_the_documents_own_bookmarks() {
    let mut d = open(FILE.to_vec());
    let own = list(&d);
    d.insert_file(6, FILE, "one.pdf").expect("inserts");
    d.insert_file(0, FILE, "two.pdf").expect("inserts");
    let r = again(&mut d, "our-insert28b.pdf");
    let l = list(&r);
    assert_eq!(l.len(), 3 * own.len() + 2);
    assert_eq!(l[own.len()].1, "one.pdf");
    assert_eq!(l[2 * own.len() + 1].1, "two.pdf");
    // A bookmark that names its destination opens the page that came with it.
    let named = |from: usize| {
        let mut i = l[from..].iter();
        i.find(|b| b.1 == "Three named").and_then(|b| b.2)
    };
    let at = own.iter().find(|b| b.1 == "Three named").and_then(|b| b.2);
    let at = at.expect("a page");
    assert_eq!(named(0), Some(at + 6));
    assert_eq!(named(own.len()), Some(at + 12));
    assert_eq!(named(2 * own.len() + 1), Some(at));
    assert_eq!(r.attachments().len(), 3);
    assert_eq!(top_tags(&r), ["Document 18"]);
}

#[test]
fn picked_pages_bring_no_bookmarks() {
    let mut d = open(crate::edit_tests::pages_pdf(1));
    d.insert_pdf(1, FILE, Some(&[2, 3])).expect("inserts");
    assert!(d.outline().is_empty() && d.attachments().is_empty());
    assert_eq!(top_tags(&d), ["Document 2"]);
}
