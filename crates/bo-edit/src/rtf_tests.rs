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
    let out = from_clip(&s.copy().internal, &mut |_, _| Drawn::new()).unwrap();
    let d = bo_rtf::read(&out);
    let p = d.sections[0].blocks[0].as_paragraph().unwrap();
    assert_eq!(p.plain_text(), "Title");
    assert_eq!(p.props.align, Some(bo_model::Alignment::Center));
    assert_eq!(p.runs[0].props.bold, Some(true));
    assert_eq!(p.runs[0].props.font.as_deref(), Some("Arial"));
    assert_eq!(bo_rtf::pictures(&out), bo_rtf::pictures(rtf.as_bytes()));
    assert!(s.clip_of_rtf(b"no rtf").is_none());
    assert!(from_clip("nonsense", &mut |_, _| Drawn::new()).is_none());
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
