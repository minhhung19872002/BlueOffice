use super::*;
use crate::{Pos, Selection};
use bo_model::{Block, Paragraph, Section};

const PNG: &str = "89504e470d0a1a0a0000000d4948445200000001000000010804000000b51c0c020000000b4944415478da63fcff1f0003030200efbfa7db0000000049454e44ae426082";

fn empty() -> Session {
    let p = Block::Paragraph(Paragraph::default());
    Session::new(Document {
        sections: vec![Section::new(vec![p])],
        ..Document::default()
    })
}

#[test]
fn rtf_is_pasted_and_copied() {
    let rtf = format!(
        r"{{\rtf1\ansi{{\fonttbl{{\f0 Arial;}}}}\pard\plain\qc\f0\fs28\b Title\par
\pard\plain x{{\pict\pngblip\picwgoal300\pichgoal150 {PNG}}}\par}}"
    );
    let mut s = empty();
    let clip = s.clip_of_rtf(rtf.as_bytes()).unwrap();
    s.paste_internal(&clip).unwrap();
    assert!(s.take_pasted_other());
    assert_eq!(s.para_text(0).as_deref(), Some("Title"));
    assert_eq!(s.doc().media.len(), 1);
    let end = s.para_text(1).unwrap().len();
    s.set_selection(Selection {
        anchor: Pos::new(0, 0),
        focus: Pos::new(1, end),
    });
    let out = from_clip(&s.copy().internal, &mut |_, _| Drawn::new(), &|_, _| None).unwrap();
    let d = bo_rtf::read(&out);
    let p = d.sections[0].blocks[0].as_paragraph().unwrap();
    assert_eq!(p.plain_text(), "Title");
    assert_eq!(p.props.align, Some(bo_model::Alignment::Center));
    assert_eq!(p.runs[0].props.bold, Some(true));
    assert_eq!(p.runs[0].props.font.as_deref(), Some("Arial"));
    assert_eq!(bo_rtf::pictures(&out), bo_rtf::pictures(rtf.as_bytes()));
    assert!(s.clip_of_rtf(b"no rtf").is_none());
    assert!(from_clip("nonsense", &mut |_, _| Drawn::new(), &|_, _| None).is_none());
}

#[test]
fn a_page_gets_its_pictures_from_the_rtf() {
    let pict = |w: i32| format!(r"{{\pict\pngblip\picwgoal{w}\pichgoal150 {PNG}}}");
    let img = |n: i32, w: i32| {
        format!(
            r#"<p>é<IMG width={w} height=10 src="file:///C:/T/image00{n}.png" alt="a > b"></p>"#
        )
    };
    let page = format!(
        "{}<img src=\"http://a.vn/x.png\">{}",
        img(1, 20),
        img(2, 40)
    );
    let both = format!(r"{{\rtf1 {}{}}}", pict(300), pict(600));
    let out = fill_pictures(&page, both.as_bytes()).unwrap();
    assert_eq!(out.matches("data:image/png;base64,").count(), 2);
    assert!(!out.contains("file:") && out.contains("http://a.vn/x.png"));
    // One is missing: the other one is found by its size.
    let one = format!(r"{{\rtf1 {}}}", pict(600));
    let out = fill_pictures(&page, one.as_bytes()).unwrap();
    assert!(out.contains("image001.png") && !out.contains("image002.png"));
    assert_eq!(fill_pictures("<p>x</p>", both.as_bytes()), None);
    assert_eq!(fill_pictures("<img src=file:x", b""), None);
    assert_eq!(fill_pictures("<img src", b""), None);
}

