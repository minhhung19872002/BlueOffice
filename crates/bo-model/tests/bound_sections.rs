//! Repeating sections, pictures and nested sections bound to custom XML nodes
//! (`bo_model::custom_xml::sections`, `picture`): both directions.
// Test helpers may unwrap: a panic is the desired failure mode here.
#![allow(clippy::unwrap_used)]

use bo_model::custom_xml::binding::{sync, SyncEdit, SyncMode, SyncOutcome};
use bo_model::custom_xml::{picture, CustomXmlPart, DataBinding};
use bo_model::index::{body_paragraphs, para_at};
use bo_model::{
    Block, Cell, ContentControl, ControlKind, Document, Emu, Image, ParaProps, Paragraph, Row, Run,
    RunContent, RunProps, Section, Table,
};
use std::sync::Arc;

const ID: &str = "{6A1C0DE1-0000-4000-8000-000000000001}";

fn cc(id: i64, kind: ControlKind, xpath: Option<&str>, block: bool) -> ContentControl {
    ContentControl {
        id: Some(id),
        alias: None,
        tag: None,
        kind,
        lock: None,
        placeholder: false,
        block,
        props_xml: None,
        data_binding: xpath.map(|x| DataBinding {
            xpath: x.into(),
            prefix_mappings: "xmlns:o='urn:o'".into(),
            store_item_id: Some(ID.into()),
        }),
        appearance: None,
        color: None,
        temporary: false,
    }
}

fn start(c: ContentControl) -> RunContent {
    RunContent::ControlStart(Box::new(c))
}

fn para(items: Vec<RunContent>) -> Block {
    Block::Paragraph(Paragraph::new(
        ParaProps::default(),
        vec![Run {
            props: RunProps::default(),
            content: items,
        }],
    ))
}

fn text() -> ControlKind {
    ControlKind::Text { multi_line: false }
}

/// `Name: [name]` bound below item `k`.
fn field(id: i64, path: &str, shown: &str) -> Vec<RunContent> {
    vec![
        RunContent::Text("Tên: ".into()),
        start(cc(id, text(), Some(path), false)),
        RunContent::Text(shown.into()),
        RunContent::ControlEnd(false),
    ]
}

/// A section around one paragraph per item.
fn section(path: &str, items: &[(usize, &str)]) -> Vec<Block> {
    let n = items.len();
    items
        .iter()
        .enumerate()
        .map(|(i, (k, shown))| {
            let mut c = Vec::new();
            if i == 0 {
                c.push(start(cc(
                    90,
                    ControlKind::RepeatingSection,
                    Some(path),
                    true,
                )));
            }
            c.push(start(cc(
                100 + i as i64,
                ControlKind::RepeatingSectionItem,
                None,
                true,
            )));
            c.extend(field(
                200 + i as i64,
                &format!("{path}[{k}]/o:name[1]"),
                shown,
            ));
            c.push(RunContent::ControlEnd(true));
            if i + 1 == n {
                c.push(RunContent::ControlEnd(true));
            }
            para(c)
        })
        .collect()
}

fn doc(blocks: Vec<Block>, xml: &str) -> Document {
    Document {
        sections: vec![Section::new(blocks)],
        custom_xml: vec![CustomXmlPart {
            part_name: "/customXml/item1.xml".into(),
            xml: xml.into(),
            item_id: Some(ID.into()),
            schema_refs: vec![],
            props_part: None,
        }],
        ..Document::default()
    }
}

fn texts(d: &Document) -> Vec<String> {
    body_paragraphs(d)
        .iter()
        .filter_map(|p| para_at(d, p))
        .map(|p| p.plain_text().replace("Tên: ", ""))
        .collect()
}

