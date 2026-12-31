//! Edit Text day to day: undo step by step (letters, styles, alignment), Vietnamese, saving.
use crate::editor_round7_tests::{paragraphs_pdf, window_with};
use crate::editor_tests::{key, Fixed};
use crate::editor_window::EditorWindow;
use crate::{Input, Key};
use bo_pdfread::{Align, PdfDocument};

/// Edit Text in the first paragraph, caret at its end.
pub(crate) fn typing(bytes: Vec<u8>) -> EditorWindow {
    let mut w = window_with(bytes);
    w.run("ed.editText", &Fixed);
    let (x, y) = {
        let v = w.view_mut().expect("view");
        let objs = v.doc_mut().page_objects(0).expect("objects");
        let b = bo_pdfread::text_blocks(&objs).remove(0);
        let r = v.doc_rect_to_window(0, b.bbox).expect("on screen");
        (r[0] + 3.0, r[1] + 3.0)
    };
    let shift = false;
    w.handle(
        Input::Press {
            x,
            y,
            count: 1,
            shift,
        },
        &Fixed,
    );
    w.handle(Input::Release { x, y }, &Fixed);
    key(&mut w, Key::End, true, false);
    w
}

fn put(w: &mut EditorWindow, s: &str) {
    for c in s.chars() {
        w.handle(Input::Text(c.to_string()), &Fixed);
    }
}

fn block(w: &EditorWindow) -> &bo_pdfread::BlockEdit {
    w.edit.block().expect("typing")
}

fn undo(w: &mut EditorWindow) {
    key(w, Key::Letter('z'), true, false);
}

/// The first paragraph of the document saved now and opened again.
fn reopened(w: &mut EditorWindow) -> String {
    let saved = w.view_mut().expect("view").doc_mut().save().expect("saves");
    let mut doc = PdfDocument::open(saved, bo_pdfread::standard_fonts()).expect("opens");
    let objs = doc.page_objects(0).expect("objects");
    // The edited paragraph is written last in the page's content.
    let blocks = bo_pdfread::text_blocks(&objs);
    let first = blocks.iter().map(|b| b.bbox[1]).fold(f32::MAX, f32::min);
    let found = blocks.into_iter().find(|b| b.bbox[1] <= first);
    found.expect("a paragraph").text
}

const FIRST: &str = "The first paragraph has three lines of text so that typing at its end \
                     makes it grow by a line or two.";

#[test]
fn undoing_a_vietnamese_letter_leaves_the_text_readable() {
    let mut w = typing(paragraphs_pdf());
    put(&mut w, "ệ");
    undo(&mut w);
    key(&mut w, Key::Escape, false, false);
    assert_eq!(reopened(&mut w), FIRST);
}

#[test]
fn vietnamese_typed_undone_redone_and_saved() {
    let mut w = typing(paragraphs_pdf());
    put(&mut w, " Tiếng Việt đẹp");
    for _ in 0.."đẹp".chars().count() {
        undo(&mut w);
    }
    key(&mut w, Key::Letter('y'), true, false);
    key(&mut w, Key::Letter('y'), true, false);
    // Saved while the caret is still in the paragraph.
    assert_eq!(reopened(&mut w), format!("{FIRST} Tiếng Việt đẹ"));
    put(&mut w, "p");
    key(&mut w, Key::Escape, false, false);
    assert_eq!(reopened(&mut w), format!("{FIRST} Tiếng Việt đẹp"));
    // Outside the paragraph the whole session is one step.
    w.run("edit.undo", &Fixed);
    assert_eq!(reopened(&mut w), FIRST);
}

#[test]
fn a_style_or_alignment_is_an_undo_step_of_its_own() {
    let mut w = typing(paragraphs_pdf());
    put(&mut w, "x");
    let n = block(&w).text.len();
    key(&mut w, Key::Letter('a'), true, false);
    key(&mut w, Key::Letter('b'), true, false);
    assert!(block(&w).style_at(0).expect("style").bold);
    undo(&mut w);
    assert!(!block(&w).style_at(0).expect("style").bold, "bold undone");
    assert_eq!(block(&w).text.len(), n, "the letter typed before it stays");
    key(&mut w, Key::Letter('y'), true, false);
    assert!(block(&w).style_at(0).expect("style").bold, "bold again");
    undo(&mut w);
    w.run("fmt.alignRight", &Fixed);
    assert_eq!(block(&w).align, Align::Right);
    undo(&mut w);
    assert_eq!((block(&w).align, block(&w).text.len()), (Align::Left, n));
    let left = block(&w).bbox[0];
    w.run("fmt.indent", &Fixed);
    assert!((block(&w).bbox[0] - left).abs() > 1.0);
    undo(&mut w);
    assert!((block(&w).bbox[0] - left).abs() < 0.01, "indent undone");
    undo(&mut w);
    assert_eq!(block(&w).text.len(), n - 1);
}

