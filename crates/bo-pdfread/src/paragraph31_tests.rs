//! Typing characters the paragraph's embedded font cannot show, and undoing it.
use super::*;
use crate::{standard_fonts, text_blocks, RenderOptions, StyleChange};
use lopdf::{dictionary, Document, Object, Stream};
use std::collections::BTreeSet;

/// `text` drawn in Liberation Sans embedded as a `WinAnsi` `TrueType` font with only the glyphs of
/// `keep` in it (the others are empty, as subset fonts leave them). `twin`: a second font of
/// the same name as `Identity-H` with every glyph (how word processors write the letters that
/// have no `WinAnsi` code).
fn subset_pdf(text: &str, keep: &str, twin: bool) -> Vec<u8> {
    let data = fallback::face_data(fallback::SANS).expect("bundled");
    let face = ttf_parser::Face::parse(data, 0).expect("face");
    let gid = |c: char| face.glyph_index(c).map_or(0, |g| g.0);
    let upem = f32::from(face.units_per_em());
    let wide = |g: u16| {
        let w = face.glyph_hor_advance(ttf_parser::GlyphId(g)).unwrap_or(0);
        Object::Real(f32::from(w) * 1000.0 / upem)
    };
    let kept: BTreeSet<u16> = keep.chars().map(gid).collect();
    let small = crate::font_subset::subset_truetype(data, &kept).expect("subset");
    let mut doc = Document::with_version("1.7");
    let file = doc.add_object(Stream::new(dictionary! {}, small));
    let desc = doc.add_object(dictionary! {
        "Type" => "FontDescriptor", "FontName" => "ABCDEF+LiberationSans", "Flags" => 32,
        "FontBBox" => vec![0.into(), (-200).into(), 1000.into(), 900.into()],
        "ItalicAngle" => 0, "Ascent" => 900, "Descent" => -200, "CapHeight" => 700,
        "StemV" => 80, "FontFile2" => file,
    });
    let widths: Vec<Object> = (32_u8..127).map(|b| wide(gid(char::from(b)))).collect();
    let f1 = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "TrueType", "BaseFont" => "ABCDEF+LiberationSans",
        "Encoding" => "WinAnsiEncoding", "FirstChar" => 32, "LastChar" => 126,
        "Widths" => widths, "FontDescriptor" => desc,
    });
    let mut fonts = dictionary! { "F1" => f1 };
    if twin {
        let file = doc.add_object(Stream::new(dictionary! {}, data.to_vec()));
        let desc = doc.add_object(dictionary! {
            "Type" => "FontDescriptor", "FontName" => "GHIJKL+LiberationSans", "Flags" => 32,
            "FontBBox" => vec![0.into(), (-200).into(), 1000.into(), 900.into()],
            "ItalicAngle" => 0, "Ascent" => 900, "Descent" => -200, "CapHeight" => 700,
            "StemV" => 80, "FontFile2" => file,
        });
        let e = 'ệ';
        let cid = dictionary! {
            "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "GHIJKL+LiberationSans",
            "CIDSystemInfo" => dictionary! {
                "Registry" => Object::string_literal("Adobe"),
                "Ordering" => Object::string_literal("Identity"), "Supplement" => 0 },
            "FontDescriptor" => desc, "CIDToGIDMap" => "Identity",
            "W" => vec![i64::from(gid(e)).into(), vec![wide(gid(e))].into()],
        };
        let cid = doc.add_object(cid);
        let map = format!(
            "begincmap 1 begincodespacerange <0000> <FFFF> endcodespacerange \
             1 beginbfchar <{:04X}> <1EC7> endbfchar endcmap",
            gid(e)
        );
        let map = doc.add_object(Stream::new(dictionary! {}, map.into_bytes()));
        let f2 = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type0", "BaseFont" => "GHIJKL+LiberationSans",
            "Encoding" => "Identity-H", "DescendantFonts" => vec![cid.into()], "ToUnicode" => map,
        });
        fonts.set("F2", f2);
    }
    let content = format!("BT /F1 12 Tf 30 150 Td ({text}) Tj ET");
    let content = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
    let pages = doc.new_object_id();
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "Contents" => content,
        "MediaBox" => vec![0.into(), 0.into(), 400.into(), 200.into()],
        "Resources" => dictionary! { "Font" => fonts },
    });
    doc.objects.insert(
        pages,
        dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }.into(),
    );
    let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", root);
    let mut out = Vec::new();
    doc.save_to(&mut out).expect("writes");
    out
}