fn controls(d: &Document) -> Vec<ContentControl> {
    fn walk(b: &[Block], out: &mut Vec<ContentControl>) {
        for b in b {
            match b {
                Block::Paragraph(p) => {
                    for c in p.runs.iter().flat_map(|r| &r.content) {
                        if let RunContent::ControlStart(c) = c {
                            out.push((**c).clone());
                        }
                    }
                }
                Block::Table(t) => {
                    for r in &t.rows {
                        out.extend(r.props.controls.clone());
                        r.cells.iter().for_each(|c| walk(&c.blocks, out));
                    }
                }
                Block::Opaque(_) => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(&d.sections[0].blocks, &mut out);
    out
}

fn paths(d: &Document) -> Vec<String> {
    controls(d)
        .into_iter()
        .filter(|c| c.kind == text())
        .filter_map(|c| c.data_binding.map(|b| b.xpath))
        .collect()
}

/// Undo the listed changes: the document must be the one before.
fn revert(d: &mut Document, out: &SyncOutcome) {
    for c in out.changes.iter().rev() {
        if let SyncEdit::Blocks(e) = c {
            let b = bo_model::index::blocks_at_mut(d, &e.path).unwrap();
            assert_eq!(b[e.index..e.index + e.insert.len()], e.insert[..]);
            b.splice(e.index..e.index + e.insert.len(), e.remove.clone());
        }
    }
    if let Some(p) = &out.old_parts {
        d.custom_xml.clone_from(p);
    }
}

const THREE: &str = "<r xmlns=\"urn:o\">\n  <i><name>An</name></i>\n  <i><name>Bình</name></i>\n  <i><name>Chi</name></i>\n</r>";
const PATH: &str = "/o:r[1]/o:i";

#[test]
fn a_section_grows_and_shrinks_to_its_nodes() {
    let before = doc(section(PATH, &[(1, "?")]), THREE);
    let mut d = before.clone();
    let out = sync(&mut d, SyncMode::FromParts, true);
    assert_eq!(texts(&d), ["An", "Bình", "Chi"]);
    assert_eq!(
        paths(&d),
        [
            "/o:r[1]/o:i[1]/o:name[1]",
            "/o:r[1]/o:i[2]/o:name[1]",
            "/o:r[1]/o:i[3]/o:name[1]"
        ]
    );
    let mut ids: Vec<_> = controls(&d).iter().map(|c| c.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 7, "one section, three items, three fields");
    // One section end, on the last item only.
    let ends = |k: usize| {
        let Block::Paragraph(p) = &d.sections[0].blocks[k] else {
            panic!()
        };
        p.runs
            .iter()
            .flat_map(|r| &r.content)
            .filter(|c| matches!(c, RunContent::ControlEnd(true)))
            .count()
    };
    assert_eq!([ends(0), ends(1), ends(2)], [1, 1, 2]);
    assert_eq!(
        sync(&mut d.clone(), SyncMode::FromParts, true).changes,
        Vec::<SyncEdit>::new()
    );
    let grown = d.clone();
    revert(&mut d, &out);
    assert_eq!(d, before);

    let mut d = grown;
    d.custom_xml[0].xml = "<r xmlns=\"urn:o\"><i><name>Dung</name></i></r>".into();
    sync(&mut d, SyncMode::FromParts, true);
    assert_eq!(texts(&d), ["Dung"]);
    // No node at all: the items stay as they are.
    d.custom_xml[0].xml = "<r xmlns=\"urn:o\"/>".into();
    assert_eq!(
        sync(&mut d, SyncMode::FromParts, true).changes,
        Vec::<SyncEdit>::new()
    );
    assert_eq!(texts(&d), ["Dung"]);
}

#[test]
fn items_changed_in_the_text_change_the_nodes() {
    let xml_of = |items: &[(usize, &str)]| {
        let mut d = doc(section(PATH, items), THREE);
        sync(&mut d, SyncMode::FromControls, true);
        let n = d.sections[0].blocks.len();
        let want: Vec<String> = (1..=n)
            .map(|k| format!("/o:r[1]/o:i[{k}]/o:name[1]"))
            .collect();
        assert_eq!(paths(&d), want);
        assert_eq!(
            texts(&d),
            items.iter().map(|i| i.1.to_owned()).collect::<Vec<_>>()
        );
        assert_eq!(
            sync(&mut d.clone(), SyncMode::FromParts, true).changes,
            Vec::<SyncEdit>::new()
        );
        d.custom_xml[0].xml.clone()
    };
    // The middle one deleted: the white space of the others stays.
    assert_eq!(
        xml_of(&[(1, "An"), (3, "Chi")]),
        "<r xmlns=\"urn:o\">\n  <i><name>An</name></i>\n  <i><name>Chi</name></i>\n</r>"
    );
    // The first one copied.
    assert_eq!(
        xml_of(&[(1, "An"), (1, "An"), (2, "Bình"), (3, "Chi")]),
        "<r xmlns=\"urn:o\">\n  <i><name>An</name></i>\n  <i><name>An</name></i>\n  <i><name>Bình</name></i>\n  <i><name>Chi</name></i>\n</r>"
    );
    // Moved, with a value typed at the same time.
    assert_eq!(
        xml_of(&[(3, "Chi"), (1, "Ân"), (2, "Bình")]),
        "<r xmlns=\"urn:o\">\n  <i><name>Chi</name></i>\n  <i><name>Ân</name></i>\n  <i><name>Bình</name></i>\n</r>"
    );
}

#[test]
fn items_without_bound_controls_never_delete_data() {
    let mut blocks = section(PATH, &[(1, "a"), (2, "b")]);
    for b in &mut blocks {
        let Block::Paragraph(p) = b else { panic!() };
        for c in p.runs.iter_mut().flat_map(|r| &mut r.content) {
            if let RunContent::ControlStart(c) = c {
                if c.kind == text() {
                    c.data_binding = None;
                }
            }
        }
    }
    let mut d = doc(blocks.clone(), THREE);
    assert!(sync(&mut d, SyncMode::FromControls, true)
        .old_parts
        .is_none());
    // An added one gets an empty node.
    let mut d = doc(
        blocks,
        "<r xmlns=\"urn:o\"><i k=\"1\"><name>An</name></i></r>",
    );
    sync(&mut d, SyncMode::FromControls, true);
    assert_eq!(
        d.custom_xml[0].xml,
        "<r xmlns=\"urn:o\"><i k=\"1\"><name>An</name></i><i k=\"\"><name/></i></r>"
    );
}

#[test]
fn another_view_of_the_same_nodes_follows() {
    let mut blocks = section(PATH, &[(1, "An"), (2, "Bình"), (3, "Chi")]);
    blocks.push(para(vec![RunContent::Text("—".into())]));
    blocks.extend(section(PATH, &[(1, "An"), (3, "Chi")]));
    let mut d = doc(blocks, THREE);
    let before = d.clone();
    let out = sync(&mut d, SyncMode::FromControls, true);
    assert_eq!(texts(&d), ["An", "Chi", "—", "An", "Chi"]);
    assert!(!d.custom_xml[0].xml.contains("Bình"));
    revert(&mut d, &out);
    assert_eq!(d, before);
}

#[test]
fn a_view_in_a_header_follows_and_undoes() {
    let mut d = doc(section(PATH, &[(1, "An"), (3, "Chi")]), THREE);
    d.sections[0].headers.default = Some(section(PATH, &[(1, "An"), (2, "Bình"), (3, "Chi")]));
    let before = d.clone();
    let out = sync(&mut d, SyncMode::FromControls, true);
    assert_eq!(d.sections[0].headers.default.as_ref().unwrap().len(), 2);
    // Replaying the changes on the document before gives the same document.
    let mut again = before;
    for c in &out.changes {
        match c {
            SyncEdit::Blocks(e) => {
                let b = bo_model::index::blocks_at_mut(&mut again, &e.path).unwrap();
                assert_eq!(b[e.index..e.index + e.remove.len()], e.remove[..]);
                b.splice(e.index..e.index + e.remove.len(), e.insert.clone());
            }
            SyncEdit::Story(bo_model::custom_xml::binding::StoryEdit::Section {
                index,
                old,
                new,
            }) => {
                assert_eq!(again.sections[*index], **old);
                again.sections[*index] = (**new).clone();
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(again.sections, d.sections);
}

/// Table rows: a header row, then one row per item.
fn rows(items: &[(usize, &str)]) -> Block {
    let row = |c: Vec<RunContent>| Row {
        cells: vec![Cell {
            blocks: vec![para(c)],
            ..Cell::default()
        }],
        ..Row::default()
    };
    let mut out = vec![row(vec![RunContent::Text("Đầu".into())])];
    for (i, (k, shown)) in items.iter().enumerate() {
        let mut r = row(field(
            200 + i as i64,
            &format!("{PATH}[{k}]/o:name[1]"),
            shown,
        ));
        r.props.controls.push(cc(
            100 + i as i64,
            ControlKind::RepeatingSectionItem,
            None,
            true,
        ));
        r.props.controls_end = 1;
        out.push(r);
    }
    out[1]
        .props
        .controls
        .insert(0, cc(90, ControlKind::RepeatingSection, Some(PATH), true));
    let last = out.len() - 1;
    out[last].props.controls_end = 2;
    out.push(row(vec![RunContent::Text("Cuối".into())]));
    Block::Table(Table {
        rows: out,
        ..Table::default()
    })
}

#[test]
fn table_rows_repeat() {
    let mut d = doc(vec![rows(&[(1, "?")])], THREE);
    let before = d.clone();
    let out = sync(&mut d, SyncMode::FromParts, true);
    assert_eq!(texts(&d), ["Đầu", "An", "Bình", "Chi", "Cuối"]);
    let Block::Table(t) = &d.sections[0].blocks[0] else {
        panic!()
    };
    let marks: Vec<_> = t
        .rows
        .iter()
        .map(|r| (r.props.controls.len(), r.props.controls_end))
        .collect();
    assert_eq!(marks, [(0, 0), (2, 1), (1, 1), (1, 2), (0, 0)]);
    revert(&mut d, &out);
    assert_eq!(d, before);

    let mut d = doc(vec![rows(&[(1, "An"), (3, "Chi")])], THREE);
    sync(&mut d, SyncMode::FromControls, true);
    assert!(!d.custom_xml[0].xml.contains("Bình"));
    assert_eq!(texts(&d), ["Đầu", "An", "Chi", "Cuối"]);
}

#[test]
fn nested_sections_repeat_per_item() {
    let inner = |a: usize, id: i64| {
        let p = format!("/o:r[1]/o:i[{a}]/o:l");
        let mut c = vec![
            start(cc(id, ControlKind::RepeatingSection, Some(&p), true)),
            start(cc(id + 1, ControlKind::RepeatingSectionItem, None, true)),
        ];
        c.extend(field(id + 2, &format!("{p}[1]/@n"), "?"));
        c.extend([RunContent::ControlEnd(true), RunContent::ControlEnd(true)]);
        c
    };
    let mut first = vec![
        start(cc(1, ControlKind::RepeatingSection, Some(PATH), true)),
        start(cc(2, ControlKind::RepeatingSectionItem, None, true)),
    ];
    first.extend(field(3, &format!("{PATH}[1]/o:name"), "?"));
    let mut last = inner(1, 10);
    last.extend([RunContent::ControlEnd(true), RunContent::ControlEnd(true)]);
    let mut d = doc(
        vec![para(first), para(last)],
        "<r xmlns=\"urn:o\"><i><name>A</name><l n=\"1\"/><l n=\"2\"/></i><i><name>B</name><l n=\"3\"/></i></r>",
    );
    sync(&mut d, SyncMode::FromParts, true);
    assert_eq!(texts(&d), ["A", "1", "2", "B", "3"]);
    assert_eq!(paths(&d)[4], "/o:r[1]/o:i[2]/o:l[1]/@n");
    // Deleting the first outer item renumbers the inner section of the second.
    d.sections[0].blocks.drain(0..3);
    let Block::Paragraph(p) = &mut d.sections[0].blocks[0] else {
        panic!()
    };
    p.runs[0].content.insert(
        0,
        start(cc(1, ControlKind::RepeatingSection, Some(PATH), true)),
    );
    sync(&mut d, SyncMode::FromControls, true);
    assert_eq!(
        d.custom_xml[0].xml,
        "<r xmlns=\"urn:o\"><i><name>B</name><l n=\"3\"/></i></r>"
    );
    assert_eq!(
        paths(&d),
        ["/o:r[1]/o:i[1]/o:name", "/o:r[1]/o:i[1]/o:l[1]/@n"]
    );
}

/// The header of a 40 × 20 GIF (enough for the size).
const GIF: &[u8] = b"GIF89a\x28\0\x14\0";

fn pic_doc(value: &str, media: Option<&[u8]>) -> Document {
    let mut c = vec![start(cc(
        1,
        ControlKind::Picture,
        Some("/o:r/o:pic"),
        false,
    ))];
    if media.is_some() {
        c.push(RunContent::Image(Box::new(Image {
            media: "/word/media/image1.png".into(),
            width: Emu(1000),
            height: Emu(1000),
            anchor: None,
            crop: None,
            rotation: 0,
            description: "Ảnh".into(),
            shape: None,
            format: None,
            ole: None,
            label: None,
            src: None,
        })));
    }
    c.push(RunContent::ControlEnd(false));
    let mut d = doc(
        vec![para(c)],
        &format!("<r xmlns=\"urn:o\"><pic>{value}</pic></r>"),
    );
    if let Some(b) = media {
        d.media
            .insert("/word/media/image1.png".into(), Arc::new(b.to_vec()));
    }
    d
}

fn image(d: &Document) -> Option<Image> {
    let Block::Paragraph(p) = &d.sections[0].blocks[0] else {
        return None;
    };
    p.runs
        .iter()
        .flat_map(|r| &r.content)
        .find_map(|c| match c {
            RunContent::Image(i) => Some((**i).clone()),
            _ => None,
        })
}

#[test]
fn a_picture_shows_its_node() {
    let mut d = pic_doc(&picture::encode(GIF), Some(&picture::EMPTY_PNG));
    let out = sync(&mut d, SyncMode::FromParts, true);
    let i = image(&d).unwrap();
    assert_eq!(d.media[&i.media].as_slice(), GIF);
    assert!(i.media.ends_with(".gif"));
    // Twice as wide as high, in the square it had.
    assert_eq!((i.width.0, i.height.0), (1000, 500));
    assert_eq!(i.description, "Ảnh");
    assert!(matches!(&out.changes[0], SyncEdit::Media { name, .. } if *name == i.media));
    assert_eq!(
        sync(&mut d, SyncMode::FromParts, true).changes,
        Vec::<SyncEdit>::new()
    );
    // An empty control gets one at 96 pixels per inch.
    let mut d = pic_doc(&picture::encode(GIF), None);
    sync(&mut d, SyncMode::FromParts, true);
    let i = image(&d).unwrap();
    assert_eq!((i.width.0, i.height.0), (40 * 9525, 20 * 9525));
    // A node holding something else is left alone, both ways.
    let mut d = pic_doc("Bluestar", Some(GIF));
    assert_eq!(
        sync(&mut d, SyncMode::FromParts, true).changes,
        Vec::<SyncEdit>::new()
    );
    assert!(sync(&mut d, SyncMode::FromControls, true)
        .old_parts
        .is_none());
    // Emptied: the grey placeholder.
    let mut d = pic_doc("", Some(GIF));
    sync(&mut d, SyncMode::FromParts, true);
    let i = image(&d).unwrap();
    assert_eq!(d.media[&i.media].as_slice(), picture::EMPTY_PNG);
    assert!(controls(&d)[0].placeholder);
}

#[test]
fn a_changed_picture_goes_to_its_node() {
    let mut d = pic_doc(&picture::encode(&picture::EMPTY_PNG), Some(GIF));
    sync(&mut d, SyncMode::FromControls, true);
    assert!(d.custom_xml[0].xml.contains(&picture::encode(GIF)));
    assert_eq!(d.media.len(), 1);
    // Deleted from the control: the node is emptied.
    let mut d = pic_doc(&picture::encode(GIF), None);
    sync(&mut d, SyncMode::FromControls, true);
    assert_eq!(d.custom_xml[0].xml, "<r xmlns=\"urn:o\"><pic/></r>");
}

#[test]
fn a_node_set_too_large_is_left_alone() {
    let xml = format!("<r xmlns=\"urn:o\">{}</r>", "<i/>".repeat(20_000));
    let mut d = doc(section(PATH, &[(1, "a")]), &xml);
    sync(&mut d, SyncMode::FromParts, true);
    assert_eq!(d.sections[0].blocks.len(), 1);
    assert!(sync(&mut d, SyncMode::FromControls, true)
        .old_parts
        .is_none());
}
