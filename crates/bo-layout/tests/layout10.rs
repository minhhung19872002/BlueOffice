//! Layout round 10 (docs/ui/REPORT.md "Dàn trang vòng 10"): paragraph frames from
//! styles (ECMA-376 Part 1, §17.3.1.11 framePr in `w:style/w:pPr`, §17.7.4.3 basedOn)
//! and table cell highlighting of tracked cell changes (§17.13.5.4 cellIns,
//! §17.13.5.3 cellDel, §17.13.5.6 cellMerge), measured on the reference word processor.
// Integration tests may unwrap.
#![allow(clippy::unwrap_used)]

use bo_layout::{
    layout_document_with, LayoutCache, LayoutDocument, LayoutOptions, Line, LineSource, MarkFilter,
    PageItem, RevisionView, CELL_HIGHLIGHT,
};
use bo_model::{
    Block, CellMerge, Color, Document, FloatingFrame, HalfPoints, LineSpacing, PageSetup,
    ParaProps, Paragraph, RevMark, RevisionInfo, Run, RunContent, RunProps, Section, Style,
    StyleKind, Twips, VMerge,
};
use bo_text::FontManager;

fn fonts() -> FontManager {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let mut fm = FontManager::new();
    fm.add_fonts_from_dir(&dir);
    fm
}

/// US Letter, 1 inch margins: the text is 468 pt wide from x = 72.
fn letter() -> PageSetup {
    PageSetup {
        width: Twips(12_240),
        height: Twips(15_840),
        margin_top: Twips(1440),
        margin_bottom: Twips(1440),
        margin_left: Twips(1440),
        margin_right: Twips(1440),
        header: Twips(720),
        footer: Twips(720),
    }
}

fn props() -> ParaProps {
    ParaProps {
        space_before: Some(Twips(0)),
        space_after: Some(Twips(0)),
        line_spacing: Some(LineSpacing::Auto(240)),
        ..ParaProps::default()
    }
}

fn styled(text: &str, style: &str) -> Block {
    Block::Paragraph(Paragraph::new(
        ParaProps {
            style: Some(style.into()),
            ..props()
        },
        vec![Run::text(text, RunProps::default())],
    ))
}

fn p(text: &str) -> Block {
    Block::Paragraph(Paragraph::new(
        props(),
        vec![Run::text(text, RunProps::default())],
    ))
}

const LONG: &str = "Body text runs beside the frame and wraps around it on every line. Body text runs beside the frame and wraps around it on every line. Body text runs beside the frame and wraps around it on every line. Body text runs beside the frame and wraps around it on every line.";

fn doc(blocks: Vec<Block>, styles: Vec<Style>) -> Document {
    let mut d = Document {
        default_run: RunProps {
            font: Some("Times New Roman".into()),
            size: Some(HalfPoints(24)),
            ..Default::default()
        },
        sections: vec![Section {
            page: letter(),
            ..Section::new(blocks)
        }],
        ..Default::default()
    };
    d.styles.styles.extend(styles);
    d
}

fn frame_style(id: &str, frame: Option<FloatingFrame>, based: Option<&str>) -> Style {
    let mut s = Style::new(id, id, StyleKind::Paragraph);
    s.ppr.floating_frame = frame.map(Box::new);
    s.based_on = based.map(Into::into);
    s
}

