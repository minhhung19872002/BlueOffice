use super::*;
use crate::editor_ocr39::tests::{scanned, wait};
use crate::editor_tests::{texts, Fixed, Rec, Store};

fn read(n: usize) -> EditorWindow {
    let mut w = scanned(n);
    w.run("conv.quickOcr", &Fixed);
    wait(&mut w);
    w
}

#[test]
fn doubtful_words_are_settled_one_after_another() {
    let mut w = read(3);
    w.run("ocr39.first", &Fixed);
    assert_eq!(w.ocr39.suspects.words.len(), 3);
    // It is framed on the page and shown in the dialog.
    let mut store = Store::default();
    while w.prepare(&mut store) {}
    w.paint(&mut Rec::default());
    while w.prepare(&mut store) {}
    assert!(matches!(&w.ocr39.suspects.piece, Some((0, Some(_)))));
    let f = &mut w.form8.last_mut().expect("dialog").0;
    assert_eq!(f.text("said"), "dồng");
    f.set("said", Val::Text("đồng".into()));
    w.form8_button("accept");
    assert_eq!(w.ocr39.suspects.words.len(), 2);
    assert_eq!(w.ocr39.suspects.words[w.ocr39.suspects.at].page, 1);
    // No text: the word goes.
    w.form8_button("not");
    let all = texts(&mut w);
    assert!(all[0].contains("Hợp đồng"), "{all:?}");
    assert!(
        all[1].contains("Hợp") && !all[1].contains("dồng"),
        "{all:?}"
    );
    // The last one: the dialog closes and says that there are no more.
    w.form8_button("next");
    w.form8_button("accept");
    assert_eq!(w.form8.len(), 1);
    assert!(texts(&mut w)[2].contains("Hợp dồng"));
}

#[test]
fn the_list_settles_what_is_ticked_as_one_step() {
    let mut w = read(3);
    w.run("ocr39.all", &Fixed);
    let click = |w: &mut EditorWindow, row: usize, part: usize| {
        let f = &mut w.form8.last_mut().expect("dialog").0;
        f.part = part;
        f.set("words39", Val::Pick(row));
        w.suspect39_after_input();
    };
    // Rows: page 1, word, page 2, word, page 3, word.
    click(&mut w, 2, 2);
    click(&mut w, 5, 2);
    assert_eq!(w.ocr39.suspects.ticked, [true, false, true]);
    // The word chosen last is corrected in the box.
    w.form8
        .last_mut()
        .expect("dialog")
        .0
        .set("said", Val::Text("đồng".into()));
    w.form8_button("accept");
    let all = texts(&mut w);
    assert!(
        all[0].contains("dồng") && all[2].contains("đồng"),
        "{all:?}"
    );
    assert_eq!(w.ocr39.suspects.words.len(), 1);
    assert_eq!(w.ocr39.suspects.words[0].page, 1);
    w.form8_button("cancel");
    w.run("edit.undo", &Fixed);
    w.run("ocr39.all", &Fixed);
    assert_eq!(w.ocr39.suspects.words.len(), 3);
}

#[test]
fn a_piece_at_the_edge_of_the_page_is_filled_with_white() {
    let g = GreyPage {
        width: 100,
        height: 100,
        dots: vec![0; 10_000],
        dpi: 72,
    };
    let p = piece(&g, [0.0, 0.0, 20.0, 10.0], 3.0);
    assert_eq!(p.pixels.len(), (p.width * p.height * 4) as usize);
    assert_eq!((p.pixels[0], p.pixels[3]), (255, 255));
    let mid = ((p.height / 2 * p.width + p.width / 2) * 4) as usize;
    assert_eq!(p.pixels[mid], 0);
}
