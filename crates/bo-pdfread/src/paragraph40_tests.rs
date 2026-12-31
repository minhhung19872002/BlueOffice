//! Lines, rules, bullets and columns kept while a paragraph is edited (`paragraph40`).
use super::*;
use crate::paragraph::BlockEdit;
use crate::{standard_fonts, text_blocks, PdfDocument, PushMode};

/// A 400 × 300 page with `content`; F1 is Helvetica.
fn page(content: &str) -> PdfDocument {
    let stream = format!(
        "<< /Length {} >>\nstream\n{content}\nendstream",
        content.len()
    );
    let bytes = crate::tests::build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 300] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>",
        &stream,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    ]);
    PdfDocument::open(bytes, standard_fonts()).expect("opens")
}

fn edit(doc: &mut PdfDocument, start: &str) -> BlockEdit {
    let objs = doc.page_objects(0).expect("objects");
    let b = text_blocks(&objs)
        .into_iter()
        .find(|b| b.text.starts_with(start))
        .expect("block");
    let mut e = doc.begin_block_edit(0, &b).expect("starts");
    doc.block_edit_push(&mut e, PushMode::Box).expect("pushes");
    e
}

fn lines(e: &BlockEdit) -> Vec<String> {
    (0..e.lines)
        .map(|l| {
            let on = |i: &usize| e.line_of[*i] == l;
            let s: String = (0..e.text.len()).filter(on).map(|i| e.text[i]).collect();
            s.trim_end().to_owned()
        })
        .collect()
}

/// Boxes of what is drawn on the page and is no text.
fn drawn(doc: &mut PdfDocument) -> Vec<[f32; 4]> {
    let objs = doc.page_objects(0).expect("objects");
    let other = objs.iter().filter(|o| o.kind != ObjectKind::Text);
    other.map(|o| o.bbox).collect()
}

#[test]
fn lines_of_a_centred_heading_stay_and_its_rule_grows() {
    // Centres at 200; a rule under the second line.
    let mut doc = page(
        "BT /F1 12 Tf 1 0 0 1 129.98 250 Tm (REPUBLIC OF EXAMPLE) Tj \
         1 0 0 1 164.99 236 Tm (Freedom Joy) Tj ET 0 g 164.99 233 70.02 0.7 re f",
    );
    let mut e = edit(&mut doc, "REPUBLIC");
    assert_eq!(e.align, Align::Center);
    let at = e.text.iter().position(|c| *c == 'F' && e.text[0] == 'R');
    let at = at.map_or(0, |_| e.text.iter().rposition(|c| *c == 'F').expect("F"));
    let at = e.insert(at, "All ");
    doc.block_edit_update(&mut e).expect("updates");
    doc.end_block_edit(&e);
    assert_eq!(lines(&e), ["REPUBLIC OF EXAMPLE", "All Freedom Joy"]);
    let (first, last) = (e.char_boxes[at - 4], e.char_boxes[e.text.len() - 1]);
    let r = drawn(&mut doc);
    assert_eq!(r.len(), 1, "one rule: {r:?}");
    assert!(
        (r[0][0] - first[0]).abs() < 1.5 && (r[0][2] - last[2]).abs() < 1.5,
        "{r:?} {first:?} {last:?}"
    );
}

#[test]
fn two_justified_lines_stay_justified() {
    // The word gaps of the first line are three points wider.
    let mut doc = page(
        "BT /F1 10 Tf 3 Tw 20 250 Td (Some words of the first line set wide) Tj \
         0 Tw 0 -12 Td (and a few of the last) Tj ET",
    );
    let e = edit(&mut doc, "Some");
    assert_eq!(e.align, Align::Justify);
    let mut doc = page(
        "BT /F1 10 Tf 20 250 Td (Some words of the first line not wide) Tj \
         0 -12 Td (and a few of the last) Tj ET",
    );
    assert_eq!(edit(&mut doc, "Some").align, Align::Left);
}