/// The reference sample frame: 1 inch square, 10 pt from the text, anchored to it.
fn square() -> FloatingFrame {
    FloatingFrame {
        width: Some(Twips(1440)),
        height: Some(Twips(1440)),
        height_rule: Some("exact".into()),
        h_space: Some(Twips(200)),
        h_anchor: Some("text".into()),
        v_anchor: Some("text".into()),
        wrap: Some("around".into()),
        ..FloatingFrame::default()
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

fn run(d: &Document) -> LayoutDocument {
    lay(d, RevisionView::Markup, MarkFilter::default())
}

fn x0(l: &Line) -> f32 {
    l.fragments.first().map_or(0.0, |f| f.x)
}

fn body(l: &LayoutDocument, para: u32) -> Vec<&Line> {
    l.pages[0]
        .lines
        .iter()
        .filter(|x| x.source == LineSource::Body(para))
        .collect()
}

/// Reference (`st/style.docx`, `based.docx`): FrameMarker at (72, 72), the body beside it
/// from x 154.2 on the first six lines.
#[test]
fn style_frame_is_laid_out_like_a_direct_frame() {
    for based in [false, true] {
        let styles = if based {
            vec![
                frame_style("FrameStyle", Some(square()), None),
                frame_style("FrameChild", None, Some("FrameStyle")),
            ]
        } else {
            vec![frame_style("FrameStyle", Some(square()), None)]
        };
        let id = if based { "FrameChild" } else { "FrameStyle" };
        let laid = run(&doc(vec![styled("FrameMarker", id), p(LONG)], styles));
        let framed = body(&laid, 0);
        let following = body(&laid, 1);
        assert!((x0(framed[0]) - 72.0).abs() < 0.1);
        assert!((framed[0].top - 72.0).abs() < 0.5);
        assert!((following[0].top - framed[0].top).abs() < 0.5, "{based}");
        for l in following.iter().take(5) {
            assert!(x0(l) > 153.5 && x0(l) < 155.0, "{based}: {}", x0(l));
        }
    }
}

/// Reference (`style2.docx`, `mixed.docx`): two paragraphs of the frame style, or one of
/// the style and one with the same direct frame, share one frame (the second 13.8 pt
/// lower, the body beside both).
#[test]
fn style_and_direct_frames_with_equal_properties_share_one_frame() {
    for mixed in [false, true] {
        let second = if mixed {
            Block::Paragraph(Paragraph::new(
                ParaProps {
                    floating_frame: Some(Box::new(square())),
                    ..props()
                },
                vec![Run::text("FrameTwo", RunProps::default())],
            ))
        } else {
            styled("FrameTwo", "FrameStyle")
        };
        let laid = run(&doc(
            vec![styled("FrameMarker", "FrameStyle"), second, p(LONG)],
            vec![frame_style("FrameStyle", Some(square()), None)],
        ));
        let first = body(&laid, 0)[0];
        let two = body(&laid, 1)[0];
        let following = body(&laid, 2);
        assert!((x0(two) - 72.0).abs() < 0.1, "{mixed}");
        assert!(
            two.top > first.top + 13.0 && two.top < first.top + 14.5,
            "{mixed}"
        );
        assert!((following[0].top - first.top).abs() < 0.5, "{mixed}");
        assert!(x0(following[1]) > 153.5, "{mixed}");
    }
}

/// Reference (`override.docx`): a direct `framePr` with only `w:w` and `w:wrap` over a
/// style frame placed at x 4320 / y 2880 on the page keeps the style's position (frame
/// 150 pt wide at 216, 144) — the direct frame overlays the style's attribute by
/// attribute.
#[test]
fn direct_frame_attributes_overlay_the_style_frame() {
    let style = FloatingFrame {
        width: Some(Twips(2000)),
        x: Some(Twips(4320)),
        y: Some(Twips(2880)),
        h_space: Some(Twips(0)),
        h_anchor: Some("page".into()),
        v_anchor: Some("page".into()),
        wrap: Some("around".into()),
        ..FloatingFrame::default()
    };
    let direct = FloatingFrame {
        width: Some(Twips(3000)),
        wrap: Some("around".into()),
        ..FloatingFrame::default()
    };
    let framed = Block::Paragraph(Paragraph::new(
        ParaProps {
            style: Some("FrameStyle".into()),
            floating_frame: Some(Box::new(direct)),
            ..props()
        },
        vec![Run::text("FrameMarker", RunProps::default())],
    ));
    let laid = run(&doc(
        vec![framed, p(LONG)],
        vec![frame_style("FrameStyle", Some(style), None)],
    ));
    let first = body(&laid, 0)[0];
    assert!((x0(first) - 216.0).abs() < 0.1, "{}", x0(first));
    assert!((first.top - 144.0).abs() < 0.5, "{}", first.top);
    // The body starts at the top margin, not below the frame.
    assert!((body(&laid, 1)[0].top - 72.0).abs() < 0.5);
}

/// Reference (`header.docx`): a page-anchored style frame in the header stands at its
/// page position (360, 18); the header text after it stays at the header distance.
#[test]
fn style_frame_in_a_header_uses_its_page_position() {
    let style = FloatingFrame {
        width: Some(Twips(2000)),
        x: Some(Twips(7200)),
        y: Some(Twips(360)),
        h_space: Some(Twips(0)),
        h_anchor: Some("page".into()),
        v_anchor: Some("page".into()),
        wrap: Some("around".into()),
        ..FloatingFrame::default()
    };
    let mut d = doc(
        vec![p(LONG)],
        vec![frame_style("FrameStyle", Some(style), None)],
    );
    d.sections[0].headers.default = Some(vec![styled("FrameMarker", "FrameStyle"), p("HeadBody")]);
    let laid = run(&d);
    let text = |l: &Line| {
        l.fragments
            .iter()
            .map(|f| f.text.as_str())
            .collect::<String>()
    };
    let lines = &laid.pages[0].lines;
    let frame = lines
        .iter()
        .find(|l| text(l).contains("FrameMarker"))
        .unwrap();
    let head = lines.iter().find(|l| text(l).contains("HeadBody")).unwrap();
    assert!((x0(frame) - 360.0).abs() < 0.1, "{}", x0(frame));
    assert!((frame.top - 18.0).abs() < 0.5, "{}", frame.top);
    assert!((x0(head) - 72.0).abs() < 0.1);
    assert!((head.top - 36.0).abs() < 0.5, "{}", head.top);
}

/// Reference (`fr/headmargin.docx`, `fr/footmargin.docx`): header / footer frames
/// anchored to the margins: `w:x` 1440 / `w:y` -360 from the margins stands at
/// (144, 54); `xAlign` center on the page with `yAlign` bottom of the margin area ends
/// at the bottom margin. The header text after it stays at the header distance.
#[test]
fn margin_anchored_header_and_footer_frames() {
    let at = FloatingFrame {
        width: Some(Twips(2000)),
        x: Some(Twips(1440)),
        y: Some(Twips(-360)),
        h_space: Some(Twips(0)),
        h_anchor: Some("margin".into()),
        v_anchor: Some("margin".into()),
        wrap: Some("around".into()),
        ..FloatingFrame::default()
    };
    let bottom = FloatingFrame {
        width: Some(Twips(2000)),
        x_align: Some("center".into()),
        y_align: Some("bottom".into()),
        h_space: Some(Twips(0)),
        h_anchor: Some("page".into()),
        v_anchor: Some("margin".into()),
        wrap: Some("around".into()),
        ..FloatingFrame::default()
    };
    let framed = |f: &FloatingFrame, text: &str| {
        Block::Paragraph(Paragraph::new(
            ParaProps {
                floating_frame: Some(Box::new(f.clone())),
                ..props()
            },
            vec![Run::text(text, RunProps::default())],
        ))
    };
    let mut d = doc(vec![p(LONG)], Vec::new());
    d.sections[0].headers.default = Some(vec![framed(&at, "HeadFrame"), p("HeadBody")]);
    d.sections[0].footers.default = Some(vec![framed(&bottom, "FootFrame"), p("FootBody")]);
    let laid = run(&d);
    let text = |l: &Line| {
        l.fragments
            .iter()
            .map(|f| f.text.as_str())
            .collect::<String>()
    };
    let find = |s: &str| {
        laid.pages[0]
            .lines
            .iter()
            .find(|l| text(l).contains(s))
            .unwrap()
    };
    assert!((x0(find("HeadFrame")) - 144.0).abs() < 0.1);
    assert!((find("HeadFrame").top - 54.0).abs() < 0.5);
    assert!((find("HeadBody").top - 36.0).abs() < 0.5);
    let foot = find("FootFrame");
    assert!((x0(foot) - (306.0 - 50.0)).abs() < 0.1, "{}", x0(foot));
    assert!((foot.top + foot.height - 720.0).abs() < 0.5, "{}", foot.top);
}

/// Reference (`fr/cellpage.docx`, `fr/cellmargin.docx`): a frame in a table cell anchored
/// to the page or the margins stays in the cell's flow, like a text-anchored one.
#[test]
fn page_anchored_frame_in_a_cell_stays_in_the_flow() {
    for anchor in ["page", "margin"] {
        let frame = Block::Paragraph(Paragraph::new(
            ParaProps {
                floating_frame: Some(Box::new(FloatingFrame {
                    width: Some(Twips(2000)),
                    x: Some(Twips(4320)),
                    y: Some(Twips(2880)),
                    h_anchor: Some(anchor.into()),
                    v_anchor: Some(anchor.into()),
                    wrap: Some("around".into()),
                    ..FloatingFrame::default()
                })),
                ..props()
            },
            vec![Run::text("FrameMarker", RunProps::default())],
        ));
        let mut table = bo_model::Table::simple(1, 1, Twips(6000));
        table.rows[0].cells[0].blocks = vec![p("CellBefore"), frame, p("Body")];
        let laid = run(&doc(vec![Block::Table(table)], Vec::new()));
        let before = body(&laid, 0)[0];
        let framed = body(&laid, 1)[0];
        let after = body(&laid, 2)[0];
        assert!((x0(framed) - x0(before)).abs() < 0.1, "{anchor}");
        assert!(framed.top >= before.top + before.height - 0.1, "{anchor}");
        assert!(after.top >= framed.top + framed.height - 0.1, "{anchor}");
    }
}

/// Reference (`fr/borders.docx`): two paragraphs of a frame style with a box border
/// and a between border share one box with the between line where they meet; the
/// second stands 16.7 pt below the first at 13.8 pt lines (no bottom / top border room
/// between them).
#[test]
fn bordered_paragraphs_of_one_frame_share_a_box_with_a_between_line() {
    let line = |sz: u32, color: &str| {
        let mut b = bo_model::Border::single(sz);
        b.space = 1;
        b.color = Color::from_hex(color);
        Some(b)
    };
    let mut style = frame_style(
        "FrameStyle",
        Some(FloatingFrame {
            width: Some(Twips(2400)),
            h_space: Some(Twips(200)),
            h_anchor: Some("text".into()),
            v_anchor: Some("text".into()),
            wrap: Some("around".into()),
            ..FloatingFrame::default()
        }),
        None,
    );
    style.ppr.borders = Some(bo_model::Borders {
        top: line(12, "C00000"),
        left: line(12, "C00000"),
        bottom: line(12, "C00000"),
        right: line(12, "C00000"),
        inside_h: line(6, "0070C0"),
        inside_v: None,
    });
    let laid = run(&doc(
        vec![
            styled("FrameMarker", "FrameStyle"),
            styled("FrameTwo", "FrameStyle"),
            p(LONG),
        ],
        vec![style],
    ));
    let first = body(&laid, 0)[0];
    let two = body(&laid, 1)[0];
    let gap = two.top - first.top;
    assert!((gap - 16.7).abs() < 0.7, "{gap}");
    let blue = Color::from_hex("0070C0").unwrap();
    let between = laid.pages[0].items.iter().filter(|i| {
        matches!(i, PageItem::Rule { color, y1, y2, .. }
            if *color == blue && (y1 - y2).abs() < 0.01 && *y1 > first.top && *y1 < two.top + 0.5)
    });
    assert_eq!(between.count(), 1);
}

/// Reference (`fr/picframe20.docx`, `picframey.docx`): a floating picture anchored in a
/// frame paragraph with offsets 20 / 20 pt from the column and the paragraph stands at
/// (92, 20) — from the frame's `w:y` taken from the page top — or at (92, 92) with
/// `w:y` 1440; the frame's text does not wrap around it.
#[test]
fn floating_picture_in_a_frame_is_placed_from_the_frame_y() {
    for (y_attr, expected_y) in [(None, 20.0), (Some(Twips(1440)), 92.0)] {
        let emu = |pt: f32| bo_model::Emu((pt * 12_700.0) as i64);
        let picture = RunContent::Image(Box::new(bo_model::Image {
            label: None,
            media: "/word/media/p.png".into(),
            width: emu(30.0),
            height: emu(30.0),
            anchor: Some(bo_model::Anchor {
                h_relative: "column".into(),
                v_relative: "paragraph".into(),
                x: emu(20.0),
                y: emu(20.0),
                wrap: bo_model::Wrap::Square,
                ..bo_model::Anchor::default()
            }),
            crop: None,
            rotation: 0,
            description: String::new(),
            shape: None,
            format: None,
            src: None,
            ole: None,
        }));
        let framed = Block::Paragraph(Paragraph::new(
            ParaProps {
                floating_frame: Some(Box::new(FloatingFrame {
                    width: Some(Twips(3600)),
                    y: y_attr,
                    h_space: Some(Twips(200)),
                    h_anchor: Some("text".into()),
                    v_anchor: Some("text".into()),
                    wrap: Some("around".into()),
                    ..FloatingFrame::default()
                })),
                ..props()
            },
            vec![
                Run::text(
                    "FrameMarker frame text wraps around the picture",
                    RunProps::default(),
                ),
                Run {
                    props: RunProps::default(),
                    content: vec![picture],
                },
            ],
        ));
        let laid = run(&doc(vec![framed, p(LONG)], Vec::new()));
        let (x, y) = laid.pages[0]
            .items
            .iter()
            .find_map(|i| match i {
                PageItem::Image { x, y, .. } => Some((*x, *y)),
                _ => None,
            })
            .unwrap();
        assert!((x - 92.0).abs() < 0.1, "{x}");
        assert!((y - expected_y).abs() < 0.1, "{y}");
        // The frame's first line starts at the frame's left edge.
        assert!((x0(body(&laid, 0)[0]) - 72.0).abs() < 0.1);
    }
}

/// Reference (`tb/hlbody.docx`): the space a wrapped line ends with is neither
/// highlighted nor underlined; the highlight stops at the last word.
#[test]
fn wrapped_line_end_space_is_not_highlighted_or_underlined() {
    let words: Vec<String> = (1..90).map(|i| format!("w{i:02}")).collect();
    let rp = RunProps {
        highlight: Some(Color::from_hex("FFFF00").unwrap()),
        underline: Some(bo_model::Underline::Single),
        ..RunProps::default()
    };
    let para = Block::Paragraph(Paragraph::new(
        props(),
        vec![Run::text(words.join(" "), rp)],
    ));
    let laid = run(&doc(vec![para], Vec::new()));
    let lines = body(&laid, 0);
    assert!(lines.len() > 2);
    let first = lines[0];
    // The line's last fragment is its end space, not underlined; the words before it are.
    let n = first.fragments.len();
    assert!(n >= 2);
    let space = &first.fragments[n - 1];
    let words = &first.fragments[n - 2];
    assert!(space.text.trim().is_empty() && space.underline == bo_model::Underline::None);
    assert_eq!(words.underline, bo_model::Underline::Single);
    let words_end = words.x + words.width;
    let highlight_end = laid.pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            PageItem::Rect { x, y, w, .. }
                if *y >= first.top - 0.5 && *y < first.top + first.height =>
            {
                Some(x + w)
            }
            _ => None,
        })
        .fold(0.0f32, f32::max);
    assert!(
        (highlight_end - words_end).abs() < 0.01,
        "{highlight_end} {words_end}"
    );
}

