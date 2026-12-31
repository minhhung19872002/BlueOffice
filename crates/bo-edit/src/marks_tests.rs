//! Comments and bookmarks of copied content; what stays behind was measured on the reference.

use crate::{Pos, Selection, Session};
use bo_model::{
    Block, Comment, Document, ParaProps, Paragraph, Raw, RevMark, RevisionInfo, Run, RunContent,
    RunProps, Section,
};

fn para(content: Vec<RunContent>) -> Block {
    Block::Paragraph(Paragraph::new(
        ParaProps::default(),
        vec![Run {
            props: RunProps::default(),
            content,
        }],
    ))
}

fn text(t: &str) -> RunContent {
    RunContent::Text(t.into())
}

fn mark(xml: &str) -> RunContent {
    RunContent::Markup(Raw::new(xml, 0))
}

fn comment(id: i32, t: &str, para_id: &str, parent: Option<&str>) -> Comment {
    Comment {
        id,
        author: "An".into(),
        date: Some("2026-12-01T08:00:00Z".into()),
        blocks: vec![para(vec![text(t)])],
        para_id: Some(para_id.into()),
        parent_para_id: parent.map(str::to_owned),
        ..Comment::default()
    }
}

/// "a [alpha beta] z" with a comment and its answer, or a bookmark, on the words between; a
/// second paragraph.
fn document(comments: bool) -> Document {
    let (before, after) = if comments {
        (
            vec![RunContent::CommentStart(3), RunContent::CommentStart(4)],
            vec![
                RunContent::CommentEnd(3),
                RunContent::CommentRef(3),
                RunContent::CommentEnd(4),
                RunContent::CommentRef(4),
            ],
        )
    } else {
        (
            vec![mark("<w:bookmarkStart w:id=\"5\" w:name=\"Mark\"/>")],
            vec![mark("<w:bookmarkEnd w:id=\"5\"/>")],
        )
    };
    let mut content = vec![text("a ")];
    content.extend(before);
    content.push(text("alpha beta"));
    content.extend(after);
    content.push(text(" z"));
    Document {
        sections: vec![Section::new(vec![para(content), para(vec![text("to")])])],
        comments: if comments {
            vec![
                comment(3, "note", "00000001", None),
                comment(4, "answer", "00000002", Some("00000001")),
            ]
        } else {
            Vec::new()
        },
        ..Document::default()
    }
}

fn session(d: Document, key: &str) -> Session {
    let mut s = Session::new(d);
    s.set_clip_key(key);
    s
}

fn select(s: &mut Session, a: usize, b: usize) {
    s.set_selection(Selection {
        anchor: Pos::new(0, a),
        focus: Pos::new(0, b),
    });
}

/// Pastes at the end of the last paragraph, in one step that takes everything back.
fn paste(s: &mut Session, json: &str) {
    let last = s.doc().sections[0].blocks.len() - 1;
    let end = s.para_text(last).unwrap().len();
    s.set_selection(Selection::caret(Pos::new(last, end)));
    let before = s.doc().clone();
    s.paste_internal(json).unwrap();
    let after = s.doc().clone();
    s.undo();
    assert_eq!(*s.doc(), before);
    s.redo();
    assert_eq!(*s.doc(), after);
}

fn names(s: &Session) -> Vec<(String, usize, usize, usize)> {
    (s.bookmark_list().into_iter())
        .map(|b| (b.name, b.start.para, b.start.offset, b.end.offset))
        .collect()
}

#[test]
fn a_whole_comment_is_copied_with_its_answers() {
    let mut s = session(document(true), "a");
    select(&mut s, 2, 12);
    let clip = s.copy();
    paste(&mut s, &clip.internal);
    let list = s.comments();
    assert_eq!(list.len(), 4);
    let (root, answer) = (&list[2], &list[3]);
    assert_eq!(
        (root.text.as_str(), root.quote.as_str()),
        ("note", "alpha beta")
    );
    assert_eq!(
        (answer.text.as_str(), answer.parent),
        ("answer", Some(root.id))
    );
    assert_eq!(root.author, "An");
    let mut ids: Vec<i32> = list.iter().map(|c| c.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 4);
    // Another document has them too.
    let mut to = session(document(false), "b");
    paste(&mut to, &clip.internal);
    assert_eq!(to.comments().len(), 2);
    assert_eq!(to.comments()[1].parent, Some(to.comments()[0].id));
}

