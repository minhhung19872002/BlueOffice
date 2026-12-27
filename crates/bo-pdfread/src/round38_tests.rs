//! Round 38: text in forms on a hidden layer, turning a page without the page tree, comments and
//! fields that come along with a page laid on as a layer.
use crate::tests::build_pdf;
use crate::{standard_fonts, Anchor, LayerImport, LayerTo, PdfDocument, RenderOptions};

fn doc(objs: &[&str]) -> PdfDocument {
    PdfDocument::open(build_pdf(objs), standard_fonts()).expect("opens")
}

fn stream(dict: &str, s: &str) -> String {
    format!("<< {dict} /Length {} >>\nstream\n{s}\nendstream", s.len())
}

const FONT: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>";

#[test]
fn text_in_forms_of_a_hidden_layer_is_noted_not_drawn() {
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 200 200]";
    let outer = stream(
        &format!("{form} /OC 7 0 R /Resources << /XObject << /In 6 0 R >> >>"),
        "/In Do",
    );
    let inner = stream(
        &format!("{form} /Resources << /Font << /F 8 0 R >> >>"),
        "BT /F 12 Tf 20 100 Td (deep) Tj ET 0 0 9 9 re f",
    );
    let page = stream("", "/Out Do");
    let mut d = doc(&[
        "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [7 0 R] /D << /OFF [7 0 R] >> >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R \
         /Resources << /XObject << /Out 5 0 R >> >> >>",
        &page,
        &outer,
        &inner,
        "<< /Type /OCG /Name (Off) >>",
        FONT,
    ]);
    let look = |d: &mut PdfDocument| {
        let p = d.render(0, RenderOptions::default()).expect("renders");
        let veiled = p.chars.iter().filter(|c| c.veil.is_some()).count();
        let paints = |c: &&bo_render::Command| {
            use bo_render::Command as C;
            matches!(c, C::Glyphs { .. } | C::Path { .. })
        };
        let drawn = p.list.commands.iter().filter(paints).count();
        (p.chars.len(), veiled, drawn)
    };
    assert_eq!(look(&mut d), (4, 4, 0));
    d.set_layer_on(0, true);
    let (all, veiled, drawn) = look(&mut d);
    assert_eq!((all, veiled), (4, 0));
    assert!(drawn > 0);
}

#[test]
fn a_turned_page_is_the_only_object_that_changes() {
    let mut d = doc(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 200 100] /Rotate 90 >>",
        "<< /Type /Page /Parent 2 0 R >>",
        "<< /Type /Page /Parent 2 0 R >>",
    ]);
    let shape = |d: &PdfDocument, i| d.page_info(i).map(|p| (p.rotate, p.width, p.height));
    d.rotate_pages(&[1], 1).expect("turns");
    assert_eq!(shape(&d, 0), Some((90, 100.0, 200.0)));
    assert_eq!(shape(&d, 1), Some((180, 200.0, 100.0)));
    assert!(!d.has_structural_edits());
    assert!(d.undo());
    assert_eq!(shape(&d, 1), Some((90, 100.0, 200.0)));
    assert!(d.redo());
    d.rotate_pages(&[1], -1).expect("turns");
    d.rotate_pages(&[1], -2).expect("turns");
    let saved = d.save().expect("saves");
    assert_eq!(saved.windows(5).filter(|w| w == b"%%EOF").count(), 2);
    let d = PdfDocument::open(saved, standard_fonts()).expect("opens");
    assert_eq!(shape(&d, 0), Some((90, 100.0, 200.0)));
    assert_eq!(shape(&d, 1), Some((270, 100.0, 200.0)));
}

/// 100 × 100 points: a square comment, one more on a hidden layer, a filled field without a
/// look of its own.
fn source() -> PdfDocument {
    let look = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 20 20]",
        "0 0 20 20 re f",
    );
    let hidden = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 20 20]",
        "1 1 7 7 re f",
    );
    doc(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [8 0 R] /DA (/Helv 0 Tf 0 g) >> \
         /OCProperties << /OCGs [9 0 R] /D << /OFF [9 0 R] >> >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [4 0 R 5 0 R 8 0 R] >>",
        "<< /Type /Annot /Subtype /Square /Rect [10 10 30 30] /AP << /N 6 0 R >> >>",
        "<< /Type /Annot /Subtype /Square /Rect [40 10 60 30] /OC 9 0 R /AP << /N 7 0 R >> >>",
        &look,
        &hidden,
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (f) /V (value) /Rect [10 50 90 70] >>",
        "<< /Type /OCG /Name (Off) >>",
    ])
}

