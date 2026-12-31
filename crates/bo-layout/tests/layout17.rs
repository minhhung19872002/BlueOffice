//! Layout round 17 (docs/ui/REPORT.md "Dàn trang vòng 17"): line and page breaks compared
//! line by line with the reference word processor; every number here was measured there.
// Integration tests may unwrap.
#![allow(clippy::unwrap_used)]

use bo_layout::{layout_document, LayoutCache, LayoutDocument, LineSource, PageItem};
use bo_model::{
    Alignment, Anchor, Block, Border, Borders, Cell, CellProps, Document, Emu, HalfPoints,
    Hyphenation, Image, LineSpacing, ParaProps, Paragraph, Row, RowProps, Run, RunContent,
    RunProps, Section, SectionBreak, TabAlign, TabLeader, TabStop, Table, TableWidth, Twips, Wrap,
    WrapText,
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
                .filter(|t| !matches!(t.as_str(), "" | "f" | "z"))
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
                indent_right: Some(Twips(2160)),
                ..ParaProps::default()
            },
        );
        let mut sec = Section::new(vec![Block::Paragraph(p)]);
        sec.page.width = Twips(12_240);
        sec.page.margin_left = Twips(1440);
        sec.page.margin_right = Twips(1440);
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

/// Lines of the two cells of a row on the first page after `fill` lines (page of 35 lines);
/// `None`: the row moves whole. Cells: lines of 100 pt (`0`) or paragraphs of 20 pt lines,
/// `after` twips below each.
fn split_cells(compat: u16, fill: usize, after: i32, cells: [&[usize]; 2]) -> Option<[usize; 2]> {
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
                        space_after: Some(Twips(after)),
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
}