#[test]
fn bullets_go_with_the_paragraphs_below() {
    let mut doc = page(
        "BT /F1 10 Tf 12 TL 20 250 Td (A paragraph as wide as its column is here) Tj \
         T* (with a second line under it) Tj ET \
         BT /F1 10 Tf 40 220 Td (First of a list) Tj ET 28 222 3 3 re f \
         BT /F1 10 Tf 40 208 Td (Second of a list) Tj ET 28 210 3 3 re f \
         0 1 0 rg 300 100 50 50 re f",
    );
    let before = drawn(&mut doc);
    let mut e = edit(&mut doc, "A paragraph");
    let n = e.text.len();
    e.insert(n, " that needs a third line by now");
    doc.block_edit_update(&mut e).expect("updates");
    doc.end_block_edit(&e);
    assert_eq!(e.lines, 3);
    let after = drawn(&mut doc);
    assert!((after[0][1] - before[0][1] - 12.0).abs() < 0.1, "{after:?}");
    assert!((after[1][1] - before[1][1] - 12.0).abs() < 0.1);
    assert_eq!(after[2], before[2]);
}

#[test]
fn a_line_wraps_at_its_column_and_before_the_text_beside_it() {
    let mut doc = page(
        "BT /F1 10 Tf 20 250 Td (Heading) Tj 0 -14 Td \
         (A paragraph as wide as its column is here) Tj 0 -12 Td (and one more line) Tj ET \
         BT /F1 10 Tf 20 100 Td (Name) Tj 60 0 Td (12.000) Tj ET",
    );
    for (start, right) in [("Heading", 215.0), ("Name", 80.0)] {
        let mut e = edit(&mut doc, start);
        let n = e.text.len();
        e.insert(n, " with many more words than there is room for in it");
        doc.block_edit_update(&mut e).expect("updates");
        assert!(e.lines > 1 && e.bbox[2] <= right, "{start}: {:?}", e.bbox);
        doc.end_block_edit(&e);
        doc.undo();
    }
}

#[test]
fn a_cell_that_grows_leaves_the_row_below() {
    let mut doc = page(
        "BT /F1 10 Tf 24 250 Td (Pump) Tj 0 -20 Td (Valve) Tj ET \
         20 264 100 0.5 re f 20 244 100 0.5 re f 20 224 100 0.5 re f \
         20 224 0.5 40 re f 120 224 0.5 40 re f",
    );
    let below = |doc: &mut PdfDocument| -> f32 {
        let objs = doc.page_objects(0).expect("objects");
        let o = objs.iter().find(|o| o.text.starts_with("Valve"));
        o.expect("the row below").bbox[1]
    };
    let before = below(&mut doc);
    let mut e = edit(&mut doc, "Pump");
    let n = e.text.len();
    e.insert(n, " for the cellar\nand the roof");
    doc.block_edit_update(&mut e).expect("updates");
    doc.end_block_edit(&e);
    assert!(e.lines > 1);
    assert!((below(&mut doc) - before).abs() < 0.1);
}

#[test]
fn the_line_distance_is_that_of_all_lines() {
    let mut doc = page(
        "BT /F1 10 Tf 20 250 Td (Lines of a paragraph) Tj 0 -14 Td (that stand on whole) Tj \
         0 -13 Td (pixels as browsers) Tj 0 -13 Td (put them there) Tj ET",
    );
    let e = edit(&mut doc, "Lines");
    assert_eq!(e.lines, 4);
    assert!((e.pitch - 40.0 / 3.0).abs() < 0.05, "{}", e.pitch);
}

