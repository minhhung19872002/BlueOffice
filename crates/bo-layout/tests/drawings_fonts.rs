//! Text boxes and shapes (§17.17.1, §20.1.9), run font slots and theme fonts
//! (§17.3.2.26), kerning (§17.3.2.19), bidirectional text (§17.3.1.6) and soft
//! hyphens (§17.3.3.29).
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_layout::{
    layout_document, IncrementalLayout, LayoutCache, LayoutDocument, LayoutOptions, LineSource,
    PageItem, UpdateKind,
};
use bo_model::change::BlockChanges;
use bo_model::{
    Alignment, Anchor, Block, Color, Document, Emu, HalfPoints, Image, ParaProps, Paragraph, Run,
    RunContent, RunProps, Section, Shape, ShapeLine, TextAnchor, TextBoxLink, ThemeFonts, Wrap,
};
use bo_text::FontManager;

fn fonts() -> FontManager {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let mut fm = FontManager::new();
    fm.add_fonts_from_dir(&dir);
    fm
}

fn doc(blocks: Vec<Block>) -> Document {
    Document {
        default_run: RunProps {
            font: Some("Times New Roman".into()),
            size: Some(HalfPoints(24)),
            ..Default::default()
        },
        sections: vec![Section::new(blocks)],
        ..Default::default()
    }
}

fn run(d: &Document, fm: &mut FontManager) -> LayoutDocument {
    layout_document(d, fm, &mut LayoutCache::new()).unwrap()
}

fn para(runs: Vec<Run>) -> Block {
    Block::Paragraph(Paragraph::new(ParaProps::default(), runs))
}

fn text_box(anchor: Option<Anchor>, preset: &str, text: &str) -> RunContent {
    RunContent::Image(Box::new(Image {
        label: None,
        media: String::new(),
        width: Emu(2_540_000),  // 200 pt
        height: Emu(1_270_000), // 100 pt
        anchor,
        crop: None,
        rotation: 0,
        description: String::new(),
        shape: Some(Box::new(Shape {
            preset: preset.into(),
            fill: Some(Color {
                r: 255,
                g: 255,
                b: 0,
            }),
            line: Some(ShapeLine {
                width: Emu(12_700),
                color: Color::BLACK,
                dash: None,
            }),
            text: Some(vec![para(vec![Run::text(text, RunProps::default())])]),
            insets: Shape::INSETS,
            anchor: TextAnchor::Center,
            ..Shape::default()
        })),
        format: None,
        src: None,
        ole: None,
    }))
}

#[test]
fn anchored_text_box_draws_its_shape_and_text() {
    let mut fm = fonts();
    let anchor = Anchor {
        h_relative: "page".into(),
        v_relative: "page".into(),
        x: Emu(1_270_000),
        y: Emu(2_540_000),
        wrap: Wrap::None,
        ..Default::default()
    };
    let d = doc(vec![
        para(vec![
            Run::text("Trước ", RunProps::default()),
            Run {
                props: RunProps::default(),
                content: vec![text_box(Some(anchor), "roundRect", "Hộp chữ tiếng Việt")],
            },
        ]),
        para(vec![Run::text("Đoạn sau", RunProps::default())]),
    ]);
    let l = run(&d, &mut fm);
    let page = &l.pages[0];
    let shape = page.items.iter().find_map(|i| match i {
        PageItem::Shape {
            x, y, w, h, paths, ..
        } => Some((*x, *y, *w, *h, paths.clone())),
        _ => None,
    });
    let (x, y, w, h, paths) = shape.expect("shape item");
    assert_eq!((x, y, w, h), (100.0, 200.0, 200.0, 100.0));
    assert!(paths[0].fill.is_some() && paths[0].stroke.is_some());
    // Rounded rectangle: curves in the outline.
    assert!(paths[0]
        .segs
        .iter()
        .any(|s| matches!(s, bo_layout::PathCmd::C(..) | bo_layout::PathCmd::Q(..))));
    let boxed: Vec<_> = page
        .lines
        .iter()
        .filter(|l| matches!(l.source, LineSource::TextBox { .. }))
        .collect();
    assert_eq!(boxed.len(), 1);
    let t: String = boxed[0].fragments.iter().map(|f| f.text.as_str()).collect();
    assert_eq!(t, "Hộp chữ tiếng Việt");
    // Inside the box, vertically centred.
    assert!(boxed[0].top > 220.0 && boxed[0].top + boxed[0].height < 280.0);
    let LineSource::TextBox { para, at, sub } = boxed[0].source else {
        unreachable!()
    };
    assert_eq!((para, at, sub), (0, 9, 0)); // "Trước " is 9 bytes
                                            // Body text keeps flowing (wrap none).
    assert!(l.page_text(0).contains("Đoạn sau"));
}