fn open(bytes: Vec<u8>) -> PdfDocument {
    PdfDocument::open(bytes, standard_fonts()).expect("opens")
}

fn start(doc: &mut PdfDocument) -> BlockEdit {
    let objs = doc.page_objects(0).expect("objects");
    let b = text_blocks(&objs).remove(0);
    doc.begin_block_edit(0, &b).expect("starts")
}

fn shown(doc: &mut PdfDocument) -> String {
    let p = doc.render(0, RenderOptions::default()).expect("renders");
    crate::TextLayer::new(p.chars).text()
}

fn family(e: &BlockEdit, i: usize) -> &str {
    &e.styles[e.style_of[i]].family
}

#[test]
fn only_the_word_with_a_missing_letter_leaves_the_embedded_font() {
    let mut doc = open(subset_pdf("Nam Viet Nam", "Nam Viet", false));
    let mut e = start(&mut doc);
    let own = family(&e, 0).to_owned();
    let at = "Nam Vi".chars().count();
    e.remove(at, at + 1);
    e.insert(at, "ệ");
    doc.block_edit_update(&mut e).expect("updates");
    assert_eq!(e.text.iter().collect::<String>(), "Nam Việt Nam");
    for i in [0, 1, 2, 9, 10, 11] {
        assert_eq!(family(&e, i), own, "character {i} keeps its font");
        assert!(e.styles[e.style_of[i]].face.is_none());
    }
    for i in 4..8 {
        assert!(
            e.styles[e.style_of[i]].face.is_some(),
            "character {i} of the word"
        );
    }
    doc.end_block_edit(&e);
    let mut again = open(doc.save().expect("saves"));
    assert_eq!(shown(&mut again).trim(), "Nam Việt Nam");
}

#[test]
fn a_letter_the_subset_left_empty_is_not_typed_invisibly() {
    // The font has a code for "Q", but its glyph was dropped.
    let mut doc = open(subset_pdf("Nam", "Nam", false));
    let mut e = start(&mut doc);
    e.insert(3, " Q");
    doc.block_edit_update(&mut e).expect("updates");
    assert!(
        e.styles[e.style_of[4]].face.is_some(),
        "drawn by a font that has it"
    );
    assert!(e.styles[e.style_of[0]].face.is_none());
    doc.end_block_edit(&e);
}

#[test]
fn a_font_of_the_same_name_on_the_page_shows_the_letter() {
    let mut doc = open(subset_pdf("Nam Viet", "Nam Viet", true));
    let mut e = start(&mut doc);
    let at = "Nam Vi".chars().count();
    e.remove(at, at + 1);
    e.insert(at, "ệ");
    doc.block_edit_update(&mut e).expect("updates");
    assert!(
        e.styles.iter().all(|s| s.face.is_none()),
        "no other typeface"
    );
    assert_eq!(e.styles[e.style_of[at]].ts.font, b"F2");
    // The letters around it stay in the first font.
    assert_eq!(e.styles[e.style_of[at - 1]].ts.font, b"F1");
    assert_eq!(e.styles[e.style_of[at + 1]].ts.font, b"F1");
    // Typing on after it goes back to the first font too.
    e.insert(at + 1, "a");
    doc.block_edit_update(&mut e).expect("updates");
    assert_eq!(e.styles[e.style_of[at + 1]].ts.font, b"F1");
    doc.end_block_edit(&e);
    let saved = doc.save().expect("saves");
    assert!(!saved.windows(15).any(|w| w == b"BlueOffice-Sans"));
    assert_eq!(shown(&mut open(saved)).trim(), "Nam Việat");
}

