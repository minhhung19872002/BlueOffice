use super::{ranges, word_at, word_left, word_right};
use crate::reader_tests::{pdf, Fixed, Rec};
use crate::reader_window::{ReaderRequest, ReaderWindow};
use crate::{Input, Key, Mods};
use bo_pdfread::{AnnotKind, NewAnnot, PdfDocument};

/// A window with a note open for typing: 300 × 200 px on screen, 5.5 px a character (`Fixed`),
/// 13 px a line.
fn window(text: &str) -> ReaderWindow {
    let doc = PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf");
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    let (width, height) = (1500.0, 1100.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    w.open(doc, "test.pdf", None);
    let new = NewAnnot {
        kind: AnnotKind::Note,
        page: 0,
        rects: vec![[300.0, 150.0, 320.0, 170.0]],
        color: [255, 255, 0],
        author: "Alice".into(),
        contents: text.into(),
    };
    let v = w.view_mut().expect("view");
    v.doc_mut().add_annotation(&new).expect("comment");
    let a = v.doc().annotations().remove(0);
    w.open_note10(&a, true);
    w.handle(Input::Tick, &Fixed);
    w
}

fn typed(w: &ReaderWindow) -> &str {
    &w.ten.editing.as_ref().expect("typing").1
}

/// Window point just right of character `col` of line `row`.
fn at(w: &ReaderWindow, row: usize, col: usize) -> (f32, f32) {
    let (n, _) = w.ten.editing.as_ref().expect("typing");
    let b = w.note_box(n).expect("shown");
    let one = crate::TextMeasure::measure_font(&Fixed, "x", &w.note_font28()).0;
    (
        b[0] + 1.0 + w.px(4.8) + one * (col as f32 + 0.1),
        b[1] + w.px(44.7) + w.px(10.4) * (row as f32 + 0.5),
    )
}

fn press(w: &mut ReaderWindow, (x, y): (f32, f32), count: u8, shift: bool) {
    let p = Input::Press { x, y, count, shift };
    w.handle(p, &Fixed);
}

fn release(w: &mut ReaderWindow, (x, y): (f32, f32)) {
    w.handle(Input::Release { x, y }, &Fixed);
}

fn key(w: &mut ReaderWindow, k: Key, shift: bool, ctrl: bool) {
    let mods = Mods {
        shift,
        ctrl,
        alt: false,
    };
    w.handle(Input::Key(k, mods), &Fixed);
}

fn put(w: &mut ReaderWindow, s: &str) {
    w.handle(Input::Text(s.into()), &Fixed);
}

#[test]
fn lines_keep_their_place_in_the_text() {
    let f = super::font(10.0);
    let lines = |t: &str| -> Vec<String> {
        ranges(t, 50.0, &Fixed, &f)
            .into_iter()
            .map(|(a, b)| t[a..b].to_owned())
            .collect()
    };
    assert_eq!(lines("one two three"), ["one two", "three"]);
    assert_eq!(lines("a\n\n  b"), ["a", "", "  b"]);
    assert_eq!(lines("x abcdefghijklmn y"), ["x", "abcdefghij", "klmn y"]);
    assert_eq!(lines(""), [""]);
    assert_eq!(lines("ăâđêôơưăâđ"), ["ăâđêôơưăâđ"]);
}

#[test]
fn words_are_found_from_any_place() {
    let t = "Số liệu, chương 1";
    let c = t.find('c').expect("c");
    assert_eq!(word_right(t, 0), t.find('l').expect("l"));
    assert_eq!(word_left(t, t.len()), t.len() - 1);
    assert_eq!(word_left(t, c + 1), c);
    assert_eq!(&t[word_at(t, c + 2).0..word_at(t, c + 2).1], "chương");
    assert_eq!(word_at("", 0), (0, 0));
}

#[test]
fn the_mouse_places_the_caret_and_selects() {
    let mut w = window("Hello world\nsecond line");
    let p = at(&w, 0, 5);
    press(&mut w, p, 1, false);
    release(&mut w, p);
    put(&mut w, ",");
    assert_eq!(typed(&w), "Hello, world\nsecond line");
    // Dragging over the lines selects; typing replaces it.
    let (a, b) = (at(&w, 0, 7), at(&w, 1, 6));
    press(&mut w, a, 1, false);
    w.handle(Input::Drag { x: b.0, y: b.1 }, &Fixed);
    release(&mut w, b);
    assert_eq!(w.ten.caret.marks.len(), 2);
    let mut rec = Rec::default();
    w.paint(&mut rec);
    assert!(w.ten.drag.is_none());
    put(&mut w, "big");
    assert_eq!(typed(&w), "Hello, big line");
    // A double click takes the word, Shift extends from the caret, a triple click the line.
    let p = at(&w, 0, 8);
    press(&mut w, p, 2, false);
    release(&mut w, p);
    put(&mut w, "small");
    assert_eq!(typed(&w), "Hello, small line");
    let p = at(&w, 0, 0);
    press(&mut w, p, 1, true);
    release(&mut w, p);
    put(&mut w, "A");
    assert_eq!(typed(&w), "A line");
    let p = at(&w, 0, 2);
    press(&mut w, p, 3, false);
    release(&mut w, p);
    key(&mut w, Key::Backspace, false, false);
    assert_eq!(typed(&w), "");
}

#[test]
fn keys_move_the_caret_and_select() {
    let mut w = window("one two\nthree");
    put(&mut w, "!");
    for (k, shift, ctrl, text, now) in [
        (Key::Left, false, false, "?", "one two\nthree?!"),
        (Key::Home, false, false, "a ", "one two\na three?!"),
        (Key::Up, false, false, "_", "on_e two\na three?!"),
        (Key::End, false, false, ".", "on_e two.\na three?!"),
        (Key::Home, false, true, ">", ">on_e two.\na three?!"),
        (Key::Right, true, true, "x ", ">x two.\na three?!"),
        (Key::Down, false, false, "y", ">x two.\na tyhree?!"),
        (Key::End, true, false, "z", ">x two.\na tyz"),
        (Key::Home, true, true, "", ""),
    ] {
        key(&mut w, k, shift, ctrl);
        put(&mut w, text);
        assert_eq!(typed(&w), now, "{k:?}");
    }
    put(&mut w, "ê1");
    key(&mut w, Key::Home, false, false);
    key(&mut w, Key::Delete, false, false);
    assert_eq!(typed(&w), "1");
    // Without Shift an arrow leaves the selection at its end.
    put(&mut w, "23");
    key(&mut w, Key::Letter('a'), false, true);
    key(&mut w, Key::Left, false, false);
    put(&mut w, "0");
    assert_eq!(typed(&w), "0231");
}

#[test]
fn copy_cut_and_paste_work_in_the_note() {
    let mut w = window("one two");
    key(&mut w, Key::Left, true, true);
    key(&mut w, Key::Letter('x'), false, true);
    assert_eq!(typed(&w), "one ");
    let copied = |w: &mut ReaderWindow| {
        w.take_requests().into_iter().find_map(|r| match r {
            ReaderRequest::Copy(s) => Some(s),
            _ => None,
        })
    };
    assert_eq!(copied(&mut w).as_deref(), Some("two"));
    key(&mut w, Key::Letter('v'), false, true);
    w.file_picked10("paste10txt", "2\r\n3".as_bytes());
    assert_eq!(typed(&w), "one 2\n3");
    // Another shortcut ends typing.
    key(&mut w, Key::Letter('s'), false, true);
    assert!(w.ten.editing.is_none());
    let a = w.view().expect("view").doc().annotations().remove(0);
    assert_eq!(a.contents, "one 2\n3");
}

#[test]
fn a_long_note_scrolls_with_the_caret() {
    let text: Vec<String> = (0..40).map(|i| format!("line {i}")).collect();
    let mut w = window(&text.join("\n"));
    assert!(w.ten.caret.top > 20);
    let top = w.ten.caret.top;
    let p = at(&w, 0, 0);
    press(&mut w, p, 1, false);
    release(&mut w, p);
    put(&mut w, "#");
    assert!(typed(&w).contains(&format!("\n#line {top}\n")));
    key(&mut w, Key::Home, false, true);
    assert_eq!(w.ten.caret.top, 0);
}

#[test]
fn a_note_opened_to_type_in_closes_when_left() {
    // As the reference (round 30): a click elsewhere hides it; the file keeps it closed.
    let mut w = window("one");
    assert_eq!(w.ten.notes.iter().filter(|n| n.open).count(), 1);
    put(&mut w, "!");
    press(&mut w, (700.0, 1000.0), 1, false);
    release(&mut w, (700.0, 1000.0));
    assert!(w.ten.editing.is_none() && w.ten.notes.iter().all(|n| !n.open));
    let d = w.view().expect("view").doc();
    assert_eq!(d.annotations()[0].contents, "one!");
    assert!(!d.popup_notes()[0].open);
}
