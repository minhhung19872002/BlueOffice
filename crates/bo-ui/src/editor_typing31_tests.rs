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
