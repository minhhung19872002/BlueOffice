//! Content pasted in another document: styles, lists, pictures and markup.

use super::*;
use crate::section::PasteMode;
use bo_model::{AbstractNum, HalfPoints, Level, Num, Paragraph, Run, Section, Twips};

fn styled(style: Option<&str>, num: Option<i32>, content: Vec<RunContent>) -> Block {
    Block::Paragraph(Paragraph::new(
        ParaProps {
            style: style.map(str::to_owned),
            num: num.map(|num_id| NumRef { num_id, ilvl: 0 }),
            ..ParaProps::default()
        },
        vec![Run {
            props: RunProps::default(),
            content,
        }],
    ))
}

fn text(t: &str) -> Vec<RunContent> {
    vec![RunContent::Text(t.into())]
}

fn style(id: &str, name: &str, size: u32, based_on: Option<&str>) -> Style {
    let mut s = Style::new(id, name, StyleKind::Paragraph);
    s.rpr.size = Some(HalfPoints(size));
    s.based_on = based_on.map(str::to_owned);
    s
}

fn doc(styles: Vec<Style>, blocks: Vec<Block>) -> Document {
    let mut d = Document {
        sections: vec![Section::new(blocks)],
        ..Document::default()
    };
    d.styles.styles = styles;
    if let Some(s) = d.styles.styles.first_mut() {
        s.is_default = true;
    }
    d
}

fn session(d: Document, key: &str) -> Session {
    let mut s = Session::new(d);
    s.set_clip_key(key);
    s
}

fn copy_all(s: &mut Session) -> String {
    s.select_all();
    s.copy().internal
}

/// Pastes in one undo step that takes everything back.
fn paste(s: &mut Session, json: &str, mode: Option<PasteMode>) {
    let before = s.doc().clone();
    let depth = s.history_len();
    match mode {
        Some(m) => s.paste_with(m, Some(json), None, None).unwrap(),
        None => s.paste_internal(json).unwrap(),
    };
    assert_eq!(s.history_len(), depth + 1);
    s.undo();
    assert_eq!(*s.doc(), before);
    s.redo();
}

fn first(s: &Session) -> &Paragraph {
    s.doc().sections[0].blocks[0].as_paragraph().unwrap()
}

fn size(s: &Session) -> Option<HalfPoints> {
    let p = first(s);
    effective_run(s.doc(), p, &p.runs[0].props).size
}

#[test]
fn a_style_both_have_keeps_the_look_of_the_destination() {
    // The id differs, as it does between languages.
    let mut from = session(
        doc(
            vec![
                style("Chun", "Normal", 26, None),
                style("u1", "heading 1", 40, Some("Chun")),
            ],
            vec![
                styled(Some("u1"), None, text("a")),
                styled(None, None, text("b")),
            ],
        ),
        "a",
    );
    let clip = copy_all(&mut from);
    let target = || {
        session(
            doc(
                vec![
                    style("Normal", "Normal", 22, None),
                    style("Heading1", "heading 1", 32, Some("Normal")),
                ],
                vec![styled(None, None, Vec::new())],
            ),
            "b",
        )
    };
    let mut to = target();
    paste(&mut to, &clip, None);
    assert_eq!(to.doc().styles.styles.len(), 2);
    assert_eq!(size(&to), Some(HalfPoints(32)));
    let mut to = target();
    paste(&mut to, &clip, Some(PasteMode::Keep));
    assert_eq!(to.doc().styles.styles.len(), 2);
    assert_eq!(size(&to), Some(HalfPoints(40)));
}

#[test]
fn a_style_that_is_missing_comes_along_and_looks_the_same() {
    let mut own = style("Rieng", "Riêng", 30, Some("Normal"));
    own.rpr.size = None;
    let mut from = session(
        doc(
            vec![style("Normal", "Normal", 26, None), own],
            vec![
                styled(Some("Rieng"), None, text("a")),
                styled(None, None, text("b")),
            ],
        ),
        "a",
    );
    let clip = copy_all(&mut from);
    // The destination uses the id for something else.
    let mut to = session(
        doc(
            vec![
                style("Normal", "Normal", 22, None),
                style("Rieng", "Khác", 50, None),
            ],
            vec![styled(None, None, Vec::new())],
        ),
        "b",
    );
    paste(&mut to, &clip, None);
    let id = first(&to).props.style.clone().unwrap();
    assert_ne!(id, "Rieng");
    assert_eq!(to.doc().style(&id).unwrap().name, "Riêng");
    assert_eq!(size(&to), Some(HalfPoints(26)));
}

fn listed() -> Document {
    let mut d = doc(
        vec![style("Normal", "Normal", 22, None)],
        vec![
            styled(None, Some(3), text("a")),
            styled(None, Some(3), text("b")),
        ],
    );
    d.numbering.abstracts.push(AbstractNum {
        id: 0,
        levels: vec![Level {
            ilvl: 0,
            start: 1,
            format: bo_model::NumFormat::Decimal,
            text: "%1)".into(),
            align: bo_model::Alignment::Left,
            ppr: ParaProps::default(),
            rpr: RunProps::default(),
            restart: None,
            suffix: "tab".into(),
            pstyle: None,
            is_lgl: false,
            picture: None,
        }],
    });
    d.numbering.nums.push(Num {
        id: 3,
        abstract_id: 0,
        start_overrides: Vec::new(),
    });
    d
}

