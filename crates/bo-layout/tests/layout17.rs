//! Layout round 17 (docs/ui/REPORT.md "Dàn trang vòng 17"): line and page breaks compared
//! line by line with the reference word processor; every number here was measured there.
// Integration tests may unwrap.
#![allow(clippy::unwrap_used)]

use bo_layout::{layout_document, LayoutCache, LayoutDocument};
use bo_model::{
    Block, Cell, CellProps, Document, HalfPoints, LineSpacing, ParaProps, Paragraph, Row, RowProps,
    Run, RunContent, RunProps, Section, SectionBreak, TabAlign, TabLeader, TabStop, Table, Twips,
};
use bo_text::FontManager;

fn fonts() -> FontManager {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let mut fm = FontManager::new();
    fm.add_fonts_from_dir(&dir);
    fm
}

fn lay(d: &Document) -> LayoutDocument {
    layout_document(d, &mut fonts(), &mut LayoutCache::new()).unwrap()
}

/// 10 pt Courier New: every character is 6 pt wide.
fn mono(text: &str, props: ParaProps) -> Paragraph {
    Paragraph::new(
        props,
        vec![Run::text(
            text,
            RunProps {
                font: Some("Courier New".into()),
                size: Some(HalfPoints(20)),
                ..RunProps::default()
            },
        )],
    )
}

fn line_text(l: &bo_layout::Line) -> String {
    l.fragments.iter().map(|f| f.text.as_str()).collect()
}

/// A paragraph of `lines` lines of exactly 20 pt.
fn lines_of(name: &str, lines: usize, keep: bool) -> Block {
    let text = [name]
        .into_iter()
        .chain(std::iter::repeat_n(
            "wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww",
            lines - 1,
        ))
        .collect::<Vec<_>>()
        .join(" ");
    Block::Paragraph(mono(
        &text,
        ParaProps {
            keep_next: keep.then_some(true),
            line_spacing: Some(LineSpacing::Exact(Twips(400))),
            space_before: Some(Twips(0)),
            space_after: Some(Twips(0)),
            ..ParaProps::default()
        },
    ))
}

/// One table row: per cell the keepNext flag of each of its one-line paragraphs.
fn row(name: &str, cells: [&[bool]; 2]) -> Row {
    Row {
        props: RowProps::default(),
        cells: cells
            .iter()
            .enumerate()
            .map(|(c, paras)| Cell {
                props: CellProps::default(),
                blocks: paras
                    .iter()
                    .map(|&k| lines_of(if c == 0 { name } else { "z" }, 1, k))
                    .collect(),
            })
            .collect(),
    }
}

fn table(rows: Vec<Row>) -> Block {
    let mut t = Table::simple(1, 2, Twips(6000));
    t.rows = rows;
    Block::Table(t)
}

/// A page of 700 pt between the margins, text 468 pt wide.
fn page_35_lines(sec: &mut Section) {
    sec.page.width = Twips(12_240);
    sec.page.height = Twips(14_400);
    sec.page.margin_top = Twips(200);
    sec.page.margin_bottom = Twips(200);
    sec.page.margin_left = Twips(1440);
    sec.page.margin_right = Twips(1440);
    sec.page.header = Twips(0);
    sec.page.footer = Twips(0);
}

