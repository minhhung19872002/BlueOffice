//! Filling a form of thousands of fields. `BO_BIG_FORM=<fields>` times the steps:
//! `cargo test -p bo-pdfread --test big_form -- --nocapture`.

#[allow(dead_code)]
mod common;

use bo_pdfread::{FieldKind, PdfDocument};
use common::pdf;
use std::time::Instant;

/// `n` text fields, fifty to a page, in groups of ten; every hundredth has a kid widget more.
fn form(n: u32) -> Vec<u8> {
    let pages = n.div_ceil(50);
    let (page, field, group) = (10, 10 + pages, 10 + pages + n);
    let list = |r: std::ops::Range<u32>| -> String { r.map(|i| format!("{i} 0 R ")).collect() };
    let mut o = vec![
        (
            1,
            format!(
                "<</Type/Catalog/Pages 2 0 R/AcroForm<</DA(/Helv 10 Tf 0 g)/DR<</Font<</Helv 3 0 R>>>>/Fields[{}]>>>>",
                list(group..group + n.div_ceil(10))
            ),
        ),
        (2, format!("<</Type/Pages/Count {pages}/Kids[{}]>>", list(page..page + pages))),
        (3, "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>".into()),
    ];
    for p in 0..pages {
        let own = field + p * 50..field + ((p + 1) * 50).min(n);
        o.push((
            page + p,
            format!(
                "<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Annots[{}]>>",
                list(own)
            ),
        ));
    }
    for i in 0..n {
        let y = 740 - (i % 50) * 14;
        o.push((
            field + i,
            format!(
                "<</Type/Annot/Subtype/Widget/FT/Tx/T(f{i})/F 4/Parent {} 0 R/P {} 0 R/Rect[72 {y} 300 {}]>>",
                group + i / 10,
                page + i / 50,
                y + 12
            ),
        ));
    }
    for g in 0..n.div_ceil(10) {
        let kids = field + g * 10..field + ((g + 1) * 10).min(n);
        o.push((group + g, format!("<</T(g{g})/Kids[{}]>>", list(kids))));
    }
    let o: Vec<(u32, Vec<u8>)> = o.into_iter().map(|(k, b)| (k, b.into_bytes())).collect();
    pdf(&o)
}

#[test]
fn a_big_form_is_filled() {
    let n = std::env::var("BO_BIG_FORM")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3000);
    let bytes = form(n);
    let mut t = Instant::now();
    let mut step = |what: &str| {
        println!("{what}: {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
        t = Instant::now();
    };
    let mut d = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("opens");
    step("open");
    let fields = d.form_fields();
    step("list the fields");
    assert_eq!(fields.len(), n as usize);
    assert!(fields.iter().all(|f| f.kind == FieldKind::Text));
    d.fill_text(&fields[0], "first").expect("fills");
    step("fill the first field");
    for f in fields.iter().skip(1).step_by(n as usize / 50) {
        d.fill_text(f, "value").expect("fills");
    }
    step("fill fifty more");
    for _ in 0..20 {
        let _ = d.recalculate();
    }
    step("recalculate twenty times");
    for _ in 0..50 {
        assert_eq!(d.form_fields().len(), n as usize);
    }
    step("list the fields fifty times");
    let saved = d.save().expect("saves");
    step("save");
    let again = PdfDocument::open(saved, bo_pdfread::standard_fonts()).expect("opens");
    let filled = again
        .form_fields()
        .iter()
        .filter(|f| !f.value.is_empty())
        .count();
    assert!(filled >= 50, "{filled}");
}

/// The kept list of fields follows the edits and the pages.
#[test]
fn the_list_of_fields_follows_every_change() {
    let mut d = PdfDocument::open(form(120), bo_pdfread::standard_fonts()).expect("opens");
    let first = d.form_fields();
    assert_eq!(d.form_fields(), first);
    d.fill_text(&first[7], "seven").expect("fills");
    assert_eq!(d.form_fields()[7].value, "seven");
    d.undo();
    assert_eq!(d.form_fields()[7].value, first[7].value);
    d.insert_blank_page(0, 200.0, 200.0).expect("inserts");
    assert_eq!(d.form_fields()[7].page, first[7].page + 1);
    d.rotate_pages(&[1], 1).expect("rotates");
    assert_ne!(d.form_fields()[7].rect, first[7].rect);
}
