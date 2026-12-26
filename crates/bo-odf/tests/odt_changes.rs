//! Tracked changes of formatting, paragraph marks, rows and cells through an `.odt` and back.
#![allow(clippy::unwrap_used)]

mod support;

use bo_model::{
    Alignment, Block, CellProps, CellPropsChange, Color, Document, HeightRule, ParaProps,
    ParaPropsChange, Paragraph, RevMark, RevisionInfo, Row, RowPropsChange, Run, RunContent,
    RunProps, RunPropsChange, Table, TableWidth, Twips,
};
use bo_odf::{read_odt, write_odt};
use support::with_content;

fn info(author: &str) -> RevisionInfo {
    RevisionInfo {
        id: 0,
        author: author.into(),
        date: Some("2026-12-01T08:00:00Z".into()),
    }
}

fn mark(author: &str, moved: bool) -> RevMark {
    RevMark {
        info: info(author),
        moved,
    }
}

fn run(text: &str, props: RunProps) -> Run {
    Run {
        props,
        content: vec![RunContent::Text(text.into())],
    }
}

fn document(blocks: Vec<Block>) -> Document {
    Document {
        sections: vec![bo_model::Section {
            blocks,
            ..bo_model::Section::default()
        }],
        ..Document::default()
    }
}

fn blocks(d: &Document) -> &[Block] {
    &d.sections[0].blocks
}

fn para(b: &Block) -> &Paragraph {
    match b {
        Block::Paragraph(p) => p,
        _ => panic!("not a paragraph"),
    }
}

fn who(m: Option<&RevMark>) -> Option<(&str, Option<&str>, bool)> {
    m.map(|m| (m.info.author.as_str(), m.info.date.as_deref(), m.moved))
}

const DAY: Option<&str> = Some("2026-12-01T08:00:00Z");

#[test]
fn a_change_of_text_formatting_keeps_what_was_there() {
    let bold = |change| RunProps {
        bold: Some(true),
        change,
        ..RunProps::default()
    };
    let change = |author, old| {
        Some(Box::new(RunPropsChange {
            info: info(author),
            old,
        }))
    };
    let italic = RunProps {
        italic: Some(true),
        color: Some(Color { r: 200, g: 0, b: 0 }),
        ..RunProps::default()
    };
    let inserted = RunProps {
        ins: Some(mark("C", false)),
        ..bold(change("B", italic.clone()))
    };
    let d = document(vec![Block::Paragraph(Paragraph::new(
        ParaProps::default(),
        vec![
            run("một ", RunProps::default()),
            run("hai ", bold(change("A", RunProps::default()))),
            run("ba ", bold(change("B", italic.clone()))),
            run("bốn ", inserted),
            run("năm", bold(None)),
        ],
    ))]);
    let odt = write_odt(&d).unwrap();
    let back = read_odt(&odt).unwrap();
    let runs = &para(&blocks(&back)[0]).runs;
    let seen: Vec<_> = runs
        .iter()
        .map(|r| {
            let c = r.props.change.as_deref();
            (
                r.props.bold == Some(true),
                c.map(|c| (c.info.author.as_str(), c.info.date.as_deref())),
                c.map(|c| c.old.clone()),
                who(r.props.ins.as_ref()),
            )
        })
        .collect();
    let plain = RunProps::default();
    assert_eq!(
        seen,
        [
            (false, None, None, None),
            (true, Some(("A", DAY)), Some(plain), None),
            (true, Some(("B", DAY)), Some(italic.clone()), None),
            (
                true,
                Some(("B", DAY)),
                Some(italic),
                Some(("C", DAY, false))
            ),
            (true, None, None, None),
        ]
    );
    // Without the former style (other programs drop it) who and when are still there.
    let bare = read_odt(&with_content(&odt, |c| {
        c.replace("bo:style-name=", "bo:unknown=")
    }))
    .unwrap();
    let r = &para(&blocks(&bare)[0]).runs[1];
    let c = r.props.change.as_deref().unwrap();
    assert_eq!((c.info.author.as_str(), c.old.bold), ("A", Some(true)));
}

#[test]
fn a_change_of_paragraph_formatting_keeps_what_was_there() {
    let old = ParaProps {
        align: Some(Alignment::Right),
        space_after: Some(Twips(200)),
        ..ParaProps::default()
    };
    let props = ParaProps {
        align: Some(Alignment::Center),
        change: Some(Box::new(ParaPropsChange {
            info: info("A"),
            old: old.clone(),
        })),
        ..ParaProps::default()
    };
    let d = document(vec![
        Block::Paragraph(Paragraph::new(
            props.clone(),
            vec![run("giữa", RunProps::default())],
        )),
        Block::Paragraph(Paragraph::new(props, Vec::new())),
        Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![run("sau", RunProps::default())],
        )),
    ]);
    let back = read_odt(&write_odt(&d).unwrap()).unwrap();
    for b in &blocks(&back)[..2] {
        let p = para(b);
        assert_eq!(p.props.align, Some(Alignment::Center));
        let c = p.props.change.as_deref().unwrap();
        assert_eq!((c.info.author.as_str(), c.info.date.as_deref()), ("A", DAY));
        assert_eq!(
            (c.old.align, c.old.space_after),
            (old.align, old.space_after)
        );
        assert!(p.runs.iter().all(|r| r.props.change.is_none()));
    }
    assert_eq!(para(&blocks(&back)[2]).props.change, None);
}