/// Pages of `blocks` after `fill` lines on a page of 35 lines, as the first words of the
/// lines of the first column, one string per page.
fn pages(compat: u16, fill: usize, blocks: Vec<Block>) -> Vec<String> {
    let mut all: Vec<Block> = (0..fill).map(|_| lines_of("f", 1, false)).collect();
    all.extend(blocks);
    let mut sec = Section::new(all);
    page_35_lines(&mut sec);
    let d = Document {
        sections: vec![sec],
        compat_mode: Some(compat),
        ..Document::default()
    };
    lay(&d)
        .pages
        .iter()
        .map(|p| {
            p.lines
                .iter()
                .map(|l| line_text(l).split(' ').next().unwrap().to_owned())
                .filter(|t| !matches!(t.as_str(), "f" | "z"))
                .map(|t| if t.starts_with("ww") { "w".into() } else { t })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

const K: &[bool] = &[true];
const N: &[bool] = &[false];

/// §17.3.1.14 keepNext: all the paragraphs of a chain move with the block after it.
#[test]
fn a_chain_of_keep_next_paragraphs_moves_as_a_whole() {
    let k = |i: usize| lines_of(&format!("k{i}"), 1, true);
    let mut five: Vec<Block> = (0..5).map(k).collect();
    five.push(lines_of("n", 1, false));
    assert_eq!(pages(15, 31, five), ["", "k0 k1 k2 k3 k4 n"]);
    let broken = vec![
        k(0),
        k(1),
        lines_of("p", 1, false),
        k(2),
        k(3),
        lines_of("n", 1, false),
    ];
    assert_eq!(pages(15, 31, broken), ["k0 k1 p", "k2 k3 n"]);
    // Three lines under widow control stay together (§17.3.1.44).
    let head = vec![k(0), lines_of("n", 3, false)];
    assert_eq!(pages(15, 32, head), ["", "k0 n w w"]);
    // A chain longer than a page starts on a new one.
    let mut long: Vec<Block> = (0..36).map(k).collect();
    long.push(lines_of("n", 1, false));
    let got = pages(15, 10, long);
    assert_eq!(got.len(), 3);
    assert_eq!(got[0], "");
    assert!(
        got[1].starts_with("k0 ") && got[1].ends_with(" k34"),
        "{}",
        got[1]
    );
    assert_eq!(got[2], "k35 n");
    // One with a paragraph taller than a page stays, and that paragraph splits.
    let tall = vec![k(0), lines_of("t", 37, true), lines_of("n", 1, false)];
    assert_eq!(pages(15, 31, tall)[0], "k0 t w w");
}

/// §17.3.1.14 keepNext in a table: a row keeps with the next one through the first
/// paragraph of its first cell only.
#[test]
fn rows_keep_through_the_first_paragraph_of_their_first_cell() {
    let run = |fill: usize, cells: [&[bool]; 2]| {
        let mut b = vec![lines_of("cap", 1, true)];
        b.push(table(
            (0..6).map(|i| row(&format!("r{i}"), cells)).collect(),
        ));
        b.push(lines_of("n", 1, false));
        pages(15, fill, b)
    };
    let whole = ["", "cap r0 r1 r2 r3 r4 r5 n"];
    assert_eq!(run(31, [K, K]), whole);
    assert_eq!(run(31, [K, N]), whole);
    let split = ["cap r0 r1", "r2 r3 r4 r5 n"];
    assert_eq!(run(31, [N, K]), split);
    assert_eq!(run(31, [N, N]), split);
    // The second paragraph of the cell does not count, its first does.
    let two = |cell: &'static [bool]| {
        let t = table((0..3).map(|i| row(&format!("r{i}"), [cell, N])).collect());
        pages(15, 30, vec![t, lines_of("n", 1, false)])
    };
    assert_eq!(two(&[true, false]), ["", "r0 r0 r1 r1 r2 r2 n"]);
    assert_eq!(two(&[false, true]), ["r0 r0 r1 r1", "r2 r2 n"]);
    // The last row keeps with the paragraph below the table; a chain may start mid-table.
    let t = table(vec![row("a", [N, N]), row("b", [N, N]), row("k", [K, N])]);
    assert_eq!(
        pages(15, 31, vec![t, lines_of("n", 2, false)]),
        ["a b", "k n w"]
    );
    // The row after a chain may split: only its first line is needed.
    let t = table(vec![
        row("k", [&[true, true], N]),
        row("s", [&[false; 3], N]),
    ]);
    assert_eq!(
        pages(15, 31, vec![t, lines_of("n", 1, false)]),
        ["k k s", "s s n"]
    );
}

/// §17.4.78 tblHeader: the current layout keeps a header row with the row below it; before
/// compatibility mode 15 it stays alone at the bottom of the page.
#[test]
fn a_header_row_keeps_with_the_row_below_it() {
    let run = |compat: u16| {
        let mut rows: Vec<Row> = (0..4).map(|i| row(&format!("r{i}"), [N, N])).collect();
        rows[0].props.header = true;
        pages(
            compat,
            32,
            vec![
                lines_of("cap", 1, true),
                table(rows),
                lines_of("n", 1, false),
            ],
        )
    };
    assert_eq!(run(15), ["", "cap r0 r1 r2 r3 n"]);
    assert_eq!(run(14), ["cap r0", "r0 r1 r2 r3 n"]);
}

/// §17.3.3.32 tab: the line breaks before a tab, never between a tab and its text; at a stop
/// past the right indent (§17.3.1.37) the text stays on the line. Text width 360 pt.
#[test]
fn a_tab_goes_down_with_the_word_after_it() {
    let run = |before: usize, stops: &[(TabAlign, i32)], text: &str| -> Vec<String> {
        let p = mono(
            &format!("{}\t{text}", "a".repeat(before)),
            ParaProps {
                tabs: Some(
                    stops
                        .iter()
                        .map(|&(align, pt)| TabStop {
                            pos: Twips(pt * 20),
                            align,
                            leader: TabLeader::None,
                        })
                        .collect(),
                ),
                ..ParaProps::default()
            },
        );
        let mut sec = Section::new(vec![Block::Paragraph(p)]);
        sec.page.width = Twips(12_240);
        sec.page.margin_left = Twips(1440);
        sec.page.margin_right = Twips(3600);
        let d = Document {
            sections: vec![sec],
            compat_mode: Some(15),
            ..Document::default()
        };
        lay(&d).pages[0]
            .lines
            .iter()
            .map(|l| line_text(l).trim().replace(&"a".repeat(before), "A"))
            .collect()
    };
    // Default stops every 36 pt: 47 characters (282 pt) go on at 288 pt, 49 at 324 pt.
    assert_eq!(run(47, &[], "bbbbbbbbb"), ["Abbbbbbbbb"]);
    assert_eq!(run(49, &[], "bbbbbbbbb"), ["A", "bbbbbbbbb"]);
    // A stop past the right indent holds its text on the line up to the margin.
    assert_eq!(run(47, &[(TabAlign::Left, 380)], "bbb"), ["Abbb"]);
    assert_eq!(
        run(47, &[(TabAlign::Right, 380)], "bbbbbbbbb"),
        ["Abbbbbbbbb"]
    );
    // A centre stop inside the text does not.
    assert_eq!(
        run(57, &[(TabAlign::Center, 350)], "bbbbbbbbb"),
        ["A", "bbbbbbbbb"]
    );
}

/// §17.3.2.33 smallCaps: lower-case letters and spaces at 0.8 × the size rounded to half a
/// point, everything else at the full size; the line keeps the full size's height.
#[test]
fn small_caps_shrink_lower_case_letters_only() {
    let run = |half: u32, small: bool, text: &str| {
        let d = Document {
            sections: vec![Section::new(vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run::text(
                    text,
                    RunProps {
                        font: Some("Courier New".into()),
                        size: Some(HalfPoints(half)),
                        small_caps: Some(small),
                        ..RunProps::default()
                    },
                )],
            ))])],
            ..Document::default()
        };
        let l = lay(&d);
        let line = &l.pages[0].lines[0];
        let width: f32 = line.fragments.iter().map(|f| f.width).sum();
        // Courier New: 0.6 em per character.
        (width / 0.600_1 / text.chars().count() as f32, line.height)
    };
    for (half, size) in [
        (12, 5.0),
        (14, 5.5),
        (16, 6.5),
        (20, 8.0),
        (22, 9.0),
        (24, 9.5),
        (26, 10.5),
        (32, 13.0),
        (72, 29.0),
    ] {
        let (small, height) = run(half, true, "aaaaaaaaaa");
        assert!((small - size).abs() < 0.03, "{half}: {small} for {size}");
        assert!(
            (height - run(half, false, "aaaaaaaaaa").1).abs() < 0.01,
            "{half}: {height}"
        );
    }
    for text in ["AAAA", "1111", "....", "%%%%"] {
        assert!((run(26, true, text).0 - 13.0).abs() < 0.03, "{text}");
    }
}

