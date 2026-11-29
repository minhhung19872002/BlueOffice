//! Page number format of a section (ECMA-376 Part 1, §17.6.12 pgNumType @w:fmt): read,
//! written for a new document and kept when the section is rewritten.
// Test helpers may unwrap: a panic is the desired failure mode here.
#![allow(clippy::unwrap_used)]

use bo_docx::{read_docx, write_docx};
use bo_model::{
    Block, Document, PageNumberFormat, ParaProps, Paragraph, Run, RunProps, Section, Twips,
};
use bo_opc::{Limits, Package};

fn part(bytes: &[u8], name: &str) -> String {
    let pkg = Package::read(bytes, &Limits::default()).unwrap();
    String::from_utf8(pkg.part(name).unwrap().data.clone()).unwrap()
}

fn section(text: &str) -> Section {
    Section::new(vec![Block::Paragraph(Paragraph::new(
        ParaProps::default(),
        vec![Run::text(text, RunProps::default())],
    ))])
}

#[test]
fn page_number_format_round_trips() {
    let mut s1 = section("Front matter");
    s1.layout.page_number_format = PageNumberFormat::LowerRoman;
    let mut s2 = section("Chapter");
    s2.page_number_start = Some(1);
    let mut s3 = section("Annex");
    s3.layout.page_number_format = PageNumberFormat::NumberInDash;
    s3.page_number_start = Some(7);
    let doc = Document {
        sections: vec![s1, s2, s3],
        ..Default::default()
    };
    let bytes = write_docx(&doc).unwrap();
    let xml = part(&bytes, "/word/document.xml");
    assert!(xml.contains("<w:pgNumType w:fmt=\"lowerRoman\"/>"), "{xml}");
    assert!(xml.contains("<w:pgNumType w:start=\"1\"/>"));
    assert!(xml.contains("<w:pgNumType w:fmt=\"numberInDash\" w:start=\"7\"/>"));
    let mut back = read_docx(&bytes).unwrap();
    let fmts: Vec<_> = back
        .sections
        .iter()
        .map(|s| (s.layout.page_number_format, s.page_number_start))
        .collect();
    assert_eq!(
        fmts,
        [
            (PageNumberFormat::LowerRoman, None),
            (PageNumberFormat::Decimal, Some(1)),
            (PageNumberFormat::NumberInDash, Some(7)),
        ]
    );
    // A rewritten section keeps its format.
    back.sections[0].page.margin_left = Twips(1800);
    back.sections[0].src = None;
    let again = read_docx(&write_docx(&back).unwrap()).unwrap();
    assert_eq!(
        again.sections[0].layout.page_number_format,
        PageNumberFormat::LowerRoman
    );
    assert_eq!(again.sections[0].page.margin_left, Twips(1800));
}
