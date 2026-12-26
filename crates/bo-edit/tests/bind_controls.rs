//! Binding repeating sections, groups and picture controls to custom XML nodes
//! (`Session::bind_control`), and editing them afterwards.
// Test helpers may unwrap: a panic is the desired failure mode here.
#![allow(clippy::unwrap_used)]

use bo_edit::{EditError, Pos, Selection, Session};
use bo_model::custom_xml::picture;
use bo_model::index::{body_paragraphs, para_at};
use bo_model::{
    Block, Cell, ContentControl, ControlKind, Document, ParaProps, Paragraph, Row, Run, RunContent,
    RunProps, Section, Table,
};

const MAPS: &str = "xmlns:ns0='urn:o'";
const XML: &str = "<r xmlns=\"urn:o\"><khach>Lan</khach><i><Ten>An</Ten><sl n=\"1\"/></i><i><Ten>Bình</Ten><sl n=\"2\"/></i><anh/></r>";

fn cc(id: i64, kind: ControlKind, tag: Option<&str>, block: bool) -> ContentControl {
    ContentControl {
        id: Some(id),
        alias: None,
        tag: tag.map(Into::into),
        kind,
        lock: None,
        placeholder: false,
        block,
        props_xml: None,
        data_binding: None,
        appearance: None,
        color: None,
        temporary: false,
    }
}

fn field(id: i64, tag: &str, shown: &str) -> Vec<RunContent> {
    vec![
        RunContent::Text("• ".into()),
        RunContent::ControlStart(Box::new(cc(
            id,
            ControlKind::Text { multi_line: false },
            Some(tag),
            false,
        ))),
        RunContent::Text(shown.into()),
        RunContent::ControlEnd(false),
    ]
}

fn para(content: Vec<RunContent>) -> Block {
    Block::Paragraph(Paragraph::new(
        ParaProps::default(),
        vec![Run {
            props: RunProps::default(),
            content,
        }],
    ))
}

fn session(blocks: Vec<Block>) -> Session {
    let mut s = Session::new(Document {
        sections: vec![Section::new(blocks)],
        ..Document::default()
    });
    s.add_custom_xml_part(XML).unwrap();
    s
}

fn texts(s: &Session) -> Vec<String> {
    body_paragraphs(s.doc())
        .iter()
        .filter_map(|p| para_at(s.doc(), p))
        .map(|p| p.plain_text().replace("• ", ""))
        .collect()
}

fn xml(s: &Session) -> &str {
    &s.doc().custom_xml[0].xml
}

fn caret(s: &mut Session, p: usize, o: usize) {
    s.set_selection(Selection::caret(Pos::new(p, o)));
}

fn refused(r: Result<(), EditError>, key: &str) -> bool {
    matches!(r, Err(EditError::Unsupported(k)) if k == key)
}

#[test]
fn a_section_binds_repeats_and_edits_its_nodes() {
    let mut s = session(vec![para(field(1, "ten", "?")), para(vec![])]);
    caret(&mut s, 0, 0);
    s.insert_repeating_section("Dòng").unwrap();
    caret(&mut s, 0, 0);
    let unbound = s.doc().clone();
    assert_eq!(s.control_binding_status(), None);
    s.bind_control(0, "/ns0:r[1]/ns0:i[1]", MAPS).unwrap();
    // The control tagged `ten` shows each node's `Ten`.
    assert_eq!(texts(&s), ["An", "Bình", ""]);
    assert_eq!(s.control_binding_status(), Some(true));
    assert_eq!(
        s.block_control_at_caret()
            .unwrap()
            .data_binding
            .unwrap()
            .xpath,
        "/ns0:r[1]/ns0:i"
    );
    assert!(s.undo());
    assert_eq!(*s.doc(), unbound);
    assert!(s.redo());

    // Adding an item copies its node; typing goes to the new one only.
    caret(&mut s, 0, 0);
    assert!(s.add_repeating_item().unwrap());
    assert_eq!(texts(&s), ["An", "An", "Bình", ""]);
    assert_eq!(xml(&s).matches("<i>").count(), 3);
    caret(&mut s, 1, "• An".len());
    s.insert_text("h").unwrap();
    assert_eq!(texts(&s), ["An", "Anh", "Bình", ""]);
    assert!(xml(&s).contains("<i><Ten>An</Ten><sl n=\"1\"/></i><i><Ten>Anh</Ten>"));
    // Deleting the first one deletes its node.
    caret(&mut s, 0, 0);
    assert!(s.delete_repeating_item().unwrap());
    assert_eq!(texts(&s), ["Anh", "Bình", ""]);
    assert!(!xml(&s).contains("<Ten>An</Ten>"));
    assert!(s.undo() && s.undo() && s.undo());
    assert_eq!(xml(&s), dom_of(XML));
    assert_eq!(texts(&s), ["An", "Bình", ""]);

    // The binding goes, the items stay.
    caret(&mut s, 0, 0);
    assert!(s.unbind_control().unwrap());
    assert_eq!(texts(&s), ["An", "Bình", ""]);
    assert_eq!(s.control_binding_status(), None);
}

fn dom_of(x: &str) -> String {
    bo_model::custom_xml::dom::write(&bo_model::custom_xml::dom::parse(x).unwrap())
}

