//! Review display modes: inline marks filtered per reviewer, change bars and
//! balloons in the markup area (ECMA-376 Part 1, §17.13.4 comments, §17.13.5
//! tracked changes).
// Integration tests may unwrap.
#![allow(clippy::unwrap_used)]

use bo_layout::{
    layout_document_with, page_markup, LayoutCache, LayoutDocument, LayoutOptions, Mark,
    MarkFilter, MarkKind, MarkupStyle, RevisionView, BALLOON_GAP,
};
use bo_model::{
    Block, Color, Document, HalfPoints, ParaProps, Paragraph, RevMark, RevisionInfo, Run, RunProps,
    Section, Underline,
};
use bo_text::FontManager;

fn fonts() -> FontManager {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let mut fm = FontManager::new();
    fm.add_fonts_from_dir(&dir);
    fm
}

fn rev(id: i32, author: &str) -> RevMark {
    RevMark {
        info: RevisionInfo {
            id,
            author: author.into(),
            date: None,
        },
        moved: false,
    }
}

/// "Giữ " + "chèn" (inserted by An) + "xoá" (deleted by Bình), then `extra` plain
/// paragraphs.
fn tracked(extra: usize) -> Document {
    let mut blocks = vec![Block::Paragraph(Paragraph::new(
        ParaProps::default(),
        vec![
            Run::text("Giữ ", RunProps::default()),
            Run::text(
                "chèn",
                RunProps {
                    ins: Some(rev(1, "An")),
                    ..Default::default()
                },
            ),
            Run::text(
                "xoá",
                RunProps {
                    del: Some(rev(2, "Bình")),
                    ..Default::default()
                },
            ),
        ],
    ))];
    for i in 0..extra {
        blocks.push(Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![Run::text(format!("Đoạn {i}"), RunProps::default())],
        )));
    }
    Document {
        default_run: RunProps {
            font: Some("Times New Roman".into()),
            size: Some(HalfPoints(26)),
            ..Default::default()
        },
        sections: vec![Section::new(blocks)],
        ..Default::default()
    }
}

fn lay(d: &Document, view: RevisionView, marks: MarkFilter) -> LayoutDocument {
    layout_document_with(
        d,
        &mut fonts(),
        &mut LayoutCache::new(),
        LayoutOptions {
            view,
            marks,
            ..LayoutOptions::default()
        },
    )
    .unwrap()
}

#[test]
fn display_modes_show_the_original_or_the_accepted_text() {
    let d = tracked(0);
    // All markup: both sides of the changes.
    assert_eq!(
        lay(&d, RevisionView::Markup, MarkFilter::default()).page_text(0),
        "Giữ chènxoá"
    );
    // Simple markup and no markup lay out the accepted text.
    assert_eq!(
        lay(&d, RevisionView::Final, MarkFilter::default()).page_text(0),
        "Giữ chèn"
    );
    // Original: every change rejected.
    assert_eq!(
        lay(&d, RevisionView::Original, MarkFilter::default()).page_text(0),
        "Giữ xoá"
    );
}

#[test]
fn markup_filter_hides_reviewers_and_moves_deletions_to_balloons() {
    let d = tracked(0);
    // Bình hidden: the deletion is shown as accepted, An's insertion still marked.
    let mut f = MarkFilter::default();
    f.hide_reviewers(["Bình"]);
    let l = lay(&d, RevisionView::Markup, f);
    assert_eq!(l.page_text(0), "Giữ chèn");
    let ins = l.pages[0].lines[0]
        .fragments
        .iter()
        .find(|f| f.text.contains("chèn"))
        .unwrap();
    assert_eq!(ins.underline, Underline::Single);
    // Insertions and deletions off: the accepted text without any mark.
    let l = lay(
        &d,
        RevisionView::Markup,
        MarkFilter {
            hide_ins_del: true,
            ..MarkFilter::default()
        },
    );
    assert_eq!(l.page_text(0), "Giữ chèn");
    assert!(l.pages[0].lines[0]
        .fragments
        .iter()
        .all(|f| f.underline == Underline::None && !f.strike));
    // Deletions in balloons: removed from the line, insertion still underlined.
    let l = lay(
        &d,
        RevisionView::Markup,
        MarkFilter {
            deletions_in_balloons: true,
            ..MarkFilter::default()
        },
    );
    assert_eq!(l.page_text(0), "Giữ chèn");
}

fn mark(id: i32, kind: MarkKind, start: (u32, u32), end: (u32, u32), text: &str) -> Mark {
    Mark {
        color: None,
        cell: false,
        id,
        kind,
        start,
        end,
        author: "An".into(),
        date: None,
        text: text.into(),
        done: false,
        balloon: kind == MarkKind::Comment,
    }
}