#[test]
fn fields_are_groups_and_notes_stay_footnotes() {
    let mark = |x: &str| bo_model::Run {
        content: vec![bo_model::RunContent::Opaque(bo_model::Raw::new(x, 0))],
        ..bo_model::Run::default()
    };
    let text = |t: &str| bo_model::Run {
        content: vec![bo_model::RunContent::Text(t.into())],
        ..bo_model::Run::default()
    };
    let page = bo_model::Run {
        content: vec![bo_model::RunContent::Field {
            instr: "PAGE".into(),
            cached: "7".into(),
            locked: false,
            codes: false,
        }],
        ..bo_model::Run::default()
    };
    let para = |runs| {
        Block::Paragraph(Paragraph {
            runs,
            ..Paragraph::default()
        })
    };
    let blocks = [
        para(vec![
            mark("<w:fldChar w:fldCharType=\"begin\"/>"),
            mark("<w:instrText> TOC </w:instrText>"),
            mark("<w:fldChar w:fldCharType=\"separate\"/>"),
            text("Một"),
        ]),
        para(vec![
            page,
            mark("<w:fldChar w:fldCharType=\"end\"/>"),
            text("hết"),
        ]),
        // The end of a field that is not here.
        para(vec![mark("<w:fldChar w:fldCharType=\"end\"/>"), text("x")]),
    ];
    let out = bo_rtf::write(&Document::default(), &blocks, true, &|_| None);
    let rtf = String::from_utf8(out.clone()).unwrap();
    let head = rtf.split("\\pard").next().unwrap();
    assert!(head.ends_with("\\fet2\\ftnbj\\aenddoc\n"), "{rtf}");
    assert_eq!(rtf.matches("{\\field").count(), 2);
    assert_eq!(rtf.matches("{\\fldrslt").count(), 2);
    assert_eq!(rtf.matches('{').count(), rtf.matches('}').count());
    let d = bo_rtf::read(&out);
    let texts: Vec<_> = (d.sections[0].blocks.iter())
        .filter_map(|b| b.as_paragraph().map(Paragraph::plain_text))
        .collect();
    assert_eq!(texts[..3], ["Một", "7hết", "x"]);
}

fn run(content: Vec<RunContent>) -> bo_model::Run {
    bo_model::Run {
        content,
        ..bo_model::Run::default()
    }
}

/// The RTF of a copy of all of `blocks` of `doc`, with a picture for every object.
fn copied(mut doc: Document, blocks: Vec<Block>) -> String {
    doc.sections = vec![Section::new(blocks)];
    let mut s = Session::new(doc);
    s.select_all();
    let mut draw = |_: &Document, all: &[Image]| {
        let one = |i: &Image| {
            let d = crate::drawn::DrawnObject {
                png: std::sync::Arc::new(
                    (0..PNG.len() / 2)
                        .map(|i| u8::from_str_radix(&PNG[2 * i..2 * i + 2], 16).unwrap())
                        .collect(),
                ),
                width: i.width,
                height: i.height,
                package: None,
                shape: None,
                members: Vec::new(),
            };
            (bo_model::fingerprint(i), d)
        };
        all.iter().map(one).collect()
    };
    let out = from_clip(&s.copy().internal, &mut draw, &|_, _| None).unwrap();
    let rtf = String::from_utf8(out).unwrap();
    assert_eq!(rtf.matches('{').count(), rtf.matches('}').count(), "{rtf}");
    rtf
}

fn words(t: &str) -> Block {
    Block::Paragraph(Paragraph {
        runs: vec![run(vec![RunContent::Text(t.into())])],
        ..Paragraph::default()
    })
}

#[test]
fn comments_and_their_replies_go_along() {
    let comment = |id: i32, text: &str, parent: Option<&str>| bo_model::Comment {
        id,
        author: "Người {A}".into(),
        date: Some("2026-01-05T09:30:00Z".into()),
        blocks: vec![words(text)],
        para_id: Some(format!("{id:08X}")),
        parent_para_id: parent.map(Into::into),
        ..bo_model::Comment::default()
    };
    let doc = Document {
        comments: vec![
            comment(7, "look", None),
            comment(8, "done", Some("00000007")),
            comment(9, "other", None),
        ],
        ..Document::default()
    };
    let text = |t: &str| RunContent::Text(t.into());
    let p = Block::Paragraph(Paragraph {
        runs: vec![run(vec![
            text("a"),
            RunContent::CommentStart(7),
            text("b"),
            RunContent::CommentEnd(7),
            RunContent::CommentRef(7),
            text("c"),
        ])],
        ..Paragraph::default()
    });
    let rtf = copied(doc, vec![p, words("end")]);
    for part in [
        "{\\*\\atrfstart 1}",
        "{\\*\\atrfend 1}",
        "\\chatn {\\*\\annotation{\\*\\atnref 1}{\\*\\atndate ",
        "{\\*\\atnauthor Ng\\u432?\\u7901?i \\{A\\}}",
        "{\\*\\atnid N",
    ] {
        assert!(rtf.contains(part), "{part}: {rtf}");
    }
    // The reply is a comment of its own at the same place; one that is on no text is not there.
    assert_eq!(rtf.matches("\\annotation").count(), 2, "{rtf}");
    assert!(rtf.contains("look") && rtf.contains("done") && !rtf.contains("other"));
    // It is no text for readers that leave comments out.
    let d = bo_rtf::read(rtf.as_bytes());
    let p = d.sections[0].blocks[0].as_paragraph().unwrap();
    assert_eq!(p.plain_text(), "abc");
}

