//! Page layout features: drop caps (ECMA-376 Part 1, §17.3.1.11 framePr), unequal
//! columns and the separator line (§17.6.4 cols, §17.6.3 col), line numbering
//! (§17.6.8 lnNumType, §17.3.1.35 suppressLineNumbers), automatic hyphenation
//! (§17.15.1.10 autoHyphenation, §17.3.1.34 suppressAutoHyphens) and vertical
//! sections (§17.6.20 textDirection).
// Integration tests may unwrap.
#![allow(clippy::unwrap_used)]

use bo_layout::{layout_document, LayoutCache, LayoutDocument, Line, LineSource, PageItem};
use bo_model::{
    Block, ColumnDef, Columns, Document, DropCap, FrameProps, HalfPoints, Hyphenation,
    LineNumbering, LineSpacing, PageSetup, ParaProps, Paragraph, Run, RunProps, Section,
    TextDirection, Twips,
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

/// Single-spaced paragraph without spacing.
fn props() -> ParaProps {
    ParaProps {
        space_before: Some(Twips(0)),
        space_after: Some(Twips(0)),
        line_spacing: Some(LineSpacing::Auto(240)),
        ..ParaProps::default()
    }
}

fn p(text: &str) -> Block {
    Block::Paragraph(Paragraph::new(
        props(),
        vec![Run::text(text, RunProps::default())],
    ))
}

fn doc(sections: Vec<Section>) -> Document {
    Document {
        default_run: RunProps {
            font: Some("Times New Roman".into()),
            size: Some(HalfPoints(24)),
            ..Default::default()
        },
        sections,
        ..Default::default()
    }
}

fn section(blocks: Vec<Block>) -> Section {
    Section {
        page: letter(),
        ..Section::new(blocks)
    }
}

fn run(d: &Document) -> LayoutDocument {
    layout_document(d, &mut fonts(), &mut LayoutCache::new()).unwrap()
}

fn text(l: &Line) -> String {
    l.fragments.iter().map(|f| f.text.as_str()).collect()
}

fn x0(l: &Line) -> f32 {
    l.fragments.first().map_or(0.0, |f| f.x)
}

fn x1(l: &Line) -> f32 {
    l.fragments
        .iter()
        .map(|f| f.x + f.width)
        .fold(f32::MIN, f32::max)
}

fn body(l: &LayoutDocument, para: u32) -> Vec<&Line> {
    l.pages[0]
        .lines
        .iter()
        .filter(|x| x.source == LineSource::Body(para))
        .collect()
}

#[test]
fn floating_paragraph_wraps_following_text_without_advancing_flow() {
    for mode in ["around", "auto", "tight", "through", "none", "notBeside"] {
        let frame = Block::Paragraph(Paragraph::new(
            ParaProps {
                floating_frame: Some(Box::new(bo_model::FloatingFrame {
                    width: Some(Twips(1440)),
                    height: Some(Twips(1440)),
                    height_rule: Some("exact".into()),
                    h_space: Some(Twips(200)),
                    wrap: Some(mode.into()),
                    ..Default::default()
                })),
                ..props()
            },
            vec![Run::text("Frame", RunProps::default())],
        ));
        let laid = run(&doc(vec![section(vec![frame, p(LONG)])]));
        let framed = body(&laid, 0);
        let following = body(&laid, 1);
        assert!(!framed.is_empty() && !following.is_empty(), "{mode}");
        assert!((x0(framed[0]) - 72.0).abs() < 0.1, "{mode}");
        match mode {
            "around" | "auto" | "tight" | "through" => {
                assert!(x0(following[0]) >= 153.9);
                assert!((following[0].top - framed[0].top).abs() < 1.0);
            }
            "none" => {
                assert!((x0(following[0]) - 72.0).abs() < 0.1);
                assert!((following[0].top - framed[0].top).abs() < 1.0);
            }
            _ => assert!(following[0].top >= framed[0].top + 71.0),
        }
    }
}

#[test]
fn floating_paragraph_uses_page_relative_offsets() {
    let frame = Block::Paragraph(Paragraph::new(
        ParaProps {
            floating_frame: Some(Box::new(bo_model::FloatingFrame {
                width: Some(Twips(1440)),
                height: Some(Twips(720)),
                height_rule: Some("exact".into()),
                h_anchor: Some("page".into()),
                v_anchor: Some("page".into()),
                x: Some(Twips(400)),
                y: Some(Twips(600)),
                ..Default::default()
            })),
            ..props()
        },
        vec![Run::text("Frame", RunProps::default())],
    ));
    let laid = run(&doc(vec![section(vec![frame, p("Body")])]));
    let framed = body(&laid, 0);
    let following = body(&laid, 1);
    assert!((x0(framed[0]) - 20.0).abs() < 0.1);
    assert!((framed[0].top - 30.0).abs() < 0.1);
    assert!((following[0].top - 72.0).abs() < 0.1);
}

#[test]
fn floating_paragraph_inside_and_outside_track_page_parity() {
    for (align, second_page, start, expected_x) in [
        ("outside", false, None, 540.0),
        ("outside", true, None, 0.0),
        ("inside", false, None, 0.0),
        ("inside", true, None, 540.0),
        ("outside", false, Some(2), 0.0),
        ("inside", false, Some(2), 540.0),
    ] {
        let frame = Block::Paragraph(Paragraph::new(
            ParaProps {
                page_break_before: Some(second_page),
                floating_frame: Some(Box::new(bo_model::FloatingFrame {
                    width: Some(Twips(1440)),
                    height: Some(Twips(1440)),
                    h_anchor: Some("page".into()),
                    x_align: Some(align.into()),
                    ..Default::default()
                })),
                ..props()
            },
            vec![Run::text("Frame", RunProps::default())],
        ));
        let blocks = if second_page {
            vec![p("Before"), frame]
        } else {
            vec![frame]
        };
        let mut sec = section(blocks);
        sec.page_number_start = start;
        let laid = run(&doc(vec![sec]));
        let page = &laid.pages[usize::from(second_page)];
        let id = u32::from(second_page);
        let line = page
            .lines
            .iter()
            .find(|line| line.source == LineSource::Body(id))
            .unwrap();
        assert!((x0(line) - expected_x).abs() < 0.1);
    }
}

#[test]
fn floating_paragraph_vertical_alignment_matches_page_margin_and_text_anchors() {
    for (anchor, align, second_page, expected_y) in [
        ("page", "inside", false, 18.0),
        ("page", "outside", false, 702.0),
        ("page", "inside", true, 702.0),
        ("page", "outside", true, 18.0),
        ("page", "top", false, 0.0),
        ("page", "bottom", false, 720.0),
        ("margin", "inside", false, 72.0),
        ("margin", "outside", false, 648.0),
        ("text", "center", false, 72.0),
        ("text", "bottom", false, 72.0),
        ("text", "outside", false, 72.0),
    ] {
        let frame = Block::Paragraph(Paragraph::new(
            ParaProps {
                page_break_before: Some(second_page),
                floating_frame: Some(Box::new(bo_model::FloatingFrame {
                    width: Some(Twips(1440)),
                    height: Some(Twips(1440)),
                    height_rule: Some("exact".into()),
                    v_anchor: Some(anchor.into()),
                    y_align: Some(align.into()),
                    ..Default::default()
                })),
                ..props()
            },
            vec![Run::text("Frame", RunProps::default())],
        ));
        let blocks = if second_page {
            vec![p("Before"), frame]
        } else {
            vec![frame]
        };
        let laid = run(&doc(vec![section(blocks)]));
        let page = &laid.pages[usize::from(second_page)];
        let line = page
            .lines
            .iter()
            .find(|line| line.source == LineSource::Body(u32::from(second_page)))
            .unwrap();
        assert!(
            (line.top - expected_y).abs() < 0.1,
            "{anchor}/{align}, second={second_page}: {}",
            line.top
        );
    }
    let frame = Block::Paragraph(Paragraph::new(
        ParaProps {
            floating_frame: Some(Box::new(bo_model::FloatingFrame {
                width: Some(Twips(1440)),
                height: Some(Twips(1440)),
                height_rule: Some("exact".into()),
                v_anchor: Some("page".into()),
                y_align: Some("outside".into()),
                ..Default::default()
            })),
            ..props()
        },
        vec![Run::text("Frame", RunProps::default())],
    ));
    let mut sec = section(vec![frame]);
    sec.page_number_start = Some(2);
    let laid = run(&doc(vec![sec]));
    assert!((body(&laid, 0)[0].top - 18.0).abs() < 0.1);
}

#[test]
fn floating_paragraph_without_width_sizes_to_its_text() {
    for width in [None, Some(Twips(0))] {
        for align in [
            None,
            Some(bo_model::Alignment::Center),
            Some(bo_model::Alignment::Right),
        ] {
            for (left, right) in [(0, 0), (400, 0), (0, 400)] {
                let frame = Block::Paragraph(Paragraph::new(
                    ParaProps {
                        align,
                        indent_left: Some(Twips(left)),
                        indent_right: Some(Twips(right)),
                        floating_frame: Some(Box::new(bo_model::FloatingFrame {
                            width,
                            height: Some(Twips(1440)),
                            height_rule: Some("exact".into()),
                            h_space: Some(Twips(200)),
                            wrap: Some("around".into()),
                            ..Default::default()
                        })),
                        ..props()
                    },
                    vec![Run::text("FrameMarker", RunProps::default())],
                ));
                let laid = run(&doc(vec![section(vec![frame, p(LONG)])]));
                let end = x1(body(&laid, 0)[0]);
                let following = x0(body(&laid, 1)[0]);
                assert!((following - end - 10.0 - right as f32 / 20.0).abs() < 0.1);
            }
        }
    }
}

#[test]
fn floating_paragraph_zero_height_uses_its_content_height() {
    let frame = Block::Paragraph(Paragraph::new(
        ParaProps {
            floating_frame: Some(Box::new(bo_model::FloatingFrame {
                width: Some(Twips(1440)),
                height: Some(Twips(0)),
                height_rule: Some("exact".into()),
                wrap: Some("notBeside".into()),
                ..Default::default()
            })),
            ..props()
        },
        vec![Run::text("Frame", RunProps::default())],
    ));
    let laid = run(&doc(vec![section(vec![frame, p("Body")])]));
    let first = body(&laid, 0)[0];
    let following = body(&laid, 1)[0];
    assert!(following.top >= first.top + first.height - 0.1);
}

#[test]
fn floating_paragraph_exact_height_keeps_overflowing_text() {
    let frame = Block::Paragraph(Paragraph::new(
        ParaProps {
            floating_frame: Some(Box::new(bo_model::FloatingFrame {
                width: Some(Twips(1440)),
                height: Some(Twips(400)),
                height_rule: Some("exact".into()),
                wrap: Some("around".into()),
                ..Default::default()
            })),
            ..props()
        },
        vec![Run::text(
            "FrameMarker word word word word word word HiddenMarker",
            RunProps::default(),
        )],
    ));
    let following = Block::Paragraph(Paragraph::new(
        props(),
        vec![Run {
            props: RunProps::default(),
            content: vec![
                bo_model::RunContent::Text("Body".into()),
                bo_model::RunContent::LineBreak,
                bo_model::RunContent::Text("Second".into()),
                bo_model::RunContent::LineBreak,
                bo_model::RunContent::Text("Third".into()),
            ],
        }],
    ));
    let laid = run(&doc(vec![section(vec![frame, following])]));
    let lines = body(&laid, 0);
    assert!(lines.len() >= 3);
    assert!(lines.last().unwrap().top > lines[0].top + 20.0);
    assert!(lines.iter().any(|line| text(line).contains("HiddenMarker")));
    let following = body(&laid, 1);
    assert!(x0(following[0]) >= 143.9);
    assert!((x0(following[2]) - 72.0).abs() < 0.1);
}

#[test]
fn floating_paragraph_exclusion_includes_its_border() {
    let mut edge = bo_model::Border::single(12);
    edge.space = 4;
    let frame = Block::Paragraph(Paragraph::new(
        ParaProps {
            floating_frame: Some(Box::new(bo_model::FloatingFrame {
                width: Some(Twips(1440)),
                height: Some(Twips(1440)),
                height_rule: Some("exact".into()),
                h_space: Some(Twips(200)),
                wrap: Some("around".into()),
                ..Default::default()
            })),
            borders: Some(bo_model::Borders {
                right: Some(edge),
                ..Default::default()
            }),
            ..props()
        },
        vec![Run::text("Frame", RunProps::default())],
    ));
    let laid = run(&doc(vec![section(vec![frame, p(LONG)])]));
    assert!(x0(body(&laid, 1)[0]) >= 160.9);
}

#[test]
fn frame_properties_inside_a_table_cell_keep_normal_paragraph_flow() {
    let frame = Block::Paragraph(Paragraph::new(
        ParaProps {
            floating_frame: Some(Box::new(bo_model::FloatingFrame {
                width: Some(Twips(1440)),
                height: Some(Twips(1440)),
                h_space: Some(Twips(200)),
                wrap: Some("around".into()),
                ..Default::default()
            })),
            ..props()
        },
        vec![Run::text("Frame", RunProps::default())],
    ));
    let mut table = bo_model::Table::simple(1, 1, Twips(6000));
    table.rows[0].cells[0].blocks = vec![frame, p("Body")];
    let laid = run(&doc(vec![section(vec![Block::Table(table)])]));
    let first = body(&laid, 0)[0];
    let following = body(&laid, 1)[0];
    assert!((x0(following) - x0(first)).abs() < 0.1);
    assert!(following.top >= first.top + first.height - 0.1);
}

#[test]
fn text_anchored_header_footer_frame_does_not_advance_story_flow() {
    for header in [true, false] {
        for mode in ["around", "none", "notBeside"] {
            let frame = Block::Paragraph(Paragraph::new(
                ParaProps {
                    floating_frame: Some(Box::new(bo_model::FloatingFrame {
                        width: Some(Twips(1440)),
                        height: Some(Twips(1440)),
                        h_space: Some(Twips(200)),
                        wrap: Some(mode.into()),
                        ..Default::default()
                    })),
                    ..props()
                },
                vec![Run::text("FrameMarker", RunProps::default())],
            ));
            let mut second = frame.clone();
            let Block::Paragraph(paragraph) = &mut second else {
                unreachable!()
            };
            paragraph.runs[0] = Run::text("FrameTwo", RunProps::default());
            let mut sec = section(vec![p("DocumentBody")]);
            if header {
                sec.headers.default = Some(vec![frame, second, p("BodyMarker")]);
            } else {
                sec.footers.default = Some(vec![frame, second, p("BodyMarker")]);
            }
            let laid = run(&doc(vec![sec]));
            let lines = &laid.pages[0].lines;
            let first = lines
                .iter()
                .find(|line| text(line).contains("FrameMarker"))
                .unwrap();
            let second = lines
                .iter()
                .find(|line| text(line).contains("FrameTwo"))
                .unwrap();
            let following = lines
                .iter()
                .find(|line| text(line).contains("BodyMarker"))
                .unwrap();
            assert!((x0(first) - x0(following)).abs() < 0.1, "{mode}");
            assert!((first.top - following.top).abs() < 0.1, "{mode}");
            assert!(second.top >= first.top + first.height - 0.1, "{mode}");
        }
    }
}

#[test]
fn header_frame_can_inherit_its_properties_from_a_style() {
    let mut style =
        bo_model::Style::new("FrameStyle", "Frame Style", bo_model::StyleKind::Paragraph);
    style.ppr.floating_frame = Some(Box::new(bo_model::FloatingFrame {
        width: Some(Twips(1440)),
        ..Default::default()
    }));
    let frame = Block::Paragraph(Paragraph::new(
        ParaProps {
            style: Some("FrameStyle".into()),
            ..props()
        },
        vec![Run::text("FrameMarker", RunProps::default())],
    ));
    let mut sec = section(vec![p("DocumentBody")]);
    sec.headers.default = Some(vec![frame, p("BodyMarker")]);
    let mut document = doc(vec![sec]);
    document.styles.styles.push(style);
    let laid = run(&document);
    let lines = &laid.pages[0].lines;
    let first = lines
        .iter()
        .find(|line| text(line).contains("FrameMarker"))
        .unwrap();
    let following = lines
        .iter()
        .find(|line| text(line).contains("BodyMarker"))
        .unwrap();
    assert!((first.top - following.top).abs() < 0.1);
}

#[test]
fn consecutive_header_frame_paragraphs_collapse_spacing() {
    let frame = bo_model::FloatingFrame {
        width: Some(Twips(1440)),
        ..Default::default()
    };
    let framed = |text: &str, before, after| {
        Block::Paragraph(Paragraph::new(
            ParaProps {
                floating_frame: Some(Box::new(frame.clone())),
                space_before: Some(Twips(before)),
                space_after: Some(Twips(after)),
                ..props()
            },
            vec![Run::text(text, RunProps::default())],
        ))
    };
    let mut sec = section(vec![p("DocumentBody")]);
    sec.headers.default = Some(vec![
        framed("FrameMarker", 0, 240),
        framed("FrameTwo", 120, 0),
        p("BodyMarker"),
    ]);
    let laid = run(&doc(vec![sec]));
    let lines = &laid.pages[0].lines;
    let first = lines
        .iter()
        .find(|line| text(line).contains("FrameMarker"))
        .unwrap();
    let second = lines
        .iter()
        .find(|line| text(line).contains("FrameTwo"))
        .unwrap();
    assert!((second.top - first.top - first.height - 12.0).abs() < 0.1);
}

#[test]
fn editing_a_header_frame_matches_a_full_layout() {
    let frame = Block::Paragraph(Paragraph::new(
        ParaProps {
            floating_frame: Some(Box::new(bo_model::FloatingFrame {
                width: Some(Twips(1440)),
                ..Default::default()
            })),
            ..props()
        },
        vec![Run::text("FrameMarker", RunProps::default())],
    ));
    let mut sec = section(vec![p("DocumentBody")]);
    sec.headers.default = Some(vec![frame, p("BodyMarker")]);
    let mut document = doc(vec![sec]);
    let mut font_manager = fonts();
    let mut cache = LayoutCache::new();
    let mut incremental = bo_layout::IncrementalLayout::new();
    let options = bo_layout::LayoutOptions::default();
    incremental
        .update(
            &document,
            &mut font_manager,
            &mut cache,
            options,
            &bo_model::change::BlockChanges::everything(),
        )
        .unwrap();
    let header = document.sections[0].headers.default.as_mut().unwrap();
    let Block::Paragraph(paragraph) = &mut header[0] else {
        unreachable!()
    };
    paragraph.runs[0] = Run::text("Changed frame text", RunProps::default());
    let mut changes = bo_model::change::BlockChanges::default();
    changes.mark_headers(0);
    incremental
        .update(&document, &mut font_manager, &mut cache, options, &changes)
        .unwrap();
    let full = bo_layout::layout_document_with(
        &document,
        &mut font_manager,
        &mut LayoutCache::new(),
        options,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_string(incremental.document()).unwrap(),
        serde_json::to_string(&full).unwrap()
    );
}

#[test]
fn text_anchored_header_frame_centers_horizontally_and_ignores_vertical_alignment() {
    let frame = Block::Paragraph(Paragraph::new(
        ParaProps {
            floating_frame: Some(Box::new(bo_model::FloatingFrame {
                width: Some(Twips(1440)),
                height: Some(Twips(1440)),
                x_align: Some("center".into()),
                y_align: Some("center".into()),
                y: Some(Twips(200)),
                ..Default::default()
            })),
            ..props()
        },
        vec![Run::text("FrameMarker", RunProps::default())],
    ));
    let mut sec = section(vec![p("DocumentBody")]);
    sec.headers.default = Some(vec![frame, p("BodyMarker")]);
    let laid = run(&doc(vec![sec]));
    let lines = &laid.pages[0].lines;
    let first = lines
        .iter()
        .find(|line| text(line).contains("FrameMarker"))
        .unwrap();
    let following = lines
        .iter()
        .find(|line| text(line).contains("BodyMarker"))
        .unwrap();
    assert!((x0(first) - 270.0).abs() < 0.1);
    assert!((first.top - following.top).abs() < 0.1);
}

#[test]
fn auto_width_header_frame_uses_content_for_one_paragraph_and_text_width_for_groups() {
    let frame = bo_model::FloatingFrame {
        x_align: Some("center".into()),
        ..Default::default()
    };
    let framed = |text: &str| {
        Block::Paragraph(Paragraph::new(
            ParaProps {
                floating_frame: Some(Box::new(frame.clone())),
                ..props()
            },
            vec![Run::text(text, RunProps::default())],
        ))
    };
    for grouped in [false, true] {
        let mut sec = section(vec![p("DocumentBody")]);
        let mut header = vec![framed("FrameMarker")];
        if grouped {
            header.push(framed("Two"));
        }
        header.push(p("BodyMarker"));
        sec.headers.default = Some(header);
        let laid = run(&doc(vec![sec]));
        let lines = &laid.pages[0].lines;
        let first = lines
            .iter()
            .find(|line| text(line).contains("FrameMarker"))
            .unwrap();
        let following = lines
            .iter()
            .find(|line| text(line).contains("BodyMarker"))
            .unwrap();
        if grouped {
            let second = lines
                .iter()
                .find(|line| text(line).contains("Two"))
                .unwrap();
            assert!((x0(first) - 72.0).abs() < 0.1);
            assert!((x0(first) - x0(second)).abs() < 0.1);
        } else {
            assert!(((x0(first) - 72.0) * 2.0 + x1(first) - x0(first) - 468.0).abs() < 0.1);
        }
        assert!((following.top - first.top).abs() < 0.1);
    }
}

#[test]
fn text_anchored_header_frame_honors_offsets_without_moving_following_text() {
    let frame = Block::Paragraph(Paragraph::new(
        ParaProps {
            floating_frame: Some(Box::new(bo_model::FloatingFrame {
                width: Some(Twips(1440)),
                x: Some(Twips(400)),
                y: Some(Twips(400)),
                ..Default::default()
            })),
            ..props()
        },
        vec![Run::text("FrameMarker", RunProps::default())],
    ));
    let mut sec = section(vec![p("DocumentBody")]);
    sec.headers.default = Some(vec![frame, p("BodyMarker")]);
    let laid = run(&doc(vec![sec]));
    let lines = &laid.pages[0].lines;
    let first = lines
        .iter()
        .find(|line| text(line).contains("FrameMarker"))
        .unwrap();
    let following = lines
        .iter()
        .find(|line| text(line).contains("BodyMarker"))
        .unwrap();
    assert!((x0(first) - x0(following) - 20.0).abs() < 0.1);
    assert!((first.top - following.top - 20.0).abs() < 0.1);
}

#[test]
fn floating_paragraph_requires_one_inch_beside_it() {
    // The Letter page has a 468 pt text column. These frames leave 71.5 and 72 pt.
    for (width, beside) in [(7930, false), (7920, true)] {
        let frame = Block::Paragraph(Paragraph::new(
            ParaProps {
                floating_frame: Some(Box::new(bo_model::FloatingFrame {
                    width: Some(Twips(width)),
                    height: Some(Twips(1440)),
                    height_rule: Some("exact".into()),
                    wrap: Some("around".into()),
                    ..Default::default()
                })),
                ..props()
            },
            vec![Run::text("Frame", RunProps::default())],
        ));
        let laid = run(&doc(vec![section(vec![frame, p("Body")])]));
        let first = body(&laid, 0)[0];
        let following = body(&laid, 1)[0];
        if beside {
            assert!((following.top - first.top).abs() < 1.0);
        } else {
            assert!(following.top >= first.top + 71.0);
        }
    }
}

#[test]
fn floating_paragraph_skips_a_narrow_side_even_when_other_side_fits() {
    let frame = Block::Paragraph(Paragraph::new(
        ParaProps {
            floating_frame: Some(Box::new(bo_model::FloatingFrame {
                width: Some(Twips(2000)),
                height: Some(Twips(1440)),
                x: Some(Twips(600)),
                wrap: Some("around".into()),
                ..Default::default()
            })),
            ..props()
        },
        vec![Run::text("Frame", RunProps::default())],
    ));
    let laid = run(&doc(vec![section(vec![
        frame,
        p("ZZ words around the frame"),
    ])]));
    assert!(x0(body(&laid, 1)[0]) >= 201.9);
}

#[test]
fn floating_frame_from_docx_affects_following_text() {
    let mut frame_props = props();
    frame_props.unknown.push(bo_model::Raw::new(
        r#"<w:framePr w:w="1440" w:h="1440" w:hRule="exact" w:hSpace="200" w:wrap="around"/>"#,
        0,
    ));
    let source = doc(vec![section(vec![
        Block::Paragraph(Paragraph::new(
            frame_props,
            vec![Run::text("Frame", RunProps::default())],
        )),
        p(LONG),
    ])]);
    let bytes = bo_docx::write_docx(&source).unwrap();
    let loaded = bo_docx::read_docx(&bytes).unwrap();
    let laid = run(&loaded);
    assert!(x0(body(&laid, 1)[0]) >= 153.9);
}

#[test]
fn floating_paragraph_keeps_its_anchored_picture() {
    let mut picture_run = Run::text("Frame", RunProps::default());
    picture_run.content.insert(
        0,
        bo_model::RunContent::Image(Box::new(bo_model::Image {
            label: None,
            media: "/word/media/picture.png".into(),
            width: bo_model::Emu(127_000),
            height: bo_model::Emu(127_000),
            anchor: Some(bo_model::Anchor {
                h_relative: "column".into(),
                v_relative: "paragraph".into(),
                x: bo_model::Emu(0),
                y: bo_model::Emu(0),
                wrap: bo_model::Wrap::None,
                ..Default::default()
            }),
            crop: None,
            rotation: 0,
            description: String::new(),
            shape: None,
            format: None,
            src: None,
            ole: None,
        })),
    );
    let frame = Block::Paragraph(Paragraph::new(
        ParaProps {
            floating_frame: Some(Box::new(bo_model::FloatingFrame {
                width: Some(Twips(1440)),
                ..Default::default()
            })),
            ..props()
        },
        vec![picture_run],
    ));
    let laid = run(&doc(vec![section(vec![frame, p("Body")])]));
    assert!(laid.pages[0]
        .items
        .iter()
        .any(|item| matches!(item, PageItem::Image { .. })));
}

#[test]
fn consecutive_paragraphs_with_the_same_frame_stack_inside_it() {
    let frame = bo_model::FloatingFrame {
        width: Some(Twips(1440)),
        height: Some(Twips(1440)),
        height_rule: Some("exact".into()),
        wrap: Some("around".into()),
        ..Default::default()
    };
    let framed = |text: &str| {
        Block::Paragraph(Paragraph::new(
            ParaProps {
                floating_frame: Some(Box::new(frame.clone())),
                ..props()
            },
            vec![Run::text(text, RunProps::default())],
        ))
    };
    let laid = run(&doc(vec![section(vec![
        framed("First"),
        framed("Second"),
        p(LONG),
    ])]));
    let first = body(&laid, 0)[0];
    let second = body(&laid, 1)[0];
    let following = body(&laid, 2)[0];
    assert!(second.top >= first.top + first.height - 0.1);
    assert!((following.top - first.top).abs() < 1.0);
    assert!(x0(following) >= 143.9);
}

#[test]
fn auto_width_body_frame_with_multiple_paragraphs_spans_the_text_column() {
    let frame = bo_model::FloatingFrame {
        height: Some(Twips(1440)),
        height_rule: Some("exact".into()),
        x_align: Some("center".into()),
        wrap: Some("around".into()),
        ..Default::default()
    };
    let framed = |text: &str| {
        Block::Paragraph(Paragraph::new(
            ParaProps {
                floating_frame: Some(Box::new(frame.clone())),
                ..props()
            },
            vec![Run::text(text, RunProps::default())],
        ))
    };
    let laid = run(&doc(vec![section(vec![
        framed("First"),
        framed("Second"),
        p("Body"),
    ])]));
    let first = body(&laid, 0)[0];
    let second = body(&laid, 1)[0];
    let following = body(&laid, 2)[0];
    assert!((x0(first) - 72.0).abs() < 0.1);
    assert!((x0(second) - 72.0).abs() < 0.1);
    assert!(following.top >= first.top + 71.0);
}

#[test]
fn consecutive_body_frame_paragraphs_collapse_spacing() {
    for (contextual, expected_gap) in [(false, 12.0), (true, 0.0)] {
        let frame = bo_model::FloatingFrame {
            width: Some(Twips(1440)),
            ..Default::default()
        };
        let framed = |text: &str, before, after| {
            Block::Paragraph(Paragraph::new(
                ParaProps {
                    floating_frame: Some(Box::new(frame.clone())),
                    contextual_spacing: Some(contextual),
                    space_before: Some(Twips(before)),
                    space_after: Some(Twips(after)),
                    ..props()
                },
                vec![Run::text(text, RunProps::default())],
            ))
        };
        let laid = run(&doc(vec![section(vec![
            framed("First", 0, 240),
            framed("Second", 120, 0),
            p("Body"),
        ])]));
        let first = body(&laid, 0)[0];
        let second = body(&laid, 1)[0];
        assert!((second.top - first.top - first.height - expected_gap).abs() < 0.1);
    }
}

#[test]
fn page_break_splits_consecutive_paragraphs_with_the_same_frame() {
    let frame = bo_model::FloatingFrame {
        width: Some(Twips(1440)),
        ..Default::default()
    };
    let framed = |text: &str, page_break_before| {
        Block::Paragraph(Paragraph::new(
            ParaProps {
                floating_frame: Some(Box::new(frame.clone())),
                page_break_before: Some(page_break_before),
                ..props()
            },
            vec![Run::text(text, RunProps::default())],
        ))
    };
    let laid = run(&doc(vec![section(vec![
        framed("First", false),
        framed("Second", true),
    ])]));
    assert_eq!(laid.pages.len(), 2);
    assert!(laid.pages[0]
        .lines
        .iter()
        .any(|l| l.source == LineSource::Body(0)));
    assert!(laid.pages[1]
        .lines
        .iter()
        .any(|l| l.source == LineSource::Body(1)));
}

#[test]
fn editing_a_paragraph_inside_a_shared_frame_matches_full_layout() {
    let frame = bo_model::FloatingFrame {
        width: Some(Twips(1440)),
        wrap: Some("around".into()),
        ..Default::default()
    };
    let framed = |text: &str| {
        Block::Paragraph(Paragraph::new(
            ParaProps {
                floating_frame: Some(Box::new(frame.clone())),
                ..props()
            },
            vec![Run::text(text, RunProps::default())],
        ))
    };
    let mut document = doc(vec![section(vec![
        p("Before"),
        framed("First"),
        framed("Second"),
        p(LONG),
    ])]);
    let mut font_manager = fonts();
    let mut cache = LayoutCache::new();
    let mut incremental = bo_layout::IncrementalLayout::new();
    let options = bo_layout::LayoutOptions::default();
    incremental
        .update(
            &document,
            &mut font_manager,
            &mut cache,
            options,
            &bo_model::change::BlockChanges::everything(),
        )
        .unwrap();
    let Block::Paragraph(paragraph) = &mut document.sections[0].blocks[2] else {
        unreachable!()
    };
    paragraph.runs[0] = Run::text(
        "A longer second paragraph inside the shared frame",
        RunProps::default(),
    );
    let mut changes = bo_model::change::BlockChanges::default();
    changes.splice(0, 2, 1, 1);
    incremental
        .update(&document, &mut font_manager, &mut cache, options, &changes)
        .unwrap();
    let full = bo_layout::layout_document_with(
        &document,
        &mut font_manager,
        &mut LayoutCache::new(),
        options,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_string(incremental.document()).unwrap(),
        serde_json::to_string(&full).unwrap()
    );
    let Block::Paragraph(paragraph) = &mut document.sections[0].blocks[2] else {
        unreachable!()
    };
    paragraph.props.floating_frame = None;
    incremental
        .update(&document, &mut font_manager, &mut cache, options, &changes)
        .unwrap();
    let full = bo_layout::layout_document_with(
        &document,
        &mut font_manager,
        &mut LayoutCache::new(),
        options,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_string(incremental.document()).unwrap(),
        serde_json::to_string(&full).unwrap()
    );
    let Block::Paragraph(paragraph) = &mut document.sections[0].blocks[2] else {
        unreachable!()
    };
    paragraph.props.floating_frame = Some(Box::new(frame));
    incremental
        .update(&document, &mut font_manager, &mut cache, options, &changes)
        .unwrap();
    let full = bo_layout::layout_document_with(
        &document,
        &mut font_manager,
        &mut LayoutCache::new(),
        options,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_string(incremental.document()).unwrap(),
        serde_json::to_string(&full).unwrap()
    );
}

const LONG: &str = "Bluestar soạn thảo văn bản với chữ hoa thả xuống ở đầu đoạn, các dòng \
    đầu tiên được thụt vào bên cạnh chữ hoa và các dòng sau trở lại lề trái của đoạn văn \
    như bình thường, đủ dài để có sáu bảy dòng trong một cột rộng của trang giấy.";

fn drop_cap_doc(kind: DropCap, h_space: i32) -> Document {
    let cap = Block::Paragraph(Paragraph::new(
        ParaProps {
            frame: Some(FrameProps {
                drop_cap: kind,
                lines: 3,
                h_space: Twips(h_space),
                text_anchor: false,
            }),
            ..props()
        },
        vec![Run::text(
            "B",
            RunProps {
                size: Some(HalfPoints(84)),
                ..RunProps::default()
            },
        )],
    ));
    doc(vec![section(vec![cap, p(&LONG.repeat(3)), p("Sau.")])])
}

#[test]
fn drop_cap_spans_three_lines_and_the_text_wraps_beside_it() {
    let l = run(&drop_cap_doc(DropCap::Drop, 120));
    let cap = body(&l, 0);
    assert_eq!(cap.len(), 1);
    assert_eq!(text(cap[0]), "B");
    let lines = body(&l, 1);
    assert!(lines.len() >= 5, "{}", lines.len());
    // The cap sits at the left edge of the text, its own line from the paragraph's top
    // (layout round 8: the reference's export, a letter of natural height).
    assert!((x0(cap[0]) - 72.0).abs() < 0.01, "{}", x0(cap[0]));
    assert!(
        (cap[0].top - lines[0].top).abs() < 0.01,
        "{} {}",
        cap[0].top,
        lines[0].top
    );
    // The frame is at least three lines tall and as tall as the letter's line: the lines
    // beside it start hSpace (6 pt) right of the cap, the next one at the margin.
    let indent = x1(cap[0]) + 6.0;
    let bottom =
        (cap[0].top + cap[0].height).max(lines[0].top + 3.0 * (lines[1].top - lines[0].top));
    let beside = lines.iter().take_while(|l| l.top < bottom - 0.5).count();
    assert!(beside >= 3, "{beside}");
    for line in &lines[..beside] {
        assert!((x0(line) - indent).abs() < 0.01, "{} vs {indent}", x0(line));
    }
    assert!(
        (x0(lines[beside]) - 72.0).abs() < 0.01,
        "{}",
        x0(lines[beside])
    );
    // The cap takes no room of its own: the paragraph starts at the top margin.
    assert!((lines[0].top - 72.0).abs() < 0.01, "{}", lines[0].top);
}

#[test]
fn margin_drop_cap_sits_left_of_the_text() {
    let l = run(&drop_cap_doc(DropCap::Margin, 120));
    let cap = body(&l, 0)[0];
    let lines = body(&l, 1);
    // Right edge of the cap 6 pt (hSpace) left of the margin; lines not indented.
    assert!((x1(cap) - 66.0).abs() < 0.01, "{}", x1(cap));
    for line in &lines[..4] {
        assert!((x0(line) - 72.0).abs() < 0.01);
    }
    assert!((cap.top - lines[0].top).abs() < 0.01);
}

#[test]
fn unequal_columns_and_the_separator_line() {
    // 2 in + 0.5 in gap + 4 in = 6.5 in, the text width.
    let mut sec = section((0..120).map(|i| p(&format!("Dòng {i}"))).collect());
    sec.columns = Columns {
        count: 2,
        space: Twips(720),
        separator: true,
        cols: vec![
            ColumnDef {
                width: Twips(2880),
                space: Twips(720),
            },
            ColumnDef {
                width: Twips(5760),
                space: Twips(0),
            },
        ],
    };
    let l = run(&doc(vec![sec]));
    let page = &l.pages[0];
    let mut xs: Vec<f32> = page.lines.iter().map(x0).collect();
    xs.sort_by(f32::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    // Column 1 at 72 pt, column 2 at 72 + 144 + 36 = 252 pt.
    assert_eq!(xs.len(), 2, "{xs:?}");
    assert!(
        (xs[0] - 72.0).abs() < 0.01 && (xs[1] - 252.0).abs() < 0.01,
        "{xs:?}"
    );
    // Column 1 lines are at most 144 pt long.
    assert!(page
        .lines
        .iter()
        .filter(|l| x0(l) < 100.0)
        .all(|l| x1(l) <= 216.01));
    // The separator is in the middle of the gap: (216 + 252) / 2 = 234 pt, from the
    // top of the columns to the bottom of the longest one.
    let rules: Vec<_> = page
        .items
        .iter()
        .filter_map(|i| match i {
            PageItem::Rule { x1, y1, x2, y2, .. } if (x1 - x2).abs() < 0.01 => {
                Some((*x1, *y1, *y2))
            }
            _ => None,
        })
        .collect();
    assert_eq!(rules.len(), 1, "{rules:?}");
    let (x, y1, y2) = rules[0];
    assert!((x - 234.0).abs() < 0.01, "{x}");
    assert!((y1 - 72.0).abs() < 0.01, "{y1}");
    let low = page
        .lines
        .iter()
        .map(|l| l.top + l.height)
        .fold(0.0f32, f32::max);
    assert!((y2 - low).abs() < 0.01, "{y2} vs {low}");
}

#[test]
fn unequal_columns_wider_than_the_text_keep_their_widths() {
    let mut sec = section((0..120).map(|i| p(&format!("{i}"))).collect());
    // 4 + 1 + 8 in = 13 in for 6.5 in of text: the reference word processor keeps the
    // widths as given (measured black-box, docs/ui/REPORT.md Fidelity round 1).
    sec.columns.cols = vec![
        ColumnDef {
            width: Twips(5760),
            space: Twips(1440),
        },
        ColumnDef {
            width: Twips(11_520),
            space: Twips(0),
        },
    ];
    sec.columns.count = 2;
    let l = run(&doc(vec![sec]));
    let mut xs: Vec<f32> = l.pages[0].lines.iter().map(x0).collect();
    xs.sort_by(f32::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    // 72 + 288 + 72.
    assert!((xs[1] - 432.0).abs() < 0.01, "{xs:?}");
}

fn numbers(l: &LayoutDocument, page: usize) -> Vec<(String, f32, f32)> {
    l.pages[page]
        .lines
        .iter()
        .filter(|x| x.source == LineSource::Other)
        .map(|x| (text(x), x1(x), x.baseline))
        .collect()
}

#[test]
fn line_numbers_on_multiples_of_count_by() {
    let mut blocks: Vec<Block> = (0..10).map(|i| p(&format!("Dòng {i}"))).collect();
    // A paragraph with suppressLineNumbers is not counted.
    if let Block::Paragraph(q) = &mut blocks[4] {
        q.props.suppress_line_numbers = Some(true);
    }
    let mut sec = section(blocks);
    sec.line_numbers = Some(LineNumbering {
        count_by: 2,
        ..LineNumbering::default()
    });
    let l = run(&doc(vec![sec]));
    let nums = numbers(&l, 0);
    let labels: Vec<&str> = nums.iter().map(|n| n.0.as_str()).collect();
    // Nine counted lines: 2, 4, 6, 8.
    assert_eq!(labels, ["2", "4", "6", "8"]);
    // Right-aligned 18 pt (automatic distance) left of the text.
    for n in &nums {
        assert!((n.1 - 54.0).abs() < 0.01, "{n:?}");
    }
    // Number 2 is on paragraph 1's line, 4 on paragraph 3's, 6 on paragraph 6's
    // (paragraph 4 is skipped).
    for (n, para) in [(0, 1), (1, 3), (2, 6)] {
        let line = body(&l, para)[0];
        assert!((nums[n].2 - line.baseline).abs() < 0.01);
    }
}

#[test]
fn line_numbers_start_and_distance() {
    let mut sec = section((0..3).map(|i| p(&format!("Dòng {i}"))).collect());
    sec.line_numbers = Some(LineNumbering {
        count_by: 1,
        // Stored less one: numbering starts at 10.
        start: 9,
        distance: Some(Twips(720)),
        ..LineNumbering::default()
    });
    let l = run(&doc(vec![sec]));
    let nums = numbers(&l, 0);
    let labels: Vec<&str> = nums.iter().map(|n| n.0.as_str()).collect();
    assert_eq!(labels, ["10", "11", "12"]);
    assert!((nums[0].1 - 36.0).abs() < 0.01, "{:?}", nums[0]);
}

/// [MS-OI29500] 2.1.215 (Part 1 §17.6.8 lnNumType, note b): `w:start` is the count of
/// numbers skipped when numbering starts or restarts — "a value of 3 means to start
/// numbering at 4" — also on every new page with `restart="newPage"`.
#[test]
fn line_numbers_start_skips_numbers_at_every_restart() {
    let mut sec = section((0..80).map(|i| p(&format!("Dòng {i}"))).collect());
    sec.line_numbers = Some(LineNumbering {
        start: 3,
        ..LineNumbering::default()
    });
    let l = run(&doc(vec![sec]));
    assert!(l.pages.len() >= 2);
    assert_eq!(numbers(&l, 0)[0].0, "4");
    assert_eq!(numbers(&l, 0)[1].0, "5");
    assert_eq!(numbers(&l, 1)[0].0, "4");
}

#[test]
fn line_numbers_restart_on_each_page() {
    let mut sec = section((0..80).map(|i| p(&format!("Dòng {i}"))).collect());
    sec.line_numbers = Some(LineNumbering::default());
    let l = run(&doc(vec![sec]));
    assert!(l.pages.len() >= 2);
    assert_eq!(numbers(&l, 1)[0].0, "1");
    let first: Vec<String> = numbers(&l, 0).into_iter().map(|n| n.0).collect();
    assert_eq!(
        first.len(),
        l.pages[0]
            .lines
            .iter()
            .filter(|x| matches!(x.source, LineSource::Body(_)))
            .count()
    );
}

/// A paragraph of "information" repeated, in a 1.5 inch column.
fn hyphen_doc(auto: bool, text: &str) -> Document {
    let mut page = letter();
    page.margin_right = Twips(12_240 - 1440 - 2160);
    let mut d = doc(vec![Section {
        page,
        ..Section::new(vec![p(text)])
    }]);
    d.hyphenation = Hyphenation {
        auto,
        zone: Some(Twips(0)),
        ..Hyphenation::default()
    };
    d
}

const INFO: &str = "an information age information society information technology information";

#[test]
fn automatic_hyphenation_breaks_at_syllables() {
    let l = run(&hyphen_doc(true, INFO));
    let lines: Vec<String> = l.pages[0].lines.iter().map(text).collect();
    let hyphenated: Vec<&String> = lines.iter().filter(|t| t.ends_with('-')).collect();
    assert!(!hyphenated.is_empty(), "{lines:?}");
    // "information" only splits as in-for-mation; the rest starts the next line.
    for (i, t) in lines.iter().enumerate() {
        if let Some(head) = t.strip_suffix('-') {
            let part = head.rsplit(' ').next().unwrap();
            assert!(["in", "infor"].contains(&part), "{t:?}");
            let rest = lines[i + 1].split(' ').next().unwrap();
            assert_eq!(format!("{part}{rest}"), "information", "{lines:?}");
        }
    }
    // No line is wider than the column (108 pt), hyphen included.
    for line in &l.pages[0].lines {
        assert!(x1(line) <= 72.0 + 108.0 + 0.01, "{}", text(line));
    }
    // Without hyphenation no hyphen is added.
    let l = run(&hyphen_doc(false, INFO));
    assert!(l.pages[0].lines.iter().all(|x| !text(x).ends_with('-')));
}

#[test]
fn hyphenation_zone_and_paragraph_suppression() {
    // A zone as wide as the column: never hyphenated before compatibility mode 15, which
    // has no zone (measured, layout round 17).
    let mut d = hyphen_doc(true, INFO);
    d.hyphenation.zone = Some(Twips(2160));
    let hyphens = |l: &LayoutDocument| l.pages[0].lines.iter().any(|x| text(x).ends_with('-'));
    assert!(hyphens(&run(&d)));
    d.compat_mode = Some(14);
    assert!(!hyphens(&run(&d)));
    // §17.3.1.34 suppressAutoHyphens.
    let mut d = hyphen_doc(true, INFO);
    if let Block::Paragraph(q) = &mut d.sections[0].blocks[0] {
        q.props.suppress_auto_hyphens = Some(true);
    }
    let l = run(&d);
    assert!(l.pages[0].lines.iter().all(|x| !text(x).ends_with('-')));
}

#[test]
fn vietnamese_text_is_not_hyphenated() {
    let l = run(&hyphen_doc(
        true,
        "Những người nghiêng ngả thuyền trưởng khuyến khích chuyển hướng nghiêng nghiêng",
    ));
    assert!(l.pages[0].lines.iter().all(|x| !text(x).ends_with('-')));
}

fn vertical(dir: TextDirection) -> LayoutDocument {
    let mut sec = section(vec![p("Dọc một"), p("Dọc hai")]);
    sec.text_direction = Some(dir);
    run(&doc(vec![sec]))
}

/// Where the rotation takes a line's start (first glyph origin) and end.
fn ends(l: &Line) -> ((f32, f32), (f32, f32)) {
    let f0 = &l.fragments[0];
    let r = l.rotation.unwrap();
    (r.apply(f0.x, f0.y), r.apply(x1(l), f0.y))
}

#[test]
fn top_to_bottom_section_runs_lines_down_from_the_right() {
    let l = vertical(TextDirection::TbRl);
    let page = &l.pages[0];
    // The page keeps its size.
    assert!((page.width - 612.0).abs() < 0.01 && (page.height - 792.0).abs() < 0.01);
    let a = body(&l, 0)[0];
    let b = body(&l, 1)[0];
    assert_eq!(a.rotation.unwrap().degrees, 90.0);
    let ((sx, sy), (ex, ey)) = ends(a);
    // Starts at the top margin, runs down, just left of the right margin (540 pt).
    assert!((sy - 72.0).abs() < 0.01, "{sy}");
    assert!(ey > sy + 20.0 && (ex - sx).abs() < 0.01);
    assert!(sx < 540.0 && sx > 520.0, "{sx}");
    // The second line is to the left of the first.
    let ((bx, by), _) = ends(b);
    assert!((by - 72.0).abs() < 0.01 && bx < sx - 5.0, "{bx} {sx}");
}

#[test]
fn bottom_to_top_section_runs_lines_up_from_the_left() {
    let l = vertical(TextDirection::BtLr);
    let a = body(&l, 0)[0];
    let b = body(&l, 1)[0];
    assert_eq!(a.rotation.unwrap().degrees, -90.0);
    let ((sx, sy), (ex, ey)) = ends(a);
    // Starts at the bottom margin (792 - 72), runs up, just right of the left margin.
    assert!((sy - 720.0).abs() < 0.01, "{sy}");
    assert!(ey < sy - 20.0 && (ex - sx).abs() < 0.01);
    assert!(sx > 72.0 && sx < 92.0, "{sx}");
    let ((bx, _), _) = ends(b);
    assert!(bx > sx + 5.0);
}

#[test]
fn vertical_section_starts_a_new_page() {
    let first = section(vec![p("Ngang")]);
    let mut second = section(vec![p("Dọc")]);
    second.break_type = bo_model::SectionBreak::Continuous;
    second.text_direction = Some(TextDirection::TbRl);
    let l = run(&doc(vec![first, second]));
    assert_eq!(l.pages.len(), 2);
    assert!(l.pages[0].lines[0].rotation.is_none());
    assert!(l.pages[1].lines.iter().all(|x| x.rotation.is_some()));
}

#[test]
fn continuous_section_columns_start_below_the_previous_section() {
    let first = section((0..10).map(|i| p(&format!("Một cột {i}"))).collect());
    let mut second = section((0..120).map(|i| p(&format!("Hai cột {i}"))).collect());
    second.break_type = bo_model::SectionBreak::Continuous;
    second.columns = Columns {
        separator: true,
        ..Columns::equal(2, Twips(720))
    };
    let l = run(&doc(vec![first, second]));
    let page = &l.pages[0];
    let bottom = page
        .lines
        .iter()
        .filter(|x| text(x).starts_with("Một"))
        .map(|x| x.top + x.height)
        .fold(0.0f32, f32::max);
    let col2: Vec<&Line> = page.lines.iter().filter(|x| x0(x) > 300.0).collect();
    assert!(!col2.is_empty());
    for x in &col2 {
        assert!(
            x.top >= bottom - 0.01,
            "{} at {} above {bottom}",
            text(x),
            x.top
        );
    }
    // The separator starts there too.
    let y1 = page
        .items
        .iter()
        .find_map(|i| match i {
            PageItem::Rule { x1, y1, x2, .. } if (x1 - x2).abs() < 0.01 => Some(*y1),
            _ => None,
        })
        .unwrap();
    assert!(y1 >= bottom - 0.01, "{y1} {bottom}");
}

/// Layout round 8 (layout-01, the reference's export): a margin drop cap anchored to the
/// text (`w:hAnchor="text"`) stands at the text's left edge with the text beside it.
#[test]
fn margin_drop_cap_anchored_to_the_text_is_dropped() {
    let mut d = drop_cap_doc(DropCap::Margin, 120);
    if let Block::Paragraph(p) = &mut d.sections[0].blocks[0] {
        if let Some(f) = p.props.frame.as_mut() {
            f.text_anchor = true;
        }
    }
    let l = run(&d);
    let cap = body(&l, 0)[0];
    let lines = body(&l, 1);
    assert!((x0(cap) - 72.0).abs() < 0.01, "{}", x0(cap));
    assert!(
        (x0(lines[0]) - (x1(cap) + 6.0)).abs() < 0.01,
        "{}",
        x0(lines[0])
    );
}

/// Texts `prefix` + two words whose width passes a whole number of twips by
/// 0.004–0.0095 pt, with that twip count: margins come in twips, so the text is chosen to
/// land the overshoot.
fn overshooting_texts(prefix: &str, width_of: impl Fn(&str) -> f32) -> Vec<(String, i32)> {
    let words = [
        "words", "frame", "around", "marker", "quick", "brown", "jumps", "lazy", "dogs", "vowel",
        "glyph", "kerning", "spacing", "border", "margin",
    ];
    let mut found = Vec::new();
    for a in words {
        for b in words {
            let text = format!("{prefix}{a} {b}");
            let w = width_of(&text);
            let twips = (w * 20.0).floor();
            let over = w - twips / 20.0;
            if over > 0.004 && over < 0.0095 {
                found.push((text, twips as i32));
            }
        }
    }
    found
}

#[test]
fn word_passing_the_right_edge_by_a_hundredth_point_wraps() {
    // Measured on the reference word processor: a word that ends 0.006 pt past the line's
    // right edge moves to the next line (a framed paragraph's hSpace stepped 198 → 200
    // twips). Plain line: the room is the text width set by the right margin.
    let with_room = |text: &str, room_twips: i32| {
        let mut s = section(vec![p(text)]);
        s.page.margin_right = Twips(12_240 - 1440 - room_twips);
        run(&doc(vec![s]))
    };
    let width_of = |text: &str| {
        let laid = with_room(text, 9360);
        let l = body(&laid, 0);
        assert_eq!(l.len(), 1);
        x1(l[0]) - x0(l[0])
    };
    let cases = overshooting_texts("", width_of);
    assert!(!cases.is_empty(), "no overshooting text found");
    for (text, twips) in cases.iter().take(3) {
        assert_eq!(
            body(&with_room(text, *twips), 0).len(),
            2,
            "{text} in {twips} twips"
        );
        assert_eq!(
            body(&with_room(text, twips + 1), 0).len(),
            1,
            "{text} in {} twips",
            twips + 1
        );
    }
}

#[test]
fn word_beside_a_frame_passing_the_edge_by_a_hundredth_point_wraps() {
    // The same threshold on a line shortened by a floating frame (the measured case).
    let laid_with = |text: &str, width: i32| {
        let frame = Block::Paragraph(Paragraph::new(
            ParaProps {
                floating_frame: Some(Box::new(bo_model::FloatingFrame {
                    width: Some(Twips(width)),
                    height: Some(Twips(1440)),
                    height_rule: Some("exact".into()),
                    h_space: Some(Twips(200)),
                    wrap: Some("around".into()),
                    ..Default::default()
                })),
                ..props()
            },
            vec![Run::text("Frame", RunProps::default())],
        ));
        run(&doc(vec![section(vec![frame, p(text)])]))
    };
    let first_line = |laid: &LayoutDocument| text(body(laid, 1)[0]).trim_end().to_string();
    // Room beside a 1 inch frame, in twips (text start to the right margin).
    let start = x0(body(&laid_with("words", 1440), 1)[0]);
    let base = ((540.0 - start) * 20.0).round() as i32;
    let width_of = |text: &str| {
        let mut s = section(vec![p(text)]);
        s.page.margin_right = Twips(0);
        let laid = run(&doc(vec![s]));
        let l = body(&laid, 0);
        x1(l[0]) - x0(l[0])
    };
    let prefix = "Body words around the frame words around the frame ";
    let cases = overshooting_texts(prefix, width_of);
    assert!(!cases.is_empty(), "no overshooting text found");
    for (text, twips) in cases.iter().take(3) {
        // A wider frame shrinks the room twip for twip.
        let width = 1440 + base - twips;
        let kept = text.rsplit_once(' ').unwrap().0;
        assert_eq!(
            first_line(&laid_with(text, width)),
            kept,
            "frame {width} twips"
        );
        assert_eq!(
            first_line(&laid_with(text, width - 1)),
            *text,
            "frame {}",
            width - 1
        );
    }
}