#[test]
fn markup_area_bars_and_balloons() {
    let d = tracked(3);
    let l = lay(&d, RevisionView::Markup, MarkFilter::default());
    let page_w = l.pages[0].width;
    let marks = vec![
        mark(1, MarkKind::Insert, (0, 7), (0, 13), "chèn"),
        mark(7, MarkKind::Comment, (2, 0), (2, 6), "Xem lại đoạn này"),
    ];
    let style = MarkupStyle {
        area_width: 180.0,
        bar_color: Some(Color { r: 0, g: 0, b: 0 }),
        icons: false,
        bars_right: false,
    };
    let pm = page_markup(&l, &marks, &style);
    assert_eq!(pm.len(), l.pages.len());
    let p0 = &pm[0];
    assert!((p0.width - 180.0).abs() < 0.01);
    // One change bar, beside the first paragraph's line, left of the text.
    assert_eq!(p0.bars.len(), 1);
    let first = &l.pages[0].lines[0];
    assert!((p0.bars[0].top - first.top).abs() < 0.01);
    assert!(p0.bars[0].x < first.carets.first().unwrap().1);
    // One balloon (the comment) in the markup area, anchored on the third line.
    assert_eq!(p0.balloons.len(), 1);
    let b = &p0.balloons[0];
    assert_eq!((b.id, b.kind), (7, MarkKind::Comment));
    assert!(b.x >= page_w && b.x + b.w <= page_w + 180.0);
    let third = l.lines_of(2).next().unwrap().1;
    assert!((b.anchor_y - (third.baseline + 2.0)).abs() < 0.01);
    // No area, no balloons; no bar colour, no bars.
    let none = page_markup(
        &l,
        &marks,
        &MarkupStyle {
            area_width: 0.0,
            bar_color: None,
            icons: false,
            bars_right: false,
        },
    );
    assert!(none[0].is_empty());
}

#[test]
fn balloons_on_one_line_are_stacked_without_overlap() {
    let d = tracked(0);
    let l = lay(&d, RevisionView::Markup, MarkFilter::default());
    let long = "Một nhận xét khá dài cần nhiều dòng trong bóng chú thích ở lề phải";
    let marks: Vec<Mark> = (0..6)
        .map(|i| mark(i, MarkKind::Comment, (0, 0), (0, 4), long))
        .collect();
    let pm = page_markup(
        &l,
        &marks,
        &MarkupStyle {
            area_width: 180.0,
            bar_color: None,
            icons: false,
            bars_right: false,
        },
    );
    let b = &pm[0].balloons;
    assert_eq!(b.len(), 6);
    for w in b.windows(2) {
        assert!(w[0].y + w[0].h + BALLOON_GAP <= w[1].y + 0.01, "{w:?}");
    }
    // Collapsed into icons (simple markup): small squares beside the page, stacked too.
    let icons = page_markup(
        &l,
        &marks,
        &MarkupStyle {
            area_width: 24.0,
            bar_color: Some(Color { r: 200, g: 0, b: 0 }),
            icons: true,
            bars_right: false,
        },
    );
    let i = &icons[0].balloons;
    assert!(i.iter().all(|b| b.icon && b.w <= 24.0));
    for w in i.windows(2) {
        assert!(w[0].y + w[0].h <= w[1].y);
    }
    // Comments never draw change bars.
    assert_eq!(icons[0].bars.len(), 0);
}

fn frag<'a>(l: &'a LayoutDocument, text: &str) -> &'a bo_layout::Fragment {
    l.pages[0].lines[0]
        .fragments
        .iter()
        .find(|f| f.text.contains(text))
        .unwrap()
}

