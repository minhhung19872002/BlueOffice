//! Copy, cut and paste of tables, equations, content controls and fields.

use super::*;
use crate::section::PasteMode;
use bo_model::{ContentControl, ControlKind, Document, Raw, Run, RunProps, Section};

const MATH: &str = "<m:oMath xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"><m:r><m:t>x</m:t></m:r></m:oMath>";

fn raw(xml: &str) -> RunContent {
    RunContent::Opaque(Raw::new(xml, 0))
}

fn text(t: &str) -> RunContent {
    RunContent::Text(t.into())
}

fn control(block: bool, lock: Option<&str>) -> RunContent {
    RunContent::ControlStart(Box::new(ContentControl {
        id: Some(7),
        alias: Some("Tên".into()),
        tag: None,
        kind: ControlKind::RichText,
        lock: lock.map(str::to_owned),
        placeholder: false,
        block,
        props_xml: None,
        data_binding: None,
        appearance: None,
        color: None,
        temporary: false,
    }))
}

fn para_of(content: Vec<RunContent>) -> Block {
    let props = RunProps::default();
    Block::Paragraph(Paragraph::new(
        ParaProps::default(),
        vec![Run { props, content }],
    ))
}

fn para(t: &str) -> Block {
    para_of(vec![text(t)])
}

/// A table whose cells hold `a1`, `b1`, … (column letter, row number).
fn table(rows: usize, cols: usize) -> Table {
    let mut t = Table::simple(rows, cols, Twips(9000));
    for (r, row) in t.rows.iter_mut().enumerate() {
        for (c, cell) in row.cells.iter_mut().enumerate() {
            let col = char::from(b'a' + u8::try_from(c).unwrap());
            cell.blocks = vec![para(&format!("{col}{}", r + 1))];
        }
    }
    t
}

fn session(blocks: Vec<Block>) -> Session {
    Session::new(Document {
        sections: vec![Section::new(blocks)],
        ..Document::default()
    })
}

fn blocks(s: &Session) -> &[Block] {
    &s.doc().sections[0].blocks
}

/// The body in short: text of paragraphs, `[a1|b1/a2|b2]` for tables.
fn shape(blocks: &[Block]) -> Vec<String> {
    blocks
        .iter()
        .map(|b| match b {
            Block::Paragraph(p) => p.plain_text(),
            Block::Table(t) => {
                let rows: Vec<String> = t
                    .rows
                    .iter()
                    .map(|r| {
                        let cells: Vec<String> =
                            r.cells.iter().map(|c| shape(&c.blocks).join(";")).collect();
                        cells.join("|")
                    })
                    .collect();
                format!("[{}]", rows.join("/"))
            }
            Block::Opaque(_) => "?".into(),
        })
        .collect()
}

fn select(s: &mut Session, a: (usize, usize), b: (usize, usize)) {
    s.set_selection(Selection {
        anchor: Pos::new(a.0, a.1),
        focus: Pos::new(b.0, b.1),
    });
}

fn copy(s: &mut Session, a: (usize, usize), b: (usize, usize)) -> crate::Clip {
    select(s, a, b);
    s.copy()
}

/// Paste at `at`; the paste is one undo step.
fn paste(s: &mut Session, clip: &crate::Clip, at: (usize, usize)) {
    let before = s.doc().clone();
    select(s, at, at);
    let depth = s.history_len();
    s.paste_internal(&clip.internal).unwrap();
    let after = s.doc().clone();
    assert_eq!(s.history_len(), depth + 1);
    s.undo();
    assert_eq!(*s.doc(), before);
    s.redo();
    assert_eq!(*s.doc(), after);
}