fn info() -> RevisionInfo {
    RevisionInfo {
        id: 1,
        author: "Scratch".into(),
        date: None,
    }
}

/// A 1 × 5 table: inserted, deleted, merged (revised vMerge), split (only vMergeOrig)
/// and a plain cell.
fn tracked_cells() -> Document {
    let mut t = bo_model::Table::simple(1, 5, Twips(9000));
    let mark = RevMark {
        info: info(),
        moved: false,
    };
    let cells = &mut t.rows[0].cells;
    cells[0].props.ins = Some(mark.clone());
    cells[1].props.del = Some(mark);
    cells[2].props.merge = Some(Box::new(CellMerge {
        info: info(),
        v_merge: Some(VMerge::Restart),
        v_merge_orig: None,
    }));
    cells[3].props.merge = Some(Box::new(CellMerge {
        info: info(),
        v_merge: None,
        v_merge_orig: Some(VMerge::Restart),
    }));
    for (i, c) in cells.iter_mut().enumerate() {
        c.blocks = vec![p(&format!("C{i}"))];
    }
    doc(vec![Block::Table(t)], Vec::new())
}

fn fills(l: &LayoutDocument) -> Vec<(f32, Color)> {
    let mut v: Vec<(f32, Color)> = l.pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            PageItem::Rect { x, color, w, .. } if *w > 20.0 => Some((*x, *color)),
            _ => None,
        })
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}

