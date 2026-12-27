use super::{dpi_of, scan_pdf};
use crate::editor_tests::{window, Fixed};
use crate::reader_window::ReaderRequest;
use bo_pdfread::PdfDocument;
use std::path::Path;

/// A white 24-bit bitmap of `w` × `h` at `ppm` pixels per metre.
fn bmp(w: u32, h: u32, ppm: u32) -> Vec<u8> {
    let row = (w as usize * 3).div_ceil(4) * 4;
    let mut b = b"BM".to_vec();
    for v in [54 + (row as u32) * h, 0, 54, 40, w, h] {
        b.extend(v.to_le_bytes());
    }
    b.extend([1, 0, 24, 0]);
    for v in [0, 0, ppm, ppm, 0, 0] {
        b.extend(v.to_le_bytes());
    }
    b.resize(54 + row * h as usize, 255);
    b
}

fn size(pdf: Vec<u8>) -> (f32, f32) {
    let d = PdfDocument::open(pdf, bo_pdfread::standard_fonts()).expect("opens");
    let p = d.page_info(0).expect("page");
    (p.width, p.height)
}

#[test]
fn a_scan_is_as_large_as_its_sheet() {
    // A4 at 150 dpi (5906 pixels per metre), and the same without saying so.
    for ppm in [5906, 0, 3780] {
        let (w, h) = size(scan_pdf(&bmp(1240, 1754, ppm)).expect("page"));
        assert!(
            (w - 595.0).abs() < 2.0 && (h - 842.0).abs() < 2.0,
            "{ppm}: {w} {h}"
        );
    }
    assert!((dpi_of(b"", 2480) - 300.0).abs() < 0.1);
    assert!(scan_pdf(b"nothing").is_none());
}

#[test]
fn scanned_pages_become_a_document_or_go_into_the_open_one() {
    let mut w = window(2);
    let p = Path::new("1.bmp");
    let page = bmp(100, 140, 5906);
    let scan = |w: &mut crate::EditorWindow| {
        let r = w.take_requests();
        assert!(
            matches!(&r[..], [ReaderRequest::Command(c)] if c == "host.scan"),
            "{r:?}"
        );
        w.file_picked("scan36", p, &page);
        w.file_picked("scan36done", p, b"");
    };
    w.run("conv.scanner", &Fixed);
    scan(&mut w);
    w.form8_button("more");
    scan(&mut w);
    w.form8_button("ok");
    let mut r = w.take_requests();
    let Some(ReaderRequest::OpenDocument { bytes, .. }) = r.pop() else {
        panic!("a document");
    };
    let d = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("opens");
    assert_eq!(d.page_count(), 2);
    w.run("org9.insertScanner", &Fixed);
    scan(&mut w);
    w.form8_button("ok");
    assert_eq!(w.view().expect("view").page_count(), 3);
    // Cancelled in the system's window: nothing happens; no scanner: it says so.
    w.run("conv.scanner", &Fixed);
    w.file_picked("scan36done", p, b"");
    assert!(w.form8.is_empty());
    w.file_picked("scan36done", p, b"none");
    assert_eq!(w.form8.len(), 1);
}