#[test]
fn a_whole_table_stays_a_table() {
    let mut s = session(vec![Block::Table(table(2, 2)), para("sau")]);
    let clip = copy(&mut s, (0, 0), (3, 2));
    assert_eq!(clip.text, "a1\tb1\na2\tb2");
    assert!(clip.html.contains("<table") && clip.html.matches("<td").count() == 4);
    // In the middle of a paragraph it is split; the caret goes on after the table.
    paste(&mut s, &clip, (4, 1));
    let want = ["[a1|b1/a2|b2]", "s", "[a1|b1/a2|b2]", "au"];
    assert_eq!(shape(blocks(&s)), want);
    assert_eq!(s.selection().focus, Pos::new(9, 0));
    // The copy is formatted as the original.
    let (Block::Table(a), Block::Table(b)) = (&blocks(&s)[0], &blocks(&s)[2]) else {
        panic!("tables")
    };
    assert_eq!(a, b);
}

#[test]
fn a_table_at_the_ends_of_a_paragraph() {
    let mut s = session(vec![Block::Table(table(1, 1)), para("một"), para("hai")]);
    let clip = {
        // From the text before to the text after: everything between.
        let mut s = session(vec![para("x"), Block::Table(table(1, 1)), para("y")]);
        copy(&mut s, (0, 1), (2, 0))
    };
    assert_eq!(clip.text, "\na1\n");
    let mut one = session(vec![Block::Table(table(1, 2)), para("một"), para("hai")]);
    let cells = copy(&mut one, (0, 0), (1, 2));
    paste(&mut s, &cells, (1, 0));
    // Its rows go on with those of the table before it.
    assert_eq!(shape(blocks(&s)), ["[a1/a1|b1]", "một", "hai"]);
    paste(&mut s, &cells, (3, "một".len()));
    assert_eq!(
        shape(blocks(&s)),
        ["[a1/a1|b1]", "một", "[a1|b1]", "", "hai"]
    );
    // At the end of the document a paragraph follows.
    let last = s.paragraph_count() - 1;
    paste(&mut s, &cells, (last, 3));
    assert_eq!(shape(blocks(&s))[4..], ["hai", "[a1|b1]", ""]);
}

#[test]
fn text_around_a_table_joins_the_text() {
    let mut s = session(vec![
        para("đầu"),
        Block::Table(table(1, 2)),
        para("cuối"),
        para("()"),
    ]);
    let clip = copy(&mut s, (0, 1 + 1), (3, 1));
    paste(&mut s, &clip, (4, 1));
    assert_eq!(
        shape(blocks(&s))[3..],
        ["(ầu", "[a1|b1]", "c)"].map(str::to_owned)
    );
    assert_eq!(s.selection().focus.offset, 1);
}

#[test]
fn part_of_a_table() {
    let mut t = table(3, 3);
    // b1 to b3 merged down.
    for (r, m) in [VMerge::Restart, VMerge::Continue, VMerge::Continue]
        .into_iter()
        .enumerate()
    {
        t.rows[r].cells[1].props.v_merge = Some(m);
    }
    let mut s = session(vec![Block::Table(t), para("x"), para("")]);
    // b2 to c3.
    let clip = copy(&mut s, (4, 0), (8, 2));
    paste(&mut s, &clip, (10, 0));
    let Block::Table(got) = &blocks(&s)[2] else {
        panic!("table")
    };
    assert_eq!(shape(&blocks(&s)[2..3]), ["[b2|c2/b3|c3]"]);
    assert_eq!(got.grid.len(), 2);
    assert_eq!(got.props.width, Some(TableWidth::Dxa(Twips(6000))));
    let merge = |r: usize| got.rows[r].cells[0].props.v_merge;
    assert_eq!(merge(0), Some(VMerge::Restart));
    assert_eq!(merge(1), Some(VMerge::Continue));
}

#[test]
fn a_selection_that_ends_in_a_table_takes_whole_rows() {
    let mut s = session(vec![para("đầu"), Block::Table(table(3, 2)), para("x")]);
    let clip = copy(&mut s, (0, 0), (3, 1));
    assert_eq!(clip.text, "đầu\na1\tb1\na2\tb2");
    let clip = copy(&mut s, (4, 1), (7, 1));
    assert_eq!(clip.text, "a2\tb2\na3\tb3\nx");
}

