//! Find / replace with special characters and wildcards (CORE-FIND-001).
//! Expected offsets are byte offsets worked out by hand (Vietnamese letters with
//! diacritics such as "ộ", "ệ", "ố" are 3 bytes in UTF-8, "à" is 2).

use super::*;
use crate::{Pos, Selection, Session};
use bo_model::{Block, ParaProps, Run, RunContent, Section};

fn para(text: &str) -> Block {
    Block::Paragraph(Paragraph::new(
        ParaProps::default(),
        vec![Run::text(text, RunProps::default())],
    ))
}

fn doc(paras: &[&str]) -> Document {
    Document {
        sections: vec![Section::new(paras.iter().map(|t| para(t)).collect())],
        ..Default::default()
    }
}

fn texts(s: &Session) -> Vec<String> {
    (0..s.paragraph_count())
        .map(|i| s.para_text(i).unwrap_or_default())
        .collect()
}

fn ranges(ms: &[Match]) -> Vec<(usize, usize, usize, Option<usize>)> {
    ms.iter()
        .map(|m| (m.para, m.start, m.end, m.end_para))
        .collect()
}

const PLAIN: FindOptions = FindOptions {
    match_case: false,
    whole_word: false,
    regex: false,
    wildcards: false,
    sounds_like: false,
    word_forms: false,
    match_prefix: false,
    match_suffix: false,
    ignore_punctuation: false,
    ignore_space: false,
};

const WILD: FindOptions = FindOptions {
    wildcards: true,
    ..PLAIN
};

#[test]
fn special_characters_in_plain_search() {
    let s = Session::new(doc(&["Một\thai", "ba", "Năm 2026 ^ x"]));
    // "Một" = M(1) ộ(3) t(1) = 5 bytes; the tab is byte 5.
    assert_eq!(
        ranges(&s.find("^t", &PLAIN).unwrap()),
        vec![(0, 5, 6, None)]
    );
    // "hai" starts after "Một\t" (6 bytes); the match ends after "ba" in paragraph 1.
    assert_eq!(
        ranges(&s.find("hai^pba", &PLAIN).unwrap()),
        vec![(0, 6, 2, Some(1))]
    );
    // Two paragraph marks in the document.
    assert_eq!(s.find("^p", &PLAIN).unwrap().len(), 2);
    assert_eq!(s.find("^13", &PLAIN).unwrap().len(), 2);
    // Any digit: 2, 0, 2, 6.
    assert_eq!(s.find("^#", &PLAIN).unwrap().len(), 4);
    assert_eq!(s.find("^#^#^#^#", &PLAIN).unwrap().len(), 1);
    // A caret: "Năm 2026 " = N(1) ă(2) m(1) space(1) 2026(4) space(1) = 10 bytes.
    assert_eq!(
        ranges(&s.find("^^", &PLAIN).unwrap()),
        vec![(2, 10, 11, None)]
    );
    // Invalid codes are errors.
    assert!(s.find("^", &PLAIN).is_err());
    assert!(s.find("^x", &PLAIN).is_err());
}

#[test]
fn any_letter_and_any_character_use_char_boundaries() {
    let s = Session::new(doc(&["Việt 1"]));
    // V(0..1) i(1..2) ệ(2..5) t(5..6)
    assert_eq!(
        ranges(&s.find("^$", &PLAIN).unwrap()),
        vec![
            (0, 0, 1, None),
            (0, 1, 2, None),
            (0, 2, 5, None),
            (0, 5, 6, None)
        ]
    );
    // Any character: 4 letters, the space and the digit.
    assert_eq!(s.find("^?", &PLAIN).unwrap().len(), 6);
    assert_eq!(
        ranges(&s.find("i^?t", &PLAIN).unwrap()),
        vec![(0, 1, 6, None)]
    );
}

