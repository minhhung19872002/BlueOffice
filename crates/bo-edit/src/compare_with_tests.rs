//! Comparing the open document with another one: every setting, and all of the documents.

use super::*;
use crate::compare::Ignored;
use bo_model::{Image, ParaProps, Paragraph, Run, RunContent, RunProps, Section, Shape};

const LONG: &str = "The report of the northern region was sent to every partner in spring";

fn para_of(content: Vec<RunContent>) -> Block {
    Block::Paragraph(Paragraph::new(
        ParaProps::default(),
        vec![Run {
            props: RunProps::default(),
            content,
        }],
    ))
}

fn para(text: &str) -> Block {
    para_of(vec![RunContent::Text(text.into())])
}

fn doc(blocks: Vec<Block>) -> Document {
    Document {
        sections: vec![Section {
            blocks,
            ..Section::default()
        }],
        ..Document::default()
    }
}

fn text(blocks: &[Block]) -> String {
    let all: Vec<String> = (blocks.iter())
        .map(|b| match b {
            Block::Paragraph(p) => p.plain_text(),
            _ => "?".into(),
        })
        .collect();
    all.join("/")
}

fn text_box(text: &str) -> RunContent {
    let raw = serde_json::json!({
        "media": "", "width": 952_500, "height": 476_250, "anchor": null, "crop": null,
        "rotation": 0, "description": ""
    });
    let mut image: Image = serde_json::from_value(raw).unwrap();
    image.shape = Some(Box::new(Shape {
        text: Some(vec![para(text)]),
        ..Shape::default()
    }));
    RunContent::Image(Box::new(image))
}

fn field(result: &str) -> RunContent {
    RunContent::Field {
        instr: format!("QUOTE \"{result}\""),
        cached: result.into(),
        locked: false,
        codes: false,
    }
}

/// The session of `new` compared with `old`, and how many changes it found.
fn compared(old: &Document, new: &Document, ignore: &[Ignored]) -> (Session, usize) {
    let mut s = Session::new(new.clone());
    let options = CompareOptions {
        ignore: ignore.to_vec(),
        characters: false,
    };
    let n = s.compare_with(old, false, &options).unwrap();
    (s, n)
}

/// Found when compared, left alone with `ignored`; undone in one step.
fn found(old: &Document, new: &Document, ignored: Ignored) -> Session {
    let (mut s, n) = compared(old, new, &[]);
    assert!(n > 0, "{ignored:?} compared");
    assert_eq!(revisions::list(&s.doc).len(), n);
    let done = s.doc.clone();
    assert!(s.undo());
    assert_eq!(s.doc.sections, new.sections);
    assert_eq!(s.doc.footnotes, new.footnotes);
    assert!(s.redo());
    assert_eq!(s.doc.sections, done.sections);
    let (_, n) = compared(old, new, &[ignored]);
    assert_eq!(n, 0, "{ignored:?} left alone");
    s
}

#[test]
fn headers_and_footers_are_compared() {
    let with = |head: &str, foot: Option<&str>| {
        let mut d = doc(vec![para("Text")]);
        d.sections[0].headers.default = Some(vec![para(head)]);
        d.sections[0].footers.default = foot.map(|f| vec![para(f)]);
        d
    };
    let s = found(
        &with("Head of May", Some("Gone")),
        &with("Head of June", None),
        Ignored::Headers,
    );
    let of = |b: &Option<Vec<Block>>, accept: bool| {
        text(&revisions::resolve_blocks(
            b.as_ref().unwrap(),
            &|_| true,
            accept,
        ))
    };
    let sec = &s.doc.sections[0];
    assert_eq!(of(&sec.headers.default, true), "Head of June");
    assert_eq!(of(&sec.headers.default, false), "Head of May");
    assert_eq!(of(&sec.footers.default, true), "");
    assert_eq!(of(&sec.footers.default, false), "Gone");
}

#[test]
fn notes_are_compared_and_deleted_ones_kept() {
    let with = |id: i32, note: &str| {
        let mut d = doc(vec![para_of(vec![
            RunContent::Text("Noted text".into()),
            RunContent::FootnoteRef(id),
        ])]);
        d.footnotes.insert(id, vec![para(note)]);
        d
    };
    // The same note under another number is the same note.
    let s = found(&with(4, "Old words"), &with(2, "New words"), Ignored::Notes);
    let note = &s.doc.footnotes[&2];
    assert_eq!(
        text(&revisions::resolve_blocks(note, &|_| true, false)),
        "Old words"
    );
    let (_, n) = compared(&with(4, "Same"), &with(2, "Same"), &[]);
    assert_eq!(n, 0);

    // One that is gone does not take the number of another.
    let mut old = with(2, "The lost note");
    old.sections[0].blocks.push(para("Last line of the text"));
    let mut new = doc(vec![
        para("Noted text"),
        para_of(vec![
            RunContent::Text("Last line of the text".into()),
            RunContent::FootnoteRef(2),
        ]),
    ]);
    new.footnotes.insert(2, vec![para("The new note")]);
    let (s, _) = compared(&old, &new, &[]);
    let gone = revisions::resolved(&s.doc, false);
    let ids: Vec<i32> = (gone.sections[0].blocks.iter())
        .filter_map(|b| match b {
            Block::Paragraph(p) => p
                .runs
                .iter()
                .flat_map(|r| &r.content)
                .find_map(|c| match c {
                    RunContent::FootnoteRef(id) => Some(*id),
                    _ => None,
                }),
            _ => None,
        })
        .collect();
    assert_eq!(ids.len(), 1);
    assert_ne!(ids[0], 2);
    let note = revisions::resolve_blocks(&s.doc.footnotes[&ids[0]], &|_| true, false);
    assert_eq!(text(&note), "The lost note");
}