#[test]
fn a_table_in_a_cell() {
    // With text around it a table goes into the cell.
    let clip = {
        let mut s = session(vec![para("x"), Block::Table(table(1, 2)), para("")]);
        copy(&mut s, (0, 1), (3, 0))
    };
    let mut s = session(vec![Block::Table(table(1, 2)), para("y"), para("")]);
    paste(&mut s, &clip, (0, 2));
    // The cell still ends with a paragraph.
    assert_eq!(shape(blocks(&s)), ["[a1;[a1|b1];|b1]", "y", ""]);
    // The nested one from inside, and the outer one with it.
    let inner = copy(&mut s, (1, 0), (2, 2));
    assert_eq!(inner.text, "a1\tb1");
    let outer = copy(&mut s, (0, 0), (4, 2));
    paste(&mut s, &outer, (6, 0));
    assert_eq!(shape(blocks(&s))[2], "[a1;[a1|b1];|b1]");
}

#[test]
fn equations_come_along() {
    let math = || RunContent::Markup(Raw::new(MATH, 0));
    let bookmark = RunContent::Markup(Raw::new("<w:bookmarkStart w:id=\"1\" w:name=\"a\"/>", 0));
    let mut s = session(vec![
        para_of(vec![bookmark, text("a"), math(), text("b")]),
        para(""),
    ]);
    let clip = copy(&mut s, (0, 0), (0, 5));
    paste(&mut s, &clip, (1, 0));
    let p = blocks(&s)[1].as_paragraph().unwrap();
    let content: Vec<&RunContent> = p.runs.iter().flat_map(|r| &r.content).collect();
    // The bookmark's name is taken: it is not copied.
    assert_eq!(content, [&text("a"), &math(), &text("b")]);
}

fn control_ids(blocks: &[Block]) -> Vec<Option<i64>> {
    blocks
        .iter()
        .filter_map(Block::as_paragraph)
        .flat_map(|p| p.runs.iter().flat_map(|r| &r.content))
        .filter_map(|c| match c {
            RunContent::ControlStart(cc) => Some(cc.id),
            _ => None,
        })
        .collect()
}

#[test]
fn a_control_is_copied_whole_with_an_id_of_its_own() {
    let line = vec![
        text("a "),
        control(false, None),
        text("nội"),
        RunContent::ControlEnd(false),
        text(" b"),
    ];
    let n = "nội".len();
    let mut s = session(vec![para_of(line), para("()")]);
    let clip = copy(&mut s, (0, 1), (0, 3 + n));
    paste(&mut s, &clip, (1, 1));
    assert_eq!(shape(blocks(&s))[1], "( nội )");
    let ids = control_ids(blocks(&s));
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    // Part of its text is text.
    let part = copy(&mut s, (0, 0), (0, 3));
    paste(&mut s, &part, (1, 0));
    assert_eq!(control_ids(blocks(&s)).len(), 2);
}

#[test]
fn a_cut_control_is_moved() {
    for (lock, left) in [(None, 1), (Some("sdtLocked"), 2)] {
        let line = vec![
            text("a"),
            control(false, lock),
            text("bc"),
            RunContent::ControlEnd(false),
            text("d"),
        ];
        let mut s = session(vec![para_of(line), para("")]);
        let before = s.doc().clone();
        select(&mut s, (0, 1), (0, 3));
        let clip = s.cut().unwrap();
        assert_eq!(s.history_len(), 1);
        assert_eq!(shape(blocks(&s))[0], "ad");
        paste(&mut s, &clip, (1, 0));
        assert_eq!(shape(blocks(&s)), ["ad", "bc"]);
        assert_eq!(control_ids(blocks(&s)).len(), left, "{lock:?}");
        s.undo();
        s.undo();
        assert_eq!(*s.doc(), before);
    }
}

#[test]
fn a_control_around_blocks_keeps_its_paragraphs() {
    let mut s = session(vec![
        para_of(vec![control(true, None), text("một")]),
        Block::Table(table(1, 1)),
        para_of(vec![text("hai"), RunContent::ControlEnd(true)]),
        para("()"),
    ]);
    let clip = copy(&mut s, (0, 0), (2, 3));
    paste(&mut s, &clip, (3, 1));
    assert_eq!(shape(blocks(&s))[3..], ["(", "một", "[a1]", "hai", ")"]);
    assert_eq!(control_ids(blocks(&s)).len(), 2);
}