#[test]
fn part_of_a_commented_range_has_no_comment() {
    for (a, b) in [(2, 7), (4, 8), (7, 12), (0, 7), (7, 14)] {
        let mut s = session(document(true), "a");
        select(&mut s, a, b);
        let clip = s.copy();
        paste(&mut s, &clip.internal);
        assert_eq!(s.comments().len(), 2, "{a}..{b}");
        assert!(!clip.internal.contains("comments"), "{}", clip.internal);
    }
}

#[test]
fn a_cut_takes_the_comment_along() {
    let mut s = session(document(true), "a");
    select(&mut s, 2, 12);
    let clip = s.cut().unwrap();
    assert_eq!(s.doc().comments, Vec::<bo_model::Comment>::new());
    paste(&mut s, &clip.internal);
    let list = s.comments();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].quote, "alpha beta");
    s.undo();
    s.undo();
    assert_eq!(s.comments()[0].quote, "alpha beta");
}

/// Measured in Word with Delete, Backspace and typing over the text.
#[test]
fn deleted_text_takes_its_comment_and_bookmark_along() {
    type Edit = fn(&mut Session) -> crate::Result<crate::Selection>;
    let edits: [(&str, Edit); 3] = [
        ("delete", |s| s.delete_forward()),
        ("backspace", |s| s.delete_backward()),
        ("type", |s| s.insert_text("n")),
    ];
    for (name, edit) in edits {
        for comments in [true, false] {
            let left = |s: &Session| s.doc().comments.len() + names(s).len();
            let mut s = session(document(comments), "a");
            let all = left(&s);
            assert!(all > 0);
            // The first half of it leaves the comment on the rest.
            select(&mut s, 2, 7);
            edit(&mut s).unwrap();
            assert_eq!(left(&s), all, "{name}");
            s.undo();
            select(&mut s, 2, 12);
            edit(&mut s).unwrap();
            assert_eq!(left(&s), 0, "{name}");
            // One step back brings the text and the comment.
            s.undo();
            assert_eq!(left(&s), all, "{name}");
            // A tracked deletion can still be rejected.
            s.set_track_changes(true);
            select(&mut s, 2, 12);
            edit(&mut s).unwrap();
            assert_eq!(left(&s), all, "{name}");
        }
    }
}

#[test]
fn a_bookmark_goes_where_its_name_is_free() {
    let was = ("Mark".to_owned(), 0, 2, 12);
    let mut s = session(document(false), "a");
    select(&mut s, 0, 14);
    let clip = s.copy();
    paste(&mut s, &clip.internal);
    assert_eq!(names(&s), std::slice::from_ref(&was));
    // Another document without it.
    let mut to = session(document(true), "b");
    paste(&mut to, &clip.internal);
    assert_eq!(names(&to), [("Mark".to_owned(), 1, 4, 14)]);
    // Pasted once more it is taken.
    paste(&mut to, &clip.internal);
    assert_eq!(names(&to).len(), 1);
    // Part of it.
    select(&mut s, 2, 7);
    let part = s.copy();
    let mut to = session(document(true), "b");
    paste(&mut to, &part.internal);
    assert_eq!(names(&to), []);
    // Cut and pasted it moves.
    select(&mut s, 2, 12);
    s.undo();
    select(&mut s, 2, 12);
    let clip = s.cut().unwrap();
    assert_eq!(names(&s), []);
    paste(&mut s, &clip.internal);
    assert_eq!(names(&s), [("Mark".to_owned(), 1, 2, 12)]);
    s.undo();
    s.undo();
    assert_eq!(names(&s), [was]);
}