#[test]
fn text_in_shapes_and_fields_are_compared() {
    let with = |c: RunContent| doc(vec![para_of(vec![RunContent::Text("See ".into()), c])]);
    let (old, new) = (with(text_box("First words")), with(text_box("Later words")));
    let s = found(&old, &new, Ignored::TextBoxes);
    // Only its text changed, not the shape.
    let Block::Paragraph(p) = &s.doc.sections[0].blocks[0] else {
        panic!()
    };
    assert!(p
        .runs
        .iter()
        .all(|r| r.props.ins.is_none() && r.props.del.is_none()));
    found(&with(field("alpha")), &with(field("beta")), Ignored::Fields);
}

#[test]
fn a_paragraph_elsewhere_has_moved() {
    let kinds = |ignore: &[Ignored]| {
        let old = doc(vec![para("One"), para(LONG), para("Two"), para("Three")]);
        let new = doc(vec![para("One"), para("Two"), para(LONG), para("Three")]);
        let (s, _) = compared(&old, &new, ignore);
        for (accept, want) in [(true, &new), (false, &old)] {
            let made = revisions::resolved(&s.doc, accept);
            assert_eq!(
                text(&made.sections[0].blocks),
                text(&want.sections[0].blocks)
            );
        }
        let moved = |b: &Block| match b {
            Block::Paragraph(p) => {
                let mark = p.props.mark_ins.as_ref().or(p.props.mark_del.as_ref());
                mark.is_some_and(|m| m.moved)
            }
            _ => false,
        };
        s.doc.sections[0].blocks.iter().filter(|b| moved(b)).count()
    };
    assert_eq!(kinds(&[]), 2);
    assert_eq!(kinds(&[Ignored::Moves]), 0);
}

/// The open document may be the original: it takes the changes of the later one.
#[test]
fn the_original_takes_the_changes() {
    let old = doc(vec![para("The first draft")]);
    let mut new = doc(vec![para("The second draft"), para("And more")]);
    new.sections.push(Section {
        blocks: vec![para("Another section")],
        ..Section::default()
    });
    let mut s = Session::new(old.clone());
    s.compare_with(&new, true, &CompareOptions::default())
        .unwrap();
    let after = revisions::resolved(&s.doc, true);
    assert_eq!(after.sections.len(), 2);
    assert_eq!(text(&after.sections[0].blocks), "The second draft/And more");
    let before = revisions::resolved(&s.doc, false);
    assert_eq!(text(&before.sections[0].blocks), "The first draft");
    assert!(s.undo());
    assert_eq!(s.doc.sections, old.sections);
}

#[test]
fn comments_of_both_documents_stay() {
    let with = |text: &str, remark: &str| {
        let mut d = doc(vec![para_of(vec![
            RunContent::CommentStart(0),
            RunContent::Text(text.into()),
            RunContent::CommentEnd(0),
            RunContent::CommentRef(0),
        ])]);
        d.comments = vec![serde_json::from_value(serde_json::json!({
            "id": 0, "author": "An", "initials": null, "date": null, "blocks": [],
            "para_id": null, "parent_para_id": null, "done": false, "durable_id": null
        }))
        .unwrap()];
        d.comments[0].blocks = vec![para(remark)];
        d
    };
    let shown = |old: &Document, new: &Document, ignore: &[Ignored]| {
        let (s, _) = compared(old, new, ignore);
        let mut marks: Vec<i32> = Vec::new();
        for_each_paragraph_mut(&mut s.doc.sections[0].blocks.clone(), &mut |p| {
            marks.extend(
                p.runs
                    .iter()
                    .flat_map(|r| &r.content)
                    .filter_map(|c| match c {
                        RunContent::CommentRef(id) => Some(*id),
                        _ => None,
                    }),
            );
        });
        marks.sort_unstable();
        let ids: Vec<i32> = s.doc.comments.iter().map(|c| c.id).collect();
        assert_eq!(marks, ids);
        ids.len()
    };
    let (old, new) = (with("Some text", "First"), with("Some text", "Later"));
    assert_eq!(shown(&old, &new, &[]), 2);
    assert_eq!(shown(&old, &new, &[Ignored::Comments]), 1);
    // The same remark on changed text is one.
    assert_eq!(shown(&old, &with("Other text", "First"), &[]), 1);
}