#[test]
fn fields_stay_fields_when_whole() {
    let field = vec![
        text("a"),
        raw("<w:fldChar w:fldCharType=\"begin\"/>"),
        raw("<w:instrText> REF x </w:instrText>"),
        raw("<w:fldChar w:fldCharType=\"separate\"/>"),
        text("kq"),
        raw("<w:fldChar w:fldCharType=\"end\"/>"),
        text("b"),
    ];
    let mut s = session(vec![para_of(field), para(""), para("")]);
    let marks = |b: &Block| {
        let p = b.as_paragraph().unwrap();
        (p.runs.iter().flat_map(|r| &r.content))
            .filter(|c| matches!(c, RunContent::Opaque(_)))
            .count()
    };
    let all = copy(&mut s, (0, 0), (0, 4));
    paste(&mut s, &all, (1, 0));
    assert_eq!(
        (shape(blocks(&s))[1].as_str(), marks(&blocks(&s)[1])),
        ("akqb", 4)
    );
    let part = copy(&mut s, (0, 2), (0, 4));
    paste(&mut s, &part, (2, 0));
    assert_eq!(
        (shape(blocks(&s))[2].as_str(), marks(&blocks(&s)[2])),
        ("qb", 0)
    );
}

#[test]
fn merging_keeps_the_table_and_takes_the_font() {
    let mut t = table(1, 1);
    let Block::Paragraph(p) = &mut t.rows[0].cells[0].blocks[0] else {
        panic!("paragraph")
    };
    p.runs[0].props.font = Some("Arial".into());
    p.runs[0].props.bold = Some(true);
    p.props.align = Some(bo_model::Alignment::Center);
    let mut s = session(vec![Block::Table(t.clone()), para("x")]);
    let mut doc = s.doc().clone();
    doc.sections[0].blocks.insert(1, Block::Table(t));
    let clip = {
        let mut s = Session::new(doc);
        copy(&mut s, (0, 0), (2, 1))
    };
    select(&mut s, (1, 0), (1, 0));
    s.paste_with(PasteMode::Merge, Some(&clip.internal), None, None)
        .unwrap();
    let Block::Table(t) = &blocks(&s)[1] else {
        panic!("table: {:?}", shape(blocks(&s)))
    };
    let p = t.rows[0].cells[0].blocks[0].as_paragraph().unwrap();
    assert_eq!(p.runs[0].props.font, None);
    assert_eq!(p.runs[0].props.bold, Some(true));
    assert_eq!(p.props.align, Some(bo_model::Alignment::Center));
}

#[test]
fn a_tracked_paste_inserts_the_rows() {
    let mut s = session(vec![Block::Table(table(2, 1)), para("ab")]);
    let clip = copy(&mut s, (0, 0), (1, 2));
    s.set_track_changes(true);
    paste(&mut s, &clip, (2, 1));
    let Block::Table(t) = &blocks(&s)[2] else {
        panic!("table")
    };
    assert!(t.rows.iter().all(|r| r.props.ins.is_some()));
    s.resolve_revisions(None, false).unwrap();
    assert_eq!(shape(blocks(&s)), ["[a1/a2]", "ab"]);
}

