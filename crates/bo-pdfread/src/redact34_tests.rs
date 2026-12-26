//! What was redacted is looked for in the saved file: every string and every stream unpacked.
use super::*;
use crate::tests::build_pdf;
use crate::{standard_fonts, HiddenData, Permissions, SaveOptions};

fn open(bytes: Vec<u8>) -> PdfDocument {
    PdfDocument::open(bytes, standard_fonts()).expect("opens")
}

fn stream(dict: &str, s: &str) -> String {
    let n = s.len();
    format!("<< {dict} /Length {n} >>\nstream\n{s}\nendstream")
}

const PICTURE: &str =
    "/Type /XObject /Subtype /Image /Width 4 /Height 2 /ColorSpace /DeviceGray /BitsPerComponent 8";

/// Everything a file says: itself, its strings as text and its streams unpacked and as text.
fn said(file: &[u8]) -> String {
    let doc = open(file.to_vec());
    let mut out = String::from_utf8_lossy(file).into_owned();
    let mut open: Vec<&Object> = doc.doc.objects.values().collect();
    open.extend(doc.doc.trailer.iter().map(|(_, o)| o));
    while let Some(o) = open.pop() {
        match o {
            Object::String(s, _) => out.push_str(&text_string(s)),
            Object::Name(n) => out.push_str(&String::from_utf8_lossy(n)),
            Object::Array(a) => open.extend(a),
            Object::Dictionary(d) => open.extend(d.iter().map(|(_, o)| o)),
            Object::Stream(s) => {
                open.extend(s.dict.iter().map(|(_, o)| o));
                let b = filters::stream_bytes(&doc.doc, s).unwrap_or_else(|_| s.content.clone());
                out.push_str(&String::from_utf8_lossy(&b));
                for op in Lexer::new(&b) {
                    for a in &op.args {
                        match a {
                            Object::String(s, _) => out.push_str(&text_string(s)),
                            Object::Array(a) => {
                                let parts = a.iter().filter_map(|o| o.as_str().ok());
                                out.extend(parts.map(text_string));
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
        out.push('\n');
    }
    out
}

/// Words and data under the area of [`sample`].
const SECRETS: [&str; 12] = [
    "Secretword",
    "Layerword",
    "Fieldword",
    "Noteword",
    "Linkword",
    "PICTUREA",
    "BROKENPX",
    "UNDRAWND",
    "THUMBPIC",
    "Pagepiece",
    "Fileindex",
    "Datasetword",
];

/// What stays.
const PUBLIC: [&str; 6] = [
    "Publicword",
    "PICTUREB",
    "Otherpage",
    "Nobody",
    "Drawing of a boat",
    "Farfield",
];

const AREA: [f32; 4] = [0.0, 0.0, 300.0, 145.0];

/// Two pages with the same resources; the upper half of the first is to be redacted.
fn sample() -> Vec<u8> {
    let xmp = "<x:xmpmeta><dc:title>About Secretword</dc:title></x:xmpmeta>";
    let content = "/OC /oc1 BDC BT /F1 12 Tf 20 270 Td (Layerword) Tj ET EMC \
        /P <</MCID 0 /ActualText (Secretword)>> BDC BT /F1 12 Tf 20 250 Td (Secretword) Tj ET EMC \
        /Span /told BDC BT /F1 12 Tf 20 230 Td (Secret) Tj (word) Tj ET EMC \
        q 40 0 0 40 20 160 cm /A Do Q q 40 0 0 40 90 160 cm /C Do Q \
        /P <</MCID 1 /Alt (Drawing of a boat)>> BDC BT /F1 12 Tf 20 60 Td (Publicword) Tj ET EMC \
        q 40 0 0 40 200 20 cm /B Do Q";
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R /StructTreeRoot 12 0 R /Metadata 16 0 R \
         /AcroForm << /Fields [17 0 R 18 0 R] /CO [17 0 R] /XFA 21 0 R >> \
         /PieceInfo << /Maker << /Private (Fileindex) >> >> \
         /OCProperties << /OCGs [11 0 R] /D << /OFF [11 0 R] >> >> >>"
            .to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /Resources << /Font << /F1 10 0 R >> \
         /XObject << /A 7 0 R /B 8 0 R /C 9 0 R /D 22 0 R >> \
         /Properties << /oc1 11 0 R /told << /Alt (Secretword) /MCID 5 >> >> >> >>"
            .to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 5 0 R /Thumb 23 0 R \
         /PieceInfo << /Maker << /Private (Pagepiece) >> >> /Annots [17 0 R 18 0 R 19 0 R 20 0 R] >>"
            .to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 6 0 R >>".to_owned(),
        stream("", content),
        stream(
            "",
            "BT /F1 12 Tf 20 250 Td (Otherpage) Tj ET q 40 0 0 40 20 160 cm /B Do Q",
        ),
        stream(PICTURE, "PICTUREA"),
        stream(PICTURE, "PICTUREB"),
        stream(&format!("{PICTURE} /Filter /Unknown"), "BROKENPX"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        "<< /Type /OCG /Name (Layer) >>".to_owned(),
        "<< /Type /StructTreeRoot /K 13 0 R >>".to_owned(),
        "<< /S /Document /P 12 0 R /Alt (All about Secretword) /K [14 0 R 15 0 R] >>".to_owned(),
        "<< /S /P /P 13 0 R /Pg 3 0 R /K 0 /ActualText (Secretword) /T (Secretword) /E (Secretword) >>"
            .to_owned(),
        "<< /S /Figure /P 13 0 R /Pg 3 0 R /K [<< /Type /MCR /MCID 1 >>] /Alt (Drawing of a boat) >>"
            .to_owned(),
        stream("/Type /Metadata /Subtype /XML", xmp),
        "<< /FT /Tx /T (name) /V (Fieldword) /DV (Fieldword) /Subtype /Widget \
         /Rect [100 240 200 260] /DA (/F1 12 Tf 0 g) /P 3 0 R >>"
            .to_owned(),
        "<< /FT /Tx /T (far) /V (Farfield) /Subtype /Widget /Rect [100 20 180 40] \
         /DA (/F1 12 Tf 0 g) /P 3 0 R >>"
            .to_owned(),
        "<< /Type /Annot /Subtype /Text /Contents (Noteword) /Rect [150 200 170 220] >>".to_owned(),
        "<< /Type /Annot /Subtype /Link /Rect [20 245 90 262] \
         /A << /S /URI /URI (https://example.com/Linkword) >> >>"
            .to_owned(),
        stream("", "<data><name>Datasetword</name></data>"),
        stream(PICTURE, "UNDRAWND"),
        stream(PICTURE, "THUMBPIC"),
    ];
    let refs: Vec<&str> = objs.iter().map(String::as_str).collect();
    let mut doc = open(build_pdf(&refs));
    doc.set_info("Title", "About Secretword").expect("title");
    doc.set_info("Author", "Nobody").expect("author");
    doc.save_full(SaveOptions {
        compress: false,
        ..SaveOptions::default()
    })
    .expect("sample")
}

fn is_clean(file: &[u8], what: &str) {
    let s = said(file);
    for w in SECRETS {
        assert!(!s.contains(w), "{what}: {w}");
    }
    for w in PUBLIC {
        assert!(s.contains(w), "{what}: {w} is gone");
    }
}

#[test]
fn nothing_redacted_is_in_the_saved_file() {
    let plain = sample();
    let all = said(&plain);
    for w in SECRETS.iter().chain(&PUBLIC) {
        assert!(all.contains(w), "{w} is not in the sample");
    }
    // The same file saved by an appended update, with object streams, and encrypted.
    let mut d = open(plain.clone());
    d.set_info("Subject", "Second revision").expect("info");
    let appended = d.save().expect("appends");
    assert!(appended.starts_with(&plain) && appended.len() > plain.len());
    let packed = SaveOptions {
        object_streams: true,
        ..SaveOptions::default()
    };
    let streams = open(plain.clone()).save_full(packed).expect("packs");
    assert!(streams.windows(6).any(|w| w == b"ObjStm"));
    let mut d = open(plain.clone());
    d.set_protection("", "owner", Permissions::default(), true)
        .expect("protects");
    let locked = d.save().expect("encrypts");
    for (file, name) in [
        (plain, "plain"),
        (appended, "appended"),
        (streams, "object streams"),
        (locked, "encrypted"),
    ] {
        let encrypted = name == "encrypted";
        let marked = || {
            let mut d = open(file.clone());
            assert_eq!(d.is_encrypted(), encrypted);
            let r = d.redact(&[(0, AREA)]).expect("redacts");
            assert!(r.changed >= 8 && r.properties, "{r:?}");
            assert_eq!(r.left, [], "{name}");
            d
        };
        // Save.
        let mut d = marked();
        let saved = d.save().expect("saves");
        is_clean(&saved, name);
        assert_eq!(open(saved).is_encrypted(), encrypted);
        // An undo after it has nothing to bring back, whatever is done next.
        assert!(!d.can_undo());
        d.rotate_pages(&[1], 1).expect("turns");
        while d.undo() {}
        d.set_info("Subject", "Third").expect("info");
        is_clean(&d.save().expect("saves again"), name);
        is_clean(&d.save_full(packed).expect("anew"), name);
        // Save As in its other forms.
        is_clean(&marked().save_full(packed).expect("packed"), name);
        is_clean(
            &marked().save_full(SaveOptions::default()).expect("full"),
            name,
        );
        // Undone before a save, all is there again.
        let mut d = marked();
        assert!(d.undo());
        let s = said(&d.save().expect("saves"));
        assert!(SECRETS.iter().all(|w| s.contains(w)), "{name}");
    }
}

#[test]
fn what_another_page_draws_stays() {
    // The picture both pages show, at the lower right of the first.
    let mut d = open(sample());
    d.redact(&[(0, [195.0, 235.0, 245.0, 285.0])])
        .expect("redacts");
    let saved = d.save().expect("saves");
    assert!(said(&saved).contains("PICTUREB"));
    let mut d = open(saved);
    let kinds = |d: &mut PdfDocument, p: usize| {
        let all = d.page_objects(p).expect("objects");
        all.iter().filter(|o| o.kind == ObjectKind::Image).count()
    };
    assert_eq!((kinds(&mut d, 0), kinds(&mut d, 1)), (1, 1));
}

#[test]
fn pages_that_repeat_the_words_are_told() {
    let page = |content: usize| {
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents {content} 0 R >>")
    };
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 \
         /Resources << /Font << /F1 9 0 R >> >> >>"
            .to_owned(),
        page(6),
        page(7),
        page(8),
        // The first page says it a second time, below the area.
        stream(
            "",
            "BT /F1 12 Tf 20 250 Td (This is Harriet Lane) Tj 0 -200 Td (for Harriet) Tj ET",
        ),
        stream("", "BT /F1 12 Tf 20 250 Td (This page, not this one) Tj ET"),
        stream("", "BT /F1 12 Tf 20 250 Td [(Har) -20 (riet)] TJ ET"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    let refs: Vec<&str> = objs.iter().map(String::as_str).collect();
    let mut d = open(build_pdf(&refs));
    let r = d.redact(&[(0, [0.0, 0.0, 300.0, 100.0])]).expect("redacts");
    assert_eq!((r.pages, r.left), (vec![0, 2], Vec::new()));
    // Those pages are left as they are.
    let text = said(&d.save().expect("saves"));
    assert!(text.contains("for Harriet") && text.contains("riet") && !text.contains("Lane"));
    // Nothing said, nothing told.
    let r = d
        .redact(&[(1, [0.0, 200.0, 300.0, 300.0])])
        .expect("redacts");
    assert_eq!(r.pages, [] as [usize; 0]);
}

#[test]
fn what_cannot_be_removed_is_told() {
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R /Outlines 6 0 R /AcroForm << /Fields [8 0 R] >> /Names \
         << /JavaScript << /Names [(a) << /S /JavaScript /JS (say Harriet) >>] >> \
         /EmbeddedFiles << /Names [(f) << /F (f.txt) /EF << /F 9 0 R >> >>] >> >> >>"
            .to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> /Annots [8 0 R 10 0 R] >>"
            .to_owned(),
        stream("", "BT /F1 12 Tf 20 250 Td (Harriet Lane) Tj ET"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        "<< /Type /Outlines /First 7 0 R /Last 7 0 R /Count 1 >>".to_owned(),
        "<< /Title (Harriet) /Parent 6 0 R /Dest [3 0 R /Fit] >>".to_owned(),
        "<< /FT /Tx /T (who) /V (Harriet) /Subtype /Widget /Rect [20 20 90 40] /P 3 0 R >>"
            .to_owned(),
        stream("/Type /EmbeddedFile", "file"),
        "<< /Type /Annot /Subtype /Text /Contents (ask Harriet) /Rect [150 20 170 40] >>"
            .to_owned(),
    ];
    let refs: Vec<&str> = objs.iter().map(String::as_str).collect();
    let mut d = open(build_pdf(&refs));
    let r = d.redact(&[(0, [0.0, 0.0, 300.0, 100.0])]).expect("redacts");
    assert_eq!(
        r.left,
        [
            Leftover::Bookmarks,
            Leftover::Fields,
            Leftover::Comments,
            Leftover::Attachments,
            Leftover::Other
        ]
    );
    assert!(!r.properties);
    // They are not touched without asking.
    let again = open(d.save().expect("saves"));
    assert_eq!(again.outline()[0].title, "Harriet");
    assert_eq!(again.form_fields()[0].value, "Harriet");
}

#[test]
fn a_redaction_that_fails_changes_nothing() {
    let mut d = open(sample());
    assert!(d.redact(&[(0, AREA), (9, AREA)]).is_err());
    assert!(!d.can_undo() && !d.can_redo());
    let s = said(&d.save().expect("saves"));
    assert!(SECRETS.iter().all(|w| s.contains(w)));
}

#[test]
fn hidden_data_leaves_the_file_as_well() {
    let mut d = open(sample());
    d.remove_hidden_data(HiddenData::all()).expect("removes");
    let saved = said(&d.save().expect("saves"));
    for w in ["Nobody", "Noteword", "Layerword", "Fieldword"] {
        assert!(!saved.contains(w), "{w}");
    }
    assert!(!d.can_undo());
}

#[test]
fn words_are_found_again_in_other_texts() {
    let words = |s: &str| {
        let mut w = Words::default();
        w.add(s);
        w
    };
    let w = words("the contract of Nguyễn Văn An from 2020");
    assert!(w.in_text("Lương của VĂN AN"));
    assert!(w.in_text("Budget 2020"));
    assert!(!w.in_text("the end of all"));
    assert!(words("An").in_text("Hỏi An nhé") && !words("An").in_text("Analysis"));
    assert!(words("山田").in_text("山田太郎"));
    assert!(!words("5").in_text("5 pages"));
}