/// §17.11.1 with §17.3.1.44 widowControl: a note that does not fit is parted only where two
/// lines stay on both sides, else its reference moves to the next page. Page of 35 lines of
/// 20 pt, notes of 11.35 pt lines, separator 20 pt; `None`: the reference moved.
#[test]
fn notes_are_parted_two_lines_from_their_ends() {
    let first_page = |compat: u16, fill: usize, notes: &[usize]| -> Option<usize> {
        let mut blocks: Vec<Block> = (0..fill).map(|_| lines_of("f", 1, false)).collect();
        let Block::Paragraph(mut p) = lines_of("ref", 1, false) else {
            unreachable!()
        };
        let mut d = Document {
            compat_mode: Some(compat),
            ..Document::default()
        };
        d.default_para.line_spacing = Some(LineSpacing::Exact(Twips(400)));
        for (i, &m) in notes.iter().enumerate() {
            let id = i32::try_from(i).unwrap() + 1;
            p.runs[0].content.push(RunContent::FootnoteRef(id));
            let mut note = mono(
                &vec!["n".repeat(70); m].join(" "),
                ParaProps {
                    line_spacing: Some(LineSpacing::Exact(Twips(227))),
                    ..ParaProps::default()
                },
            );
            note.runs[0].content.insert(0, RunContent::NoteMark);
            d.footnotes.insert(id, vec![Block::Paragraph(note)]);
        }
        blocks.push(Block::Paragraph(p));
        let mut sec = Section::new(blocks);
        page_35_lines(&mut sec);
        // The separator was a 20 pt line in the measured file; here it is one of 11.35 pt.
        sec.page.margin_bottom = Twips(200 + 173);
        d.sections = vec![sec];
        let l = lay(&d);
        let texts: Vec<String> = l.pages[0].lines.iter().map(line_text).collect();
        texts
            .iter()
            .any(|t| t.starts_with("ref"))
            .then(|| texts.iter().filter(|t| t.contains("nnn")).count())
    };
    for (fill, lines, shown) in [
        (31, 3, Some(3)),
        (32, 3, None),
        (30, 4, Some(4)),
        (31, 4, Some(2)),
        (32, 4, None),
        (29, 6, Some(6)),
        (30, 6, Some(4)),
        (31, 6, Some(3)),
        (30, 10, Some(5)),
        (28, 20, Some(8)),
    ] {
        assert_eq!(first_page(15, fill, &[lines]), shown, "{fill} {lines}");
    }
    // Two notes on one line: the second must start on the page, before mode 15 the first.
    for (fill, notes, modern, legacy) in [
        (30, [3, 3], None, Some(3)),
        (30, [1, 6], Some(5), Some(5)),
        (32, [1, 6], None, Some(1)),
        (30, [6, 1], None, Some(4)),
        (33, [1, 6], None, None),
    ] {
        assert_eq!(first_page(15, fill, &notes), modern, "15: {fill} {notes:?}");
        assert_eq!(first_page(14, fill, &notes), legacy, "14: {fill} {notes:?}");
    }
}