#[test]
fn equations_are_equations() {
    let xml = "<m:oMath><m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:rPr>\
        <m:sty m:val=\"p\"/></m:rPr><w:rPr><w:color w:val=\"FF0000\"/></w:rPr><m:t>π</m:t></m:r>\
        </m:den></m:f><m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e><m:r>\
        <m:t>x</m:t></m:r></m:e></m:rad></m:oMath>";
    let p = Block::Paragraph(Paragraph {
        runs: vec![run(vec![
            RunContent::Text("y = ".into()),
            RunContent::Markup(bo_model::Raw::new(xml, 0)),
        ])],
        ..Paragraph::default()
    });
    let rtf = copied(Document::default(), vec![p, words("end")]);
    for part in [
        "Cambria Math",
        "\\red255\\green0\\blue0;",
        "{\\mmath{\\*\\moMath{\\mf{\\mfPr{\\mctrlPr",
        "{\\mnum{\\mr\\mscr0\\msty2",
        "{\\mden{\\mr\\mscr0\\msty0",
        "\\u960?}",
        "{\\mrad{\\mradPr{\\mctrlPr",
        "{\\mdegHide on}}{\\mdeg }{\\me{\\mr",
        "}{\\mmathPict ",
    ] {
        assert!(rtf.contains(part), "{part}: {rtf}");
    }
    // Readers without equations have the text.
    let d = bo_rtf::read(rtf.as_bytes());
    let text = d.sections[0].blocks[0].as_paragraph().unwrap().plain_text();
    assert!(
        text.starts_with("y = ") && text.contains('a') && text.contains('π'),
        "{text}"
    );
}

#[test]
fn objects_in_a_note_are_drawn_too() {
    let mut shape = crate::drawn::tests::blank(30.0, 20.0);
    shape.shape = Some(Box::new(bo_model::Shape {
        preset: "ellipse".into(),
        ..bo_model::Shape::default()
    }));
    let mut doc = Document::default();
    let note = Block::Paragraph(Paragraph {
        runs: vec![run(vec![
            RunContent::NoteMark,
            RunContent::Image(Box::new(shape)),
        ])],
        ..Paragraph::default()
    });
    doc.footnotes.insert(2, vec![note]);
    let p = Block::Paragraph(Paragraph {
        runs: vec![run(vec![
            RunContent::Text("a".into()),
            RunContent::FootnoteRef(2),
        ])],
        ..Paragraph::default()
    });
    let rtf = copied(doc, vec![p, words("end")]);
    let note = rtf.split_once("{\\footnote").unwrap().1;
    assert!(note.contains("\\pngblip"), "{rtf}");
}