#[test]
fn line_and_page_breaks() {
    let mut d = doc(&[]);
    d.sections[0].blocks.push(Block::Paragraph(Paragraph::new(
        ParaProps::default(),
        vec![Run {
            props: RunProps::default(),
            content: vec![
                RunContent::Text("a".into()),
                RunContent::LineBreak,
                RunContent::Text("b".into()),
                RunContent::PageBreak,
                RunContent::Text("c".into()),
            ],
        }],
    )));
    let mut s = Session::new(d);
    // "a" (1) + U+2028 (3 bytes) + "b" (1) + U+000C (1) + "c".
    assert_eq!(
        ranges(&s.find("^l", &PLAIN).unwrap()),
        vec![(0, 1, 4, None)]
    );
    assert_eq!(
        ranges(&s.find("^m", &PLAIN).unwrap()),
        vec![(0, 5, 6, None)]
    );
    // Replacing the line break by a paragraph mark splits the paragraph.
    assert_eq!(s.replace_all("^l", &PLAIN, "^p").unwrap(), 1);
    assert_eq!(texts(&s), vec!["a", "b\u{000C}c"]);
    // A tab typed as ^t in the replacement becomes a tab.
    assert_eq!(s.replace_all("^m", &PLAIN, "^t").unwrap(), 1);
    assert_eq!(texts(&s), vec!["a", "b\tc"]);
}

#[test]
fn replacing_paragraph_marks_merges_and_undo_restores() {
    let mut s = Session::new(doc(&["Xin chào", "Việt Nam", "!"]));
    let before = s.doc().clone();
    assert_eq!(s.replace_all("^p", &PLAIN, " ").unwrap(), 2);
    assert_eq!(texts(&s), vec!["Xin chào Việt Nam !"]);
    // One undo step restores both paragraph marks.
    assert!(s.undo());
    assert_eq!(texts(&s), vec!["Xin chào", "Việt Nam", "!"]);
    assert_eq!(*s.doc(), before);
    assert!(s.redo());
    assert_eq!(texts(&s), vec!["Xin chào Việt Nam !"]);
}

#[test]
fn replacing_with_paragraph_marks_splits() {
    let mut s = Session::new(doc(&["một, hai, ba"]));
    assert_eq!(s.replace_all(", ", &PLAIN, "^p").unwrap(), 2);
    assert_eq!(texts(&s), vec!["một", "hai", "ba"]);
    assert!(s.undo());
    assert_eq!(texts(&s), vec!["một, hai, ba"]);
    // A match over a paragraph mark replaced by text with paragraph marks.
    let mut s = Session::new(doc(&["a", "b", "c"]));
    assert_eq!(s.replace_all("a^pb", &PLAIN, "x^py^pz").unwrap(), 1);
    assert_eq!(texts(&s), vec!["x", "y", "z", "c"]);
    assert!(s.undo());
    assert_eq!(texts(&s), vec!["a", "b", "c"]);
}

#[test]
fn double_paragraph_marks_collapse() {
    // Story text "a\n\n\nb": one non-overlapping "\n\n" at bytes 1..3.
    let mut s = Session::new(doc(&["a", "", "", "b"]));
    assert_eq!(
        ranges(&s.find("^p^p", &PLAIN).unwrap()),
        vec![(0, 1, 0, Some(2))]
    );
    assert_eq!(s.replace_all("^p^p", &PLAIN, "^p").unwrap(), 1);
    assert_eq!(texts(&s), vec!["a", "", "b"]);
}

#[test]
fn replace_one_match_with_matched_text() {
    let mut s = Session::new(doc(&["Hà Nội", "đẹp"]));
    let m = s.find("nội^p", &PLAIN).unwrap()[0];
    // "Hà " = 4 bytes; the match ends at the start of paragraph 1.
    assert_eq!((m.para, m.start, m.end, m.end_para), (0, 4, 0, Some(1)));
    let sel = s.replace(m, "[^&]").unwrap();
    // "^&" keeps the matched text, paragraph mark included.
    assert_eq!(texts(&s), vec!["Hà [Nội", "]đẹp"]);
    assert_eq!(sel.focus, Pos::new(1, 1));
    // A stale match is refused.
    let stale = Match::new(0, 4, 400);
    assert!(s.replace(stale, "x").is_err());
}