/// Lines per (page, column) of a section with `cols` columns under `fill` lines of a page of
/// 35. `paras`: kind (`h` keepNext, `k` keepLines, `p` plain) and lines of each paragraph.
fn columns_under(cols: u16, fill: usize, paras: &[(char, usize)]) -> Vec<(usize, usize, usize)> {
    let mut first = Section::new((0..fill).map(|_| lines_of("f", 1, false)).collect());
    page_35_lines(&mut first);
    let width = if cols == 2 { 22 } else { 14 };
    let blocks = paras
        .iter()
        .map(|&(kind, lines)| {
            Block::Paragraph(mono(
                &vec!["w".repeat(width); lines].join(" "),
                ParaProps {
                    keep_next: (kind == 'h').then_some(true),
                    keep_lines: (kind == 'k').then_some(true),
                    line_spacing: Some(LineSpacing::Exact(Twips(400))),
                    space_before: Some(Twips(0)),
                    space_after: Some(Twips(0)),
                    ..ParaProps::default()
                },
            ))
        })
        .collect();
    let mut columns = Section::new(blocks);
    page_35_lines(&mut columns);
    columns.break_type = SectionBreak::Continuous;
    columns.columns.count = cols;
    columns.columns.space = Twips(720);
    let mut end = Section::new(vec![lines_of("end", 1, false)]);
    page_35_lines(&mut end);
    end.break_type = SectionBreak::Continuous;
    let l = lay(&Document {
        sections: vec![first, columns, end],
        compat_mode: Some(15),
        ..Document::default()
    });
    let mut out: Vec<(usize, i32, usize)> = Vec::new();
    for (p, page) in l.pages.iter().enumerate() {
        for line in page.lines.iter().filter(|l| line_text(l).contains("www")) {
            #[allow(clippy::cast_possible_truncation)]
            let x = line.fragments[0].x as i32;
            match out.iter_mut().find(|o| (o.0, o.1) == (p, x)) {
                Some(o) => o.2 += 1,
                None => out.push((p, x, 1)),
            }
        }
    }
    out.sort_unstable();
    out.iter()
        .enumerate()
        .map(|(i, o)| (o.0, out[..i].iter().filter(|q| q.0 == o.0).count(), o.2))
        .collect()
}

/// §17.18.77 `continuous`: a section whose first lines find no room under the one above
/// starts on the next page, not in its next column.
#[test]
fn a_section_without_room_in_its_first_column_opens_the_next_page() {
    let (h, p, k) = (('h', 1), ('p', 4), ('k', 4));
    assert_eq!(columns_under(2, 32, &[h, p, p, p])[0], (0, 0, 3));
    assert_eq!(columns_under(2, 33, &[h, p, p, p]), [(1, 0, 7), (1, 1, 6)]);
    assert_eq!(columns_under(2, 34, &[p, p, p]), [(1, 0, 6), (1, 1, 6)]);
    assert_eq!(
        columns_under(2, 31, &[k, k, k]),
        [(0, 0, 4), (0, 1, 4), (1, 0, 4)]
    );
    assert_eq!(columns_under(2, 32, &[k, k, k]), [(1, 0, 8), (1, 1, 4)]);
    assert_eq!(
        columns_under(3, 33, &[h, p, p, p]),
        [(1, 0, 5), (1, 1, 4), (1, 2, 4)]
    );
}

