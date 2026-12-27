//! A story that ends with a table gets the empty paragraph after it that desktop word processors
//! add; a file nobody edited is saved as it was.
#![allow(clippy::unwrap_used)]

use bo_docx::{read_docx, write_docx};
use bo_model::{Block, Document, Run, RunContent, RunProps};
use bo_opc::{Limits, Package};

const TABLE: &str = "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>ô</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";

fn file(name: &str) -> Vec<u8> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/doc")
        .join(name);
    std::fs::read(p).unwrap()
}

/// A file of the corpus with `part` changed by `f`.
fn changed(name: &str, part: &str, f: impl Fn(&str) -> String) -> Vec<u8> {
    let mut pkg = Package::read(&file(name), &Limits::default()).unwrap();
    let old = String::from_utf8(pkg.part(part).unwrap().data.clone()).unwrap();
    let new = f(&old);
    assert_ne!(old, new, "{name}");
    pkg.put_part(part, new.into_bytes());
    pkg.write().unwrap()
}

fn part(bytes: &[u8], name: &str) -> String {
    let pkg = Package::read(bytes, &Limits::default()).unwrap();
    String::from_utf8(pkg.part(name).unwrap().data.clone()).unwrap()
}

fn main_part(bytes: &[u8]) -> String {
    part(bytes, "/word/document.xml")
}

/// White space aside.
fn squeezed(xml: &str) -> String {
    xml.split_ascii_whitespace().collect()
}

fn closed(blocks: &[Block]) -> bool {
    matches!(blocks, [.., Block::Table(_) | Block::Opaque(_), Block::Paragraph(p)] if p.runs.is_empty())
}

/// Text at the start of the first paragraph.
fn edit(d: &mut Document) {
    let p = (d.sections[0].blocks.iter_mut())
        .find_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            _ => None,
        })
        .unwrap();
    p.runs.insert(0, Run::text("mới", RunProps::default()));
}

/// Unchanged as it was; edited with the paragraph, which is then one of the file.
fn round_trip(bytes: &[u8]) {
    let d = read_docx(bytes).unwrap();
    let blocks = &d.sections.last().unwrap().blocks;
    assert!(closed(blocks));
    let same = write_docx(&d).unwrap();
    assert_eq!(squeezed(&main_part(&same)), squeezed(&main_part(bytes)));
    let mut e = d.clone();
    edit(&mut e);
    let saved = write_docx(&e).unwrap();
    let xml = main_part(&saved);
    let end = &xml[xml.rfind("</w:tbl>").unwrap()..];
    assert_eq!(end.matches("<w:p>").count(), 1, "{end}");
    let back = read_docx(&saved).unwrap();
    assert_eq!(back.sections.last().unwrap().blocks.len(), blocks.len());
    assert_eq!(
        squeezed(&main_part(&write_docx(&back).unwrap())),
        squeezed(&xml)
    );
}

#[test]
fn a_body_that_ends_with_a_table() {
    round_trip(&file("office-25-cv.docx"));
    round_trip(&file("office-01-cong-van.docx"));
}

#[test]
fn a_body_that_ends_with_a_table_in_a_content_control() {
    let control = format!("<w:sdt><w:sdtPr><w:id w:val=\"5\"/></w:sdtPr><w:sdtContent>{TABLE}</w:sdtContent></w:sdt><w:sectPr");
    round_trip(&changed(
        "comments-01-basic.docx",
        "/word/document.xml",
        |x| {
            let at = x.rfind("<w:sectPr").unwrap();
            format!("{}{control}{}", &x[..at], &x[at + "<w:sectPr".len()..])
        },
    ));
}

#[test]
fn a_cell_that_ends_with_a_table() {
    let outer = TABLE.replace("</w:p></w:tc>", &format!("</w:p>{TABLE}</w:tc>"));
    let bytes = changed("comments-01-basic.docx", "/word/document.xml", |x| {
        x.replacen("<w:body>", &format!("<w:body>{outer}<w:p/>"), 1)
    });
    let d = read_docx(&bytes).unwrap();
    let Block::Table(t) = &d.sections[0].blocks[0] else {
        panic!("table");
    };
    assert!(closed(&t.rows[0].cells[0].blocks));
    let same = main_part(&write_docx(&d).unwrap());
    assert_eq!(squeezed(&same), squeezed(&main_part(&bytes)));
    let mut e = d.clone();
    edit(&mut e);
    let xml = main_part(&write_docx(&e).unwrap());
    assert!(!squeezed(&xml).contains("</w:tbl></w:tc>"), "{xml}");
}

#[test]
fn a_note_that_ends_with_a_table() {
    let name = "/word/footnotes.xml";
    let bytes = changed("notes-01-footnotes.docx", name, |x| {
        let at = x.rfind("</w:footnote>").unwrap();
        format!("{}{TABLE}{}", &x[..at], &x[at..])
    });
    let d = read_docx(&bytes).unwrap();
    assert_eq!(d.footnotes.values().filter(|b| closed(b)).count(), 1);
    let same = write_docx(&d).unwrap();
    assert_eq!(part(&same, name), part(&bytes, name));
    let mut e = d.clone();
    let note = e.footnotes.values_mut().find(|b| closed(b)).unwrap();
    let Some(Block::Paragraph(p)) = note.first_mut() else {
        panic!("paragraph");
    };
    p.runs.push(Run::text("mới", RunProps::default()));
    let xml = part(&write_docx(&e).unwrap(), name);
    assert!(!xml.contains("</w:tbl></w:footnote>"), "{xml}");
}

#[test]
fn a_text_box_that_ends_with_a_table() {
    let bytes = changed("office-07-hop-van-ban.docx", "/word/document.xml", |x| {
        x.replace("</w:txbxContent>", &format!("{TABLE}</w:txbxContent>"))
    });
    let d = read_docx(&bytes).unwrap();
    let texts: Vec<&Vec<Block>> = (d.sections.iter().flat_map(|s| &s.blocks))
        .filter_map(Block::as_paragraph)
        .flat_map(|p| p.runs.iter().flat_map(|r| &r.content))
        .filter_map(|c| match c {
            RunContent::Image(i) => i.shape.as_ref()?.text.as_ref(),
            _ => None,
        })
        .collect();
    assert!(!texts.is_empty() && texts.iter().all(|b| closed(b)));
    let same = main_part(&write_docx(&d).unwrap());
    assert_eq!(squeezed(&same), squeezed(&main_part(&bytes)));
}

/// Measured: headers and footers stay as they are, also when edited.
#[test]
fn a_header_may_end_with_a_table() {
    let name = "/word/header1.xml";
    let bytes = changed("sections-02-header-footer.docx", name, |x| {
        let at = x.rfind("</w:hdr>").unwrap();
        format!("{}{TABLE}{}", &x[..at], &x[at..])
    });
    let d = read_docx(&bytes).unwrap();
    let ends = (d.sections.iter())
        .flat_map(|s| [&s.headers.default, &s.headers.first, &s.headers.even])
        .flatten()
        .filter(|b| matches!(b.last(), Some(Block::Table(_))))
        .count();
    assert!(ends > 0);
}