#[test]
fn words_set_with_gaps_keep_them_when_edited() {
    // TeX: no space characters, the gaps are in the array.
    let mut doc = page(
        "BT /F1 12 Tf 60 250 Td [(Pro)15(vided)-250(proper)-250(works)]TJ ET \
         BT /F1 12 Tf 6 Tc 60 200 Td (SPACED) Tj ET",
    );
    let mut e = edit(&mut doc, "Provided");
    let text: String = e.text.iter().collect();
    assert_eq!(text, "Provided proper works");
    assert_eq!(e.char_boxes.len(), e.text.len());
    // A letter the font lacks takes its word only to another font.
    let at = e.insert(9, "\u{1eab} ");
    doc.block_edit_update(&mut e).expect("updates");
    doc.end_block_edit(&e);
    assert_eq!(at, 11);
    assert_ne!(e.style_of[9], e.style_of[0]);
    assert_eq!(e.style_of[11], e.style_of[0]);
    let gap = e.char_boxes[11][0] - e.char_boxes[7][2];
    assert!(gap > 8.0, "two gaps and a letter: {gap}");
    let objs = doc.page_objects(0).expect("objects");
    let all: Vec<String> = text_blocks(&objs).into_iter().map(|b| b.text).collect();
    assert!(all.iter().any(|t| t == "SPACED"), "{all:?}");
}

#[test]
fn a_joined_paragraph_keeps_its_looks() {
    let mut doc = page(
        "BT /F1 12 Tf 24 250 Td (One plain line) Tj ET \
         BT /F1 12 Tf 1 0 0 rg 24 200 Td (Red) Tj 0 g ( rest) Tj ET 1 0 0 rg 24 198 21 0.7 re f",
    );
    let objs = doc.page_objects(0).expect("objects");
    let blocks = text_blocks(&objs);
    let low = blocks.iter().find(|b| b.text.starts_with("Red"));
    let taken = doc.take_text(0, low.expect("lower")).expect("taken");
    assert_eq!(drawn(&mut doc).len(), 0, "the underline went with it");
    let mut e = edit(&mut doc, "One");
    let end = e.text.len();
    assert_eq!(e.insert_styled(end, &taken), end + 8);
    doc.block_edit_update(&mut e).expect("updates");
    doc.end_block_edit(&e);
    let look = |i: usize| &e.styles[e.style_of[i]];
    assert_eq!((look(end).color, look(end).underline), ([255, 0, 0], true));
    let plain = |i: usize| (look(i).color, look(i).underline);
    assert_eq!(plain(end + 5), plain(0));
    assert_eq!(drawn(&mut doc).len(), 1);
}

#[test]
fn a_typed_paragraph_end_leaves_the_space_of_the_others() {
    // Lines 12 apart, paragraphs 18.
    let mut doc = page(
        "BT /F1 10 Tf 12 TL 20 270 Td (The quick brown fox jumps over) Tj \
         T* (the lazy dog and keeps on.) Tj 0 -18 Td (A second paragraph follows it) Tj \
         T* (in the same column.) Tj 0 -18 Td (And one more of these comes) Tj \
         T* (at the end.) Tj ET",
    );
    let top = |doc: &mut PdfDocument, start: &str| {
        let objs = doc.page_objects(0).expect("objects");
        let o = objs.iter().find(|o| o.text.starts_with(start));
        o.expect("the text").bbox[1]
    };
    let last = top(&mut doc, "And one");
    let mut e = edit(&mut doc, "A second");
    let n = e.text.len();
    e.insert(n, "\n");
    doc.block_edit_update(&mut e).expect("updates");
    // The caret stands where the next letter goes.
    let caret = e.caret_box(n + 1);
    e.insert(n + 1, "New words");
    doc.block_edit_update(&mut e).expect("updates");
    assert_eq!(e.lines, 3);
    let y = |i: usize| e.char_boxes[i][3];
    assert!(
        (y(n + 1) - y(n - 1) - 18.0).abs() < 0.3,
        "{}",
        y(n + 1) - y(n - 1)
    );
    assert!((caret[3] - y(n + 1)).abs() < 0.3, "{caret:?}");
    // What follows moves by as much.
    let moved = top(&mut doc, "And one") - last;
    assert!((moved - 18.0).abs() < 0.3, "{moved}");
    // The last paragraph of a box takes the space above it.
    doc.end_block_edit(&e);
    let mut e = edit(&mut doc, "And one");
    let n = e.text.len();
    e.insert(n, "\nx");
    doc.block_edit_update(&mut e).expect("updates");
    let step = e.char_boxes[n + 1][3] - e.char_boxes[n - 1][3];
    assert!((step - 18.0).abs() < 0.3, "{step}");
}