#[test]
fn text_box_text_starts_inside_its_outline() {
    // Measured on the reference word processor: the first line of a top-anchored box
    // starts at the insets with no outline, and half the line width further in with one
    // (a 6 pt outline: 3 pt right and down).
    let first_line = |width: Option<i64>| {
        let mut fm = fonts();
        let RunContent::Image(mut img) = text_box(
            Some(Anchor {
                h_relative: "page".into(),
                v_relative: "page".into(),
                x: Emu(1_270_000),
                y: Emu(1_270_000),
                wrap: Wrap::None,
                ..Anchor::default()
            }),
            "rect",
            "Inset",
        ) else {
            unreachable!()
        };
        let shape = img.shape.as_mut().unwrap();
        shape.anchor = TextAnchor::Top;
        shape.line = width.map(|w| ShapeLine {
            width: Emu(w),
            color: Color::BLACK,
            dash: None,
        });
        let d = doc(vec![para(vec![Run {
            props: RunProps::default(),
            content: vec![RunContent::Image(img)],
        }])]);
        let l = run(&d, &mut fm);
        let line = l.pages[0]
            .lines
            .iter()
            .find(|l| matches!(l.source, LineSource::TextBox { .. }))
            .unwrap()
            .clone();
        (line.fragments[0].x, line.top)
    };
    let (x0, y0) = first_line(None);
    let (x6, y6) = first_line(Some(76_200));
    assert!(
        (x0 - 107.2).abs() < 0.01 && (y0 - 103.6).abs() < 0.01,
        "{x0} {y0}"
    );
    assert!(
        (x6 - x0 - 3.0).abs() < 0.01 && (y6 - y0 - 3.0).abs() < 0.01,
        "{x6} {y6}"
    );
}

#[test]
fn rotated_text_box_turns_its_text_about_the_box_centre() {
    // Measured on the reference word processor: a text box rotated 30° shows its lines at
    // 30° inside the turned outline, overset text cut at the text rectangle.
    let mut fm = fonts();
    let RunContent::Image(mut img) = text_box(
        Some(Anchor {
            h_relative: "page".into(),
            v_relative: "page".into(),
            x: Emu(1_270_000),
            y: Emu(1_270_000),
            wrap: Wrap::None,
            ..Anchor::default()
        }),
        "rect",
        "Rotated text box",
    ) else {
        unreachable!()
    };
    img.rotation = 30 * 60_000;
    let d = doc(vec![para(vec![Run {
        props: RunProps::default(),
        content: vec![RunContent::Image(img)],
    }])]);
    let l = run(&d, &mut fm);
    let line = l.pages[0]
        .lines
        .iter()
        .find(|l| matches!(l.source, LineSource::TextBox { .. }))
        .unwrap();
    let r = line.rotation.expect("turned with the shape");
    assert!((r.degrees - 30.0).abs() < 0.01);
    // The pivot is the centre of the 200 × 100 pt box at (100, 100).
    assert!(
        (r.cx - 200.0).abs() < 0.01 && (r.cy - 150.0).abs() < 0.01,
        "{r:?}"
    );
    assert!(line.clip.is_some());
}

