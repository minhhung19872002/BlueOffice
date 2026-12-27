use super::{free_face, iso_date, Archive24};
use crate::tests::build_pdf;
use crate::{standard_fonts, PdfDocument, Profile, Verdict};

/// A profile header good enough for the check: RGB, version 2.
fn srgb() -> Vec<u8> {
    let mut b = vec![0; 132];
    b[8] = 2;
    b[16..20].copy_from_slice(b"RGB ");
    b[36..40].copy_from_slice(b"acsp");
    b
}

fn page(catalog: &str, font: &str, content: &str) -> PdfDocument {
    page_with(catalog, font, content, &[])
}

fn page_with(catalog: &str, font: &str, content: &str, more: &[&str]) -> PdfDocument {
    let content = format!(
        "<< /Length {} >>\nstream\n{content}\nendstream",
        content.len()
    );
    let mut objs = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R \
         /Resources << /Font << /F 5 0 R >> >> >>"
            .to_owned(),
        content,
        format!("<< /Type /Font {font} >>"),
    ];
    objs.extend(more.iter().map(|o| (*o).to_owned()));
    let refs: Vec<&str> = objs.iter().map(String::as_str).collect();
    PdfDocument::open(build_pdf(&refs), standard_fonts()).expect("opens")
}

fn failed(a: &Archive24) -> Vec<(&'static str, String)> {
    a.findings
        .iter()
        .filter(|f| f.verdict == Verdict::Fail)
        .map(|f| (f.key, f.detail.clone()))
        .collect()
}

fn save(d: &PdfDocument, part: Profile) -> Archive24 {
    d.save_pdfa24(part, &srgb()).expect("runs")
}

const HELV: &str = "/Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding";
const TEXT: &str = "BT /F 12 Tf 10 50 Td (Caf\\351 page) Tj ET";

fn claims(bytes: &[u8]) -> bool {
    bytes.windows(12).any(|w| w == b"pdfaid:part>")
}

#[test]
fn a_plain_file_becomes_pdfa_and_the_open_one_stays() {
    let d = page("", HELV, TEXT);
    let a = save(&d, Profile::PdfA2);
    assert_eq!(failed(&a), []);
    let fonts = a.done.iter().find(|x| x.0 == "fonts").expect("embedded");
    assert_eq!(fonts.1, "Helvetica-Bold → LiberationSans-Bold");
    let bytes = a.bytes.expect("saved");
    assert!(claims(&bytes));
    let mut new = PdfDocument::open(bytes, standard_fonts()).expect("opens");
    let text: String = new
        .render(0, crate::RenderOptions::default())
        .expect("draws")
        .chars
        .iter()
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(text, "Café page");
    let claim = new.preflight_on(Profile::PdfA2, 0..1);
    let claim = claim.iter().find(|f| f.key == "claim").expect("claim");
    assert_eq!(claim.detail, "PDF/A-2b");
    // The open document: no metadata, no program, nothing to undo.
    assert!(d.xmp18().is_none() && d.edit_count() == 0);
}

#[test]
fn what_cannot_be_done_truthfully_stops_it_and_nothing_is_claimed() {
    let odd = "/Subtype /TrueType /BaseFont /Calibri /Encoding /WinAnsiEncoding";
    let wide = format!("{HELV} /FirstChar 67 /LastChar 67 /Widths [500]");
    let cases = vec![
        (page("", odd, TEXT), "embedded", "Calibri"),
        // The file gives a width of its own: the free face would not fit it.
        (page("", &wide, TEXT), "embedded", "Helvetica-Bold"),
        (
            page("", HELV, "0 1 0 0 k 0 0 9 9 re f"),
            "aIntent",
            "DeviceCMYK",
        ),
        (
            page(
                "/OpenAction << /S /JavaScript /JS (app.alert\\(1\\)) >>",
                HELV,
                TEXT,
            ),
            "actions",
            "JavaScript",
        ),
        (page("", HELV, "0 0 9 9 re f zz"), "aContent", "zz"),
        (
            page("/AcroForm << /Fields [] /XFA (x) >>", HELV, TEXT),
            "aDocument",
            "XFA",
        ),
    ];
    for (d, key, detail) in cases {
        let a = save(&d, Profile::PdfA2);
        assert!(a.bytes.is_none(), "{key}");
        let f = failed(&a);
        assert!(
            f.iter().any(|x| x.0 == key && x.1.contains(detail)),
            "{key} {detail}: {f:?}"
        );
        assert!(a.findings.iter().all(|f| f.key != "claim"));
    }
}

#[test]
fn attached_files_go_along_in_part_three_only() {
    let d = page_with(
        "/Names << /EmbeddedFiles << /Names [(note.txt) 6 0 R] >> >>",
        HELV,
        TEXT,
        &[
            "<< /Type /Filespec /F (note.txt) /EF << /F 7 0 R >> >>",
            "<< /Type /EmbeddedFile /Length 5 >>\nstream\nhello\nendstream",
        ],
    );
    let a = save(&d, Profile::PdfA2);
    assert!(a.bytes.is_none());
    assert_eq!(failed(&a)[0].0, "attachments");
    let a = save(&d, Profile::PdfA3);
    assert_eq!(failed(&a), []);
    let new = PdfDocument::open(a.bytes.expect("saved"), standard_fonts()).expect("opens");
    assert_eq!(new.attachments().len(), 1);
    assert!(new.xmp18().is_some_and(|x| x.contains("part>3<")));
}

#[test]
fn free_faces_stand_for_the_fonts_of_their_width_only() {
    assert_eq!(free_face("Helvetica"), Some(4));
    assert_eq!(free_face("Arial,BoldItalic"), Some(7));
    assert_eq!(free_face("TimesNewRomanPS-BoldMT"), Some(1));
    assert_eq!(free_face("Times-Roman"), Some(0));
    assert_eq!(free_face("CourierNewPSMT"), Some(8));
    for other in [
        "ArialNarrow",
        "Arial-Black",
        "Symbol",
        "ZapfDingbats",
        "Calibri",
    ] {
        assert_eq!(free_face(other), None, "{other}");
    }
}

#[test]
fn dates_become_iso_or_are_left_out() {
    let d = |s: &str| iso_date(s).unwrap_or_default();
    assert_eq!(d("D:20260102030405+07'00'"), "2026-01-02T03:04:05+07:00");
    assert_eq!(d("D:20260102"), "2026-01-02T00:00:00Z");
    assert_eq!(d("yesterday"), "");
}
