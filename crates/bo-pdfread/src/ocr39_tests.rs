use super::*;
use crate::tests::build_pdf;
use crate::{standard_fonts, TextLayer};

/// A page of 360 x 180 points under one grey picture of 720 x 360 dots with two black bars,
/// shown turned by `rotate` degrees, with one typed word at the bottom.
fn scan(rotate: u16) -> PdfDocument {
    scan_of(rotate, 360.0)
}

/// The scanned page with its picture `across` points wide.
fn scan_of(rotate: u16, across: f32) -> PdfDocument {
    let mut dots = String::new();
    for y in 0..360u32 {
        for x in 0..720u32 {
            let bar = (100..160).contains(&y) && (100..300).contains(&x);
            let bar = bar || ((100..160).contains(&y) && (340..500).contains(&x));
            let _ = write!(dots, "{:02X}", if bar { 16 } else { 224 });
        }
    }
    let img = format!(
        "<< /Type /XObject /Subtype /Image /Width 720 /Height 360 /ColorSpace /DeviceGray \
         /BitsPerComponent 8 /Filter /ASCIIHexDecode /Length {} >>\nstream\n{dots}>\nendstream",
        dots.len() + 1
    );
    let down = across / 2.0;
    let text =
        format!("q {across} 0 0 {down} 0 0 cm /Im0 Do Q BT /F1 12 Tf 20 20 Td (typed) Tj ET");
    let content = format!("<< /Length {} >>\nstream\n{text}\nendstream", text.len());
    let page = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 360 180] /Rotate {rotate} /Contents 4 0 R \
         /Resources << /XObject << /Im0 5 0 R >> /Font << /F1 6 0 R >> >> >>"
    );
    let b = build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        &page,
        &content,
        &img,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    ]);
    PdfDocument::open(b, standard_fonts()).expect("opens")
}

fn word(text: &str, x: [f32; 2], confidence: f32) -> OcrWord {
    OcrWord {
        rect: [x[0], 50.0, x[1], 80.0],
        text: text.into(),
        confidence,
    }
}

/// What the recognition would say of the two bars, and of the typed word.
fn lines() -> Vec<OcrLine> {
    vec![
        OcrLine {
            baseline: [50.0, 76.0, 160.0, 76.0],
            x_height: 14.0,
            words: vec![
                word("Hợp", [50.0, 100.0], 90.0),
                word("dồng", [110.0, 160.0], 40.0),
            ],
        },
        OcrLine {
            baseline: [20.0, 160.0, 50.0, 160.0],
            x_height: 6.0,
            words: vec![OcrWord {
                rect: [20.0, 151.0, 49.0, 163.0],
                text: "typed".into(),
                confidence: 95.0,
            }],
        },
    ]
}

fn text(d: &mut PdfDocument) -> String {
    let p = d.render(0, RenderOptions::default()).expect("renders");
    TextLayer::new(p.chars).text()
}

fn put(d: &mut PdfDocument, how: OcrOutput) -> usize {
    let g = d.grey_page(0).expect("page").expect("picture");
    d.put_recognized(0, &lines(), how, 60.0, &g)
        .expect("written")
}

#[test]
fn the_pictures_of_a_page_become_grey_dots() {
    let g = scan(0).grey_page(0).expect("page").expect("picture");
    // 144 dpi are too few: it is made larger.
    assert_eq!((g.dpi, g.width, g.height), (200, 1000, 500));
    let at = |x: usize, y: usize| g.dots[y * g.width + x];
    assert_eq!((at(10, 10), at(250, 180), at(440, 180)), (224, 16, 224));
    // The typed word is no picture.
    assert!(g.dots.iter().all(|d| (16..=224).contains(d)));
    // As it is shown.
    let g = scan(90).grey_page(0).expect("page").expect("picture");
    assert_eq!((g.width, g.height), (500, 1000));
    assert_eq!(g.dots[250 * 500 + 500 - 180], 16);
}

#[test]
fn a_scan_that_is_fine_enough_is_read_dot_by_dot() {
    // 150 dpi: every dot of the picture is one of the page, at its left bottom corner.
    let g = scan_of(0, 345.6)
        .grey_page(0)
        .expect("page")
        .expect("picture");
    assert_eq!((g.dpi, g.width, g.height), (150, 750, 375));
    let row = &g.dots[(15 + 120) * g.width..][..720];
    for (x, d) in row.iter().enumerate() {
        let bar = (100..300).contains(&x) || (340..500).contains(&x);
        assert_eq!(*d, if bar { 16 } else { 224 }, "{x}");
    }
}

#[test]
fn a_page_without_pictures_has_nothing_to_recognise() {
    let mut d = scan(0);
    let id = d.page_objects(0).expect("objects");
    let pic = id.iter().position(|o| o.kind == ObjectKind::Image);
    d.delete_objects(0, &[pic.expect("picture")]).expect("gone");
    assert_eq!(d.grey_page(0), Ok(None));
}

