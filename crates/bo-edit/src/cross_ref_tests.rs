use super::*;
use crate::Pos;
use bo_model::{Block, NumFormat, NumRef, ParaProps, Run, Section};

fn para(text: &str, style: Option<&str>, num: Option<NumRef>) -> Block {
    Block::Paragraph(Paragraph::new(
        ParaProps {
            style: style.map(str::to_owned),
            num,
            ..ParaProps::default()
        },
        vec![Run {
            props: RunProps::default(),
            content: vec![RunContent::Text(text.into())],
        }],
    ))
}

/// Headings numbered 1 / 1.1 / 1.1.1 / 2, a list 1. / a) / (i) / b) / 2. and a plain
/// paragraph: the document measured in the reference word processor.
fn session() -> Session {
    let mut d = Document::default();
    let heads = d.numbering.add_simple_list(false);
    let list = d.numbering.add_simple_list(false);
    let set = |d: &mut Document, num: i32, texts: [&str; 3], formats: [NumFormat; 3]| {
        let id = d
            .numbering
            .nums
            .iter()
            .find(|n| n.id == num)
            .unwrap()
            .abstract_id;
        let a = d
            .numbering
            .abstracts
            .iter_mut()
            .find(|a| a.id == id)
            .unwrap();
        for ((l, text), format) in a.levels.iter_mut().zip(texts).zip(formats) {
            l.text = text.into();
            l.format = format;
        }
    };
    let decimal = || NumFormat::Decimal;
    set(
        &mut d,
        heads,
        ["%1", "%1.%2", "%1.%2.%3"],
        [decimal(), decimal(), decimal()],
    );
    set(
        &mut d,
        list,
        ["%1.", "%2)", "(%3)"],
        [decimal(), NumFormat::LowerLetter, NumFormat::LowerRoman],
    );
    let h = |text, ilvl: u8| {
        let num = NumRef {
            num_id: heads,
            ilvl,
        };
        let mut b = para(text, None, Some(num));
        if let Block::Paragraph(p) = &mut b {
            p.props.outline_level = Some(ilvl);
        }
        b
    };
    let l = |text, ilvl| para(text, None, Some(NumRef { num_id: list, ilvl }));
    d.sections = vec![Section::new(vec![
        h("Intro", 0),
        h("Sub", 1),
        h("Deep", 2),
        h("Second", 0),
        l("one", 0),
        l("alpha", 1),
        l("roman", 2),
        l("beta", 1),
        l("two", 0),
        para("See ", None, None),
    ])];
    Session::new(d)
}

/// The reference to `target` at the end of paragraph `at`.
fn shown(s: &mut Session, at: usize, target: &str, part: RefPart, position: bool) -> String {
    let before = s.para_text(at).unwrap();
    s.set_selection(Selection::caret(Pos::new(at, before.len())));
    let spec = CrossRef {
        target: target.into(),
        page: false,
        part: Some(part),
        link: true,
        position,
    };
    s.insert_cross_reference(&spec, &mut |_| Vec::new())
        .unwrap();
    let path = body_paragraphs(s.doc())[at].clone();
    let p = para_at(s.doc(), &path).unwrap();
    let mut results = (p.runs.iter().flat_map(|r| &r.content)).filter_map(|c| match c {
        RunContent::Field { cached, .. } => Some(cached.clone()),
        _ => None,
    });
    let text = results.next_back().unwrap();
    s.undo();
    text
}