#[test]
fn going_back_to_a_state_measures_its_styles_again() {
    let mut doc = open(subset_pdf("Nam Viet", "Nam Viet", false));
    let mut e = start(&mut doc);
    let before = e.state();
    let w0 = e.bbox[2] - e.bbox[0];
    // A size, back, then another size in the same place of the style list.
    doc.block_edit_style(&mut e, 0..0, &StyleChange::Size(24.0))
        .expect("size");
    let big = e.bbox[2] - e.bbox[0];
    e.set_state(before.clone());
    doc.block_edit_update(&mut e).expect("updates");
    assert!((e.bbox[2] - e.bbox[0] - w0).abs() < 0.05);
    doc.block_edit_style(&mut e, 0..0, &StyleChange::Size(18.0))
        .expect("size");
    let mid = e.bbox[2] - e.bbox[0];
    assert!((mid / big - 0.75).abs() < 0.01, "{mid} of {big}");
    // A letter from another font, back: the text is written in its own font's codes.
    e.set_state(before.clone());
    e.insert(8, "ệ");
    doc.block_edit_update(&mut e).expect("updates");
    e.set_state(before);
    doc.block_edit_update(&mut e).expect("updates");
    assert_eq!(shown(&mut doc).trim(), "Nam Viet");
    doc.end_block_edit(&e);
}

#[test]
fn typing_over_text_keeps_its_style() {
    let mut doc = open(subset_pdf("Nam Viet", "Nam Viet", false));
    let mut e = start(&mut doc);
    doc.block_edit_style(&mut e, 4..8, &StyleChange::Size(24.0))
        .expect("size");
    e.remove(4, 8);
    e.insert(4, "Nam");
    assert!((e.styles[e.style_of[4]].size - 24.0).abs() < 0.01);
    // All of it deleted, then typed again.
    e.remove(0, 4);
    e.remove(0, 3);
    e.insert(0, "V");
    assert!((e.styles[e.style_of[0]].size - 24.0).abs() < 0.01);
    doc.block_edit_update(&mut e).expect("updates");
    doc.end_block_edit(&e);
}

#[test]
fn combining_marks_join_the_letter_before_them() {
    let mut doc = open(subset_pdf("Nam", "Nam", false));
    let mut e = start(&mut doc);
    // Keyboards that send the marks on their own (e + ◌̂ + ◌̣).
    let mut at = e.insert(3, " Vie");
    at = e.insert(at, "\u{302}");
    at = e.insert(at, "\u{323}");
    at = e.insert(at, "t");
    assert_eq!(e.text.iter().collect::<String>(), "Nam Việt");
    assert_eq!((at, e.style_of.len()), (8, 8));
    // Pasted text in the decomposed form too.
    let n = e.insert(8, " D\u{111}u\u{31b}o\u{31b}\u{300}ng");
    assert_eq!(e.text[8..].iter().collect::<String>(), " Dđường");
    assert_eq!(n, e.text.len());
    doc.end_block_edit(&e);
}

#[test]
fn numbers_are_written_as_the_other_writer_does() {
    for v in [
        0.0,
        -0.0,
        1.0,
        -1.5,
        0.25,
        12.3456,
        0.0001,
        -0.000_01,
        10_150.5,
        -7.07,
        0.1,
        99_999.99,
        f32::NAN,
        f32::INFINITY,
    ] {
        let mut out = Vec::new();
        push_num(&mut out, v);
        assert_eq!(
            String::from_utf8_lossy(&out),
            format!("{} ", crate::objects::num(v)),
            "{v}"
        );
    }
}

#[test]
fn trimmed_states_lead_back_step_by_step() {
    let mut doc = open(subset_pdf("Nam Viet", "Nam Viet", false));
    let mut e = start(&mut doc);
    let mut states = Vec::new();
    let mut texts = Vec::new();
    for (at, s) in [(3, "x"), (0, "ab"), (5, " N"), (12, "z"), (12, "zz")] {
        if let Some(top) = states.last_mut() {
            BlockState::trim_to(top, &e);
        }
        states.push(e.state());
        texts.push(e.text.clone());
        e.insert(at, s);
    }
    assert!(states[0].text.is_empty(), "only the difference is kept");
    while let (Some(s), Some(t)) = (states.pop(), texts.pop()) {
        e.set_state(s);
        assert_eq!(e.text, t);
        assert_eq!(e.style_of.len(), t.len());
    }
    doc.end_block_edit(&e);
}