#[test]
fn turned_pages_find_their_way_back() {
    let mut g = GreyPage {
        width: 3,
        height: 2,
        dots: vec![0, 1, 2, 3, 4, 5],
        dpi: 72,
    };
    assert_eq!(g.turned(1).dots, [3, 0, 4, 1, 5, 2]);
    assert_eq!(g.turned(3).dots, [2, 5, 1, 4, 0, 3]);
    for t in 0..4 {
        let u = g.turned(t);
        for y in 0..u.height {
            for x in 0..u.width {
                let [a, b] = g.unturned(t, x as f32 + 0.5, y as f32 + 0.5);
                let (a, b) = (a.floor() as usize, b.floor() as usize);
                assert_eq!(u.dots[y * u.width + x], g.dots[b * 3 + a], "{t}");
            }
        }
    }
    g.dpi = 144;
    assert_eq!(g.unturned(0, 2.0, 2.0), [1.0, 1.0]);
}

#[test]
fn searchable_text_lies_unseen_under_the_picture() {
    for rotate in [0, 90, 180, 270] {
        let mut d = scan(rotate);
        let before = d.render(0, RenderOptions::default()).expect("renders");
        let mut all = lines();
        if rotate != 0 {
            all.pop();
        }
        let again = |d: &mut PdfDocument| {
            let g = d.grey_page(0).expect("page").expect("picture");
            d.put_recognized(0, &all, OcrOutput::Searchable, 60.0, &g)
        };
        assert_eq!(again(&mut d), Ok(2));
        // Nothing that is drawn changed.
        let after = d.render(0, RenderOptions::default()).expect("renders");
        assert_eq!(after.list.commands, before.list.commands);
        let t = text(&mut d);
        assert!(t.contains("Hợp dồng"), "{rotate}: {t}");
        assert_eq!(t.matches("typed").count(), 1, "{t}");
        // Each letter lies over its place in the picture.
        let first = after.chars.iter().find(|c| c.text == "H").expect("H");
        assert!(
            (first.rect[0] - 50.0).abs() < 1.0,
            "{rotate}: {:?}",
            first.rect
        );
        let last = after.chars.iter().find(|c| c.text == "g").expect("g");
        assert!(
            (last.rect[2] - 160.0).abs() < 1.0,
            "{rotate}: {:?}",
            last.rect
        );
        assert!((last.origin[1] - 76.0).abs() < 0.1);
        // The same again after saving; a second go adds nothing.
        let b = d.save().expect("saves");
        let mut d = PdfDocument::open(b, standard_fonts()).expect("opens");
        assert_eq!(text(&mut d), t);
        assert_eq!(again(&mut d), Ok(0));
    }
}

#[test]
fn recognising_is_one_step_back() {
    let mut d = scan(0);
    let before = text(&mut d);
    put(&mut d, OcrOutput::Searchable);
    assert!(d.undo());
    assert_eq!(text(&mut d), before);
    assert!(!d.can_undo());
    assert!(d.redo());
    assert!(text(&mut d).contains("Hợp"));
}

#[test]
fn a_page_of_text_costs_little() {
    let mut d = scan(0);
    d.duplicate_pages(&[0]).expect("two pages");
    let mut size = d.save().expect("saves").len();
    // The font without shapes comes with the first page, once for the whole document.
    for (page, most) in [(0, 30_000), (1, 1500)] {
        let g = d.grey_page(page).expect("page").expect("picture");
        d.put_recognized(page, &lines(), OcrOutput::Searchable, 60.0, &g)
            .expect("written");
        let now = d.save().expect("saves").len();
        assert!(now < size + most, "page {page}: {size} to {now}");
        size = now;
    }
}

#[test]
fn editable_text_is_drawn_over_covered_letters() {
    let mut d = scan(0);
    let mut g = d.grey_page(0).expect("page").expect("picture");
    // Letters leave paper between their strokes, the solid bars do not.
    for row in g.dots.chunks_mut(g.width).step_by(2) {
        row.fill(224);
    }
    let n = d.put_recognized(0, &lines(), OcrOutput::Editable, 60.0, &g);
    assert_eq!(n, Ok(2));
    let objs = d.page_objects(0).expect("objects");
    let words: Vec<&str> = objs
        .iter()
        .filter(|o| o.kind == ObjectKind::Text)
        .map(|o| o.text.as_str())
        .collect();
    assert_eq!(words, ["typed", "Hợp", "dồng"]);
    // The paper's shade over the bars, and under the words.
    let cover = objs
        .iter()
        .find(|o| o.kind == ObjectKind::Path)
        .expect("cover");
    assert!(
        cover.bbox[0] < 50.0 && cover.bbox[2] > 160.0,
        "{:?}",
        cover.bbox
    );
    let page = d.render(0, RenderOptions::default()).expect("renders");
    let paper = page.list.commands.iter().any(
        |c| matches!(c, Command::Path { fill: Some(bo_render::Paint::Solid { color: f }), .. } if f.0.abs_diff(224) < 3 && f.0 == f.2),
    );
    assert!(paper);
}

