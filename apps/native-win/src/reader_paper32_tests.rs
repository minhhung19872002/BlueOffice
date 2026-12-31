//! What a printed page holds: the document, never the window's selection. Nothing is printed
//! here: the page pictures made for the printer are looked at.
use super::*;
use bo_pdfread::{AnnotKind, NewAnnot, PrintWhat};
use bo_ui::{Input, PrintColor, PrintSettings, ReaderWindow, TextMeasure, TextStyle};
use std::fmt::Write as _;

pub(crate) struct Fixed;
impl TextMeasure for Fixed {
    fn measure(&self, text: &str, style: TextStyle) -> (f32, f32) {
        (
            text.chars().count() as f32 * style.size * 0.5,
            style.size * 1.3,
        )
    }
}

/// One Letter page with a line of text.
pub(crate) fn pdf() -> Vec<u8> {
    let text = "BT /F1 24 Tf 72 700 Td (Document management system) Tj ET";
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [4 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 5 0 R \
         /Resources << /Font << /F1 3 0 R >> >> >>"
            .to_owned(),
        format!("<< /Length {} >>\nstream\n{text}\nendstream", text.len()),
    ];
    let mut out = "%PDF-1.7\n".to_owned();
    let mut at = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        at.push(out.len());
        let _ = write!(out, "{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let xref = out.len();
    let _ = write!(out, "xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
    for a in at {
        let _ = writeln!(out, "{a:010} 00000 n ");
    }
    let _ = write!(
        out,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objs.len() + 1
    );
    out.into_bytes()
}

pub(crate) fn settings() -> PrintSettings {
    PrintSettings {
        printer: String::new(),
        copies: 1,
        collate: true,
        pages: vec![0],
        scaling: bo_ui::PrintScaling::Fit,
        grayscale: false,
        auto_rotate: true,
        auto_center: true,
        layout: bo_ui::PrintLayout::Size,
        duplex: bo_ui::Duplex::Off,
        view: None,
        orientation: bo_ui::Orientation::Portrait,
        what: PrintWhat::DocumentAndMarkups,
        as_image: false,
        overprint: false,
        paper_by_page: false,
        image_dpi: 150,
        color: PrintColor::Color,
        paper: None,
        margins: [0.0; 4],
        bleed: false,
    }
}

/// A window with "management" selected and a yellow highlight over "system".
fn window() -> ReaderWindow {
    let doc = PdfDocument::open(pdf(), bo_pdfread::standard_fonts()).expect("pdf");
    let mut w = ReaderWindow::new("en-US");
    let (width, height) = (1500.0, 1100.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    w.open(doc, "test.pdf", None);
    let v = w.view_mut().expect("view");
    assert_eq!(v.find("system", false, false), 1);
    let rects = v.selection_rects();
    assert_eq!(rects.len(), 1);
    let mark = NewAnnot {
        kind: AnnotKind::Highlight,
        page: 0,
        rects,
        color: [255, 237, 0],
        author: String::new(),
        contents: String::new(),
    };
    v.doc_mut().add_annotation_with(&mark, 1.0).expect("mark");
    v.set_selection(None);
    w
}

fn count(img: &PageImage, what: impl Fn(&[u8]) -> bool) -> usize {
    img.pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| what(*p))
        .count()
}

#[test]
fn a_printed_page_has_the_marks_and_never_the_selection() {
    let device = Device::new().expect("Direct2D hardware or WARP");
    // As in the window.
    let screen = super::super::page_text();
    device.set_text_rendering(screen);
    let mut w = window();
    // The print path at the dialog's three kinds of resolution ("Print as image" 150 dpi).
    for dpi in [72.0, 150.0, 300.0] {
        let scale = dpi / 72.0;
        let v = w.view_mut().expect("view");
        v.set_selection(None);
        let plain = printed_page(&device, v.doc_mut(), 0, scale, &settings()).expect("page");
        assert_eq!(v.find("management", false, false), 1);
        assert!(!v.selection_rects().is_empty(), "text is selected");
        let doc = v.doc_mut();
        let selected = printed_page(&device, doc, 0, scale, &settings()).expect("page");
        assert_eq!(plain.pixels, selected.pixels);
        // SnapShot and exported pictures.
        let extra = RenderExtra::default();
        let picture = paper_image(&device, doc, 0, scale, extra).expect("page");
        for img in [&selected, &picture] {
            // The highlight keeps its own colour.
            assert!(count(img, |p| p[..3] == [255, 237, 0]) > 200, "{dpi}");
            // No blue anywhere: neither a selection tint nor a mark in a wrong colour.
            let blue = |p: &[u8]| i16::from(p[2]) > i16::from(p[0]) + 8;
            assert_eq!(count(img, blue), 0, "{dpi}");
        }
    }
}

#[test]
fn a_blue_mark_prints_blue_and_a_page_without_markups_has_none() {
    let device = Device::new().expect("Direct2D hardware or WARP");
    let screen = TextRendering::ClearType {
        gamma: 1.8,
        contrast: 1.0,
        level: 1.0,
    };
    device.set_text_rendering(screen);
    let mut w = window();
    let doc = w.view_mut().expect("view").doc_mut();
    let what = PrintWhat::Document;
    let s = PrintSettings { what, ..settings() };
    let bare = printed_page(&device, doc, 0, 1.0, &s).expect("page");
    // Grey letters only: no colour fringes on paper, and the window keeps its own setting.
    assert_eq!(count(&bare, |p| p[0] != p[1] || p[1] != p[2]), 0);
    assert_eq!(device.text_rendering(), screen);
    let mark = NewAnnot {
        kind: AnnotKind::Highlight,
        page: 0,
        rects: vec![[72.0, 300.0, 200.0, 320.0]],
        color: [84, 175, 255],
        author: String::new(),
        contents: String::new(),
    };
    doc.add_annotation_with(&mark, 1.0).expect("mark");
    let page = printed_page(&device, doc, 0, 1.0, &settings()).expect("page");
    assert!(count(&page, |p| p[..3] == [84, 175, 255]) > 2000);
}

#[test]
fn letters_are_outlines_when_the_font_is_refused() {
    let mut tried = Vec::new();
    let r = with_outlines(|outlines| {
        tried.push(outlines);
        if outlines {
            Ok(7)
        } else {
            Err("unsupported font".to_owned())
        }
    });
    assert_eq!((r, tried), (Ok(7), vec![false, true]));
    // Both ways give the same page: outlines leave nothing out.
    let device = Device::new().expect("Direct2D hardware or WARP");
    let mut doc = PdfDocument::open(pdf(), bo_pdfread::standard_fonts()).expect("pdf");
    let dark = |img: &PageImage| count(img, |p| p[0] < 128);
    let glyphs = paper_image(&device, &mut doc, 0, 2.0, RenderExtra::default()).expect("page");
    let opts = RenderOptions {
        text_as_paths: true,
        ..RenderOptions::default()
    };
    let p = doc.render(0, opts).expect("page");
    let paths = device
        .render_page(&p.list, doc.fonts(), 2.0, &|_| None)
        .expect("page");
    let (a, b) = (dark(&glyphs), dark(&paths));
    assert!(a > 500 && a.abs_diff(b) * 5 < a, "{a} {b}");
    // A page that cannot be drawn is an error, not an empty sheet.
    assert!(printed_page(&device, &mut doc, 9, 1.0, &settings()).is_err());
}