#[test]
fn marks_that_do_not_match_stay_behind() {
    let content = vec![
        RunContent::CommentEnd(1),
        RunContent::CommentStart(1),
        RunContent::CommentRef(1),
        RunContent::CommentRef(9),
        mark("<w:bookmarkEnd w:id=\"1\"/>"),
        mark("<w:bookmarkStart w:id=\"1\" w:name=\"x\"/>"),
        mark("<w:bookmarkStart w:id=\"2\"/>"),
        mark("<w:bookmarkEnd w:id=\"2\"/>"),
        mark("<w:permStart w:id=\"2\"/>"),
        text("t"),
    ];
    let json = serde_json::json!({
        "blocks": [para(content)],
        "comments": [comment(1, "n", "1", None), comment(2, "loop", "2", Some("2"))],
    });
    let mut s = session(document(true), "a");
    paste(&mut s, &json.to_string());
    assert_eq!(s.comments().len(), 2);
    let p = s.doc().sections[0].blocks[1].as_paragraph().unwrap();
    let all: Vec<&RunContent> = p.runs.iter().flat_map(|r| &r.content).collect();
    assert_eq!(all, [&text("tot")]);
}

/// An object the model does not know has no place in the text; what is around it takes it along.
#[test]
fn unseen_objects_go_with_the_text_around_them() {
    let xml = "<mc:AlternateContent><mc:Choice Requires=\"x\"><w:t>secret</w:t></mc:Choice></mc:AlternateContent>";
    let object = || RunContent::Opaque(Raw::new(xml, 0));
    let doc = || {
        let mut d = document(false);
        d.sections[0].blocks = vec![
            para(vec![object()]),
            para(vec![text("ab"), object(), text("cd")]),
            para(vec![object(), text("e")]),
            para(vec![object()]),
        ];
        d
    };
    let left = |s: &Session| {
        let all = serde_json::to_string(s.doc()).unwrap();
        all.matches("secret").count()
    };
    let run = |a: Pos, b: Pos, typed: bool| {
        let mut s = session(doc(), "a");
        s.set_selection(Selection {
            anchor: a,
            focus: b,
        });
        if typed {
            s.insert_text("x").unwrap();
        } else {
            s.delete_backward().unwrap();
        }
        let n = left(&s);
        s.undo();
        assert_eq!(left(&s), 4);
        n
    };
    for typed in [false, true] {
        // Everything.
        assert_eq!(run(Pos::new(0, 0), Pos::new(3, 0), typed), 0);
        // Around the one in the middle, up to it and after it.
        assert_eq!(run(Pos::new(1, 1), Pos::new(1, 3), typed), 3);
        assert_eq!(run(Pos::new(1, 0), Pos::new(1, 2), typed), 4);
        assert_eq!(run(Pos::new(1, 2), Pos::new(1, 4), typed), 4);
        // A whole paragraph with its mark: not what is at the start of the next one.
        assert_eq!(run(Pos::new(1, 0), Pos::new(2, 0), typed), 3);
    }
    // Tracked: they stay until it is accepted, as one revision with the text.
    for (a, b, gone) in [
        (Pos::new(0, 0), Pos::new(3, 0), 4),
        (Pos::new(1, 1), Pos::new(1, 3), 1),
        (Pos::new(1, 0), Pos::new(2, 0), 1),
        (Pos::new(1, 0), Pos::new(1, 2), 0),
    ] {
        for accept in [true, false] {
            let mut s = session(doc(), "a");
            let was = s.doc().clone();
            s.set_track_changes(true);
            s.set_selection(Selection {
                anchor: a,
                focus: b,
            });
            s.delete_backward().unwrap();
            assert_eq!(left(&s), 4);
            let deleted: Vec<i32> = (s.revisions().iter())
                .filter(|r| r.kind == crate::revisions::RevKind::Delete)
                .map(|r| r.id)
                .collect();
            assert_eq!(deleted.len(), 1, "{deleted:?}");
            s.resolve_revisions(None, accept).unwrap();
            assert_eq!(left(&s), if accept { 4 - gone } else { 4 });
            if !accept {
                assert_eq!(s.doc(), &was);
            }
            s.undo();
            s.undo();
            assert_eq!(s.doc(), &was);
        }
    }
    // What is cut comes back when it is pasted.
    for (a, b, stay) in [
        (Pos::new(0, 0), Pos::new(3, 0), 0),
        (Pos::new(1, 1), Pos::new(1, 3), 3),
        (Pos::new(1, 0), Pos::new(2, 0), 3),
    ] {
        let mut s = session(doc(), "a");
        s.set_selection(Selection {
            anchor: a,
            focus: b,
        });
        let clip = s.cut().unwrap();
        assert_eq!(left(&s), stay);
        paste(&mut s, &clip.internal);
        assert_eq!(left(&s), 4, "{a:?} {b:?}");
    }
    // One character without a selection.
    let mut s = session(doc(), "a");
    s.set_selection(Selection::caret(Pos::new(2, 1)));
    s.delete_backward().unwrap();
    assert_eq!(left(&s), 4);
}