#[test]
fn a_control_bound_in_one_item_is_bound_in_every_item() {
    let mut s = session(vec![para(field(1, "x", "?")), para(vec![])]);
    caret(&mut s, 0, 0);
    s.insert_repeating_section("").unwrap();
    caret(&mut s, 0, 0);
    // No control is named like a node: the items repeat, their controls stay unbound.
    s.bind_control(0, "/ns0:r[1]/ns0:i[1]", MAPS).unwrap();
    assert_eq!(texts(&s), ["?", "?", ""]);
    caret(&mut s, 1, "• ?".len());
    // Item 1's node chosen with the caret in item 2: each item gets its own.
    s.bind_control(0, "/ns0:r[1]/ns0:i[1]/ns0:sl[1]/@n", MAPS)
        .unwrap();
    assert_eq!(texts(&s), ["1", "2", ""]);
    assert!(s.undo());
    assert_eq!(texts(&s), ["?", "?", ""]);
}

#[test]
fn table_rows_repeat_per_node() {
    let row = |c: Vec<RunContent>| Row {
        cells: vec![Cell {
            blocks: vec![para(c)],
            ..Cell::default()
        }],
        ..Row::default()
    };
    let mut item = row(field(1, "Ten", "?"));
    item.props.controls = vec![
        cc(10, ControlKind::RepeatingSection, None, true),
        cc(11, ControlKind::RepeatingSectionItem, None, true),
    ];
    item.props.controls_end = 2;
    let mut s = session(vec![Block::Table(Table {
        rows: vec![row(vec![RunContent::Text("Tên".into())]), item],
        ..Table::default()
    })]);
    caret(&mut s, 1, 0);
    s.bind_control(0, "/ns0:r[1]/ns0:i[1]", MAPS).unwrap();
    assert_eq!(texts(&s), ["Tên", "An", "Bình"]);
    caret(&mut s, 2, 0);
    assert!(s.add_repeating_item().unwrap());
    assert_eq!(texts(&s), ["Tên", "An", "Bình", "Bình"]);
    caret(&mut s, 1, 0);
    assert!(s.delete_repeating_item().unwrap());
    assert_eq!(texts(&s), ["Tên", "Bình", "Bình"]);
    assert_eq!(xml(&s).matches("<Ten>Bình</Ten>").count(), 2);
    assert!(!xml(&s).contains("An"));
    assert!(s.undo() && s.undo() && s.undo());
    assert_eq!(texts(&s), ["Tên", "?"]);
    // A deletion tracked as a change keeps the node until it is accepted.
    assert!(s.redo());
    s.set_track_changes(true);
    caret(&mut s, 1, 0);
    assert!(s.delete_repeating_item().unwrap());
    assert!(xml(&s).contains("<Ten>An</Ten>"));
}

#[test]
fn a_group_binds_the_controls_in_it_by_name() {
    let mut first = vec![RunContent::ControlStart(Box::new(cc(
        9,
        ControlKind::Group,
        None,
        true,
    )))];
    first.extend(field(1, "KHACH", "?"));
    let mut last = field(2, "khac", "?");
    last.push(RunContent::ControlEnd(true));
    let mut s = session(vec![para(first), para(last)]);
    caret(&mut s, 0, 0);
    s.bind_control(0, "/ns0:r[1]", MAPS).unwrap();
    assert_eq!(texts(&s), ["Lan", "?"]);
    // Wherever the caret is in the group: an element with children goes to it.
    caret(&mut s, 0, "• L".len());
    assert!(refused(
        s.bind_control(0, "/ns0:r[1]/ns0:i[1]", MAPS),
        "noMatch"
    ));
    s.insert_text("i").unwrap();
    assert!(xml(&s).contains("<khach>Lian</khach>"));
}

#[test]
fn a_picture_control_takes_and_gives_its_picture() {
    let mut s = session(vec![para(vec![])]);
    s.insert_picture_control(picture::EMPTY_PNG.to_vec(), 1000)
        .unwrap();
    caret(&mut s, 0, 1);
    assert!(refused(
        s.bind_control(0, "/ns0:r[1]/ns0:khach[1]", MAPS),
        "notPicture"
    ));
    s.bind_control(0, "/ns0:r[1]/ns0:anh[1]", MAPS).unwrap();
    assert!(xml(&s).contains("<anh/>"), "a placeholder is not a value");
    // A picture chosen for it.
    let gif = b"GIF89a\x28\0\x14\0".to_vec();
    s.set_selection(Selection {
        anchor: Pos::new(0, 0),
        focus: Pos::new(0, "\u{FFFC}".len()),
    });
    s.insert_image(gif.clone(), "gif", 400, 200).unwrap();
    assert!(xml(&s).contains(&picture::encode(&gif)));
    // The node changed: the control shows it, and the old picture leaves the document.
    let other = b"GIF89a\x14\0\x28\0".to_vec();
    s.set_custom_xml_value(0, "/ns0:r/ns0:anh", MAPS, &picture::encode(&other))
        .unwrap();
    assert!(s.doc().media.values().any(|m| **m == other));
    assert!(!s.doc().media.values().any(|m| **m == gif));
    assert!(s.undo());
    assert!(s.doc().media.values().any(|m| **m == gif));
    assert!(!s.doc().media.values().any(|m| **m == other));
}

#[test]
fn what_cannot_be_bound_says_why() {
    let mut s = session(vec![para(field(1, "x", "?"))]);
    s.insert_repeating_section("").unwrap();
    caret(&mut s, 0, 0);
    assert!(refused(
        s.bind_control(0, "/ns0:r[1]", MAPS),
        "notRepeating"
    ));
    assert!(refused(
        s.bind_control(0, "/ns0:r[1]/ns0:i[1]/ns0:sl[1]/@n", MAPS),
        "notRepeating"
    ));
    assert!(refused(s.bind_control(3, "/ns0:r[1]", MAPS), "badPart"));
}