#[test]
fn doubtful_words_are_found_and_settled() {
    let mut d = scan(0);
    put(&mut d, OcrOutput::Searchable);
    let b = d.save().expect("saves");
    let mut d = PdfDocument::open(b.clone(), standard_fonts()).expect("opens");
    let s = d.suspects(0).expect("words");
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].text, "dồng");
    assert!((s[0].rect[0] - 110.0).abs() < 1.0 && (s[0].rect[2] - 160.0).abs() < 1.0);
    let k = s[0].object;
    d.settle_suspects(0, &[(k, Some("đồng ý".into()))])
        .expect("said");
    assert_eq!(d.suspects(0), Ok(Vec::new()));
    let t = text(&mut d);
    assert!(t.contains("Hợp đồng ý"), "{t}");
    let p = d.render(0, RenderOptions::default()).expect("renders");
    let end = p.chars.iter().find(|c| c.text == "ý").expect("last");
    assert!((end.rect[2] - 160.0).abs() < 1.0, "{:?}", end.rect);
    // As it was, and not text at all.
    let mut d = PdfDocument::open(b.clone(), standard_fonts()).expect("opens");
    d.settle_suspects(0, &[(k, Some("dồng".into()))])
        .expect("said");
    assert_eq!(d.suspects(0), Ok(Vec::new()));
    assert!(text(&mut d).contains("Hợp dồng"));
    let mut d = PdfDocument::open(b, standard_fonts()).expect("opens");
    d.settle_suspects(0, &[(k, None)]).expect("said");
    assert_eq!(d.suspects(0), Ok(Vec::new()));
    let t = text(&mut d);
    assert!(t.contains("Hợp") && !t.contains("dồng"), "{t}");
}

#[test]
fn guesses_keep_their_picture_in_editable_text() {
    let mut d = scan(0);
    let mut all = lines();
    all[0].words[1].confidence = 12.0;
    let g = d.grey_page(0).expect("page").expect("picture");
    d.put_recognized(0, &all, OcrOutput::Editable, 60.0, &g)
        .expect("written");
    let objs = d.page_objects(0).expect("objects");
    let covers: Vec<_> = objs
        .iter()
        .filter(|o| o.kind == ObjectKind::Path)
        .map(|o| o.bbox)
        .collect();
    assert!(covers.iter().all(|c| c[2] < 108.0), "{covers:?}");
    let s = d.suspects(0).expect("words");
    assert_eq!((s.len(), s[0].text.as_str()), (1, "dồng"));
    let t = text(&mut d);
    assert!(t.contains("Hợp") && t.contains("dồng"), "{t}");
    assert!(d.undo() && !d.can_undo());
}

#[test]
fn the_box_of_a_doubtful_word_ends_with_the_word() {
    let mut d = scan(0);
    let mut all = lines();
    all[0].words[0].confidence = 40.0;
    let g = d.grey_page(0).expect("page").expect("picture");
    d.put_recognized(0, &all, OcrOutput::Searchable, 60.0, &g)
        .expect("written");
    let s = d.suspects(0).expect("words");
    assert_eq!((s.len(), s[0].text.as_str()), (2, "Hợp"));
    // The next word begins at 110.
    let end = s[0].rect[2];
    assert!((90.0..104.0).contains(&end), "{end}");
}

#[test]
fn doubtful_words_of_another_program_are_found() {
    let mut d = scan(0);
    let (id, mut c) = d.page_stream(0).expect("content");
    c.extend_from_slice(
        b"/Suspect <</Conf 0/Other(Suspect)>> BDC BT /F1 12 Tf 3 Tr 90 90 Td (tif) Tj ET EMC\n",
    );
    d.set_stream(id, c);
    let s = d.suspects(0).expect("words");
    assert_eq!((s.len(), s[0].text.as_str()), (1, "tif"));
    // Letters its western font does not have.
    let k = s[0].object;
    d.settle_suspects(0, &[(k, Some("từ".into()))])
        .expect("said");
    assert!(text(&mut d).contains("từ"));
}

#[test]
fn redaction_takes_unseen_text_along() {
    let mut d = scan(0);
    put(&mut d, OcrOutput::Searchable);
    d.redact(&[(0, [40.0, 40.0, 104.0, 90.0])])
        .expect("redacts");
    let t = text(&mut d);
    assert!(!t.contains("Hợp") && t.contains("dồng"), "{t}");
    let b = d.save().expect("saves");
    let mut d = PdfDocument::open(b, standard_fonts()).expect("opens");
    assert!(!text(&mut d).contains("Hợp"));
}
