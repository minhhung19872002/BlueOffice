//! Files whose cross-reference table or objects are damaged: the latest version of an object
//! is the one shown, and objects that cannot be read are made known (ISO 32000-1 §7.5.6,
//! §7.5.7).

#[allow(dead_code)]
mod common;

use bo_pdfread::PdfDocument;
use common::{pdf, stream};

fn open(b: Vec<u8>) -> PdfDocument {
    PdfDocument::open(b, bo_pdfread::standard_fonts()).expect("opens")
}

fn page(width: u32) -> Vec<u8> {
    format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 {width} 200]>>").into_bytes()
}

fn file() -> Vec<u8> {
    pdf(&[
        (1, b"<</Type/Catalog/Pages 2 0 R>>".to_vec()),
        (2, b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec()),
        (3, page(300)),
        (4, b"(note)".to_vec()),
    ])
}

#[test]
fn an_update_in_an_object_stream_wins_over_the_older_page() {
    let mut b = file();
    let mut content = b"3 0 ".to_vec();
    content.extend(page(500));
    b.extend_from_slice(b"6 0 obj\n");
    b.extend(stream("/Type/ObjStm/N 1/First 4", &content));
    // The table of the update is lost.
    b.extend_from_slice(b"\nendobj\nstartxref\n99999999\n%%EOF\n");
    let mut d = open(b);
    let width = |d: &PdfDocument| d.page_info(0).map(|p| p.width);
    assert_eq!(width(&d), Some(500.0));
    let saved = d.save_full(bo_pdfread::SaveOptions::default());
    assert_eq!(width(&open(saved.expect("saves"))), Some(500.0));
}

#[test]
fn objects_that_cannot_be_read_are_counted() {
    assert!(open(file()).unreadable_objects().is_empty());
    let mut b = file();
    let at = b.windows(6).position(|w| w == b"(note)").expect("note");
    b[at..at + 6].copy_from_slice(b")note)");
    assert_eq!(open(b).unreadable_objects(), [(4, 0)]);
}