#[test]
fn inserted_and_deleted_paragraph_marks_come_back() {
    let p = |text: &str, ins, del| {
        Block::Paragraph(Paragraph::new(
            ParaProps {
                mark_ins: ins,
                mark_del: del,
                ..ParaProps::default()
            },
            vec![run(text, RunProps::default())],
        ))
    };
    let d = document(vec![
        p("một", Some(mark("A", false)), None),
        p("hai", None, Some(mark("B", true))),
        p("ba", Some(mark("A", false)), Some(mark("B", false))),
        p("bốn", None, None),
    ]);
    let odt = write_odt(&d).unwrap();
    let back = read_odt(&odt).unwrap();
    let marks: Vec<_> = blocks(&back)
        .iter()
        .map(|b| {
            let p = para(b);
            assert!(p.runs.iter().all(|r| r.props.ins.is_none()));
            (
                who(p.props.mark_ins.as_ref()),
                who(p.props.mark_del.as_ref()),
            )
        })
        .collect();
    let (a, b) = (("A", DAY, false), ("B", DAY, false));
    assert_eq!(
        marks,
        [
            (Some(a), None),
            (None, Some(("B", DAY, true))),
            (Some(a), Some(b)),
            (None, None)
        ]
    );
    // Without our attributes the region that spans both paragraphs says it.
    let bare = read_odt(&with_content(&odt, |c| {
        c.replace("bo:mark-inserted-by=", "bo:unknown=")
    }))
    .unwrap();
    let first = para(&blocks(&bare)[0]);
    assert_eq!(
        first
            .props
            .mark_ins
            .as_ref()
            .map(|m| m.info.author.as_str()),
        Some("A")
    );
    assert_eq!(para(&blocks(&bare)[1]).props.mark_ins, None);
}

#[test]
fn moves_and_deleted_insertions_come_back() {
    let props = |ins, del| RunProps {
        ins,
        del,
        ..RunProps::default()
    };
    let d = document(vec![Block::Paragraph(Paragraph::new(
        ParaProps::default(),
        vec![
            run("đi", props(None, Some(mark("A", true)))),
            run("ở", RunProps::default()),
            run("đến", props(Some(mark("A", true)), None)),
            run("bỏ", props(Some(mark("A", false)), Some(mark("B", false)))),
        ],
    ))]);
    let back = read_odt(&write_odt(&d).unwrap()).unwrap();
    let seen: Vec<_> = para(&blocks(&back)[0])
        .runs
        .iter()
        .map(|r| (who(r.props.ins.as_ref()), who(r.props.del.as_ref())))
        .collect();
    let (moved, a, b) = (("A", DAY, true), ("A", DAY, false), ("B", DAY, false));
    assert_eq!(
        seen,
        [
            (None, Some(moved)),
            (None, None),
            (Some(moved), None),
            (Some(a), Some(b))
        ]
    );
}

#[test]
fn changes_of_rows_and_cells_come_back() {
    let cell = |props| bo_model::Cell {
        props,
        blocks: vec![Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![run("ô", RunProps::default())],
        ))],
    };
    let old_cell = CellProps {
        shading: Some(Color { r: 1, g: 2, b: 3 }),
        width: Some(TableWidth::Pct(1250)),
        grid_span: 2,
        ..CellProps::default()
    };
    let old_row = RowPropsChange {
        info: info("A"),
        header: true,
        cant_split: true,
        height: Some((Twips(400), HeightRule::Exact)),
    };
    let mut rows = vec![
        Row {
            cells: vec![
                cell(CellProps {
                    ins: Some(mark("A", false)),
                    ..CellProps::default()
                }),
                cell(CellProps {
                    del: Some(mark("B", false)),
                    change: Some(Box::new(CellPropsChange {
                        info: info("C"),
                        old: old_cell.clone(),
                    })),
                    ..CellProps::default()
                }),
            ],
            ..Row::default()
        },
        Row {
            cells: vec![cell(CellProps::default()), cell(CellProps::default())],
            ..Row::default()
        },
    ];
    rows[0].props.ins = Some(mark("A", false));
    rows[1].props.del = Some(mark("B", false));
    rows[1].props.change = Some(Box::new(old_row.clone()));
    let d = document(vec![Block::Table(Table {
        grid: vec![Twips(3000), Twips(3000)],
        rows,
        ..Table::default()
    })]);
    let back = read_odt(&write_odt(&d).unwrap()).unwrap();
    let Block::Table(t) = &blocks(&back)[0] else {
        panic!("no table");
    };
    assert_eq!(who(t.rows[0].props.ins.as_ref()), Some(("A", DAY, false)));
    assert_eq!(who(t.rows[1].props.del.as_ref()), Some(("B", DAY, false)));
    let mut row = t.rows[1].props.change.as_deref().unwrap().clone();
    row.info.id = 0;
    assert_eq!(row, old_row);
    let cells = &t.rows[0].cells;
    assert_eq!(who(cells[0].props.ins.as_ref()), Some(("A", DAY, false)));
    assert_eq!(who(cells[1].props.del.as_ref()), Some(("B", DAY, false)));
    let c = cells[1].props.change.as_deref().unwrap();
    assert_eq!(c.info.author, "C");
    assert_eq!(
        (c.old.shading, c.old.width, c.old.grid_span, &c.old.borders),
        (old_cell.shading, old_cell.width, 2, &None)
    );
}