#[test]
fn text_box_without_wrapping_takes_the_width_of_its_text() {
    // Measured on the reference word processor (wrap="none", no autofit): "Hi" makes the
    // box as wide as the text plus the insets and the outline; a long story still breaks
    // at the column width less the insets and the box takes that whole width.
    let shape_width = |text: &str| {
        let mut fm = fonts();
        let RunContent::Image(mut img) = text_box(
            Some(Anchor {
                h_relative: "page".into(),
                v_relative: "page".into(),
                x: Emu(1_270_000),
                y: Emu(1_270_000),
                wrap: Wrap::None,
                ..Anchor::default()
            }),
            "rect",
            text,
        ) else {
            unreachable!()
        };
        img.shape.as_mut().unwrap().style = Some(Box::new(bo_model::shape_style::ShapeStyle {
            no_wrap: true,
            ..Default::default()
        }));
        let d = doc(vec![para(vec![Run {
            props: RunProps::default(),
            content: vec![RunContent::Image(img)],
        }])]);
        let l = run(&d, &mut fm);
        let w = l.pages[0]
            .items
            .iter()
            .find_map(|i| match i {
                PageItem::Shape { w, .. } => Some(*w),
                _ => None,
            })
            .unwrap();
        let text_right = l.pages[0]
            .lines
            .iter()
            .filter(|l| matches!(l.source, LineSource::TextBox { .. }))
            .count();
        (w, text_right)
    };
    let (short, lines) = shape_width("Hi");
    assert_eq!(lines, 1);
    // 7.2 pt insets and half the 1 pt outline on each side around the text.
    assert!(short > 15.4 && short < 40.0, "{short}");
    let (long, lines) = shape_width(&"word ".repeat(200));
    assert!(lines > 1);
    // The test page has a 468 pt column: the box spans about the whole of it.
    assert!((long - 469.0).abs() < 0.5, "{long}");
}

#[test]
fn centred_lines_of_a_box_without_wrapping_centre_in_its_new_width() {
    // Measured on the reference word processor: "Hi" centred over "Hello wide world" in a
    // wrap="none" box sits in the middle of the box sized to the longer line.
    let mut fm = fonts();
    let RunContent::Image(mut img) = text_box(
        Some(Anchor {
            h_relative: "page".into(),
            v_relative: "page".into(),
            x: Emu(1_270_000),
            y: Emu(1_270_000),
            wrap: Wrap::None,
            ..Anchor::default()
        }),
        "rect",
        "",
    ) else {
        unreachable!()
    };
    let centred = |t: &str| {
        Block::Paragraph(Paragraph::new(
            ParaProps {
                align: Some(Alignment::Center),
                ..ParaProps::default()
            },
            vec![Run::text(t, RunProps::default())],
        ))
    };
    let shape = img.shape.as_mut().unwrap();
    shape.text = Some(vec![centred("Hi"), centred("Hello wide world")]);
    shape.anchor = TextAnchor::Top;
    shape.style = Some(Box::new(bo_model::shape_style::ShapeStyle {
        no_wrap: true,
        ..Default::default()
    }));
    let d = doc(vec![para(vec![Run {
        props: RunProps::default(),
        content: vec![RunContent::Image(img)],
    }])]);
    let l = run(&d, &mut fm);
    let (bx, bw) = l.pages[0]
        .items
        .iter()
        .find_map(|i| match i {
            PageItem::Shape { x, w, .. } => Some((*x, *w)),
            _ => None,
        })
        .unwrap();
    let mid = |t: &str| {
        let line = l.pages[0]
            .lines
            .iter()
            .find(|l| l.fragments.iter().any(|f| f.text.contains(t)))
            .unwrap();
        let f = line.fragments.iter().find(|f| f.text.contains(t)).unwrap();
        f.x + f.width / 2.0
    };
    assert!(bw < 200.0, "{bw}");
    let centre = bx + bw / 2.0;
    assert!((mid("Hi") - centre).abs() < 1.0, "{} {centre}", mid("Hi"));
    assert!((mid("Hello") - centre).abs() < 1.0);
}

