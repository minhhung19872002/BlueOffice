//! Jobs written as PDF files: nothing goes to a printer here.
use super::super::paper32::tests::{pdf, settings};
use super::*;
use bo_ui::{Orientation, PrintColor, PrintLayout};

fn doc() -> PdfDocument {
    PdfDocument::open(pdf(), bo_pdfread::standard_fonts()).expect("pdf")
}

fn text(d: &mut PdfDocument, page: usize) -> String {
    let p = d.render(page, bo_pdfread::RenderOptions::default());
    bo_pdfread::TextLayer::new(p.expect("renders").chars).text()
}

#[test]
fn a_printed_file_keeps_the_text() {
    let mut s = settings();
    s.printer = "To file".into();
    assert!(ours(&s, "To file"));
    let (bytes, n) = file(&doc(), "Report", &s, None).expect("written");
    assert_eq!(n, 1);
    let mut d = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("opens");
    assert_eq!(text(&mut d, 0).trim(), "Document management system");
    let i = d.page_info(0).expect("page");
    assert!((i.width - A4.0).abs() < 0.1 && (i.height - A4.1).abs() < 0.1);
    // Two copies side by side on Letter, landscape.
    s.copies = 2;
    s.pages = vec![0, 0];
    s.paper = Some((612.0, 792.0));
    s.orientation = Orientation::Landscape;
    s.layout = PrintLayout::Multiple {
        per_sheet: 2,
        order: bo_ui::PageOrder::Horizontal,
        border: true,
        margin: 14.4,
        custom: None,
    };
    let (bytes, n) = file(&doc(), "Report", &s, None).expect("written");
    let mut d = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("opens");
    assert_eq!((n, d.page_count()), (2, 2));
    assert_eq!(text(&mut d, 1).matches("management").count(), 2);
    let i = d.page_info(0).expect("page");
    // The wide pages lie on their side on the paper: the sheet is shown upright.
    assert!((i.width - 612.0).abs() < 0.1 && (i.height - 792.0).abs() < 0.1);
}

#[test]
fn only_pdf_printers_are_written_here() {
    let mut s = settings();
    s.printer = SYSTEM.into();
    assert!(ours(&s, "To file"));
    s.color = PrintColor::BlackWhite;
    assert!(!ours(&s, "To file"));
    s.color = PrintColor::Color;
    s.as_image = true;
    assert!(!ours(&s, "To file"));
    s.printer = "Laser".into();
    s.as_image = false;
    assert!(!ours(&s, "To file"));
}