#[test]
fn comments_and_fields_come_along_as_they_look() {
    let target = || {
        doc(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
        ])
    };
    let mut how = LayerImport {
        from: 0,
        page: 0,
        to: LayerTo::New {
            name: "Plan".into(),
            group: None,
        },
        angle: 0.0,
        scale: 1.0,
        relative: true,
        across: (0.0, Anchor::Center),
        along: (0.0, Anchor::Center),
        opacity: 1.0,
        behind: false,
    };
    let mut d = target();
    d.import_layer(&mut source(), &how).expect("imports");
    assert_eq!(d.annotations(), []);
    assert_eq!(d.form_fields().len(), 0);
    let p = d.render(0, RenderOptions::default()).expect("renders");
    let said: String = p.chars.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(said, "value");
    let all = crate::forms_tests::all_bytes(&d.save().expect("saves"));
    let has = |what: &[u8]| all.windows(what.len()).any(|w| w == what);
    assert!(has(b"0 0 20 20 re"));
    assert!(!has(b"1 1 7 7 re"), "what a hidden layer holds stays out");
    // With the layers of the page, the hidden comment comes along hidden.
    how.to = LayerTo::Copy;
    let mut d = target();
    d.import_layer(&mut source(), &how).expect("imports");
    let layers: Vec<bool> = d.layers().iter().map(|l| l.on).collect();
    assert_eq!(layers, [false]);
    let all = crate::forms_tests::all_bytes(&d.save().expect("saves"));
    assert!(all.windows(12).any(|w| w == b"1 1 7 7 re f"));
}

fn note(d: &mut PdfDocument, author: &str, text: &str) {
    d.add_annotation(&crate::NewAnnot {
        kind: crate::AnnotKind::Note,
        page: 0,
        rects: vec![[20.0, 20.0, 40.0, 40.0]],
        contents: text.into(),
        author: author.into(),
        color: [255, 220, 0],
    })
    .expect("note");
}

fn said(d: &PdfDocument) -> Vec<(String, String)> {
    let mut v: Vec<_> = d
        .annotations()
        .into_iter()
        .map(|a| (a.author, a.contents))
        .collect();
    v.sort();
    v
}

#[test]
fn reviewers_exchange_new_changed_and_deleted_comments() {
    let base = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] >>",
    ];
    let (mut an, mut bo) = (doc(&base), doc(&base));
    note(&mut an, "An", "one");
    note(&mut an, "An", "two");
    let (first, n) = an.publish_comments("An", None).expect("file");
    assert_eq!(n, 2);
    let got = bo.receive_comments(&first).expect("taken in");
    assert_eq!((got.added, got.changed, got.removed), (2, 0, 0));
    let again = bo.receive_comments(&first).expect("taken in");
    assert_eq!(again, crate::Received::default());
    let one = |d: &PdfDocument, text: &str| {
        let all = d.annotations();
        all.into_iter().find(|a| a.contents == text).expect("there")
    };
    // Bo answers the second one; An changes the first and deletes the second.
    let two = one(&bo, "two");
    bo.reply_to_annotation(&two, "Bo", "why?").expect("reply");
    let (reply, n) = bo.publish_comments("Bo", None).expect("file");
    assert_eq!(n, 1);
    assert_eq!(an.receive_comments(&reply).expect("taken in").added, 1);
    let a = one(&an, "one");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    an.set_annotation_contents(&a, "one!").expect("changed");
    let two = one(&an, "two");
    an.delete_comment_thread(&two).expect("deleted");
    let (second, n) = an.publish_comments("An", Some(&first)).expect("file");
    assert_eq!(n, 1);
    let got = bo.receive_comments(&second).expect("taken in");
    assert_eq!((got.added, got.changed, got.removed), (0, 1, 1));
    assert_eq!(said(&bo), [("An".to_owned(), "one!".to_owned())]);
    // One step back for all of it.
    assert!(bo.undo());
    assert_eq!(said(&bo).len(), 3);
    // Bo's reply is still in the file put out before: it does not come back without its comment.
    assert_eq!(an.receive_comments(&reply).expect("taken in").added, 0);
    assert_eq!(said(&an).len(), 1);
    assert!(an.receive_comments(b"%PDF-1.4").is_err());
}