#[test]
fn flipped_text_box_turns_text_upside_down_only_vertically() {
    // Measured on the reference word processor: flipV shows the text rotated 180°, flipH
    // leaves it as it is.
    let turn = |h: bool, v: bool| {
        let mut fm = fonts();
        let RunContent::Image(mut img) = text_box(
            Some(Anchor {
                h_relative: "page".into(),
                v_relative: "page".into(),
                x: Emu(1_270_000),
                y: Emu(1_270_000),
                wrap: Wrap::None,
                ..Anchor::default()
            }),
            "rect",
            "Flipped",
        ) else {
            unreachable!()
        };
        let shape = img.shape.as_mut().unwrap();
        shape.flip_h = h;
        shape.flip_v = v;
        let d = doc(vec![para(vec![Run {
            props: RunProps::default(),
            content: vec![RunContent::Image(img)],
        }])]);
        let l = run(&d, &mut fm);
        l.pages[0]
            .lines
            .iter()
            .find(|l| matches!(l.source, LineSource::TextBox { .. }))
            .unwrap()
            .rotation
            .map(|r| r.degrees)
    };
    assert_eq!(turn(true, false), None);
    assert_eq!(turn(false, true), Some(180.0));
}

#[test]
fn body_pictures_are_marked_apart_from_header_pictures() {
    // The native view fades headers and footers while the body is edited but, as on the
    // reference word processor, leaves a body picture reaching into the margin at full
    // strength: layout tells the two apart.
    let picture = |media: &str| {
        RunContent::Image(Box::new(Image {
            label: None,
            media: media.into(),
            width: Emu(1_270_000),
            height: Emu(635_000),
            anchor: Some(Anchor {
                h_relative: "page".into(),
                v_relative: "page".into(),
                x: Emu(1_270_000),
                y: Emu(254_000),
                wrap: Wrap::None,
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
    };
    let mut d = doc(vec![para(vec![Run {
        props: RunProps::default(),
        content: vec![picture("/word/media/body.png")],
    }])]);
    d.sections[0].headers.default = Some(vec![para(vec![Run {
        props: RunProps::default(),
        content: vec![picture("/word/media/header.png")],
    }])]);
    let mut fm = fonts();
    let l = run(&d, &mut fm);
    let body_of = |m: &str| {
        l.pages[0].items.iter().find_map(|i| match i {
            PageItem::Image { media, body, .. } if media == m => Some(*body),
            _ => None,
        })
    };
    assert_eq!(body_of("/word/media/body.png"), Some(true));
    assert_eq!(body_of("/word/media/header.png"), Some(false));
}

#[test]
fn vertical_text_box_columns_stand_further_apart_than_lines() {
    // Measured on the reference word processor: the font's height grows by 3.26 % of its size
    // in vertical text (four fonts of 10 to 22 pt), an exact line height does not.
    let height = |vert: Option<&str>, spacing: Option<bo_model::LineSpacing>| {
        let mut fm = fonts();
        let RunContent::Image(mut img) = text_box(
            Some(Anchor {
                h_relative: "page".into(),
                v_relative: "page".into(),
                x: Emu(1_270_000),
                y: Emu(1_270_000),
                wrap: Wrap::None,
                ..Anchor::default()
            }),
            "rect",
            "Line",
        ) else {
            unreachable!()
        };
        img.shape.as_mut().unwrap().style = vert.map(|v| {
            Box::new(bo_model::shape_style::ShapeStyle {
                vert: Some(v.into()),
                ..Default::default()
            })
        });
        for b in img.shape.as_mut().unwrap().text.iter_mut().flatten() {
            if let bo_model::Block::Paragraph(p) = b {
                p.props.line_spacing = spacing;
                for r in &mut p.runs {
                    r.props.size = Some(bo_model::HalfPoints(44));
                }
            }
        }
        let d = doc(vec![para(vec![Run {
            props: RunProps::default(),
            content: vec![RunContent::Image(img)],
        }])]);
        let l = run(&d, &mut fm);
        l.pages[0]
            .lines
            .iter()
            .find(|l| matches!(l.source, LineSource::TextBox { .. }))
            .unwrap()
            .height
    };
    let (flat, up) = (height(None, None), height(Some("vert"), None));
    assert!((up - flat - 0.717).abs() < 0.01, "{flat} {up}");
    let exact = Some(bo_model::LineSpacing::Exact(bo_model::Twips(600)));
    assert!((height(Some("vert"), exact) - 30.0).abs() < 0.01);
}

#[test]
fn inline_shape_sits_on_the_baseline() {
    let mut fm = fonts();
    let d = doc(vec![para(vec![Run {
        props: RunProps::default(),
        content: vec![
            RunContent::Text("A ".into()),
            text_box(None, "ellipse", "Elip"),
        ],
    }])]);
    let l = run(&d, &mut fm);
    let page = &l.pages[0];
    let line = page
        .lines
        .iter()
        .find(|l| l.source == LineSource::Body(0))
        .unwrap();
    assert!(line.height >= 100.0);
    let (y, h) = page
        .items
        .iter()
        .find_map(|i| match i {
            PageItem::Shape { y, h, .. } => Some((*y, *h)),
            _ => None,
        })
        .unwrap();
    assert!((y + h - line.baseline).abs() < 0.01);
    assert!(page
        .lines
        .iter()
        .any(|l| matches!(l.source, LineSource::TextBox { para: 0, .. })));
}

#[test]
fn linked_text_box_story_continues_in_the_next_frame() {
    let mut fm = fonts();
    let anchor = |y| Anchor {
        h_relative: "page".into(),
        v_relative: "page".into(),
        x: Emu(1_270_000),
        y: Emu(y),
        wrap: Wrap::None,
        ..Anchor::default()
    };
    let box_at = |seq, y, text: Option<Vec<Block>>| {
        RunContent::Image(Box::new(Image {
            label: None,
            media: String::new(),
            width: Emu(2_540_000),
            // The inner height holds two ordinary 12 pt Times lines, but not three.
            height: Emu(508_000),
            anchor: Some(anchor(y)),
            crop: None,
            rotation: 0,
            description: String::new(),
            shape: Some(Box::new(Shape {
                preset: "rect".into(),
                // A transparent linked frame still needs geometry for flow and hit-test.
                fill: None,
                line: None,
                text,
                text_link: Some(Box::new(TextBoxLink { id: 42, seq })),
                insets: Shape::INSETS,
                anchor: TextAnchor::Top,
                ..Shape::default()
            })),
            format: None,
            src: None,
            ole: None,
        }))
    };
    let story = vec![
        para(vec![Run::text("First marker", RunProps::default())]),
        para(vec![Run::text("Second marker", RunProps::default())]),
        para(vec![Run::text("Third marker", RunProps::default())]),
    ];
    let d = doc(vec![
        para(vec![Run {
            props: RunProps::default(),
            content: vec![box_at(0, 1_270_000, Some(story))],
        }]),
        Block::Paragraph(Paragraph::new(
            ParaProps {
                page_break_before: Some(true),
                ..ParaProps::default()
            },
            vec![Run {
                props: RunProps::default(),
                content: vec![box_at(1, 3_810_000, None)],
            }],
        )),
    ]);
    let l = run(&d, &mut fm);
    assert!(l.pages.len() >= 2);
    let lines = |page: &bo_layout::Page, para, at| {
        page.lines
            .iter()
            .filter(|line| matches!(line.source, LineSource::TextBox { para: p, at: a, .. } if p == para && a == at))
            .map(|line| {
                line.fragments
                    .iter()
                    .map(|fragment| fragment.text.as_str())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        lines(&l.pages[0], 0, 0),
        vec!["First marker", "Second marker"]
    );
    assert_eq!(lines(&l.pages[1], 1, 0), vec!["Third marker"]);
    // The continuation uses the second page's frame, not the overflow position below
    // the first frame on the first page.
    let third = l.pages[1]
        .lines
        .iter()
        .find(|line| {
            matches!(line.source, LineSource::TextBox { para: 1, at: 0, .. })
                && line
                    .fragments
                    .iter()
                    .any(|f| f.text.as_str().contains("Third"))
        })
        .unwrap();
    assert!(third.top > 300.0);
}

#[test]
fn vertical_linked_text_box_story_continues_in_the_next_frame() {
    // Measured on the reference word processor (two linked 40 × 150 pt boxes side by
    // side): with vert the first column stands at the right of the first box and the
    // next column moves to the second box; vert270 starts at the left.
    for (vert, forward) in [("vert", true), ("vert270", false)] {
        let mut fm = fonts();
        let box_at = |seq, x, text: Option<Vec<Block>>| {
            RunContent::Image(Box::new(Image {
                label: None,
                media: String::new(),
                // Inner width 25.6 pt: one 12 pt Times column, not two.
                width: Emu(508_000),
                height: Emu(2_540_000),
                anchor: Some(Anchor {
                    h_relative: "page".into(),
                    v_relative: "page".into(),
                    x: Emu(x),
                    y: Emu(1_270_000),
                    wrap: Wrap::None,
                    ..Anchor::default()
                }),
                crop: None,
                rotation: 0,
                description: String::new(),
                shape: Some(Box::new(Shape {
                    preset: "rect".into(),
                    text,
                    text_link: Some(Box::new(TextBoxLink { id: 7, seq })),
                    insets: Shape::INSETS,
                    anchor: TextAnchor::Top,
                    style: Some(Box::new(bo_model::shape_style::ShapeStyle {
                        vert: Some(vert.into()),
                        ..Default::default()
                    })),
                    ..Shape::default()
                })),
                format: None,
                src: None,
                ole: None,
            }))
        };
        let story = vec![
            para(vec![Run::text("First marker", RunProps::default())]),
            para(vec![Run::text("Second marker", RunProps::default())]),
            para(vec![Run::text("Third marker", RunProps::default())]),
        ];
        let d = doc(vec![para(vec![Run {
            props: RunProps::default(),
            content: vec![
                box_at(0, 1_270_000, Some(story)),
                box_at(1, 2_540_000, None),
            ],
        }])]);
        let l = run(&d, &mut fm);
        // Drawn horizontal extent of each text box column.
        let columns: Vec<(String, f32, f32)> = l.pages[0]
            .lines
            .iter()
            .filter(|line| matches!(line.source, LineSource::TextBox { .. }))
            .map(|line| {
                let r = line.rotation.expect("vertical column");
                let x0 = line.fragments.iter().map(|f| f.x).fold(f32::MAX, f32::min);
                let x1 = line
                    .fragments
                    .iter()
                    .map(|f| f.x + f.width)
                    .fold(f32::MIN, f32::max);
                let a = r.apply(x0, line.top).0;
                let b = r.apply(x1, line.top + line.height).0;
                let text = line.fragments.iter().map(|f| f.text.as_str()).collect();
                (text, a.min(b), a.max(b))
            })
            .collect();
        let find = |t: &str| columns.iter().find(|c| c.0 == t).cloned();
        let (_, a0, a1) = find("First marker").expect(vert);
        let (_, b0, b1) = find("Second marker").expect(vert);
        // Box 1 spans 100–140 pt, box 2 200–240 pt; insets 7.2 pt.
        assert!(a0 >= 107.1 && a1 <= 132.9, "{vert}: first {a0}–{a1}");
        assert!(b0 >= 207.1 && b1 <= 232.9, "{vert}: second {b0}–{b1}");
        if forward {
            assert!((a1 - 132.8).abs() < 0.1, "{vert}: starts at the right");
        } else {
            assert!((a0 - 107.2).abs() < 0.1, "{vert}: starts at the left");
        }
        // The overset third column starts inside the last box and is cut at the edge
        // of its text rectangle, as on the reference.
        let third = l.pages[0]
            .lines
            .iter()
            .find(|line| line.fragments.iter().any(|f| f.text.contains("Third")))
            .expect(vert);
        // The clip is in the column's own coordinates: turn it back to the page.
        let [cx, cy, cw, ch] = third.clip.expect("clipped");
        let r = third.rotation.expect("vertical column");
        let xs = [r.apply(cx, cy).0, r.apply(cx + cw, cy + ch).0];
        let (x0, x1) = (xs[0].min(xs[1]), xs[0].max(xs[1]));
        assert!(
            (x0 - 207.2).abs() < 0.1 && (x1 - x0 - 25.6).abs() < 0.1,
            "{vert}: {x0}–{x1}"
        );
        let (_, c0, c1) = find("Third marker").expect(vert);
        if forward {
            assert!(c0 < 207.2 && c1 > 207.2, "{vert}: third {c0}–{c1}");
        } else {
            assert!(c0 < 232.8 && c1 > 232.8, "{vert}: third {c0}–{c1}");
        }
    }
}

#[test]
fn linked_text_box_geometry_forces_a_full_incremental_pass() {
    let mut fm = fonts();
    let anchor = Anchor {
        h_relative: "page".into(),
        v_relative: "page".into(),
        wrap: Wrap::None,
        ..Anchor::default()
    };
    let mut d = doc(vec![
        para(vec![Run {
            props: RunProps::default(),
            content: vec![text_box(Some(anchor.clone()), "rect", "Story")],
        }]),
        para(vec![Run {
            props: RunProps::default(),
            content: vec![text_box(Some(anchor), "rect", "Unused")],
        }]),
    ]);
    for (index, block) in d.sections[0].blocks.iter_mut().enumerate() {
        let Block::Paragraph(paragraph) = block else {
            unreachable!();
        };
        let RunContent::Image(image) = &mut paragraph.runs[0].content[0] else {
            unreachable!();
        };
        let shape = image.shape.as_mut().unwrap();
        shape.text_link = Some(Box::new(TextBoxLink {
            id: 77,
            seq: index as u16,
        }));
        if index == 1 {
            shape.text = None;
        }
    }
    let mut cache = LayoutCache::new();
    let mut inc = IncrementalLayout::new();
    inc.update(
        &d,
        &mut fm,
        &mut cache,
        LayoutOptions::default(),
        &BlockChanges::everything(),
    )
    .unwrap();
    let Block::Paragraph(follower) = &mut d.sections[0].blocks[1] else {
        unreachable!();
    };
    let RunContent::Image(image) = &mut follower.runs[0].content[0] else {
        unreachable!();
    };
    image.height = Emu(762_000);
    let mut changes = BlockChanges::default();
    changes.splice(0, 1, 1, 1);
    inc.update(&d, &mut fm, &mut cache, LayoutOptions::default(), &changes)
        .unwrap();
    assert_eq!(inc.last_update(), UpdateKind::Full);
}

#[test]
fn font_slots_and_theme_fonts() {
    let mut fm = fonts();
    // ascii Arial, hAnsi Times New Roman: "a" in Liberation Sans, "ă" in Tinos.
    let rp = RunProps {
        font: Some("Arial".into()),
        font_h_ansi: Some("Times New Roman".into()),
        ..Default::default()
    };
    let d = doc(vec![para(vec![Run::text("aă", rp)])]);
    let l = run(&d, &mut fm);
    let fams: Vec<String> = l.pages[0].lines[0]
        .fragments
        .iter()
        .map(|f| fm.info(f.face).family.clone())
        .collect();
    assert_eq!(fams, vec!["Liberation Sans", "Tinos"]);

    // Theme fonts (§17.18.96): minorHAnsi → the theme's minor Latin font.
    let mut d = doc(vec![para(vec![Run::text(
        "Theme",
        RunProps {
            theme_ascii: Some("minorHAnsi".into()),
            font: Some("Times New Roman".into()),
            ..Default::default()
        },
    )])]);
    d.theme_fonts = ThemeFonts {
        minor_latin: "Calibri".into(),
        ..Default::default()
    };
    let l = run(&d, &mut fm);
    let f = &l.pages[0].lines[0].fragments[0];
    assert_eq!(fm.info(f.face).family, "Carlito");

    // eastAsia slot for CJK, cs slot for a complex script run.
    let rp = RunProps {
        font: Some("Arial".into()),
        font_east_asia: Some("Calibri".into()),
        font_cs: Some("Times New Roman".into()),
        ..Default::default()
    };
    let d = doc(vec![para(vec![
        Run::text("a\u{4E00}", rp.clone()),
        Run::text(
            "b",
            RunProps {
                complex: Some(true),
                ..rp
            },
        ),
    ])]);
    let l = run(&d, &mut fm);
    let frags = &l.pages[0].lines[0].fragments;
    assert_eq!(fm.info(frags[0].face).family, "Liberation Sans");
    assert_eq!(fm.info(frags.last().unwrap().face).family, "Tinos");
}

#[test]
fn kerning_only_from_the_threshold() {
    let mut fm = fonts();
    let width = |kern: Option<u32>, fm: &mut FontManager| {
        let d = doc(vec![para(vec![Run::text(
            "AVAVAVAV",
            RunProps {
                kern: kern.map(HalfPoints),
                ..Default::default()
            },
        )])]);
        let l = run(&d, fm);
        l.pages[0].lines[0].fragments[0].width
    };
    let none = width(None, &mut fm);
    let on = width(Some(2), &mut fm);
    let above = width(Some(48), &mut fm); // 24 pt threshold > 12 pt text: no kerning
    assert!(on < none - 1.0, "{on} vs {none}");
    assert!((above - none).abs() < 0.01);
}

#[test]
fn right_to_left_runs_are_reordered() {
    let mut fm = fonts();
    // Hebrew (strong R) between Latin words: visual order "abc", Hebrew reversed, "xyz".
    let d = doc(vec![para(vec![Run::text(
        "abc \u{05D0}\u{05D1}\u{05D2} \u{05D3}\u{05D4} xyz",
        RunProps::default(),
    )])]);
    let l = run(&d, &mut fm);
    let line = &l.pages[0].lines[0];
    let mut frags: Vec<_> = line.fragments.iter().collect();
    frags.sort_by(|a, b| a.x.total_cmp(&b.x));
    let order: String = frags.iter().map(|f| f.text.as_str()).collect();
    let second = order.find('\u{05D3}').unwrap();
    let first = order.find('\u{05D0}').unwrap();
    assert!(second < first, "{order}");
    // Carets inside the first Hebrew word are right of those of the second one and
    // move leftwards.
    let x_of = |off: u32| {
        line.carets
            .iter()
            .find(|c| c.0 == off)
            .map(|c| c.1)
            .unwrap()
    };
    assert!(x_of(6) > x_of(13));
    assert!(x_of(8) < x_of(6));

    // A bidi paragraph (§17.3.1.6) is right aligned by default.
    let d = doc(vec![Block::Paragraph(Paragraph::new(
        ParaProps {
            bidi: Some(true),
            ..Default::default()
        },
        vec![Run::text(
            "\u{05E9}\u{05DC}\u{05D5}\u{05DD}",
            RunProps::default(),
        )],
    ))]);
    let l = run(&d, &mut fm);
    let f = &l.pages[0].lines[0].fragments[0];
    let s = bo_model::PageSetup::default();
    let right = s.width.to_pt() - s.margin_right.to_pt();
    assert!(
        (f.x + f.width - right).abs() < 1.0,
        "{} {}",
        f.x + f.width,
        right
    );
    let _ = Alignment::Right;
}

/// `text` with §17.3.3.29 softHyphen where it has `|`.
fn soft_hyphens(text: &str, props: RunProps) -> Run {
    let mut r = Run::text("", props);
    r.content.clear();
    for (i, part) in text.split('|').enumerate() {
        if i > 0 {
            r.content.push(RunContent::SoftHyphen);
        }
        r.content.push(RunContent::Text(part.into()));
    }
    r
}

#[test]
fn soft_hyphen_break_shows_a_hyphen() {
    let mut fm = fonts();
    let word = "Hyphen|ation";
    let text = std::iter::repeat_n(word, 30).collect::<Vec<_>>().join("");
    let d = doc(vec![para(vec![soft_hyphens(&text, RunProps::default())])]);
    let l = run(&d, &mut fm);
    let lines = &l.pages[0].lines;
    assert!(lines.len() > 1);
    let first: String = lines[0].fragments.iter().map(|f| f.text.as_str()).collect();
    assert!(first.ends_with('-'), "{first}");
    assert!(!first.contains('\u{00AD}'));
}