#[test]
fn numbers_of_numbered_paragraphs_as_measured() {
    use RefPart::{Number, NumberFull, NumberNoContext, Position};
    let mut s = session();
    for (at, target, part, want) in [
        (9, "para:1", Number, "1.1"),
        (9, "para:2", NumberNoContext, "1.1.1"),
        (9, "para:2", NumberFull, "1.1.1"),
        (9, "para:5", Number, "1.a)"),
        (9, "para:5", NumberNoContext, "a)"),
        (9, "para:6", Number, "1.a)(i)"),
        (9, "para:6", NumberNoContext, "(i)"),
        (9, "para:8", NumberFull, "2"),
        // From inside the list only what differs is said.
        (7, "para:6", Number, "a)(i)"),
        (7, "para:5", Number, "a)"),
        (6, "para:5", Number, "a)"),
        (9, "para:1", Position, "ở trên"),
        (0, "para:2", Position, "ở dưới"),
    ] {
        assert_eq!(
            shown(&mut s, at, target, part, false),
            want,
            "{at} {target} {part:?}"
        );
    }
    assert_eq!(shown(&mut s, 9, "para:5", Number, true), "1.a) ở trên");
    assert_eq!(shown(&mut s, 9, "para:3", RefPart::Text, false), "Second");
}

#[test]
fn targets_are_listed_by_kind() {
    let mut s = session();
    s.set_selection(Selection::caret(Pos::new(9, 0)));
    s.insert_caption("Figure", "Map").unwrap();
    let id = s.insert_note(false, "Source").unwrap();
    let all = s.ref_targets();
    let of = |kind: &str| {
        (all.iter().filter(|t| t.kind == kind))
            .map(|t| t.label.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        of("heading"),
        ["1 Intro", "1.1 Sub", "1.1.1 Deep", "2 Second"]
    );
    assert_eq!(of("numbered").len(), 9);
    assert_eq!(of("footnote"), ["1 Source"]);
    let caption = all.iter().find(|t| t.kind == "caption").unwrap().clone();
    assert_eq!(caption.seq.as_deref(), Some("Figure"));
    let at = 0;
    let note = format!("footnote:{id}");
    for (target, part, want) in [
        (caption.id.as_str(), RefPart::Text, "Figure 1: Map"),
        (&caption.id, RefPart::LabelNumber, "Figure 1"),
        (&caption.id, RefPart::CaptionText, "Map"),
        (&note, RefPart::Note, "1"),
    ] {
        assert_eq!(
            shown(&mut s, at, target, part, false),
            want,
            "{target} {part:?}"
        );
    }
}

#[test]
fn a_second_reference_uses_the_same_bookmark() {
    let mut s = session();
    let spec = CrossRef {
        target: "para:3".into(),
        page: false,
        part: None,
        link: false,
        position: false,
    };
    s.set_selection(Selection::caret(Pos::new(9, 4)));
    s.insert_cross_reference(&spec, &mut |_| Vec::new())
        .unwrap();
    s.insert_cross_reference(&spec, &mut |_| Vec::new())
        .unwrap();
    let names: Vec<String> = bookmarks(s.doc()).into_iter().map(|b| b.name).collect();
    assert_eq!(names.len(), 1, "{names:?}");
    // The hidden bookmark is no target of its own.
    assert!(s.ref_targets().iter().all(|t| t.kind != "bookmark"));
}

#[test]
fn contents_show_the_numbers_of_headings() {
    let mut s = session();
    s.set_selection(Selection::caret(Pos::new(0, 0)));
    s.insert_toc(&mut |_| vec![1; 40]).unwrap();
    let toc: Vec<Paragraph> = (s.doc().sections[0].blocks.iter())
        .filter_map(Block::as_paragraph)
        .filter(|p| {
            p.props
                .style
                .as_deref()
                .is_some_and(|x| x.starts_with("TOC"))
        })
        .filter(|p| p.props.tabs.as_ref().is_some_and(|t| t.len() == 2))
        .cloned()
        .collect();
    let text: Vec<String> = toc
        .iter()
        .map(|p| display_text(&para::flatten(p)))
        .collect();
    assert_eq!(text.len(), 4, "{text:?}");
    assert!(
        text[1].starts_with("1.1") && text[1].contains("Sub"),
        "{text:?}"
    );
    let first = |p: &Paragraph| p.props.tabs.as_ref().unwrap()[0].pos.0;
    // Measured: 480 twips per level.
    assert_eq!(
        toc.iter().map(first).collect::<Vec<_>>(),
        [480, 960, 1440, 480]
    );
}
