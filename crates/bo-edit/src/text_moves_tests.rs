//! Cut and paste as tracked moves. Expected values follow from the description of each element
//! in ECMA-376 Part 1, §17.13.5.22–27.

use super::*;
use crate::revisions::RevKind;
use bo_model::{Document, ParaProps, Run, Section};

fn session(texts: &[&str]) -> Session {
    let para = |t: &&str| {
        Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![Run::text(*t, RunProps::default())],
        ))
    };
    let mut s = Session::new(Document {
        sections: vec![Section::new(texts.iter().map(para).collect())],
        ..Document::default()
    });
    s.set_author("An");
    s.set_track_changes(true);
    s
}

fn texts(s: &Session) -> Vec<String> {
    (0..s.paragraph_count())
        .map(|i| s.para_text(i).unwrap_or_default())
        .collect()
}

fn select(s: &mut Session, a: (usize, usize), b: (usize, usize)) {
    s.set_selection(Selection {
        anchor: Pos::new(a.0, a.1),
        focus: Pos::new(b.0, b.1),
    });
}

fn caret(s: &mut Session, p: usize, o: usize) {
    s.set_selection(Selection::caret(Pos::new(p, o)));
}

fn kinds(s: &Session) -> Vec<(RevKind, String)> {
    s.revisions()
        .into_iter()
        .map(|r| (r.kind, r.text))
        .collect()
}

fn of(k: RevKind, t: &str) -> (RevKind, String) {
    (k, t.to_owned())
}

#[test]
fn cut_and_paste_of_a_word_is_one_move() {
    let mut s = session(&["one two three"]);
    let original = s.doc().clone();
    select(&mut s, (0, 4), (0, 8));
    let clip = s.cut().unwrap();
    assert_eq!(kinds(&s), [of(RevKind::Delete, "two ")]);
    caret(&mut s, 0, 13);
    let depth = s.history_len();
    s.paste_internal(&clip.internal).unwrap();
    assert_eq!(s.history_len(), depth + 1, "one undo step");
    assert_eq!(texts(&s), ["one two threetwo "]);
    assert_eq!(
        kinds(&s),
        [of(RevKind::MoveFrom, "two "), of(RevKind::MoveTo, "two ")]
    );
    // One half answers for both.
    let id = s.revisions()[0].id;
    let mut accepted = s.clone();
    accepted.resolve_revisions(Some(&[id]), true).unwrap();
    assert_eq!(texts(&accepted), ["one threetwo "]);
    assert_eq!(accepted.revisions().len(), 0);
    let mut rejected = s.clone();
    rejected.resolve_revisions(Some(&[id]), false).unwrap();
    assert_eq!(texts(&rejected), ["one two three"]);
    assert_eq!(rejected.revisions().len(), 0);
    assert!(move_groups(rejected.doc()).marker_names.is_empty());
    // Undo: the paste, then the cut; the paste again is a move again.
    s.undo();
    assert_eq!(kinds(&s), [of(RevKind::Delete, "two ")]);
    s.paste_internal(&clip.internal).unwrap();
    assert_eq!(s.revisions()[0].kind, RevKind::MoveFrom);
    s.undo();
    s.undo();
    assert_eq!(s.doc().sections, original.sections);
}

#[test]
fn only_the_first_paste_moves_and_a_copy_never_does() {
    let mut s = session(&["alpha beta", "x"]);
    select(&mut s, (0, 0), (0, 5));
    let clip = s.cut().unwrap();
    caret(&mut s, 1, 1);
    s.paste_internal(&clip.internal).unwrap();
    s.paste_internal(&clip.internal).unwrap();
    assert_eq!(
        kinds(&s),
        [
            of(RevKind::MoveFrom, "alpha"),
            of(RevKind::MoveTo, "alpha"),
            of(RevKind::Insert, "alpha"),
        ]
    );
    let mut s = session(&["alpha beta"]);
    select(&mut s, (0, 0), (0, 5));
    let clip = s.copy();
    s.delete_forward().unwrap();
    caret(&mut s, 0, 10);
    s.paste_internal(&clip.internal).unwrap();
    assert_eq!(
        kinds(&s),
        [of(RevKind::Delete, "alpha"), of(RevKind::Insert, "alpha")]
    );
}