/// Notes 1 and 2 pasted where note 1 is taken: 1 → 2 must not be followed by 2 → 3.
#[test]
fn every_pasted_reference_has_a_note_of_its_own() {
    let refs = |s: &Session| {
        let mut out = Vec::new();
        crate::section::note_refs(blocks(s), &mut out);
        out
    };
    let mut from = session(vec![para("ab")]);
    for (at, note, endnote) in [(1, "một", false), (5, "hai", false), (8, "ba", true)] {
        // A mark takes three bytes.
        let len = from.para_text(0).unwrap().len();
        select(&mut from, (0, at.min(len)), (0, at.min(len)));
        from.insert_note(endnote, note).unwrap();
    }
    let len = from.para_text(0).unwrap().len();
    let clip = copy(&mut from, (0, 0), (0, len));
    let mut s = session(vec![para("x")]);
    s.set_selection(Selection::caret(Pos::new(0, 1)));
    s.insert_note(false, "cũ").unwrap();
    let end = s.para_text(0).unwrap().len();
    paste(&mut s, &clip, (0, end));
    paste(&mut s, &clip, (0, 0));
    let refs = refs(&s);
    assert_eq!(refs.len(), 7);
    let mut ids = refs.clone();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 7, "{refs:?}");
    let note = |k: &(bool, i32)| {
        let map = if k.0 {
            &s.doc().endnotes
        } else {
            &s.doc().footnotes
        };
        plain(&map[&k.1]).trim().to_owned()
    };
    let texts: Vec<String> = refs.iter().map(note).collect();
    assert_eq!(texts, ["một", "hai", "ba", "cũ", "một", "hai", "ba"]);
    assert_eq!((s.doc().footnotes.len(), s.doc().endnotes.len()), (5, 2));
    // A reference whose note is not there is not pasted.
    let json = serde_json::to_string(&vec![para_of(vec![text("y"), RunContent::FootnoteRef(1)])]);
    s.paste_internal(&json.unwrap()).unwrap();
    let mut out = Vec::new();
    crate::section::note_refs(blocks(&s), &mut out);
    assert_eq!(out.len(), 7);
}

/// Clipboard content is somebody else's: whatever it says, the document stays one.
#[test]
fn odd_tables_are_brought_into_shape() {
    let mut t = table(2, 2);
    t.rows[0].cells[1].props.grid_span = u32::MAX;
    t.rows[0].cells[1].blocks.clear();
    t.rows[1].cells.clear();
    t.grid = vec![Twips(i32::MAX); 500];
    let mut deep = table(1, 1);
    for _ in 0..8 {
        let mut outer = table(1, 1);
        outer.rows[0].cells[0].blocks = vec![Block::Table(deep)];
        deep = outer;
    }
    let empty = Table {
        rows: Vec::new(),
        ..table(1, 1)
    };
    let odd = vec![
        Block::Table(t),
        Block::Table(empty),
        Block::Table(deep),
        para_of(vec![
            RunContent::ControlEnd(true),
            text("x"),
            control(false, None),
        ]),
    ];
    let json = serde_json::to_string(&odd).unwrap();
    let mut s = session(vec![para("")]);
    s.paste_internal(&json).unwrap();
    let Block::Table(t) = &blocks(&s)[0] else {
        panic!("table")
    };
    assert_eq!((t.rows.len(), t.grid.len()), (1, MAX_COLS));
    let spans: usize = t.rows[0].cells.iter().map(span).sum();
    assert_eq!(spans, MAX_COLS);
    assert!(matches!(
        t.rows[0].cells[1].blocks.last(),
        Some(Block::Paragraph(_))
    ));
    assert_eq!(blocks(&s).len(), 3);
    assert_eq!(control_ids(blocks(&s)), []);
    for bad in ["{", "[1]", "{\"blocks\":7}", "[{\"Table\":{}}]"] {
        assert!(s.paste_internal(bad).is_err(), "{bad}");
    }
}

fn picture(media: &str) -> RunContent {
    let raw = serde_json::json!({
        "media": media, "width": 952_500, "height": 476_250, "anchor": null, "crop": null,
        "rotation": 0, "description": "Ảnh \"1\""
    });
    RunContent::Image(Box::new(serde_json::from_value(raw).unwrap()))
}