/// Reference (`tc/cells.docx`, all markup): inserted #E1F2FA, deleted #FCE6F4, merged
/// #FEF4DE, split #FCE3D0, the whole cell filled, deleted cells not crossed out.
#[test]
fn tracked_cells_are_highlighted_by_kind() {
    let d = tracked_cells();
    let laid = run(&d);
    let got: Vec<Color> = fills(&laid).into_iter().map(|(_, c)| c).collect();
    assert_eq!(got, CELL_HIGHLIGHT.to_vec());
    let hex = |h: &str| Color::from_hex(h).unwrap();
    assert_eq!(CELL_HIGHLIGHT[0], hex("E1F2FA"));
    assert_eq!(CELL_HIGHLIGHT[3], hex("FCE3D0"));
    // No diagonal rule through the deleted cell.
    assert!(!laid.pages[0].items.iter().any(|i| matches!(
        i,
        PageItem::Rule { x1, x2, y1, y2, .. } if (x1 - x2).abs() > 1.0 && (y1 - y2).abs() > 1.0
    )));
    // Options colours replace the defaults; final / original views and a hidden reviewer
    // show plain cells.
    let marks = MarkFilter {
        cell_colors: [Some(hex("00FF00")), None, None, Some(hex("0000FF"))],
        ..MarkFilter::default()
    };
    let got: Vec<Color> = fills(&lay(&d, RevisionView::Markup, marks))
        .into_iter()
        .map(|(_, c)| c)
        .collect();
    assert_eq!(
        got,
        vec![
            hex("00FF00"),
            CELL_HIGHLIGHT[1],
            CELL_HIGHLIGHT[2],
            hex("0000FF")
        ]
    );
    assert_eq!(
        fills(&lay(&d, RevisionView::Final, MarkFilter::default())),
        []
    );
    let mut hidden = MarkFilter::default();
    hidden.hide_reviewers(["Scratch"]);
    assert_eq!(fills(&lay(&d, RevisionView::Markup, hidden)), []);
}