#[test]
fn a_text_box_is_one_in_rtf() {
    let mut inner = crate::drawn::tests::blank(5.0, 5.0);
    inner.shape = Some(Box::new(bo_model::Shape {
        preset: "ellipse".into(),
        ..bo_model::Shape::default()
    }));
    let held = Block::Paragraph(Paragraph {
        runs: vec![run(vec![
            RunContent::Text("in {the} box".into()),
            RunContent::Image(Box::new(inner)),
        ])],
        ..Paragraph::default()
    });
    let mut i = crate::drawn::tests::blank(100.0, 50.0);
    i.anchor = Some(bo_model::Anchor {
        h_relative: "margin".into(),
        v_relative: "paragraph".into(),
        x: bo_model::Emu::from_pt(10.0),
        wrap: bo_model::Wrap::Square,
        ..bo_model::Anchor::default()
    });
    i.shape = Some(Box::new(bo_model::Shape {
        preset: "rect".into(),
        text: Some(vec![held]),
        insets: bo_model::Shape::INSETS,
        ..bo_model::Shape::default()
    }));
    let p = Block::Paragraph(Paragraph {
        runs: vec![run(vec![
            RunContent::Text("a".into()),
            RunContent::Image(Box::new(i)),
        ])],
        ..Paragraph::default()
    });
    let rtf = copied(Document::default(), vec![p, words("end")]);
    for part in [
        "{\\shp{\\*\\shpinst\\shpleft200\\shptop0\\shpright2200\\shpbottom1000",
        "\\shpbxmargin\\shpbxignore\\shpbypara\\shpbyignore\\shpwr2\\shpwrk0",
        "{\\sp{\\sn shapeType}{\\sv 202}}",
        "{\\shptxt \\pard",
        "in \\{the\\} box",
        "\\par}}{\\shprslt {\\pict\\pngblip",
    ] {
        assert!(rtf.contains(part), "{part}: {rtf}");
    }
    // The one in the box, and the box for readers without drawing objects.
    assert_eq!(rtf.matches("\\pngblip").count(), 2, "{rtf}");
    let d = bo_rtf::read(rtf.as_bytes());
    assert_eq!(
        d.sections[0].blocks[0]
            .as_paragraph()
            .unwrap()
            .plain_text()
            .trim_end_matches('\u{FFFC}'),
        "a"
    );
}

#[test]
fn a_group_is_one_in_rtf() {
    let mut inner = crate::drawn::tests::blank(50.0, 20.0);
    inner.shape = Some(Box::new(bo_model::Shape {
        preset: "ellipse".into(),
        text: Some(vec![words("inside")]),
        ..bo_model::Shape::default()
    }));
    let one = Member {
        image: inner,
        at: (635_000, 0),
        members: Vec::new(),
    };
    let doc = Document::default();
    let mut group = crate::drawn::tests::blank(100.0, 20.0);
    group.anchor = Some(bo_model::Anchor::default());
    let p = Block::Paragraph(Paragraph {
        runs: vec![run(vec![RunContent::Image(Box::new(group))])],
        ..Paragraph::default()
    });
    let other = |_: &RunContent| Some(Other::Group(vec![member(&doc, &one)]));
    let rtf = String::from_utf8(bo_rtf::write(&doc, &[p], true, &other)).unwrap();
    assert_eq!(rtf.matches('{').count(), rtf.matches('}').count(), "{rtf}");
    for part in [
        "{\\shpgrp{\\*\\shpinst\\shpleft0\\shptop0\\shpright2000\\shpbottom400",
        "{\\sp{\\sn groupRight}{\\sv 2000}}",
        "{\\shp{\\*\\shpinst\\shplid1026{\\sp{\\sn relLeft}{\\sv 1000}}",
        "{\\sp{\\sn relRight}{\\sv 2000}}",
        "{\\sp{\\sn shapeType}{\\sv 3}}",
        "inside",
    ] {
        assert!(rtf.contains(part), "{part}: {rtf}");
    }
}

/// Measured in the reference: it writes the side of an equation as a number, and shows a word
/// there as text before the equation.
#[test]
fn the_side_of_an_equation_is_a_number() {
    for (side, n) in [("centerGroup", 1), ("center", 2), ("left", 3), ("right", 4)] {
        let xml = format!(
            "<m:oMathPara><m:oMathParaPr><m:jc m:val=\"{side}\"/></m:oMathParaPr><m:oMath><m:r>\
             <m:t>x</m:t></m:r></m:oMath></m:oMathPara>"
        );
        let p = Block::Paragraph(Paragraph {
            runs: vec![run(vec![RunContent::Markup(bo_model::Raw::new(xml, 0))])],
            ..Paragraph::default()
        });
        let rtf = copied(Document::default(), vec![p, words("end")]);
        let head = format!("{{\\*\\moMathPara{{\\moMathParaPr\\mjc{n}}}{{\\*\\moMath{{\\mr");
        assert!(rtf.contains(&head), "{side}: {rtf}");
        assert!(!rtf.contains(&format!(" {side}")), "{side}: {rtf}");
    }
}