/// A CFF font of the first 35 glyphs of the predefined charset; only `A` (the last) has a shape.
fn whole_cff() -> Vec<u8> {
    let mut f = vec![1, 0, 4, 1];
    f.extend([0, 1, 1, 1, 2, b'T']); // names
    let at = (f.len() + 5 + 9 + 2 + 2) as u8;
    f.extend([0, 1, 1, 1, 10]);
    // CharStrings, and a private dictionary of no bytes.
    f.extend([28, 0, at, 17, 139, 28, 0, at, 18]);
    f.extend([0, 0, 0, 0]); // no strings, no subroutines
    let shape = [139, 139, 21, 239, 6, 239, 7, 39, 6, 14];
    f.extend([0, 35, 1]);
    f.extend(1..=35);
    f.push(35 + shape.len() as u8);
    f.extend([14; 34]);
    f.extend(shape);
    f
}

#[test]
fn a_font_with_the_predefined_charset_shows_its_text() {
    let mut hex = String::new();
    for b in whole_cff() {
        hex.push(char::from_digit(u32::from(b >> 4), 16).expect("digit"));
        hex.push(char::from_digit(u32::from(b & 15), 16).expect("digit"));
    }
    let mut d = doc(&[
        "<< /Type /Catalog /Pages 2 0 R /ViewerPreferences << /DisplayDocTitle true >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R \
         /Resources << /Font << /F 5 0 R >> >> >>",
        &stream("", "BT /F 100 Tf 20 100 Td (A) Tj ET"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /T /FirstChar 65 /LastChar 65 /Widths [600] \
         /Encoding /WinAnsiEncoding /FontDescriptor 6 0 R >>",
        "<< /Type /FontDescriptor /FontName /T /Flags 32 /FontBBox [0 0 100 100] /FontFile3 7 0 R >>",
        &stream("/Subtype /Type1C /Filter /ASCIIHexDecode", &hex),
    ]);
    let opts = RenderOptions {
        text_as_paths: true,
        ..RenderOptions::default()
    };
    let page = d.render(0, opts).expect("renders");
    assert_eq!(page.chars.len(), 1);
    assert!(!page.cut);
    assert!(!page.list.commands.is_empty(), "the letter has no shape");
    // No title in the document: its file name is shown.
    assert_eq!(d.shown_title(), None);
}

#[test]
fn a_map_of_millions_of_lines_is_drawn_to_its_end() {
    let mut s = String::from("0 0 m\n");
    for _ in 0..4_100_000 {
        s.push_str("1 1 l\n");
    }
    s.push_str("S 1 0 0 rg 5 5 50 50 re f");
    let mut d = doc(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R >>",
        &stream("", &s),
    ]);
    let page = d.render(0, RenderOptions::default()).expect("renders");
    assert_eq!(page.list.commands.len(), 2);
}

#[test]
fn a_file_with_object_streams_keeps_them_when_it_is_saved() {
    let packed = |b: &[u8]| b.windows(7).any(|w| w == b"/ObjStm");
    let mut d = doc(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] >>",
    ]);
    assert!(!d.file_style().object_streams);
    let opts = crate::SaveOptions {
        object_streams: true,
        ..crate::SaveOptions::default()
    };
    let file = d.save_full(opts).expect("saved");
    let open = |b: &[u8]| PdfDocument::open(b.to_vec(), standard_fonts()).expect("opens");
    let mut d = open(&file);
    d.delete_pages(&[1]).expect("deleted");
    let out = d.save().expect("saved");
    assert!(packed(&out));
    assert_eq!(open(&out).page_count(), 1);
    // The same with a password.
    let mut locked = open(&out);
    note(&mut locked, "An", "secret");
    locked.set_password("open", "own").expect("set");
    let file = locked.save().expect("saved");
    assert!(packed(&file));
    assert!(!file.windows(6).any(|w| w == b"secret"));
    let again = |b: &[u8]| {
        PdfDocument::open_with_password(b.to_vec(), standard_fonts(), "open").expect("opens")
    };
    let mut locked = again(&file);
    assert_eq!(locked.annotations()[0].contents, "secret");
    note(&mut locked, "An", "more");
    assert_eq!(again(&locked.save().expect("saved")).annotations().len(), 2);
    // More saves of the same document, appended and whole.
    for n in 1..4 {
        note(&mut d, "An", &n.to_string());
        let out = d.save().expect("saved");
        assert_eq!(open(&out).annotations().len(), n, "save {n}");
        d.insert_blank_page(1, 300.0, 200.0).expect("blank");
        let out = d.save().expect("saved");
        assert_eq!(open(&out).page_count(), n + 1, "save {n}");
        assert!(packed(&out));
    }
}