#[test]
fn matches_do_not_cross_table_cells() {
    let mut s = Session::new(doc(&["trước sau"]));
    s.set_selection(Selection::caret(Pos::new(0, "trước".len())));
    s.insert_table(1, 2).unwrap();
    s.set_selection(Selection::caret(Pos::new(1, 0)));
    s.insert_text("x").unwrap();
    s.set_selection(Selection::caret(Pos::new(2, 0)));
    s.insert_text("y").unwrap();
    assert_eq!(texts(&s), vec!["trước", "x", "y", " sau"]);
    assert_eq!(s.find("x^py", &PLAIN).unwrap().len(), 0);
    assert_eq!(s.find("trước^p", &PLAIN).unwrap().len(), 0);
    assert_eq!(s.find("^p", &PLAIN).unwrap().len(), 0);
}

#[test]
fn regex_anchors_stay_per_paragraph() {
    let s = Session::new(doc(&["ab", "bc"]));
    let re = FindOptions {
        regex: true,
        ..PLAIN
    };
    assert_eq!(ranges(&s.find("^b", &re).unwrap()), vec![(1, 0, 1, None)]);
    assert_eq!(ranges(&s.find("b$", &re).unwrap()), vec![(0, 1, 2, None)]);
}

#[test]
fn wildcard_basics() {
    let s = Session::new(doc(&["bat bet bit but"]));
    assert_eq!(s.find("b?t", &WILD).unwrap().len(), 4);
    // `*` is the shortest run: "bat", "bet", "bit", "but".
    assert_eq!(
        ranges(&s.find("b*t", &WILD).unwrap()),
        vec![
            (0, 0, 3, None),
            (0, 4, 7, None),
            (0, 8, 11, None),
            (0, 12, 15, None)
        ]
    );
    assert_eq!(s.find("b[ae]t", &WILD).unwrap().len(), 2);
    assert_eq!(s.find("b[!ae]t", &WILD).unwrap().len(), 2);
    assert_eq!(s.find("b[a-f]t", &WILD).unwrap().len(), 2);
    // Ranges must ascend.
    assert!(s.find("b[f-a]t", &WILD).is_err());

    let s = Session::new(doc(&["abcxcab aab"]));
    // One or more of [a-c]: "abc", "cab", "aab".
    assert_eq!(
        ranges(&s.find("[a-c]@", &WILD).unwrap()),
        vec![(0, 0, 3, None), (0, 4, 7, None), (0, 8, 11, None)]
    );
    // Not "a": x (3), space (7), b (10), plus "b" (1), "c" (2), "c" (4), "b" (6).
    assert_eq!(s.find("[!a]", &WILD).unwrap().len(), 7);
}

#[test]
fn wildcard_repetition_and_words() {
    let s = Session::new(doc(&["1111 foo fo"]));
    // Greedy count: "111" then a single "1" is left.
    assert_eq!(
        ranges(&s.find("1{2,3}", &WILD).unwrap()),
        vec![(0, 0, 3, None)]
    );
    assert_eq!(
        ranges(&s.find("1{2;3}", &WILD).unwrap()),
        vec![(0, 0, 3, None)]
    );
    assert_eq!(s.find("1{2}", &WILD).unwrap().len(), 2);
    assert_eq!(s.find("o{1,}", &WILD).unwrap().len(), 2);
    // Whole words starting with "f": "foo" (5..8) and "fo" (9..11).
    assert_eq!(
        ranges(&s.find("<f*>", &WILD).unwrap()),
        vec![(0, 5, 8, None), (0, 9, 11, None)]
    );
    // "<o" never matches inside "foo".
    assert_eq!(s.find("<o", &WILD).unwrap().len(), 0);
    assert!(s.find("{2}", &WILD).is_err());
    assert!(s.find("@", &WILD).is_err());
}