/// A page-anchored text box `w` × `h` pt at (`x`, `y`) of linked story 42, number `seq`
/// (the first one holds `story`), outlined 0.75 pt as the reference sample.
fn linked_box(
    seq: u16,
    (x, y, w, h): (f32, f32, f32, f32),
    rotation: i32,
    story: Option<Vec<Block>>,
) -> RunContent {
    let emu = |pt: f32| bo_model::Emu((pt * 12_700.0) as i64);
    RunContent::Image(Box::new(bo_model::Image {
        label: None,
        media: String::new(),
        width: emu(w),
        height: emu(h),
        anchor: Some(bo_model::Anchor {
            h_relative: "page".into(),
            v_relative: "page".into(),
            x: emu(x),
            y: emu(y),
            wrap: bo_model::Wrap::None,
            ..bo_model::Anchor::default()
        }),
        crop: None,
        rotation,
        description: String::new(),
        shape: Some(Box::new(bo_model::Shape {
            preset: "rect".into(),
            fill: None,
            line: Some(bo_model::ShapeLine {
                width: emu(0.75),
                color: Color { r: 0, g: 0, b: 0 },
                dash: None,
            }),
            text: story,
            text_link: Some(Box::new(bo_model::TextBoxLink { id: 42, seq })),
            insets: bo_model::Shape::INSETS,
            anchor: bo_model::TextAnchor::Top,
            ..bo_model::Shape::default()
        })),
        format: None,
        src: None,
        ole: None,
    }))
}