/// Two pages with the same resources: the first draws two pictures (one of them inside a form),
/// the second only the first picture.
fn pictures() -> PdfDocument {
    let picture = |bytes: &str| {
        stream(
            "/Type /XObject /Subtype /Image /Width 2 /Height 1 /BitsPerComponent 8 \
             /ColorSpace /DeviceRGB",
            bytes,
        )
    };
    let page = |c: u32| {
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents {c} 0 R /Resources 9 0 R >>")
    };
    let both = stream(
        "",
        "q 20 0 0 20 10 10 cm /A Do Q q 20 0 0 20 50 10 cm /B Do Q q 9 0 0 9 5 80 cm /C Do Q",
    );
    doc(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
        &page(5),
        &page(6),
        &both,
        &stream("", "q 20 0 0 20 10 10 cm /A Do Q"),
        &picture("SHARED"),
        &picture("SECRET"),
        "<< /XObject << /A 7 0 R /B 8 0 R /C 10 0 R >> >>",
        &picture("STAYED"),
    ])
}

#[test]
fn a_deleted_picture_leaves_the_file_and_comes_back_with_undo() {
    let has = |file: &[u8], what: &[u8]| {
        let all = crate::forms_tests::all_bytes(file);
        all.windows(what.len()).any(|w| w == what)
    };
    let delete = |d: &mut PdfDocument, k: usize| {
        d.delete_objects(0, &[k]).expect("deleted");
    };
    let mut d = pictures();
    delete(&mut d, 1);
    let copy = d.snapshot().expect("copies");
    let out = d.save().expect("saves");
    for file in [&copy, &out] {
        assert!(!has(file, b"SECRET"));
        assert!(has(file, b"SHARED") && has(file, b"STAYED"));
    }
    // A later save, whole or appended, does not bring it back.
    d.rotate_pages(&[0], 1).expect("turns");
    assert!(!has(&d.save().expect("saves"), b"SECRET"));
    assert!(!has(
        &d.save_full(crate::SaveOptions::default()).expect("saves"),
        b"SECRET"
    ));
    // Undo does.
    while d.undo() {}
    let back = d.save().expect("saves");
    assert!(has(&back, b"SECRET"));
    let mut again = PdfDocument::open(back, standard_fonts()).expect("opens");
    assert_eq!(again.page_objects(0).expect("objects").len(), 3);
    // One another page still draws stays.
    let mut d = pictures();
    delete(&mut d, 0);
    assert!(has(&d.save().expect("saves"), b"SHARED"));
}

#[test]
fn a_filled_field_names_the_fonts_of_the_form() {
    let form = || {
        doc(&[
            "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] /DA (/Helv 0 Tf 0 g) \
             /DR << /Font << /Helv 5 0 R >> >> >> >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Annots [4 0 R] >>",
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (f) /DA (/Helv 9 Tf 0 g) \
             /Rect [10 50 190 70] >>",
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        ])
    };
    let fill = |text: &str| {
        let mut d = form();
        let f = d.form_fields().remove(0);
        d.set_field_text(&f, text).expect("filled");
        let out = d.save().expect("saves");
        let mut d = PdfDocument::open(out.clone(), standard_fonts()).expect("opens");
        let p = d.render(0, RenderOptions::default()).expect("renders");
        let said: String = p.chars.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(said, text);
        out.len()
    };
    assert!(fill("Plain text") < 4_000);
    // Letters the font may not have come with a typeface of ours.
    assert!(fill("Tiếng Việt") > 50_000);
}