/// §17.4.6: a row breaks across pages only where every cell shows something on the first.
#[test]
fn a_row_breaks_only_where_every_cell_shows_a_line() {
    let first_page =
        |compat: u16, fill: usize, cells: [&[usize]; 2]| split_cells(compat, fill, 0, cells);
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

/// §17.3.1.33 spacing: the last line of a cell's paragraph stays on the page only with the
/// space after it (10 pt here).
#[test]
fn a_split_row_counts_the_space_after_its_paragraphs() {
    for (compat, fill, cells, shown) in [
        (15, 31, [4, 6], Some([2, 4])),
        (15, 29, [4, 6], Some([4, 4])),
        (15, 30, [5, 6], Some([3, 4])),
        (15, 31, [4, 4], Some([2, 2])),
        (15, 32, [3, 6], None),
        (14, 31, [4, 6], Some([3, 4])),
        (14, 29, [4, 6], Some([4, 5])),
        (14, 32, [3, 6], Some([2, 3])),
    ] {
        assert_eq!(
            split_cells(compat, fill, 200, [&cells[..1], &cells[1..]]),
            shown,
            "{compat} {fill} {cells:?}"
        );
    }
}

/// §17.4.63 tblW: right grid line of each column of a table, from its left grid line, in a
/// text 453.55 pt wide (inside a 6000-twip fixed cell when `nested`).
fn column_edges(
    compat: u16,
    width: Option<TableWidth>,
    border: u32,
    cols: &[i32],
    text: &str,
    nested: bool,
    tweak: impl Fn(&mut Table),
) -> Vec<f32> {
    let para = |t: &str, end: bool| {
        Block::Paragraph(Paragraph::new(
            ParaProps {
                align: end.then_some(bo_model::Alignment::Right),
                space_before: Some(Twips(0)),
                space_after: Some(Twips(0)),
                ..ParaProps::default()
            },
            vec![Run::text(
                t,
                RunProps {
                    font: Some("Times New Roman".into()),
                    size: Some(HalfPoints(20)),
                    ..RunProps::default()
                },
            )],
        ))
    };
    let mut t = Table::simple(1, cols.len(), Twips(1000));
    t.props.width = width;
    t.props.borders = (border > 0).then(|| Borders::all(&Border::single(border)));
    t.grid = cols.iter().map(|&c| Twips(c)).collect();
    for (cell, &c) in t.rows[0].cells.iter_mut().zip(cols) {
        cell.props.width = Some(TableWidth::Dxa(Twips(c)));
        cell.blocks = vec![para(text, false), para("z", true)];
    }
    tweak(&mut t);
    let (align, indent) = (t.props.align, t.props.indent);
    assert!(align.is_none());
    let mut block = Block::Table(t);
    if nested {
        let mut outer = Table::simple(1, 1, Twips(6000));
        outer.props.borders = None;
        outer.props.fixed_layout = true;
        outer.rows[0].cells[0].blocks = vec![block, para("", false)];
        block = Block::Table(outer);
    }
    let mut sec = Section::new(vec![block, para("", false)]);
    sec.page.width = Twips(11_906);
    sec.page.margin_left = Twips(1701);
    sec.page.margin_right = Twips(1134);
    let l = lay(&Document {
        sections: vec![sec],
        compat_mode: Some(compat),
        ..Document::default()
    });
    // The text of an empty-bordered cell starts one cell margin (5.4 pt) right of its grid
    // line and right-aligned text ends one before the next.
    let indent = indent.map_or(0.0, Twips::to_pt);
    let half = if compat < 15 || border == 0 {
        0.0
    } else {
        border as f32 / 16.0
    };
    let hang = match (compat < 15, nested) {
        (true, _) => -5.4,
        (false, true) => 5.4,
        (false, false) => 0.0,
    };
    let left = 85.05 + indent + half + hang;
    let mut ends: Vec<f32> = l.pages[0]
        .lines
        .iter()
        .filter(|l| line_text(l) == "z")
        .filter_map(|l| l.fragments.last())
        .map(|f| f.x + f.width + 5.4 - left)
        .collect();
    ends.sort_by(f32::total_cmp);
    ends
}

/// §17.4.63 tblW, §17.4.52 tblLayout: a table of automatic width fits the text with the outer
/// edges of its borders (before compatibility mode 15: with its cell margins outside), one of
/// a width of its own and a fixed one keep theirs.
#[test]
fn an_automatic_table_fits_the_text() {
    let even = |total: i32| [total / 4, total / 4, total / 4, total - total / 4 * 3];
    let auto = Some(TableWidth::Auto);
    let last = |v: Vec<f32>| v.last().copied().unwrap();
    let plain = |compat, width, border, total| {
        last(column_edges(
            compat,
            width,
            border,
            &even(total),
            "a",
            false,
            |_| {},
        ))
    };
    let pct = |p| Some(TableWidth::Pct(p));
    let dxa = |w| Some(TableWidth::Dxa(Twips(w)));
    for (compat, width, border, total, measured) in [
        (15, auto, 0, 9200, 453.55),
        (15, auto, 4, 9072, 453.07),
        (15, auto, 8, 8000, 400.0),
        (15, auto, 8, 9040, 452.0),
        (15, auto, 8, 9072, 452.6),
        (15, auto, 18, 11_000, 451.3),
        (15, auto, 48, 9200, 447.55),
        (15, dxa(9200), 8, 9200, 460.0),
        (15, pct(5000), 48, 8000, 447.55),
        (15, pct(2500), 8, 8000, 226.3),
        (14, auto, 8, 9200, 460.0),
        (14, auto, 8, 11_000, 464.35),
        (14, pct(5000), 48, 8000, 464.35),
        (14, pct(2500), 8, 8000, 232.25),
    ] {
        let ours = plain(compat, width, border, total);
        assert!(
            (ours - measured).abs() < 0.3,
            "{compat} {width:?} {border} {total}: {ours} {measured}"
        );
    }
    let nested = |width| last(column_edges(15, width, 8, &even(7000), "a", true, |_| {}));
    assert!((nested(auto) - 350.0).abs() < 0.3);
    assert!((nested(pct(5000)) - 288.2).abs() < 0.3);
    let indented = column_edges(15, auto, 8, &even(9200), "a", false, |t| {
        t.props.indent = Some(Twips(200));
    });
    assert!((last(indented) - 442.6).abs() < 0.3);
    let fixed = column_edges(15, auto, 8, &even(9200), "a", false, |t| {
        t.props.fixed_layout = true;
    });
    assert!((last(fixed) - 460.0).abs() < 0.3);
}

/// Columns give way in proportion to what they have beyond their longest word.
#[test]
fn columns_give_way_down_to_their_longest_word() {
    let long = "Kho lưu trữ của thị trấn nằm trong một ngôi nhà gạch cũ bên bờ sông";
    for (text, cols, measured) in [
        ("a", [1000, 1000, 6000, 3000], [43.1, 43.1, 243.3, 123.1]),
        (long, [1000, 1000, 6000, 3000], [45.7, 45.8, 238.1, 122.8]),
        (long, [300, 300, 8000, 1000], [31.9, 31.9, 341.5, 47.2]),
        (
            "kilometervergoedingen",
            [900, 900, 900, 6500],
            [103.6, 103.6, 103.6, 141.9],
        ),
    ] {
        let edges = column_edges(15, Some(TableWidth::Auto), 8, &cols, text, false, |_| {});
        let mut from = 0.0;
        for (e, m) in edges.iter().zip(measured) {
            assert!((e - from - m).abs() < 0.8, "{text} {cols:?}: {edges:?}");
            from = *e;
        }
    }
}

/// Lines of a one-cell table (inner width `chars` characters of 6 pt) as the character
/// column they start in and their text; no space between cell text and tabs.
fn cell_lines(
    chars: i32,
    stops: &[(TabAlign, i32)],
    align: Option<bo_model::Alignment>,
    text: &str,
) -> Vec<(f32, String)> {
    let mut p = mono(
        text,
        ParaProps {
            align,
            space_before: Some(Twips(0)),
            space_after: Some(Twips(0)),
            tabs: Some(
                stops
                    .iter()
                    .map(|&(align, at)| TabStop {
                        pos: Twips(at * 120),
                        align,
                        leader: TabLeader::None,
                    })
                    .collect(),
            ),
            ..ParaProps::default()
        },
    );
    if let Some(rest) = text.strip_prefix('\t') {
        p.runs[0].content = vec![RunContent::Tab, RunContent::Text(rest.into())];
    }
    let mut t = Table::simple(1, 1, Twips(chars * 120 + 226));
    t.props.borders = None;
    t.props.fixed_layout = true;
    t.rows[0].cells[0].blocks = vec![Block::Paragraph(p)];
    let sec = Section::new(vec![Block::Table(t)]);
    let left = sec.page.margin_left.to_pt() + 5.4;
    let l = lay(&Document {
        sections: vec![sec],
        compat_mode: Some(15),
        ..Document::default()
    });
    l.pages[0]
        .lines
        .iter()
        .filter_map(|l| {
            let f = l.fragments.iter().find(|f| !f.text.trim().is_empty())?;
            Some(((f.x - left) / 6.0, line_text(l).trim().to_owned()))
        })
        .collect()
}

/// §17.18.84 `decimal`: a decimal stop alone in a cell's paragraph aligns every line without
/// a tab character; with one, the text starts at the stop.
#[test]
fn a_decimal_stop_aligns_the_lines_of_a_cell() {
    let d = |p| [(TabAlign::Decimal, p)];
    let at = |chars, stops: &[(TabAlign, i32)], align, text: &str, lines: &[(f32, &str)]| {
        let got = cell_lines(chars, stops, align, text);
        assert_eq!(got.len(), lines.len(), "{text}: {got:?}");
        for (g, l) in got.iter().zip(lines) {
            assert!(
                (g.0 - l.0).abs() < 0.15 && g.1 == l.1,
                "{text}: {got:?} {lines:?}"
            );
        }
    };
    for (text, x) in [
        ("12.5", 3.0),
        ("1234", 1.0),
        ("1,234", 0.0),
        ("5%", 4.0),
        ("(12)", 2.0),
        ("12 345", 3.0),
        ("$12.50", 2.0),
        ("ab cd", 0.0),
        ("abc def", 0.0),
    ] {
        at(20, &d(5), None, text, &[(x, text)]);
    }
    at(10, &d(8), None, "1.234.567", &[(1.1, "1.234.567")]);
    at(
        10,
        &d(8),
        None,
        "9.876.543.210",
        &[(0.1, "9.876.543."), (5.0, "210")],
    );
    at(
        10,
        &d(8),
        None,
        "\t9.876.543.210",
        &[(8.1, "9."), (0.1, "876.543.21"), (7.0, "0")],
    );
    at(
        10,
        &d(8),
        None,
        "\t1.234.567",
        &[(8.1, "1."), (3.1, "234.567")],
    );
    at(20, &d(5), None, "\t12.5", &[(6.0, "12.5")]);
    at(
        20,
        &d(5),
        Some(bo_model::Alignment::Right),
        "12.5",
        &[(16.1, "12.5")],
    );
    at(
        20,
        &[(TabAlign::Decimal, 5), (TabAlign::Right, 9)],
        None,
        "12.5",
        &[(0.0, "12.5")],
    );
}

/// §17.3.3.31 t: U+00AD as a character is a hyphen no line ends at; only §17.3.3.29
/// softHyphen is an optional one.
#[test]
fn a_soft_hyphen_character_is_a_plain_hyphen() {
    let lines = |chars, text| -> Vec<String> {
        cell_lines(chars, &[], None, text)
            .into_iter()
            .map(|l| l.1)
            .collect()
    };
    assert_eq!(lines(20, "abc\u{AD}def"), ["abc-def"]);
    assert_eq!(lines(10, "abc\u{AD}defghijkl"), ["abc-defghi", "jkl"]);
    assert_eq!(
        lines(12, "aaa bbb\u{AD}ccc\u{AD}ddd"),
        ["aaa", "bbb-ccc-ddd"]
    );
}

/// §17.4.65 tc: the empty paragraph after a nested table that ends a cell takes no room.
#[test]
fn the_empty_paragraph_after_a_nested_table_takes_no_room() {
    let below = |after: usize, text: &str, space: i32| {
        let mut inner = Table::simple(1, 1, Twips(2000));
        inner.props.borders = None;
        inner.rows[0].cells[0].blocks = vec![lines_of("in", 1, false)];
        let mut outer = Table::simple(1, 1, Twips(4000));
        outer.props.borders = None;
        let cell = &mut outer.rows[0].cells[0].blocks;
        *cell = vec![Block::Table(inner)];
        for _ in 0..after {
            let mut p = mono(
                text,
                ParaProps {
                    line_spacing: Some(LineSpacing::Exact(Twips(400))),
                    space_before: Some(Twips(space)),
                    space_after: Some(Twips(space)),
                    ..ParaProps::default()
                },
            );
            if text.is_empty() {
                p.runs.clear();
            }
            cell.push(Block::Paragraph(p));
        }
        let mut sec = Section::new(vec![Block::Table(outer), lines_of("end", 1, false)]);
        page_35_lines(&mut sec);
        let l = lay(&Document {
            sections: vec![sec],
            compat_mode: Some(15),
            ..Document::default()
        });
        let top = |t: &str| {
            l.pages[0]
                .lines
                .iter()
                .find(|l| line_text(l) == t)
                .map(|l| l.top)
                .unwrap()
        };
        top("end") - top("in")
    };
    assert!((below(1, "", 0) - 20.0).abs() < 0.1);
    assert!((below(1, "", 200) - 20.0).abs() < 0.1);
    assert!((below(1, "x", 0) - 40.0).abs() < 0.1);
    assert!((below(2, "", 0) - 60.0).abs() < 0.1);
}

/// §17.3.1.9 contextualSpacing leaves out the space of the paragraph it is set on; the space
/// before counts as far as it exceeds the space after above it, left out or not.
#[test]
fn contextual_spacing_leaves_out_its_own_space_only() {
    let gap = |after: i32, before: i32, above: bool, below: bool| {
        let para = |b: i32, a: i32, contextual: bool| {
            Block::Paragraph(mono(
                "x",
                ParaProps {
                    line_spacing: Some(LineSpacing::Exact(Twips(240))),
                    space_before: Some(Twips(b * 20)),
                    space_after: Some(Twips(a * 20)),
                    contextual_spacing: Some(contextual),
                    ..ParaProps::default()
                },
            ))
        };
        let l = lay(&Document {
            sections: vec![Section::new(vec![
                para(0, after, above),
                para(before, 0, below),
            ])],
            compat_mode: Some(15),
            ..Document::default()
        });
        let lines = &l.pages[0].lines;
        lines[1].top - lines[0].top - 12.0
    };
    for (after, before, above, below, measured) in [
        (12, 12, true, false, 0.0),
        (6, 20, true, false, 14.0),
        (20, 6, true, false, 0.0),
        (0, 12, true, false, 12.0),
        (12, 20, false, true, 12.0),
        (0, 12, false, true, 0.0),
        (12, 12, true, true, 0.0),
        (6, 20, true, true, 0.0),
        (6, 20, false, false, 20.0),
    ] {
        let ours = gap(after, before, above, below);
        assert!(
            (ours - measured).abs() < 0.05,
            "{after} {before} {above} {below}: {ours}"
        );
    }
}

/// §17.3.1.37 tab: a tab with no text after it stays on the line when it has a stop of the
/// paragraph's own, past the edge too; with only a default stop beyond the edge it wraps.
#[test]
fn a_last_tab_without_a_stop_opens_a_line() {
    let lines = |stop: i32, chars: usize, tabs: usize| {
        let mut p = mono(
            &format!("{} {}", "a".repeat(chars - 10), "a".repeat(9)),
            ParaProps {
                tabs: Some(vec![TabStop {
                    pos: Twips(stop),
                    align: TabAlign::Right,
                    leader: TabLeader::Dot,
                }]),
                ..ParaProps::default()
            },
        );
        for _ in 0..tabs {
            p.runs[0].content.push(RunContent::Tab);
        }
        let mut sec = Section::new(vec![Block::Paragraph(p)]);
        sec.page.width = Twips(11_906);
        sec.page.margin_left = Twips(1701);
        sec.page.margin_right = Twips(1134);
        lay(&Document {
            sections: vec![sec],
            compat_mode: Some(15),
            ..Document::default()
        })
        .pages[0]
            .lines
            .len()
    };
    for (stop, chars, tabs, measured) in [
        (9070, 75, 1, 1),
        (9200, 75, 1, 1),
        (8900, 74, 1, 1),
        (8900, 75, 1, 2),
        (7200, 70, 1, 1),
        (7200, 74, 1, 2),
        (9070, 60, 2, 2),
    ] {
        assert_eq!(lines(stop, chars, tabs), measured, "{stop} {chars} {tabs}");
    }
}

/// A square-wrapped picture `x` pt from the column, `w` pt wide and 40 pt tall, 9 pt clear.
fn picture(x: i64, w: i64) -> RunContent {
    let pt = |v: i64| Emu(v * 12_700);
    RunContent::Image(Box::new(Image {
        label: None,
        media: "/word/media/image1.png".into(),
        width: pt(w),
        height: pt(40),
        anchor: Some(Anchor {
            h_relative: "column".into(),
            v_relative: "paragraph".into(),
            x: pt(x),
            y: Emu(0),
            wrap: Wrap::Square,
            wrap_text: WrapText::BothSides,
            dist: [Emu(0), Emu(0), pt(9), pt(9)],
            ..Anchor::default()
        }),
        crop: None,
        rotation: 0,
        description: String::new(),
        shape: None,
        format: None,
        src: None,
        ole: None,
    }))
}

/// §17.3.1.12 ind beside a square-wrapped picture (§20.4.2.17): where the first and the
/// second line start, from the column's edge, and the characters of 6 pt each part holds.
#[test]
fn indents_start_from_the_picture_beside_the_line() {
    type Parts = Vec<(f32, usize)>;
    let rows = |compat: u16, x: i64, w: i64, ind: [i32; 3]| -> Vec<Parts> {
        let mut p = mono(
            &"q ".repeat(110),
            ParaProps {
                indent_left: Some(Twips(ind[0] * 20)),
                indent_first_line: Some(Twips(ind[1] * 20)),
                indent_right: Some(Twips(ind[2] * 20)),
                line_spacing: Some(LineSpacing::Exact(Twips(240))),
                ..ParaProps::default()
            },
        );
        p.runs[0].content.insert(0, picture(x, w));
        let mut sec = Section::new(vec![Block::Paragraph(p)]);
        sec.page.width = Twips(11_906);
        sec.page.margin_left = Twips(1701);
        sec.page.margin_right = Twips(1134);
        let l = lay(&Document {
            sections: vec![sec],
            compat_mode: Some(compat),
            ..Document::default()
        });
        let mut rows: Vec<(f32, Parts)> = Vec::new();
        let mut end = 0.0;
        for line in &l.pages[0].lines {
            for f in &line.fragments {
                let chars = f.text.matches('q').count();
                if chars == 0 {
                    continue;
                }
                let part = ((f.x - 85.05).round(), chars);
                match rows.last_mut() {
                    Some((y, parts)) if (*y - line.top).abs() < 0.1 => match parts.last_mut() {
                        Some(p) if f.x - end < 8.0 => p.1 += chars,
                        _ => parts.push(part),
                    },
                    _ => rows.push((line.top, vec![part])),
                }
                end = f.x + f.width;
            }
        }
        rows.into_iter().take(2).map(|r| r.1).collect()
    };
    for (compat, x, w, ind, first, second) in [
        (15, -30, 60, [0, 24, 0], vec![(63.0, 33)], vec![(39.0, 35)]),
        (15, -30, 60, [0, 60, 0], vec![(99.0, 30)], vec![(39.0, 35)]),
        (
            15,
            0,
            100,
            [0, 120, 0],
            vec![(229.0, 19)],
            vec![(109.0, 29)],
        ),
        (15, -30, 60, [30, 24, 0], vec![(63.0, 33)], vec![(39.0, 35)]),
        (
            15,
            -30,
            60,
            [60, -24, 0],
            vec![(39.0, 35)],
            vec![(60.0, 33)],
        ),
        (
            14,
            -30,
            60,
            [60, -24, 0],
            vec![(75.0, 32)],
            vec![(60.0, 33)],
        ),
        (
            14,
            0,
            100,
            [130, -24, 0],
            vec![(215.0, 20)],
            vec![(130.0, 27)],
        ),
        (
            15,
            150,
            100,
            [130, 24, 0],
            vec![(283.0, 14)],
            vec![(130.0, 1), (259.0, 16)],
        ),
        (
            15,
            150,
            100,
            [130, -24, 0],
            vec![(106.0, 3), (259.0, 16)],
            vec![(130.0, 1), (259.0, 16)],
        ),
        (
            15,
            210,
            100,
            [0, 0, 124],
            vec![(0.0, 17), (319.0, 1)],
            vec![(0.0, 17), (319.0, 1)],
        ),
    ] {
        assert_eq!(
            rows(compat, x, w, ind),
            [first, second],
            "{compat} {x} {w} {ind:?}"
        );
    }
}

/// A paragraph beside a picture that has no room for its first lines there is laid out for
/// the page it moves to, not for the picture it leaves.
#[test]
fn a_paragraph_that_leaves_a_picture_takes_the_full_width() {
    let mut blocks: Vec<Block> = (0..33).map(|_| lines_of("f", 1, false)).collect();
    let Block::Paragraph(mut p) = lines_of("p", 1, false) else {
        unreachable!()
    };
    p.runs[0].content.insert(0, picture(0, 100));
    blocks.push(Block::Paragraph(p));
    blocks.push(lines_of("moved", 4, false));
    let mut sec = Section::new(blocks);
    page_35_lines(&mut sec);
    let l = lay(&Document {
        sections: vec![sec],
        compat_mode: Some(15),
        ..Document::default()
    });
    assert_eq!(l.pages.len(), 2);
    let xs: Vec<f32> = l.pages[1].lines.iter().map(|l| l.fragments[0].x).collect();
    assert_eq!(xs.len(), 4);
    assert!(xs.iter().all(|x| (x - 72.0).abs() < 0.1), "{xs:?}");
}

/// §17.3.1.33: the extra space of a line spaced by a multiple may reach into the notes
/// below the text before compatibility mode 15 (two files of 125 and 134 lines).
#[test]
fn line_spacing_may_reach_into_the_notes_of_older_files() {
    let last_on_first_page = |compat: u16| {
        let mut blocks: Vec<Block> = (0..32).map(|_| lines_of("f", 1, false)).collect();
        let Block::Paragraph(mut p) = lines_of("ref", 1, false) else {
            unreachable!()
        };
        p.runs[0].content.push(RunContent::FootnoteRef(1));
        blocks.insert(0, Block::Paragraph(p));
        blocks.push(Block::Paragraph(mono(
            "last",
            ParaProps {
                line_spacing: Some(LineSpacing::Auto(480)),
                ..ParaProps::default()
            },
        )));
        let mut sec = Section::new(blocks);
        page_35_lines(&mut sec);
        let mut d = Document {
            sections: vec![sec],
            compat_mode: Some(compat),
            ..Document::default()
        };
        let mut note = mono(
            "note",
            ParaProps {
                line_spacing: Some(LineSpacing::Exact(Twips(200))),
                ..ParaProps::default()
            },
        );
        note.runs[0].content.insert(0, RunContent::NoteMark);
        d.footnotes.insert(1, vec![Block::Paragraph(note)]);
        d.default_para.line_spacing = Some(LineSpacing::Exact(Twips(240)));
        let l = lay(&d);
        // The note stays whole on its page.
        let has = |t: &str| l.pages[0].lines.iter().any(|l| line_text(l).ends_with(t));
        assert!(has("note"), "{compat}");
        has("last")
    };
    assert!(last_on_first_page(14));
    assert!(!last_on_first_page(15));
}

/// §17.15.1.10 autoHyphenation in justified text: a longer part of the word stays when that
/// narrows the spaces by a quarter at most and by no more than half of what the shorter part
/// would widen them (960 lines measured; Times New Roman 11 pt, `spaces` before the word).
#[test]
fn a_justified_line_takes_the_longer_part_of_a_word() {
    const FILL: &str = "on the side of all in one row as we go by it to be";
    let head = |word: &str, spaces: usize, width: f32| {
        let words: Vec<&str> = FILL.split(' ').take(spaces).collect();
        let p = Paragraph::new(
            ParaProps {
                align: Some(Alignment::Justify),
                ..ParaProps::default()
            },
            vec![Run::text(
                format!("{} {word} on the row", words.join(" ")),
                RunProps {
                    font: Some("Times New Roman".into()),
                    size: Some(HalfPoints(22)),
                    ..RunProps::default()
                },
            )],
        );
        let mut sec = Section::new(vec![Block::Paragraph(p)]);
        page_35_lines(&mut sec);
        #[allow(clippy::cast_possible_truncation)]
        let twips = (width * 20.0).round() as i32;
        sec.page.margin_right = Twips(12_240 - 1440 - twips);
        let l = lay(&Document {
            sections: vec![sec],
            compat_mode: Some(15),
            hyphenation: Hyphenation {
                auto: true,
                zone: Some(Twips(20)),
                ..Hyphenation::default()
            },
            ..Document::default()
        });
        let line = line_text(&l.pages[0].lines[0]);
        line.split(' ').next_back().unwrap().to_owned()
    };
    for (word, spaces, longer, kept, moved) in [
        ("hospital", 4, 89.82, 2.65, 2.85),
        ("hospital", 7, 133.50, 2.80, 2.95),
        ("inspection", 4, 94.09, 2.70, 3.05),
        ("inspection", 7, 137.77, 4.55, 4.90),
        ("inspection", 15, 245.92, 6.40, 6.75),
    ] {
        let (long, short) = if word == "hospital" {
            ("hospi-", "hos-")
        } else {
            ("inspec-", "in-")
        };
        assert_eq!(head(word, spaces, longer - kept), long, "{word} {spaces}");
        assert_eq!(head(word, spaces, longer - moved), short, "{word} {spaces}");
    }
}

/// §17.3.1.14 keepNext on paragraphs of several lines (§17.3.1.44 widowControl on): only the
/// last two lines go with the next paragraph; before compatibility mode 15 the whole
/// paragraph, unless it would not end on the page anyway. `room` lines are left, the numbers
/// are the lines of each paragraph on the first page.
#[test]
fn a_kept_paragraph_leaves_the_lines_it_can() {
    let first = |compat: u16, room: usize, paras: &[(usize, bool)]| -> Vec<usize> {
        let mut blocks: Vec<Block> = (0..35 - room).map(|_| lines_of("f", 1, false)).collect();
        for (i, &(n, keep)) in paras.iter().enumerate() {
            blocks.push(lines_of(&format!("p{i}"), n, keep));
        }
        let mut sec = Section::new(blocks);
        page_35_lines(&mut sec);
        let l = lay(&Document {
            sections: vec![sec],
            compat_mode: Some(compat),
            ..Document::default()
        });
        let mut counts = vec![0; paras.len()];
        let mut at = None;
        for line in &l.pages[0].lines {
            let t = line_text(line);
            if let Some(i) = t.strip_prefix('p') {
                at = i.trim().parse::<usize>().ok();
            }
            if let Some(i) = at {
                counts[i] += 1;
            }
        }
        counts
    };
    for (room, paras, modern, legacy) in [
        (3, &[(8, true), (1, false)][..], [3, 0, 0], [3, 0, 0]),
        (8, &[(8, true), (1, false)], [6, 0, 0], [0, 0, 0]),
        (9, &[(8, true), (1, false)], [8, 1, 0], [8, 1, 0]),
        (9, &[(8, true), (4, false)], [6, 0, 0], [0, 0, 0]),
        (3, &[(3, true), (1, false)], [0, 0, 0], [0, 0, 0]),
        (4, &[(1, true), (8, true), (1, false)], [1, 3, 0], [1, 3, 0]),
        (5, &[(1, true), (4, true), (1, false)], [1, 2, 0], [0, 0, 0]),
        (6, &[(4, true), (4, true), (1, false)], [4, 2, 0], [4, 2, 0]),
        (5, &[(4, true), (4, true), (1, false)], [2, 0, 0], [0, 0, 0]),
        (8, &[(4, true), (4, true), (1, false)], [4, 2, 0], [0, 0, 0]),
        (6, &[(2, false), (4, true), (2, true)], [2, 2, 0], [2, 0, 0]),
    ] {
        let n = paras.len();
        assert_eq!(first(15, room, paras), modern[..n], "15: {room} {paras:?}");
        assert_eq!(first(14, room, paras), legacy[..n], "14: {room} {paras:?}");
    }
}

/// §17.3.1.14 keepNext on a paragraph with a footnote (§17.11.14) on its last line: with the
/// note it fits, the next paragraph does not. Its last two lines go there with their note;
/// before compatibility mode 15 all of it. One line more and the note itself does not fit:
/// both modes split the paragraph.
#[test]
fn a_kept_paragraph_counts_its_footnotes() {
    let kept = |compat: u16, room: usize, lines: bool| -> (usize, usize) {
        let mut blocks: Vec<Block> = (0..35 - room).map(|_| lines_of("f", 1, false)).collect();
        let mut para = lines_of("p", 4, true);
        if let Block::Paragraph(p) = &mut para {
            // Room for the reference in the last line.
            if let Some(RunContent::Text(t)) = p.runs[0].content.first_mut() {
                t.truncate(t.len() - 5);
            }
            p.runs[0].content.push(RunContent::FootnoteRef(1));
            p.props.keep_lines = lines.then_some(true);
            p.props.keep_next = (!lines).then_some(true);
        }
        blocks.push(para);
        blocks.push(lines_of("q", 1, false));
        let mut sec = Section::new(blocks);
        page_35_lines(&mut sec);
        let mut doc = Document {
            sections: vec![sec],
            compat_mode: Some(compat),
            ..Document::default()
        };
        doc.footnotes.insert(1, vec![lines_of("n", 1, false)]);
        let l = lay(&doc);
        let body = l.pages[0]
            .lines
            .iter()
            .filter(|l| matches!(l.source, LineSource::Body(_)));
        let texts: Vec<String> = body.map(line_text).collect();
        let next = usize::from(texts.last().is_some_and(|t| t.starts_with('q')));
        (texts.len() - (35 - room) - next, next)
    };
    let first = |compat, room| kept(compat, room, false);
    for (room, modern, legacy) in [
        (4, (2, 0), (0, 0)),
        (5, (2, 0), (2, 0)),
        (6, (2, 0), (0, 0)),
        (7, (4, 1), (4, 1)),
    ] {
        assert_eq!(first(15, room), modern, "15: {room}");
        assert_eq!(first(14, room), legacy, "14: {room}");
    }
    // §17.3.1.15 keepLines: the paragraph with its note, or nothing of it.
    for compat in [14, 15] {
        for (room, lines) in [(5, (0, 0)), (6, (4, 0)), (7, (4, 1))] {
            assert_eq!(
                kept(compat, room, true),
                lines,
                "{compat}: {room} lines kept"
            );
        }
    }
}

/// §17.3.1.33 line: of the last line of kept paragraphs (§17.3.1.14 keepNext, §17.3.1.15
/// keepLines) only the text must fit on the page, not the extra spacing below it (10 pt here).
#[test]
fn kept_paragraphs_may_leave_their_last_line_spacing_out() {
    let first = |compat: u16, room: i32, paras: &[(usize, bool, bool)]| -> usize {
        let mut blocks = vec![lines_of("f", 1, false)];
        let Block::Paragraph(p) = &mut blocks[0] else {
            unreachable!()
        };
        p.props.line_spacing = Some(LineSpacing::Exact(Twips((700 - room) * 20)));
        for &(n, next, lines) in paras {
            let mut b = lines_of("k", n, next);
            if let Block::Paragraph(p) = &mut b {
                p.props.line_spacing = Some(LineSpacing::Auto(480));
                p.props.keep_lines = lines.then_some(true);
            }
            blocks.push(b);
        }
        let mut sec = Section::new(blocks);
        page_35_lines(&mut sec);
        let l = lay(&Document {
            sections: vec![sec],
            compat_mode: Some(compat),
            ..Document::default()
        });
        l.pages[0].lines.len() - 1
    };
    // Courier New 10 pt: text 11.33 pt high, lines 22.66 pt apart.
    for compat in [15, 14] {
        for (paras, n) in [
            (&[(1, true, false), (2, false, false)][..], 3),
            (&[(1, true, false), (1, false, false)], 2),
            (&[(3, false, true)], 3),
            (&[(1, true, false), (3, false, true)], 4),
        ] {
            let text = 22.66 * n as f32 - 11.33;
            assert_eq!(
                first(compat, text as i32 + 2, paras),
                n,
                "{compat} {paras:?}"
            );
            assert_eq!(
                first(compat, text as i32 - 1, paras),
                0,
                "{compat} {paras:?}"
            );
        }
    }
}

/// §20.4.2.3 anchor `layoutInCell` off: before compatibility mode 15 the object counts from the
/// column and the rows that meet it go below it, the ones above its own too. From mode 15 on
/// it is in the cell whatever the attribute says, not above its top (measured, 112 tables per
/// mode). A line of 20 pt stands above the table, its rows are 20 pt high.
#[test]
fn an_object_outside_its_cell_pushes_the_rows() {
    // Tops of the rows, the object, and where the line above the table starts.
    let all = |compat: u16, at: usize, y: i64| -> (Vec<f32>, (f32, f32), f32) {
        let mut rows = vec![
            row("a", [&[false], &[false]]),
            row("b", [&[false], &[false]]),
        ];
        let mut object = picture(10, 60);
        if let RunContent::Image(i) = &mut object {
            let a = i.anchor.as_mut().unwrap();
            a.y = Emu(y * 12_700);
            a.dist = [Emu(0); 4];
            a.flags.out_of_cell = true;
        }
        let Block::Paragraph(p) = &mut rows[at].cells[1].blocks[0] else {
            unreachable!()
        };
        p.runs[0].content.insert(0, object);
        let table = Table {
            rows,
            grid: vec![Twips(4000), Twips(4000)],
            ..Table::default()
        };
        let mut sec = Section::new(vec![lines_of("t", 1, false), Block::Table(table)]);
        page_35_lines(&mut sec);
        let l = lay(&Document {
            sections: vec![sec],
            compat_mode: Some(compat),
            ..Document::default()
        });
        let first = l.pages[0].lines[0].top;
        let mut out: Vec<f32> = Vec::new();
        for line in &l.pages[0].lines[1..] {
            let top = (line.top - first).round();
            if !line_text(line).trim().is_empty() && !out.contains(&top) {
                out.push(top);
            }
        }
        let object = l.pages[0].items.iter().find_map(|i| match i {
            PageItem::Image { x, y, .. } => Some(((x - 72.0).round(), (y - first).round())),
            _ => None,
        });
        let start = l.pages[0].lines[0].fragments.iter().map(|f| f.x);
        (out, object.unwrap(), start.fold(f32::MAX, f32::min))
    };
    let tops = |compat, at, y| {
        let (rows, object, _) = all(compat, at, y);
        (rows, object)
    };
    assert_eq!(tops(14, 0, 0), (vec![60.0, 80.0], (10.0, 20.0)));
    assert_eq!(tops(14, 1, -10), (vec![70.0, 90.0], (10.0, 30.0)));
    assert_eq!(tops(14, 0, 50), (vec![20.0, 40.0], (10.0, 70.0)));
    // It reaches over the line above the table, which flows around it.
    assert_eq!(tops(14, 0, -30), (vec![30.0, 50.0], (10.0, -10.0)));
    assert!(all(14, 0, -30).2 > all(14, 0, 50).2 + 30.0);
    assert_eq!(tops(15, 1, -10).1 .1, 40.0);
}