/// Text of the story lines standing in the linked frame at offset `at` of body
/// paragraph 0.
fn frame_lines(l: &LayoutDocument, k: usize) -> Vec<String> {
    let at = frame_at(l, k);
    l.pages[0]
        .lines
        .iter()
        .filter(|line| matches!(line.source, LineSource::TextBox { para: 0, at: a, .. } if a == at))
        .map(|line| {
            line.fragments
                .iter()
                .map(|f| f.text.as_str())
                .collect::<String>()
                .trim_end()
                .to_owned()
        })
        .collect()
}

/// Index offset of the `k`-th text box frame of body paragraph 0.
fn frame_at(l: &LayoutDocument, k: usize) -> u32 {
    let mut ats: Vec<u32> = l.pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            PageItem::Shape {
                source: LineSource::TextBox { para: 0, at, .. },
                ..
            } => Some(*at),
            _ => None,
        })
        .collect();
    ats.sort_unstable();
    ats.dedup();
    ats[k]
}

/// A linked frame: (x, y, width, height) in points and its rotation (60 000ths of a degree).
type ChainFrame = ((f32, f32, f32, f32), i32);

fn chain_doc(frames: &[ChainFrame]) -> Document {
    let words: Vec<String> = (1..=60).map(|i| format!("w{i:02}")).collect();
    let text = format!("FirstMarker {} LastMarker", words.join(" "));
    let mut story = Some(vec![p(&text)]);
    let content = frames
        .iter()
        .enumerate()
        .map(|(i, &(f, rot))| linked_box(i as u16, f, rot, story.take()))
        .collect();
    let body = Block::Paragraph(Paragraph::new(
        props(),
        vec![Run {
            props: RunProps::default(),
            content,
        }],
    ));
    doc(vec![body], Vec::new())
}

