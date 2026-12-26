//! Round 33: the Print dialog follows what the printer can do.
use super::*;
use crate::reader_print::{Paper, PaperAnswer};
use crate::reader_tests::{Fixed, Rec};

fn dialog(editor: bool, one_sided: bool) -> PrintDialog {
    let mut d = PrintDialog::new(vec!["A".into(), "B".into()], None, 6, 0);
    if editor {
        d.for_editor();
    }
    let paper = Paper {
        size: (612.0, 792.0),
        area: [0.0, 0.0, 612.0, 792.0],
        one_sided,
        uncollated: one_sided,
    };
    d.set_answer("A", PaperAnswer::Known(paper));
    d.layout(&Fixed, (1600.0, 1000.0), 1.25);
    d
}

fn press(d: &mut PrintDialog, part: Part) {
    let r = d.rect(part);
    assert!(r[2] > 0.0, "{part:?}");
    d.press(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
}

#[test]
fn a_one_sided_printer_greys_both_sides_and_does_not_collate() {
    for editor in [false, true] {
        let mut d = dialog(editor, true);
        assert!(!d.collate);
        press(&mut d, Part::Duplex);
        assert!(!d.duplex);
        press(&mut d, Part::Handling(Handling::Booklet));
        assert!(!d.duplex && !d.flips_free33());
        press(&mut d, Part::CopiesUp);
        press(&mut d, Part::Collate);
        assert!(d.collate);
        // The same answer again keeps what was chosen; the other printer has its own way.
        let known = d.answer();
        d.set_answer("A", known);
        assert!(d.collate);
        d.set_answer("B", PaperAnswer::Known(Paper::default()));
        assert!(d.collate);
        press(&mut d, Part::Printer);
        press(&mut d, Part::Item(1));
        assert_eq!(d.duplex, !editor);
        press(&mut d, Part::Printer);
        press(&mut d, Part::Item(0));
        assert!(!d.collate && !d.duplex);
    }
}

#[test]
fn a_booklet_gives_the_choice_of_sides_back() {
    let mut d = dialog(false, false);
    press(&mut d, Part::Handling(Handling::Booklet));
    assert!(d.duplex && !d.flip_long && d.flips_free33() && !d.sides_free33());
    press(&mut d, Part::Handling(Handling::Booklet));
    press(&mut d, Part::Handling(Handling::Scale));
    assert!(!d.duplex);
    press(&mut d, Part::Duplex);
    press(&mut d, Part::Handling(Handling::Booklet));
    press(&mut d, Part::Handling(Handling::Multiple));
    assert!(d.duplex);
    // The editor leaves the choice alone and only turns the edge.
    let mut d = dialog(true, false);
    press(&mut d, Part::Handling(Handling::Booklet));
    assert!(!d.duplex);
    press(&mut d, Part::Handling(Handling::Scale));
    press(&mut d, Part::Duplex);
    press(&mut d, Part::Flip(true));
    press(&mut d, Part::Handling(Handling::Booklet));
    assert!(d.duplex && !d.flip_long && !d.flips_free33());
}

#[test]
fn only_scale_offers_auto_orientation() {
    let mut d = dialog(true, false);
    assert_eq!(d.item_count(Part::Orientation), 3);
    press(&mut d, Part::Handling(Handling::Multiple));
    assert_eq!(d.orientation, Orientation::Portrait);
    assert_eq!(
        (
            d.item_count(Part::Orientation),
            d.item_now(Part::Orientation)
        ),
        (2, 0)
    );
    press(&mut d, Part::Handling(Handling::Scale));
    assert_eq!(d.orientation, Orientation::Auto);
    press(&mut d, Part::Handling(Handling::Multiple));
    press(&mut d, Part::Orientation);
    press(&mut d, Part::Item(1));
    assert_eq!(d.orientation, Orientation::Landscape);
    press(&mut d, Part::Handling(Handling::Scale));
    assert_eq!(d.orientation, Orientation::Landscape);
}

#[test]
fn the_sign_tells_how_ranges_are_typed() {
    let s = Strings::load("en-US");
    for editor in [false, true] {
        let mut d = dialog(editor, false);
        let told = |d: &PrintDialog| {
            let mut rec = Rec::default();
            d.paint_hint33(&mut rec, &s);
            rec.texts.len()
        };
        assert_eq!(told(&d), 0);
        let r = d.rect(Part::Info);
        d.hover(r[0] + 3.0, r[1] + 3.0);
        assert_eq!(told(&d), 2);
        d.set_page_labels(["i", "ii", "1", "2", "3", "4"].map(String::from).to_vec());
        assert_eq!(told(&d), 3);
    }
}