#[test]
fn an_equation_alone_is_content() {
    let math = || RunContent::Markup(Raw::new(MATH, 0));
    let mut s = session(vec![para_of(vec![text("a"), math()]), para("sau")]);
    let clip = copy(&mut s, (0, 1), (0, 4));
    assert_eq!(clip.text, "x");
    // For word processors, and as text for all others.
    assert!(clip.html.contains("<m:r>"));
    assert!(clip.html.contains("<![if !msEquation]>x<![endif]>"));
    paste(&mut s, &clip, (1, 3));
    let p = blocks(&s)[1].as_paragraph().unwrap();
    let last = p.runs.iter().flat_map(|r| &r.content).next_back();
    assert_eq!(last, Some(&math()));
    // Pasted as text it is in the linear form.
    select(&mut s, (1, 0), (1, 3));
    s.paste_with(PasteMode::Text, Some(&clip.internal), None, None)
        .unwrap();
    let p = blocks(&s)[1].as_paragraph().unwrap();
    assert!(p.plain_text().starts_with('x'));
}

#[test]
fn a_picture_alone_is_content() {
    let mut s = session(vec![para_of(vec![picture("/word/media/a.png")]), para("")]);
    let mut doc = s.doc().clone();
    let png = std::sync::Arc::new(b"\x89PNG....".to_vec());
    doc.media.insert("/word/media/a.png".into(), png);
    s = Session::new(doc);
    let clip = copy(&mut s, (0, 0), (0, 3));
    assert_eq!(clip.text, "");
    assert!(clip.html.contains("src=\"data:image/png;base64,iVBORy4uLi4=\" width=\"100\" height=\"50\" alt=\"Ảnh &quot;1&quot;\""));
    paste(&mut s, &clip, (1, 0));
    let shown = |b: &Block| {
        let p = b.as_paragraph().unwrap();
        p.runs
            .iter()
            .flat_map(|r| &r.content)
            .any(|c| matches!(c, RunContent::Image(i) if i.media == "/word/media/a.png"))
    };
    assert!(blocks(&s).iter().all(shown));
}

#[test]
fn nothing_selected_is_no_copy() {
    let mut s = session(vec![para("a")]);
    assert_eq!(copy(&mut s, (0, 1), (0, 1)), crate::Clip::default());
}

/// Paragraph formatting is that of the paragraph's mark, as measured on the reference.
#[test]
fn a_paragraph_mark_brings_its_formatting() {
    use bo_model::Alignment::{Center, Justify, Right};
    let aligned = |t: &str, a| {
        let mut b = para(t);
        if let Block::Paragraph(p) = &mut b {
            p.props.align = a;
        }
        b
    };
    let doc = || {
        session(vec![
            aligned("aaa", Some(Center)),
            aligned("bbb", Some(Right)),
            para("cc"),
            aligned("XXYY", Some(Justify)),
            para(""),
        ])
    };
    let look = |s: &Session| -> Vec<(String, Option<bo_model::Alignment>)> {
        (blocks(s)[3..].iter())
            .filter_map(Block::as_paragraph)
            .map(|p| (p.plain_text(), p.props.align))
            .collect()
    };
    let t = |s: &str| s.to_owned();
    // Part of the last paragraph.
    let mut s = doc();
    let clip = copy(&mut s, (0, 0), (1, 2));
    paste(&mut s, &clip, (3, 2));
    let want = [
        (t("XXaaa"), Some(Center)),
        (t("bbYY"), Some(Justify)),
        (t(""), None),
    ];
    assert_eq!(look(&s), want);
    // With its mark.
    let mut s = doc();
    let clip = copy(&mut s, (0, 0), (2, 0));
    paste(&mut s, &clip, (3, 2));
    let want = [
        (t("XXaaa"), Some(Center)),
        (t("bbb"), Some(Right)),
        (t("YY"), Some(Justify)),
        (t(""), None),
    ];
    assert_eq!(look(&s), want);
    // A whole paragraph is itself in an empty one, and text in other text.
    let mut s = doc();
    let clip = copy(&mut s, (0, 0), (0, 3));
    paste(&mut s, &clip, (4, 0));
    paste(&mut s, &clip, (3, 2));
    let want = [(t("XXaaaYY"), Some(Justify)), (t("aaa"), Some(Center))];
    assert_eq!(look(&s), want);
}