#[test]
fn whole_paragraphs_move_with_their_marks() {
    let mut s = session(&["A", "B", "C", "D"]);
    let original = s.doc().clone();
    select(&mut s, (0, 0), (2, 0));
    let clip = s.cut().unwrap();
    caret(&mut s, 3, 0);
    s.paste_internal(&clip.internal).unwrap();
    assert_eq!(texts(&s), ["A", "B", "C", "A", "B", "D"]);
    let k: Vec<RevKind> = s.revisions().iter().map(|r| r.kind).collect();
    assert_eq!(k, [RevKind::MoveFrom, RevKind::MoveTo]);
    let mut accepted = s.clone();
    accepted.resolve_revisions(None, true).unwrap();
    assert_eq!(texts(&accepted), ["C", "A", "B", "D"]);
    let id = s.revisions()[1].id;
    s.resolve_revisions(Some(&[id]), false).unwrap();
    assert_eq!(s.doc().sections, original.sections);
}

#[test]
fn moving_backwards_and_typing_after_moved_text() {
    let mut s = session(&["one two"]);
    select(&mut s, (0, 3), (0, 7));
    let clip = s.cut().unwrap();
    caret(&mut s, 0, 0);
    s.paste_internal(&clip.internal).unwrap();
    s.insert_text("!").unwrap();
    assert_eq!(texts(&s), [" two!one two"]);
    assert_eq!(
        kinds(&s),
        [
            of(RevKind::MoveTo, " two"),
            of(RevKind::Insert, "!"),
            of(RevKind::MoveFrom, " two"),
        ]
    );
}

#[test]
fn own_new_text_moves_without_a_trace() {
    let mut s = session(&["one "]);
    caret(&mut s, 0, 4);
    s.insert_text("new").unwrap();
    select(&mut s, (0, 4), (0, 7));
    let clip = s.cut().unwrap();
    caret(&mut s, 0, 0);
    s.paste_internal(&clip.internal).unwrap();
    assert_eq!(kinds(&s), [of(RevKind::Insert, "new")]);
}

#[test]
fn pasting_with_destination_formatting_is_a_move_too() {
    let mut s = session(&["one two"]);
    select(&mut s, (0, 0), (0, 3));
    let clip = s.cut().unwrap();
    caret(&mut s, 0, 7);
    s.paste_with(
        crate::section::PasteMode::Merge,
        Some(&clip.internal),
        None,
        None,
    )
    .unwrap();
    assert_eq!(
        kinds(&s),
        [of(RevKind::MoveFrom, "one"), of(RevKind::MoveTo, "one")]
    );
}

#[test]
fn a_paste_does_not_bring_deleted_text_back() {
    let mut s = session(&["one two three"]);
    select(&mut s, (0, 4), (0, 8));
    s.delete_forward().unwrap();
    s.set_author("Binh");
    select(&mut s, (0, 0), (0, 13));
    let clip = s.copy();
    caret(&mut s, 0, 13);
    s.paste_internal(&clip.internal).unwrap();
    assert_eq!(texts(&s), ["one two threeone three"]);
}

#[test]
fn the_last_cut_of_a_text_already_partly_deleted() {
    let mut s = session(&["one two three"]);
    select(&mut s, (0, 4), (0, 8));
    s.delete_forward().unwrap();
    select(&mut s, (0, 0), (0, 13));
    let clip = s.cut().unwrap();
    caret(&mut s, 0, 0);
    s.paste_internal(&clip.internal).unwrap();
    assert_eq!(texts(&s), ["one threeone two three"]);
    // The text deleted before stays a deletion of its own.
    let k: Vec<RevKind> = s.revisions().iter().map(|r| r.kind).collect();
    assert_eq!(k, [RevKind::MoveTo, RevKind::MoveFrom, RevKind::Delete]);
}