/// Reference (`tb/widths.docx`): a story poured through linked boxes 100, 300 and 180 pt
/// wide breaks its lines at each box's width.
#[test]
fn linked_story_breaks_its_lines_at_each_frame_width() {
    let laid = run(&chain_doc(&[
        ((72.0, 72.0, 100.0, 60.0), 0),
        ((72.0, 160.0, 300.0, 60.0), 0),
        ((72.0, 250.0, 180.0, 80.0), 0),
    ]));
    assert_eq!(
        frame_lines(&laid, 0),
        ["FirstMarker w01", "w02 w03 w04", "w05 w06 w07"]
    );
    assert_eq!(
        frame_lines(&laid, 1),
        [
            "w08 w09 w10 w11 w12 w13 w14 w15 w16 w17 w18 w19",
            "w20 w21 w22 w23 w24 w25 w26 w27 w28 w29 w30 w31",
            "w32 w33 w34 w35 w36 w37 w38 w39 w40 w41 w42 w43",
        ]
    );
    assert_eq!(
        frame_lines(&laid, 2),
        [
            "w44 w45 w46 w47 w48 w49 w50",
            "w51 w52 w53 w54 w55 w56 w57",
            "w58 w59 w60 LastMarker",
        ]
    );
}

/// Reference (`tb/rotated.docx`): the story goes on into a linked box rotated 30°, its
/// lines turned with that box about its centre.
#[test]
fn linked_story_continues_into_a_rotated_frame() {
    let laid = run(&chain_doc(&[
        ((72.0, 72.0, 160.0, 60.0), 0),
        ((300.0, 120.0, 160.0, 60.0), 30 * 60_000),
    ]));
    assert_eq!(
        frame_lines(&laid, 0),
        [
            "FirstMarker w01 w02 w03",
            "w04 w05 w06 w07 w08 w09",
            "w10 w11 w12 w13 w14 w15"
        ]
    );
    let second: Vec<&Line> = laid.pages[0]
        .lines
        .iter()
        .filter(|l| matches!(l.source, LineSource::TextBox { para: 0, at, .. } if at == frame_at(&laid, 1)))
        .collect();
    assert!(!second.is_empty());
    let first_text: String = second[0]
        .fragments
        .iter()
        .map(|f| f.text.as_str())
        .collect();
    assert!(first_text.starts_with("w16"), "{first_text}");
    for l in &second {
        let r = l.rotation.unwrap();
        assert!((r.degrees - 30.0).abs() < 0.01);
        assert!((r.cx - 380.0).abs() < 0.1 && (r.cy - 150.0).abs() < 0.1);
    }
}