#[test]
fn wildcards_are_case_sensitive_and_unicode_aware() {
    let s = Session::new(doc(&["Hà hà", "Việt"]));
    // "Hà " = H(1) à(2) space(1) = 4 bytes.
    assert_eq!(ranges(&s.find("hà", &WILD).unwrap()), vec![(0, 4, 7, None)]);
    // `?` is one character: ệ is 3 bytes.
    assert_eq!(
        ranges(&s.find("Vi?t", &WILD).unwrap()),
        vec![(1, 0, 6, None)]
    );
    // `?` and `*` never take a paragraph mark …
    assert_eq!(s.find("hà?Việt", &WILD).unwrap().len(), 0);
    // … but ^p does: "hà" (4..7) to the end of "Vi" in paragraph 1.
    assert_eq!(
        ranges(&s.find("hà^pVi", &WILD).unwrap()),
        vec![(0, 4, 2, Some(1))]
    );
    // Escaped special characters are literal.
    let s = Session::new(doc(&["(x) x?"]));
    assert_eq!(
        ranges(&s.find(r"\(x\)", &WILD).unwrap()),
        vec![(0, 0, 3, None)]
    );
    assert_eq!(
        ranges(&s.find(r"x\?", &WILD).unwrap()),
        vec![(0, 4, 6, None)]
    );
    assert!(s.find("(x", &WILD).is_err());
    assert!(s.find("x)", &WILD).is_err());
}

#[test]
fn wildcard_groups_in_replacement() {
    let mut s = Session::new(doc(&["Hà Nội đẹp", "Bùi Hùng"]));
    // Shortest pairs of words: ("Hà", "Nội") and ("Bùi", "Hùng"); "đẹp" has no
    // following word in its paragraph (`*` never takes a paragraph mark).
    assert_eq!(s.replace_all("(<*>) (<*>)", &WILD, r"\2 \1").unwrap(), 2);
    assert_eq!(texts(&s), vec!["Nội Hà đẹp", "Hùng Bùi"]);
}

#[test]
fn wildcard_groups_with_paragraph_marks() {
    // "1. Một 2. Hai": numbers followed by ". " start new paragraphs.
    let mut s = Session::new(doc(&["1. Một 2. Hai"]));
    assert_eq!(s.replace_all(" ([0-9]@). ", &WILD, r"^p\1) ").unwrap(), 1);
    assert_eq!(texts(&s), vec!["1. Một", "2) Hai"]);
    assert!(s.undo());
    assert_eq!(texts(&s), vec!["1. Một 2. Hai"]);
    // Replace one match: groups are expanded against the match found again in context.
    let mut s = Session::new(doc(&["ab ab"]));
    let ms = s.find("(a)(b)", &WILD).unwrap();
    assert_eq!(ranges(&ms), vec![(0, 0, 2, None), (0, 3, 5, None)]);
    s.replace_match(ms[1], Some(("(a)(b)", &WILD)), r"\2\1")
        .unwrap();
    assert_eq!(texts(&s), vec!["ab ba"]);
}

#[test]
fn tracked_paragraph_mark_replacement_undoes() {
    let mut s = Session::new(doc(&["một", "hai"]));
    let before = s.doc().clone();
    s.set_track_changes(true);
    assert_eq!(s.replace_all("^p", &PLAIN, "-").unwrap(), 1);
    assert_ne!(*s.doc(), before);
    assert!(s.undo());
    assert_eq!(texts(&s), vec!["một", "hai"]);
}