#[test]
fn advanced_options_bold_italic_moves_and_formatting_marks() {
    let mut d = tracked(0);
    let plain = lay(&d, RevisionView::Markup, MarkFilter::default());
    let regular = frag(&plain, "Giữ").face;
    // Insertions bold, deletions italic: other faces, no underline / strikethrough.
    let l = lay(
        &d,
        RevisionView::Markup,
        MarkFilter {
            ins_mark: 5,
            del_mark: 7,
            ..MarkFilter::default()
        },
    );
    let (ins, del) = (frag(&l, "chèn"), frag(&l, "xoá"));
    assert_ne!(ins.face, regular);
    assert_ne!(del.face, regular);
    assert_ne!(ins.face, del.face);
    assert_eq!(ins.underline, Underline::None);
    assert!(!del.strike && !del.double_strike);
    // Caret / hash: the deleted text shows as one symbol in the deletion colour.
    let l = lay(
        &d,
        RevisionView::Markup,
        MarkFilter {
            del_mark: 8,
            ..MarkFilter::default()
        },
    );
    assert_eq!(l.page_text(0), "Giữ chèn^");
    let l = lay(
        &d,
        RevisionView::Markup,
        MarkFilter {
            del_mark: 9,
            ..MarkFilter::default()
        },
    );
    assert_eq!(l.page_text(0), "Giữ chèn#");
    // Moves: double strikethrough / underline in the move colour, or (moves not tracked)
    // the insertion / deletion marks.
    if let Block::Paragraph(p) = &mut d.sections[0].blocks[0] {
        for r in &mut p.runs {
            for m in [r.props.ins.as_mut(), r.props.del.as_mut()]
                .into_iter()
                .flatten()
            {
                m.moved = true;
            }
        }
    }
    let green = Color::from_hex("00B050").unwrap();
    let l = lay(
        &d,
        RevisionView::Markup,
        MarkFilter {
            move_to_color: Some(green),
            ..MarkFilter::default()
        },
    );
    assert_eq!(frag(&l, "chèn").underline, Underline::Double);
    assert_eq!(frag(&l, "chèn").color, green);
    assert!(frag(&l, "xoá").double_strike);
    let l = lay(
        &d,
        RevisionView::Markup,
        MarkFilter {
            no_moves: true,
            ..MarkFilter::default()
        },
    );
    assert_eq!(frag(&l, "chèn").underline, Underline::Single);
    assert!(frag(&l, "xoá").strike);
    // Formatting changes (rPrChange): unmarked by default, underlined in red when asked.
    let mut d = tracked(0);
    if let Block::Paragraph(p) = &mut d.sections[0].blocks[0] {
        p.runs[0].props.bold = Some(true);
        p.runs[0].props.change = Some(Box::new(bo_model::RunPropsChange {
            info: rev(3, "An").info,
            old: RunProps::default(),
        }));
    }
    let l = lay(&d, RevisionView::Markup, MarkFilter::default());
    assert_eq!(frag(&l, "Giữ").underline, Underline::None);
    let red = Color::from_hex("FF0000").unwrap();
    let l = lay(
        &d,
        RevisionView::Markup,
        MarkFilter {
            fmt_mark: 3,
            fmt_color: Some(red),
            ..MarkFilter::default()
        },
    );
    assert_eq!(frag(&l, "Giữ").underline, Underline::Single);
    assert_eq!(frag(&l, "Giữ").color, red);
}

#[test]
fn change_bars_on_the_right() {
    let d = tracked(0);
    let l = lay(&d, RevisionView::Markup, MarkFilter::default());
    let marks = vec![mark(1, MarkKind::Insert, (0, 7), (0, 13), "chèn")];
    let style = |right| MarkupStyle {
        area_width: 0.0,
        bar_color: Some(Color::BLACK),
        icons: false,
        bars_right: right,
    };
    let left = page_markup(&l, &marks, &style(false))[0].bars[0].x;
    let right = page_markup(&l, &marks, &style(true))[0].bars[0].x;
    // Left of the text / right of the (short) line, inside the page.
    assert!(left > 4.0 && left + 60.0 < right, "{left} {right}");
    assert!(right < l.pages[0].width, "{right}");
}

/// Layout round 12: below the last line of a paragraph with nothing after it on the page
/// (end of document, page foot), the bar runs on by the paragraph's space after, up to
/// the bottom margin (reference PDF with markup: 12 pt after → bar 12 pt below the line).
#[test]
fn change_bar_runs_on_by_space_after_at_the_end() {
    use bo_model::Twips;
    let para = |after: i32, text: &str, ins: bool| {
        Block::Paragraph(Paragraph::new(
            ParaProps {
                space_after: Some(Twips(after * 20)),
                ..ParaProps::default()
            },
            vec![Run::text(
                text,
                RunProps {
                    ins: ins.then(|| rev(1, "An")),
                    ..Default::default()
                },
            )],
        ))
    };
    let style = MarkupStyle {
        area_width: 0.0,
        bar_color: Some(Color::BLACK),
        icons: false,
        bars_right: false,
    };
    for after in [0i32, 12, 24] {
        let d = Document {
            sections: vec![Section::new(vec![
                para(after, "Một", false),
                para(after, "Hai", true),
            ])],
            ..Default::default()
        };
        let l = lay(&d, RevisionView::Markup, MarkFilter::default());
        let marks = vec![mark(1, MarkKind::Insert, (1, 0), (1, 3), "Hai")];
        let line = &l.pages[0].lines[1];
        let bottom = line.top + line.height;
        let plain = page_markup(&l, &marks, &style)[0].bars[0].bottom;
        assert!((plain - bottom).abs() < 0.01, "{after}: {plain} {bottom}");
        let bar = &bo_layout::page_markup_doc(&d, &l, &marks, &style)[0].bars[0];
        assert!((bar.top - line.top).abs() < 0.01);
        assert!(
            (bar.bottom - (bottom + after as f32)).abs() < 0.01,
            "{after}: {} {bottom}",
            bar.bottom
        );
    }
}