#[test]
fn the_picture_of_a_bullet_comes_along() {
    let mut d = listed();
    let png: Bytes = std::sync::Arc::new(b"\x89PNG bullet".to_vec());
    d.media.insert("/word/media/image7.png".into(), png.clone());
    d.numbering.abstracts[0].levels[0].picture = Some(Box::new(bo_model::PictureBullet {
        media: "/word/media/image7.png".into(),
        width: bo_model::Emu(114_300),
        height: bo_model::Emu(114_300),
    }));
    let mut from = session(d, "a");
    let clip = copy_all(&mut from);
    let shown = |s: &Session| {
        let l = &s.doc().numbering.abstracts.last().unwrap().levels[0];
        l.picture.as_ref().map(|p| p.media.clone())
    };
    let mut to = session(listed(), "b");
    paste(&mut to, &clip, None);
    let name = shown(&to).unwrap();
    assert_eq!(to.doc().media.get(&name), Some(&png));
    // Without its bytes the level shows its text.
    let mut clip: serde_json::Value = serde_json::from_str(&clip).unwrap();
    clip["parcel"]["parts"] = serde_json::json!({});
    let clip = clip.to_string();
    let mut to = session(listed(), "b");
    paste(&mut to, &clip, None);
    assert_eq!(to.doc().numbering.abstracts.len(), 2);
    assert_eq!(shown(&to), None);
}

#[test]
fn a_list_is_one_of_its_own_in_another_document() {
    let mut from = session(listed(), "a");
    let clip = copy_all(&mut from);
    let mut to = session(listed(), "b");
    to.set_selection(crate::Selection::caret(crate::Pos::new(1, 1)));
    paste(&mut to, &clip, None);
    let nums: Vec<i32> = (to.doc().sections[0].blocks.iter())
        .filter_map(|b| b.as_paragraph()?.props.num.map(|n| n.num_id))
        .collect();
    assert_eq!(to.doc().numbering.nums.len(), 2);
    assert_eq!(nums.last(), Some(&4), "{nums:?}");
    // In its own document it goes on.
    from.set_selection(crate::Selection::caret(crate::Pos::new(1, 1)));
    paste(&mut from, &clip, None);
    assert_eq!(from.doc().numbering.nums.len(), 1);
}

#[test]
fn pictures_bring_their_bytes_and_equal_ones_are_shared() {
    let image = |media: &str| {
        let raw = serde_json::json!({
            "media": media, "width": 9525, "height": 9525, "anchor": null, "crop": null,
            "rotation": 0, "description": ""
        });
        RunContent::Image(Box::new(serde_json::from_value(raw).unwrap()))
    };
    let with = |media: &str, bytes: &[u8]| {
        let mut d = doc(Vec::new(), vec![styled(None, None, vec![image(media)])]);
        d.media.insert(media.into(), Arc::new(bytes.to_vec()));
        d
    };
    let mut from = session(with("/word/media/image1.png", b"mot"), "a");
    let clip = copy_all(&mut from);
    // Another picture has the name.
    let mut to = session(with("/word/media/image1.png", b"hai"), "b");
    paste(&mut to, &clip, None);
    let of = |s: &Session, name: &str| s.doc().media.get(name).map(|b| b.as_ref().clone());
    assert_eq!(of(&to, "/word/media/image1.png").unwrap(), b"hai");
    assert_eq!(of(&to, "/word/media/image2.png").unwrap(), b"mot");
    // The same picture is there under another name.
    let mut to = session(with("/word/media/image7.png", b"mot"), "b");
    paste(&mut to, &clip, None);
    assert_eq!(to.doc().media.len(), 1);
    // Without its bytes there is nothing to show.
    let mut bare: serde_json::Value = serde_json::from_str(&clip).unwrap();
    bare["parcel"]["parts"] = serde_json::json!({});
    let mut to = session(with("/word/media/image1.png", b"hai"), "b");
    to.set_selection(crate::Selection::caret(crate::Pos::new(0, 0)));
    to.paste_internal(&bare.to_string()).unwrap();
    assert_eq!(to.doc().media.len(), 1);
    let images = first(&to).runs.iter().flat_map(|r| &r.content).count();
    assert_eq!(images, 1);
}

#[test]
fn markup_declares_its_prefixes_or_stays_behind() {
    let raw = |x: &str| Raw::new(x, 0);
    let mut r = raw("<w14:glow w14:rad=\"5\"><a:b/></w14:glow>");
    declare(&mut r, "<w:document xmlns:a=\"urn:own\">");
    assert!(r.xml.contains("xmlns:a=\"urn:own\""), "{}", r.xml);
    assert!(r.xml.contains("xmlns:w14=\"http://schemas.microsoft.com/"));
    assert!(sound(&r, true));
    for (x, here, there) in [
        ("<w:sym w:char=\"F0\"/>", true, true),
        ("<w:sym", false, false),
        ("<w:a></w:b>", false, false),
        ("</bo-clip><w:p/><bo-clip>", false, false),
        ("</x><w:p/><x>", false, false),
        ("<nn:x/>", true, false),
        ("<w:object r:id=\"rId9\"/>", true, false),
    ] {
        assert_eq!(sound(&raw(x), false), here, "{x}");
        assert_eq!(sound(&raw(x), true), there, "{x}");
    }
}

#[test]
fn widths_of_a_missing_style_with_other_defaults_stay() {
    let mut d = doc(
        vec![
            style("Normal", "Normal", 22, None),
            style("X", "X", 22, Some("Normal")),
        ],
        vec![
            styled(Some("X"), None, text("a")),
            styled(None, None, text("b")),
        ],
    );
    d.default_para.space_after = Some(Twips(160));
    let mut from = session(d, "a");
    let clip = copy_all(&mut from);
    let mut to = session(
        doc(
            vec![style("Normal", "Normal", 22, None)],
            vec![styled(None, None, Vec::new())],
        ),
        "b",
    );
    paste(&mut to, &clip, None);
    let p = effective_para(to.doc(), &first(&to).props);
    assert_eq!(p.space_after, Some(Twips(160)));
}