/// §17.3.1.14 keepNext and §17.3.1.15 keepLines hold in balanced columns.
#[test]
fn balanced_columns_keep_lines_together() {
    let (h, p, k) = (('h', 1), |n| ('p', n), |n| ('k', n));
    let lines = |cols: u16, paras: &[(char, usize)]| -> Vec<usize> {
        columns_under(cols, 4, paras).iter().map(|c| c.2).collect()
    };
    assert_eq!(lines(2, &[p(4), h, p(4)]), [4, 5]);
    assert_eq!(lines(2, &[p(4), h, p(4), p(4)]), [7, 6]);
    assert_eq!(lines(2, &[p(5), h, h, p(5)]), [5, 7]);
    assert_eq!(lines(2, &[k(4), k(5), k(4)]), [9, 4]);
    assert_eq!(lines(2, &[p(4), h, k(6)]), [4, 7]);
    assert_eq!(lines(2, &[h, p(3), h, p(3), h, p(3)]), [8, 4]);
    assert_eq!(lines(3, &[p(4), h, p(4)]), [4, 3, 2]);
    assert_eq!(lines(3, &[p(4), h, p(4), p(4)]), [4, 5, 4]);
    assert_eq!(lines(3, &[k(3), p(4), k(5), p(2)]), [7, 7]);
    assert_eq!(lines(3, &[p(6), h, p(3), h, p(3)]), [6, 4, 4]);
}

/// §17.4.6: a row breaks across pages only where every cell shows something on the first;
/// `None`: the row moves whole. Cells: lines of 100 pt (`0`) or paragraphs of 20 pt lines.
#[test]
fn a_row_breaks_only_where_every_cell_shows_a_line() {
    let first_page = |compat: u16, fill: usize, cells: [&[usize]; 2]| -> Option<[usize; 2]> {
        let mut blocks: Vec<Block> = (0..fill).map(|_| lines_of("f", 1, false)).collect();
        let cell = |name: &str, paras: &[usize]| Cell {
            props: CellProps::default(),
            blocks: paras
                .iter()
                .map(|&n| {
                    Block::Paragraph(mono(
                        &vec![name.repeat(20); n.max(1)].join(" "),
                        ParaProps {
                            line_spacing: Some(LineSpacing::Exact(Twips(if n == 0 {
                                2000
                            } else {
                                400
                            }))),
                            space_before: Some(Twips(0)),
                            space_after: Some(Twips(0)),
                            ..ParaProps::default()
                        },
                    ))
                })
                .collect(),
        };
        let mut t = Table::simple(1, 2, Twips(6000));
        t.props.borders = None;
        t.rows = vec![Row {
            props: RowProps::default(),
            cells: vec![cell("a", cells[0]), cell("b", cells[1])],
        }];
        blocks.push(Block::Table(t));
        let mut sec = Section::new(blocks);
        page_35_lines(&mut sec);
        let l = lay(&Document {
            sections: vec![sec],
            compat_mode: Some(compat),
            ..Document::default()
        });
        let count = |t: &str| {
            let lines = l.pages[0].lines.iter();
            lines.filter(|l| line_text(l).contains(t)).count()
        };
        let shown = [count("aaa"), count("bbb")];
        (shown != [0, 0]).then_some(shown)
    };
    let (tall, ten, one, eight) = ([0], [1; 10], [1, 0], [1; 8]);
    assert_eq!(first_page(15, 30, [&tall, &ten]), Some([1, 5]));
    assert_eq!(first_page(15, 31, [&tall, &ten]), None);
    assert_eq!(first_page(15, 34, [&one, &eight]), Some([1, 1]));
    for (compat, fill, lines, shown) in [
        (15, 32, 4, Some([2, 3])),
        (15, 33, 4, Some([2, 2])),
        (15, 34, 4, None),
        (15, 32, 3, Some([3, 3])),
        (15, 33, 3, None),
        (14, 32, 4, Some([3, 3])),
        (14, 34, 4, Some([1, 1])),
        (14, 33, 3, Some([2, 2])),
    ] {
        assert_eq!(
            first_page(compat, fill, [&[lines], &[1; 6]]),
            shown,
            "{compat} {fill} {lines}"
        );
    }
}