/// A page 10 200 pt high with 1 000 lines: one column of steady lines (one paragraph box), or
/// with `gap` every line a paragraph of its own, too far from the next to share its box.
fn long_page(gap: bool) -> Vec<u8> {
    use std::fmt::Write as _;
    let mut s = String::from("BT /F1 6 Tf 10 TL 72 10150 Td\n");
    for k in 0..1000 {
        // Different ends: no line looks like the wrapped last one of a paragraph.
        let _ = writeln!(s, "(Line {k} of a very long page with words to read) Tj T*");
        if gap && k % 3 == 2 {
            s.push_str("0 -4 Td\n");
        }
    }
    s.push_str("ET");
    let h = if gap { 11600 } else { 10200 };
    if gap {
        s = s.replacen("10150", "11550", 1);
    }
    crate::editor_round7_tests::build(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 {h}] /Contents 4 0 R \
             /Resources << /Font << /F1 5 0 R >> >> >>"
        ),
        format!("<< /Length {} >>\nstream\n{s}\nendstream", s.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    ])
}

/// CPU time per key in a page of 1 000 lines (no window, drawing recorded only):
/// `cargo test --release -p bo-ui --lib long_page_typing_cost -- --ignored --nocapture`.
#[test]
#[ignore = "timing"]
fn long_page_typing_cost() {
    let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1e3;
    for gap in [false, true] {
        let mut w = typing(long_page(gap));
        let mut store = crate::editor_tools_tests::BandStore::default();
        while w.prepare(&mut store) {}
        let lines = block(&w).lines;
        key(&mut w, Key::Home, true, false);
        key(&mut w, Key::Right, false, false);
        let (mut a, mut b, mut c, mut all) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for ch in "nhanh hon nua di, go them mot doan dai hon xem sao nhe".chars() {
            let t0 = std::time::Instant::now();
            w.handle(Input::Text(ch.to_string()), &Fixed);
            a.push(ms(t0));
            let t = std::time::Instant::now();
            while w.prepare(&mut store) {}
            b.push(ms(t));
            let t = std::time::Instant::now();
            w.paint(&mut crate::editor_tests::Rec::default());
            c.push(ms(t));
            all.push(ms(t0));
        }
        let q = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            format!("{:.1} / {:.1}", v[v.len() / 2], v[v.len() * 95 / 100])
        };
        eprintln!(
            "gap {gap}, {lines} lines: key {} prepare {} paint {} total {} ms (p50 / p95)",
            q(&mut a),
            q(&mut b),
            q(&mut c),
            q(&mut all)
        );
    }
}

#[test]
fn undo_and_redo_walk_through_mixed_changes() {
    let mut w = typing(paragraphs_pdf());
    let text = |w: &EditorWindow| block(w).text.iter().collect::<String>();
    let mut seen = vec![text(&w)];
    for step in 0..6 {
        match step {
            0 => put(&mut w, "a"),
            1 => {
                key(&mut w, Key::Home, true, false);
                put(&mut w, "\u{1EC7}");
            }
            2 => key(&mut w, Key::Backspace, false, false),
            3 => {
                key(&mut w, Key::End, true, true);
                // One piece of text, as an input method sends a word.
                w.handle(Input::Text("new".into()), &Fixed);
            }
            4 => key(&mut w, Key::Enter, false, false),
            _ => put(&mut w, "b"),
        }
        seen.push(text(&w));
    }
    for _ in 0..2 {
        for want in seen.iter().rev().skip(1) {
            undo(&mut w);
            assert_eq!(text(&w), *want);
        }
        for want in &seen[1..] {
            key(&mut w, Key::Letter('y'), true, false);
            assert_eq!(text(&w), *want);
        }
    }
    // A new change after undo drops what was undone, and the steps before it stay.
    undo(&mut w);
    undo(&mut w);
    put(&mut w, "c");
    undo(&mut w);
    undo(&mut w);
    assert_eq!(text(&w), seen[3]);
}

#[test]
fn the_undo_button_takes_typing_back_letter_by_letter() {
    let mut w = typing(paragraphs_pdf());
    let before = block(&w).text.clone();
    put(&mut w, "ab");
    w.run("edit.undo", &Fixed);
    assert_eq!(block(&w).text.len(), before.len() + 1);
    w.run("edit.undo", &Fixed);
    assert_eq!(block(&w).text, before);
    w.run("edit.redo", &Fixed);
    assert_eq!(block(&w).text.len(), before.len() + 1);
}