#[test]
fn replacement_expansion() {
    assert_eq!(expand_replacement("a^pb^tc^^d^&", None, false), "a\nb\tc^d");
    assert_eq!(expand_replacement("^13^9^q", None, false), "\n\t^q");
    // Backslashes are literal outside wildcard mode.
    assert_eq!(expand_replacement(r"\1", None, false), r"\1");
    assert_eq!(expand_replacement(r"\1\\", None, true), r"\");
}

#[test]
fn match_json_shape() {
    let one = serde_json::to_string(&Match::new(2, 1, 4)).unwrap();
    assert_eq!(one, r#"{"p":2,"start":1,"end":4}"#);
    let multi: Match = serde_json::from_str(r#"{"p":0,"start":3,"end":1,"ep":1}"#).unwrap();
    assert_eq!(multi.last_para(), 1);
    assert!(multi.is_multi_para());
}

// Find and Replace › Format ▾ (round 11): paragraph, tab, language and frame criteria, and
// Replace with formatting. Expected values follow the reference's Find Paragraph / Find Tabs
// / Find Language semantics (a paragraph property matches all the text of the paragraph).
#[test]
fn find_by_paragraph_tab_and_language() {
    let mut d = doc(&["left one", "centre one", "tab one"]);
    if let Block::Paragraph(p) = &mut d.sections[0].blocks[1] {
        p.props.align = Some(bo_model::Alignment::Center);
        p.props.space_after = Some(bo_model::Twips(240));
    }
    if let Block::Paragraph(p) = &mut d.sections[0].blocks[2] {
        p.props.tabs = Some(vec![bo_model::TabStop {
            pos: bo_model::Twips(720),
            align: bo_model::TabAlign::Left,
            leader: bo_model::TabLeader::None,
        }]);
        p.runs[0].props.lang = Some(bo_model::Lang {
            val: Some("vi-VN".into()),
            ..Default::default()
        });
    }
    let s = Session::new(d);
    let centre = FindFormat {
        align: Some("center".into()),
        ..Default::default()
    };
    assert_eq!(
        ranges(&s.find_formatted("one", &PLAIN, &centre).unwrap()),
        [(1, 7, 10, None)]
    );
    // Empty query: the whole paragraph text with the format.
    assert_eq!(
        ranges(&s.find_formatted("", &PLAIN, &centre).unwrap()),
        [(1, 0, 10, None)]
    );
    let after = FindFormat {
        space_after: Some(240),
        align: Some("center".into()),
        ..Default::default()
    };
    assert_eq!(s.find_formatted("one", &PLAIN, &after).unwrap().len(), 1);
    let tab = FindFormat {
        tab: Some(720),
        ..Default::default()
    };
    assert_eq!(
        ranges(&s.find_formatted("one", &PLAIN, &tab).unwrap()),
        [(2, 4, 7, None)]
    );
    let vi = FindFormat {
        lang: Some("vi-VN".into()),
        ..Default::default()
    };
    assert_eq!(
        ranges(&s.find_formatted("one", &PLAIN, &vi).unwrap()),
        [(2, 4, 7, None)]
    );
    let none = FindFormat {
        lang: Some("none".into()),
        ..Default::default()
    };
    assert_eq!(s.find_formatted("one", &PLAIN, &none).unwrap().len(), 2);
    let frame = FindFormat {
        frame: Some(true),
        ..Default::default()
    };
    assert_eq!(s.find_formatted("one", &PLAIN, &frame).unwrap(), []);
}

#[test]
fn replace_with_formatting() {
    let mut s = Session::new(doc(&["a fox and a fox", "no match"]));
    let bold = FindFormat {
        bold: Some(true),
        align: Some("right".into()),
        ..Default::default()
    };
    // Empty "Replace with": the text found keeps its letters and takes the format.
    assert_eq!(
        s.replace_all_reformat("fox", &PLAIN, None, "", &bold)
            .unwrap(),
        2
    );
    assert_eq!(texts(&s)[0], "a fox and a fox");
    let p = para_at(s.doc(), &body_paragraphs(s.doc())[0])
        .unwrap()
        .clone();
    assert_eq!(p.props.align, Some(bo_model::Alignment::Right));
    let bold_text: String = p
        .runs
        .iter()
        .filter(|r| r.props.bold == Some(true))
        .flat_map(|r| r.content.iter())
        .filter_map(|c| match c {
            RunContent::Text(t) => Some(t.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(bold_text, "foxfox");
    // One undo step.
    assert!(s.undo());
    // New text with a format: "§" and "¶" codes too.
    let italic = FindFormat {
        italic: Some(true),
        ..Default::default()
    };
    assert_eq!(
        s.replace_all_reformat("match", &PLAIN, None, "^%1^v", &italic)
            .unwrap(),
        1
    );
    assert_eq!(texts(&s)[1], "no \u{a7}1\u{b6}");
}

/// "Tracked: " and "inserted" in a run of its own with the properties `f` sets.
fn two_runs(f: impl FnOnce(&mut bo_model::RunProps)) -> Session {
    let mut props = bo_model::RunProps::default();
    f(&mut props);
    let mut d = doc(&["Tracked: "]);
    if let Some(Block::Paragraph(p)) = d.sections[0].blocks.first_mut() {
        p.runs.push(Run {
            props,
            content: vec![RunContent::Text("inserted".into())],
        });
    }
    Session::new(d)
}

fn runs(s: &Session) -> Vec<(String, bo_model::RunProps)> {
    let Some(Block::Paragraph(p)) = s.doc().sections[0].blocks.first() else {
        panic!("paragraph expected");
    };
    p.runs
        .iter()
        .map(|r| {
            let text = r.content.iter().filter_map(|c| match c {
                RunContent::Text(t) => Some(t.as_str()),
                _ => None,
            });
            (text.collect(), r.props.clone())
        })
        .collect()
}

fn by_ana() -> bo_model::RevMark {
    bo_model::RevMark {
        info: bo_model::RevisionInfo {
            id: 7,
            author: "Ana".into(),
            date: None,
        },
        moved: false,
    }
}

/// New text looks like the first character it replaces: format, link and tracked insertion.
#[test]
fn replaced_text_keeps_the_run_of_its_first_character() {
    type Set = fn(&mut bo_model::RunProps);
    let cases: [Set; 3] = [
        |r| r.bold = Some(true),
        |r| r.link = Some("https://example.com/".into()),
        |r| r.ins = Some(by_ana()),
    ];
    for set in cases {
        let before = runs(&two_runs(set));
        // Find and replace, on the first character and over the whole run.
        let mut s = two_runs(set);
        let m = s.find("i", &PLAIN).unwrap()[0];
        s.replace(m, "i").unwrap();
        assert_eq!(runs(&s), before);
        assert_eq!(s.replace_all("inserted", &PLAIN, "added").unwrap(), 1);
        assert_eq!(runs(&s)[1], ("added".to_owned(), before[1].1.clone()));
        // Typing over the first character.
        let mut s = two_runs(set);
        s.set_selection(Selection {
            anchor: Pos::new(0, 9),
            focus: Pos::new(0, 10),
        });
        s.insert_text("I").unwrap();
        assert_eq!(runs(&s)[1], ("Inserted".to_owned(), before[1].1.clone()));
        assert_eq!(runs(&s).len(), 2);
        assert!(s.undo());
        assert_eq!(runs(&s), before);
    }
}

/// With tracking on, the replacement is the reviewer's own change of Ana's insertion.
#[test]
fn tracked_replacement_of_an_insertion_has_its_own_author() {
    let mut s = two_runs(|r| r.ins = Some(by_ana()));
    s.set_author("Binh");
    s.set_track_changes(true);
    let m = s.find("i", &PLAIN).unwrap()[0];
    s.replace(m, "I").unwrap();
    let got = runs(&s);
    let new = got.iter().find(|r| r.0 == "I").unwrap();
    assert_eq!(new.1.ins.as_ref().unwrap().info.author, "Binh");
    let rest = got.iter().find(|r| r.0 == "nserted").unwrap();
    assert_eq!(rest.1.ins.as_ref().unwrap().info.author, "Ana");
}

#[test]
fn marks_and_fields_are_found_by_kind() {
    let field = RunContent::Field {
        instr: "PAGE".into(),
        cached: "1".into(),
        locked: false,
        codes: false,
    };
    let content = vec![
        RunContent::Text("ab".into()),
        RunContent::FootnoteRef(2),
        RunContent::EndnoteRef(2),
        field,
    ];
    let mut s = Session::new(Document {
        sections: vec![Section::new(vec![Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![Run {
                props: RunProps::default(),
                content,
            }],
        ))])],
        ..Document::default()
    });
    // Each object takes three bytes of the index text, after "ab".
    let at = |s: &Session, q: &str| ranges(&s.find(q, &PLAIN).unwrap());
    assert_eq!(at(&s, "^f"), [(0, 2, 5, None)]);
    assert_eq!(at(&s, "^e"), [(0, 5, 8, None)]);
    assert_eq!(at(&s, "^d"), [(0, 8, 11, None)]);
    assert_eq!(at(&s, "^g").len(), 3);
    assert_eq!(at(&s, "b^f^g"), [(0, 1, 8, None)]);
    // The number of footnotes goes, the rest stays.
    assert_eq!(s.replace_all("^f", &PLAIN, "").unwrap(), 1);
    assert_eq!(texts(&s), ["ab\u{FFFC}\u{FFFC}"]);
}