/// Measured on the reference: with the accepted deletion of all of its text a comment goes with
/// its answers, and so does a bookmark; with a part of it left, or the deletion rejected, not.
#[test]
fn accepted_deletions_take_marks_along() {
    for (a, b, accept, stays) in [
        (2, 12, true, false),
        (0, 14, true, false),
        (2, 7, true, true),
        (2, 12, false, true),
    ] {
        for comments in [true, false] {
            let mut s = session(document(comments), "a");
            let was = s.doc().clone();
            s.set_track_changes(true);
            select(&mut s, a, b);
            s.delete_backward().unwrap();
            let there = |s: &Session| (s.comments().len(), names(s).len());
            let all = if comments { (2, 0) } else { (0, 1) };
            assert_eq!(there(&s), all);
            s.resolve_revisions(None, accept).unwrap();
            assert_eq!(there(&s), if stays { all } else { (0, 0) }, "{a} {b}");
            let left = serde_json::to_string(s.doc()).unwrap();
            assert_eq!(left.contains("answer"), comments && stays);
            s.undo();
            assert_eq!(there(&s), all);
            s.undo();
            assert_eq!(s.doc(), &was);
        }
    }
}

/// Measured on the reference: the comment and the bookmark of inserted text go when the insertion
/// is rejected, and at once when its author deletes it; not when somebody else does.
#[test]
fn undone_insertions_take_marks_along() {
    for how in ["reject", "own", "other"] {
        for comments in [true, false] {
            let author = Session::new(Document::default()).author().to_owned();
            let author = if how == "other" {
                "Somebody"
            } else {
                author.as_str()
            };
            let mut d = document(comments);
            let Block::Paragraph(p) = &mut d.sections[0].blocks[0] else {
                panic!("paragraph");
            };
            p.runs = (p.runs[0].content.drain(..))
                .map(|c| Run {
                    props: RunProps {
                        ins: matches!(&c, RunContent::Text(t) if t == "alpha beta").then(|| {
                            RevMark {
                                info: RevisionInfo {
                                    id: 9,
                                    author: author.into(),
                                    ..RevisionInfo::default()
                                },
                                moved: false,
                            }
                        }),
                        ..RunProps::default()
                    },
                    content: vec![c],
                })
                .collect();
            let mut s = session(d, "a");
            let was = s.doc().clone();
            let there = |s: &Session| (s.comments().len(), names(s).len());
            let all = there(&s);
            assert_eq!(all, if comments { (2, 0) } else { (0, 1) });
            s.set_track_changes(true);
            if how == "reject" {
                s.resolve_revisions(None, false).unwrap();
            } else {
                select(&mut s, 2, 12);
                s.delete_backward().unwrap();
            }
            let stays = how == "other";
            assert_eq!(there(&s), if stays { all } else { (0, 0) }, "{how}");
            while s.doc() != &was {
                assert!(s.undo(), "{how}");
            }
        }
    }
}
