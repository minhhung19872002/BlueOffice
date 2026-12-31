//! Layout round 18 (docs/ui/REPORT.md "Dàn trang vòng 18"): objects text flows around,
//! measured against the reference word processor.
// Integration tests may unwrap.
#![allow(clippy::unwrap_used)]

use bo_layout::{layout_document, LayoutCache, LayoutDocument, Line, LineSource, PageItem};
use bo_model::shape_style::ShapeStyle;
use bo_model::{
    Anchor, Block, Color, Columns, Document, Emu, HalfPoints, Image, LineSpacing, ParaProps,
    Paragraph, Run, RunContent, RunProps, Section, SectionBreak, Shape, TextAnchor, Twips, Wrap,
    WrapText,
};
use bo_text::FontManager;

fn fonts() -> FontManager {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let mut fm = FontManager::new();
    fm.add_fonts_from_dir(&dir);
    fm
}

fn lay(blocks: Vec<Block>, mode: u16) -> LayoutDocument {
    let doc = Document {
        sections: vec![Section::new(blocks)],
        compat_mode: Some(mode),
        ..Document::default()
    };
    layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap()
}

/// Lines of exactly 12 pt of 10 pt Courier New: every character is 6 pt wide.
fn para(text: &str, objects: Vec<Image>) -> Paragraph {
    let props = RunProps {
        font: Some("Courier New".into()),
        size: Some(HalfPoints(20)),
        ..RunProps::default()
    };
    let mut runs: Vec<Run> = objects
        .into_iter()
        .map(|i| Run {
            props: props.clone(),
            content: vec![RunContent::Image(Box::new(i))],
        })
        .collect();
    runs.push(Run::text(text, props));
    Paragraph::new(
        ParaProps {
            line_spacing: Some(LineSpacing::Exact(Twips(240))),
            space_before: Some(Twips(0)),
            space_after: Some(Twips(0)),
            ..ParaProps::default()
        },
        runs,
    )
}

fn plain(text: &str) -> Block {
    Block::Paragraph(para(text, Vec::new()))
}

/// A text box of `w` × `h` pt at (`x`, `y`) from its column and paragraph, without
/// distances and insets.
fn text_box(at: (f32, f32), size: (f32, f32), wrap: Wrap, fit: bool) -> Image {
    Image {
        media: String::new(),
        width: Emu::from_pt(size.0),
        height: Emu::from_pt(size.1),
        anchor: Some(Anchor {
            h_relative: "column".into(),
            v_relative: "paragraph".into(),
            x: Emu::from_pt(at.0),
            y: Emu::from_pt(at.1),
            wrap,
            behind: false,
            wrap_text: WrapText::BothSides,
            dist: [Emu(0); 4],
            effect: [Emu(0); 4],
            polygon: None,
            polygon_points: Vec::new(),
            h_align: None,
            v_align: None,
            relative_height: 1,
            flags: bo_model::AnchorFlags::default(),
            percent: None,
        }),
        crop: None,
        rotation: 0,
        description: String::new(),
        shape: Some(Box::new(Shape {
            preset: "rect".into(),
            adjust: Vec::new(),
            fill: Some(Color {
                r: 255,
                g: 255,
                b: 255,
            }),
            line: None,
            flip_h: false,
            flip_v: false,
            text: Some(vec![plain("Q"), plain("Q"), plain("Q")]),
            text_link: None,
            insets: [Emu(0); 4],
            anchor: TextAnchor::Top,
            vml: false,
            art: None,
            style: Some(Box::new(ShapeStyle {
                auto_fit: fit,
                ..ShapeStyle::default()
            })),
        })),
        format: None,
        ole: None,
        label: None,
        src: None,
    }
}

/// The body lines starting with `word`: (page, top, left).
fn starts(l: &LayoutDocument, word: &str) -> Vec<(usize, f32, f32)> {
    let text = |l: &Line| -> String { l.fragments.iter().map(|f| f.text.as_str()).collect() };
    l.pages
        .iter()
        .enumerate()
        .flat_map(|(i, p)| p.lines.iter().map(move |l| (i, l)))
        .filter(|(_, l)| matches!(l.source, LineSource::Body(_)) && text(l).starts_with(word))
        .map(|(i, l)| (i, l.top, l.fragments[0].x))
        .collect()
}

/// The first shape: (page, x, y, height).
fn shape(l: &LayoutDocument) -> (usize, f32, f32, f32) {
    l.pages
        .iter()
        .enumerate()
        .flat_map(|(i, p)| p.items.iter().map(move |it| (i, it)))
        .find_map(|(i, it)| match it {
            PageItem::Shape { x, y, h, .. } => Some((i, *x, *y, *h)),
            _ => None,
        })
        .unwrap()
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.1
}

/// Room for lines of 12 pt on the default page, and what is left of it.
fn page_lines() -> (usize, f32) {
    let s = bo_model::PageSetup::default();
    let room = s.height.to_pt() - s.margin_top.to_pt() - s.margin_bottom.to_pt();
    let n = (room / 12.0).floor();
    (n as usize, room - n * 12.0)
}

/// `n` one-line paragraphs, then `text` with the objects.
fn after(n: usize, text: &str, object: Image) -> Vec<Block> {
    let mut v: Vec<Block> = (0..n).map(|_| plain("pppp")).collect();
    v.push(Block::Paragraph(para(text, vec![object])));
    v
}

/// §21.1.2.1.4 spAutoFit: a box stored higher or lower than its text takes its height, and
/// the text around it follows.
#[test]
fn box_that_fits_its_text_gives_the_wrap_its_height() {
    for stored in [10.0, 200.0] {
        let b = text_box((0.0, 0.0), (100.0, stored), Wrap::TopAndBottom, true);
        let l = lay(after(0, "body", b), 15);
        let (_, _, y, h) = shape(&l);
        assert!(near(h, 36.0), "{h}");
        assert!(near(starts(&l, "body")[0].1, y + 36.0));
    }
    let b = text_box((0.0, 0.0), (100.0, 200.0), Wrap::TopAndBottom, false);
    assert!(near(shape(&lay(after(0, "body", b), 15)).3, 200.0));
}

/// An object text flows around stays between the side edges of the page.
#[test]
fn wrapped_object_stays_on_the_page_sideways() {
    let s = bo_model::PageSetup::default();
    let (left, page) = (s.margin_left.to_pt(), s.width.to_pt());
    for (x, wrap, at) in [
        (page, Wrap::Square, page - 180.0),
        (-page, Wrap::TopAndBottom, 0.0),
        (page - left - 90.0, Wrap::None, page - 90.0),
    ] {
        let b = text_box((x, 14.0), (180.0, 50.0), wrap, false);
        assert!(near(shape(&lay(after(0, "body", b), 15)).1, at));
    }
}

/// Near the page end: the object is lifted to the end of the text area; when it then stands
/// beside the first line, the paragraph moves. Before compatibility mode 15 it stays.
#[test]
fn wrapped_object_near_the_page_end() {
    let (n, rest) = page_lines();
    let s = bo_model::PageSetup::default();
    let end = s.height.to_pt() - s.margin_bottom.to_pt();
    let object = |y: f32, h: f32| text_box((0.0, y), (140.0, h), Wrap::Square, false);
    // Four lines of room: 48 pt and the rest.
    let room = 48.0 + rest;
    let l = lay(after(n - 4, "body", object(30.0, room - 14.0)), 15);
    let (page, _, y, h) = shape(&l);
    assert!(page == 0 && near(y + h, end), "{page} {y} {h}");
    assert_eq!(starts(&l, "body")[0].0, 0);
    let l = lay(after(n - 4, "body", object(0.0, room + 1.0)), 15);
    assert_eq!((shape(&l).0, starts(&l, "body")[0].0), (1, 1));
    let l = lay(after(n - 4, "body", object(0.0, room + 1.0)), 14);
    assert_eq!((shape(&l).0, starts(&l, "body")[0].0), (0, 0));
}

/// §20.4.2.19 wrapTopAndBottom: the object goes to the next page with the text it leaves no
/// room for; its distance above pushes the line there under it as well.
#[test]
fn object_above_its_text_moves_with_it() {
    let (n, rest) = page_lines();
    let room = 120.0 + rest;
    for (dist, h, page) in [
        (0.0, room - 12.1, 0),
        (0.0, room - 11.0, 1),
        (3.0, room - 24.1, 0),
        (3.0, room - 23.0, 1),
    ] {
        let mut b = text_box((0.0, 0.0), (140.0, h), Wrap::TopAndBottom, false);
        b.anchor.as_mut().unwrap().dist[0] = Emu::from_pt(dist);
        let l = lay(after(n - 10, "body", b), 15);
        assert_eq!(
            (shape(&l).0, starts(&l, "body")[0].0),
            (page, page),
            "{dist} {h}"
        );
    }
}

/// Offsets from the column count from where the first line starts beside the objects above,
/// before compatibility mode 15.
#[test]
fn older_offsets_start_beside_the_objects_above() {
    let s = bo_model::PageSetup::default();
    let left = s.margin_left.to_pt();
    for (mode, x) in [(15, left + 200.0), (14, left + 300.0)] {
        let first = text_box((0.0, 0.0), (100.0, 100.0), Wrap::Square, false);
        let second = text_box((200.0, 14.0), (60.0, 40.0), Wrap::Square, false);
        let l = lay(
            vec![
                Block::Paragraph(para("one", vec![first])),
                Block::Paragraph(para("two", vec![second])),
            ],
            mode,
        );
        let xs: Vec<f32> = l.pages[0]
            .items
            .iter()
            .filter_map(|i| match i {
                PageItem::Shape { x, .. } => Some(*x),
                _ => None,
            })
            .collect();
        assert!(near(xs[1], x), "{mode} {xs:?}");
    }
}

/// Lines that go on on the next page leave the object of the page before.
#[test]
fn next_page_forgets_the_object_beside_the_text() {
    let (n, _) = page_lines();
    let b = text_box((0.0, 0.0), (140.0, 72.0), Wrap::Square, false);
    let l = lay(after(n - 6, &"body ".repeat(200), b), 14);
    let lines = starts(&l, "body");
    let left = bo_model::PageSetup::default().margin_left.to_pt();
    assert!(lines.iter().any(|l| l.0 == 0 && near(l.2, left + 140.0)));
    assert!(lines.iter().any(|l| l.0 == 1));
    assert!(lines.iter().filter(|l| l.0 == 1).all(|l| near(l.2, left)));
}

/// §17.3.2.16 i: a font without an italic design is slanted, not left upright; the text after a
/// leader is not part of it (§17.3.1.37 tab).
#[test]
fn italic_text_of_an_upright_font_is_slanted() {
    let line = |font: &str| {
        let props = |italic| RunProps {
            font: Some(font.into()),
            italic: Some(italic),
            ..RunProps::default()
        };
        let mut p = para("", Vec::new());
        p.runs = vec![
            Run::text("up", props(false)),
            Run::text("slanted", props(true)),
            Run {
                props: props(false),
                content: vec![RunContent::Tab, RunContent::Text("7".into())],
            },
        ];
        p.props.tabs = Some(vec![bo_model::TabStop {
            pos: Twips(6000),
            align: bo_model::TabAlign::Right,
            leader: bo_model::TabLeader::Dot,
        }]);
        let l = lay(vec![Block::Paragraph(p)], 15);
        let f = l.pages[0].lines[0].fragments.iter();
        f.map(|f| (f.text.to_string(), f.slant, f.leader.is_some()))
            .collect::<Vec<_>>()
    };
    let got = line("STIX Two Math");
    assert!(got.contains(&("slanted".into(), true, false)), "{got:?}");
    assert!(got.contains(&("up".into(), false, false)), "{got:?}");
    assert!(
        got.iter().any(|f| f.2 && f.0.chars().all(|c| c == '.')),
        "{got:?}"
    );
    assert_eq!(got.last().unwrap().0, "7");
    // An italic face is drawn as it is.
    assert!(line("Times New Roman").iter().all(|f| !f.1));
}

/// Text that comes to a page flows around an object at its top that is anchored further down,
/// both lines that go on there and a paragraph that moves there whole (layout round 20).
#[test]
fn text_of_a_new_page_flows_around_an_object_anchored_below() {
    let (n, _) = page_lines();
    let left = bo_model::PageSetup::default().margin_left.to_pt();
    let top = bo_model::PageSetup::default().margin_top.to_pt();
    for whole in [false, true] {
        let blocks = |below: Option<f32>| {
            let mut v: Vec<Block> = (0..n - 3).map(|_| plain("pppp")).collect();
            let mut body = para(&"body ".repeat(200), Vec::new());
            body.props.keep_lines = Some(whole);
            v.push(Block::Paragraph(body));
            let boxes = below.map(|y| {
                let b = text_box((0.0, -y), (140.0, 36.0), Wrap::Square, false);
                vec![b]
            });
            v.push(Block::Paragraph(para("next", boxes.unwrap_or_default())));
            v
        };
        let next = starts(&lay(blocks(None), 15), "next")[0];
        assert_eq!(next.0, 1);
        let l = lay(blocks(Some(next.1 - top)), 15);
        let (page, _, y, _) = shape(&l);
        assert!(page == 1 && near(y, top), "{whole} {page} {y}");
        let page_two: Vec<_> = starts(&l, "body")
            .into_iter()
            .filter(|b| b.0 == 1)
            .collect();
        for (_, y, x) in &page_two {
            let beside = *y < top + 35.9;
            assert!(
                near(*x, if beside { left + 140.0 } else { left }),
                "{whole} {y} {x}"
            );
        }
        assert!(page_two.len() > 4);
        assert_eq!(starts(&l, "body").iter().any(|b| b.0 == 0), !whole);
    }
}

/// §17.3.3.30 sym: the character shows, as a letter of its word (measured, layout round 20: 40
/// characters of 7 fonts); without its font as the nearest Unicode character.
#[test]
fn symbol_characters_are_shown() {
    let sym = |font: &str, code: &str| {
        let xml = format!("<w:sym w:font=\"{font}\" w:char=\"{code}\"/>");
        let raw = bo_model::Raw::new(xml, 0);
        Run {
            props: RunProps::default(),
            content: vec![RunContent::Opaque(raw)],
        }
    };
    let mut p = para("a", Vec::new());
    p.runs.push(sym("Wingdings", "F0FE"));
    p.runs.push(sym("Wingdings", "00FE"));
    p.runs.push(sym("Symbol", "F061"));
    p.runs.push(sym("Courier New", "00D7"));
    p.runs.push(Run::text("b", RunProps::default()));
    let l = lay(vec![Block::Paragraph(p.clone())], 15);
    let text = |l: &Line| -> String { l.fragments.iter().map(|f| f.text.as_str()).collect() };
    assert_eq!(
        text(&l.pages[0].lines[0]),
        "a\u{2611}\u{2611}\u{03B1}\u{D7}b"
    );
    // The bundled fonts have a check mark, but no heavy one.
    let mut check = para("", Vec::new());
    check.runs.push(sym("Wingdings", "F0FC"));
    let l = lay(vec![Block::Paragraph(check)], 15);
    assert_eq!(text(&l.pages[0].lines[0]), "\u{2713}");
    // No line ends beside it.
    for n in 60..90 {
        let mut q = p.clone();
        q.runs.insert(
            0,
            Run::text(format!("{} ", "x".repeat(n)), q.runs[0].props.clone()),
        );
        let l = lay(vec![Block::Paragraph(q)], 15);
        let last = text(l.pages[0].lines.last().unwrap());
        assert!(
            last.ends_with("a\u{2611}\u{2611}\u{03B1}\u{D7}b"),
            "{n} {last}"
        );
    }
}

/// On a page with footnotes the space after its last paragraph keeps clear of them (28 series of
/// 100 places measured, layout round 20); contextual spacing leaves it out.
#[test]
fn space_after_keeps_clear_of_footnotes() {
    // The largest gap in steps of a point that leaves the last paragraph on the page.
    let most = |mode: u16, note_at: Option<usize>, change: &dyn Fn(&mut [Paragraph; 3])| {
        let fits = |h: i32| {
            let mut ps = ["first", "head", "last"].map(|t| para(t, Vec::new()));
            ps[1].props.line_spacing = Some(LineSpacing::Exact(Twips(h * 20)));
            change(&mut ps);
            if let Some(i) = note_at {
                ps[i].runs[0].content.push(RunContent::FootnoteRef(1));
            }
            let mut doc = Document {
                sections: vec![Section::new(ps.map(Block::Paragraph).to_vec())],
                compat_mode: Some(mode),
                ..Document::default()
            };
            doc.sections[0].blocks.push(plain("next"));
            doc.footnotes.insert(1, vec![plain("note")]);
            let l = layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap();
            starts(&l, "last")[0].0 == 0
        };
        (400..800).rev().find(|h| fits(*h)).unwrap()
    };
    let spaced = |p: &mut [Paragraph; 3]| p[2].props.space_after = Some(Twips(200));
    let context = |p: &mut [Paragraph; 3]| {
        p[2].props.space_after = Some(Twips(200));
        p[2].props.contextual_spacing = Some(true);
    };
    let kept = |p: &mut [Paragraph; 3]| {
        p[2].props.space_after = Some(Twips(200));
        p[2].props.keep_lines = Some(true);
        p[1].props.keep_next = Some(true);
    };
    for (mode, note_at, own, contextual) in [
        (15, None, 0, 0),
        (15, Some(0), 10, 0),
        (15, Some(2), 10, 0),
        (14, None, 0, 0),
        (14, Some(0), 0, 0),
        (14, Some(2), 10, 0),
    ] {
        let none = most(mode, note_at, &|_| {});
        let case = format!("{mode} {note_at:?}");
        assert_eq!(none - most(mode, note_at, &spaced), own, "{case}");
        assert_eq!(none - most(mode, note_at, &context), contextual, "{case}");
        if mode == 15 {
            assert_eq!(none - most(mode, note_at, &kept), own, "{case}");
        }
    }
}

/// §17.9.9 lvlPicBulletId: the picture stands on the baseline, 2 pt lower than the number's
/// font size when the file gives it its natural size; another size scales it.
#[test]
fn picture_bullets_follow_the_number_size() {
    // The start of a PNG file (ISO/IEC 15948): 16 × 32 pixels, at 96 dpi 12 × 24 pt.
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend([0, 0, 0, 16, 0, 0, 0, 32, 8, 2, 0, 0, 0, 0, 0, 0, 0]);
    for (stated, drawn) in [
        ((12.0, 24.0), (4.0, 8.0)),
        ((12.0, 12.0), (4.0, 4.0)),
        ((96.0, 48.0), (32.0, 16.0)),
    ] {
        let mut doc = Document {
            sections: vec![Section::new(vec![plain("item")])],
            ..Document::default()
        };
        let num_id = doc.numbering.add_simple_list(true);
        let level = &mut doc.numbering.abstracts[0].levels[0];
        level.rpr.size = Some(HalfPoints(20));
        level.picture = Some(Box::new(bo_model::PictureBullet {
            media: "/word/media/b.png".into(),
            width: Emu::from_pt(stated.0),
            height: Emu::from_pt(stated.1),
        }));
        doc.media
            .insert("/word/media/b.png".into(), std::sync::Arc::new(png.clone()));
        if let Block::Paragraph(p) = &mut doc.sections[0].blocks[0] {
            p.props.num = Some(bo_model::NumRef { num_id, ilvl: 0 });
        }
        let l = layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap();
        let line = &l.pages[0].lines[0];
        let at = l.pages[0].items.iter().find_map(|i| match i {
            PageItem::Image { x, y, w, h, .. } => Some((*x, *y, *w, *h)),
            _ => None,
        });
        let (x, y, w, h) = at.unwrap();
        assert!(near(w, drawn.0) && near(h, drawn.1), "{w} {h}");
        assert!(near(y + h, line.baseline), "{y} {}", line.baseline);
        assert!(x + w < line.fragments[0].x + 0.1);
        assert_eq!(line.fragments.len(), 1);
        // The font of the text it stands for does not count.
        if let Block::Paragraph(p) = &mut doc.sections[0].blocks[0] {
            p.props.line_spacing = None;
        }
        // A picture higher than the text starts at the page's top, without a gap above it.
        if drawn.1 > 12.0 {
            let l = layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap();
            let top = doc.sections[0].page.margin_top.to_pt();
            let line = &l.pages[0].lines[0];
            assert!(
                near(line.baseline - drawn.1, top),
                "{} {top}",
                line.baseline
            );
        }
        let mut height = |font: &str| {
            doc.numbering.abstracts[0].levels[0].rpr.font = Some(font.into());
            let l = layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap();
            l.pages[0].lines[0].height
        };
        assert!(near(height("Courier New"), height("Cambria")));
    }
}

/// Measured (15 lists): a level passed over counts as used.
#[test]
fn passed_over_list_levels_count() {
    let mut doc = Document::default();
    let num_id = doc.numbering.add_simple_list(false);
    let level = |ilvl: u8| {
        let mut p = para("item", Vec::new());
        p.props.num = Some(bo_model::NumRef { num_id, ilvl });
        Block::Paragraph(p)
    };
    doc.sections = vec![Section::new([2, 1, 0, 2, 2, 1].map(level).to_vec())];
    let l = layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap();
    let labels: Vec<&str> = l.pages[0]
        .lines
        .iter()
        .map(|l| l.fragments[0].text.as_str())
        .collect();
    assert_eq!(labels, ["i.", "b.", "2.", "i.", "ii.", "b."]);
}

/// A table of a cell with `merged` lines beside `rows` rows of `lines` lines, after `n`
/// one-line paragraphs, and a last row. Every line is a paragraph of its own.
fn merged_table(n: usize, merged: usize, rows: usize, lines: usize) -> Vec<Block> {
    use bo_model::{Cell, CellProps, Row, RowProps, Table, VMerge};
    let texts = |name: &str, n: usize| (1..=n).map(|i| plain(&format!("{name}{i}"))).collect();
    let cell = |blocks: Vec<Block>, v_merge| Cell {
        props: CellProps {
            v_merge,
            ..CellProps::default()
        },
        blocks,
    };
    let row = |cells| Row {
        props: RowProps::default(),
        cells,
    };
    let mut all: Vec<Row> = (0..rows)
        .map(|r| {
            let first = match r {
                0 => cell(texts("M", merged), Some(VMerge::Restart)),
                _ => cell(vec![plain("")], Some(VMerge::Continue)),
            };
            row(vec![first, cell(texts(&format!("R{r}."), lines), None)])
        })
        .collect();
    all.push(row(vec![
        cell(vec![plain("E")], None),
        cell(vec![plain("E")], None),
    ]));
    let mut v: Vec<Block> = (0..n).map(|_| plain("pppp")).collect();
    v.push(Block::Table(Table {
        grid: vec![Twips(2000), Twips(3000)],
        rows: all,
        ..Table::default()
    }));
    v
}

/// §17.4.84 vMerge over a page end: the merged text goes on on the next page, and the row the
/// merge ends in only grows by what is left there.
#[test]
fn merged_cells_go_on_on_the_next_page() {
    let (n, _) = page_lines();
    let top = bo_model::PageSetup::default().margin_top.to_pt();
    // Lines free on the page, merged lines, rows, their lines; merged lines on the first page,
    // lines above the row after the merge on the second.
    for (free, merged, rows, lines, shown, end) in [
        (8, 5, 5, 3, 5, 7),
        (8, 16, 5, 3, 8, 8),
        (8, 26, 5, 3, 8, 18),
        (4, 9, 5, 1, 4, 5),
        (3, 9, 3, 6, 3, 15),
        (3, 20, 3, 6, 3, 17),
        (5, 5, 3, 1, 5, 0),
        (4, 5, 3, 1, 4, 1),
        (4, 20, 3, 1, 4, 16),
    ] {
        let l = lay(merged_table(n - free, merged, rows, lines), 15);
        let case = format!("{free} {merged} {rows} {lines}");
        let m = starts(&l, "M");
        assert_eq!(m.len(), merged, "{case}");
        assert_eq!(m.iter().filter(|l| l.0 == 0).count(), shown, "{case}");
        let e = starts(&l, "E")[0];
        assert_eq!(e.0, 1, "{case}");
        assert!(near(e.1, top + 12.0 * end as f32), "{case}: {}", e.1);
        // Nothing stands on another line of its cell.
        for w in m.windows(2) {
            assert!(w[1].0 > w[0].0 || near(w[1].1, w[0].1 + 12.0), "{case}");
        }
    }
}

/// §17.3.1.2 autoSpaceDE, §17.3.1.3 autoSpaceDN: a quarter of the size after an East Asian
/// character, half the mean character width of the font after the other one.
#[test]
fn east_asian_text_keeps_apart_from_letters_and_digits() {
    let at = |text: &str, de: Option<bool>, dn: Option<bool>| -> Vec<f32> {
        let mut p = para(text, Vec::new());
        p.props.auto_space_de = de;
        p.props.auto_space_dn = dn;
        let l = lay(vec![Block::Paragraph(p)], 15);
        let line = &l.pages[0].lines[0];
        let start = line.carets.first().unwrap().1;
        line.carets.iter().map(|c| c.1 - start).collect()
    };
    for (text, letter) in [("重5重", false), ("重A重", true), ("あéか", true)] {
        let (none, both) = (at(text, Some(false), Some(false)), at(text, None, None));
        let own = if letter {
            at(text, None, Some(false))
        } else {
            at(text, Some(false), None)
        };
        assert_eq!(own, both, "{text}");
        let more: Vec<f32> = both.iter().zip(&none).map(|(a, b)| a - b).collect();
        assert!(near(*more.last().unwrap(), 2.5 + 3.0), "{text} {more:?}");
    }
    // Signs, full-width forms and the iteration mark take none.
    for text in ["重(A)重", "重、5", "Ａ5", "々5", "重%重"] {
        assert_eq!(at(text, None, None), at(text, Some(false), Some(false)));
    }
}

/// §17.3.1.21 overflowPunct: a full stop stands past the end of the line where its
/// character still fits; from compatibility mode 15 on only in justified text.
#[test]
fn east_asian_punctuation_hangs() {
    let first_line = |mode: u16, align: bo_model::Alignment, none: bool| {
        // Ten characters of 6 pt fit, the eleventh is the sign.
        let mut p = para(
            &format!("{}。{}", "重".repeat(10), "重".repeat(5)),
            Vec::new(),
        );
        p.props.align = Some(align);
        p.runs[0].props.lang = Some(bo_model::Lang {
            east_asia: Some("ja-JP".into()),
            ..bo_model::Lang::default()
        });
        let page = Section::new(Vec::new()).page;
        let text = page.width.0 - page.margin_left.0 - page.margin_right.0;
        p.props.indent_right = Some(Twips(text - 61 * 20));
        let doc = Document {
            sections: vec![Section::new(vec![Block::Paragraph(p)])],
            compat_mode: Some(mode),
            no_east_asian_default: none,
            ..Document::default()
        };
        let l = layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap();
        l.pages[0].lines[0].fragments[0].text.chars().count()
    };
    assert_eq!(first_line(15, bo_model::Alignment::Justify, false), 11);
    assert_eq!(first_line(15, bo_model::Alignment::Left, false), 9);
    assert_eq!(first_line(14, bo_model::Alignment::Left, false), 11);
    // Not when the file's default East Asian font is none for East Asian text.
    assert_eq!(first_line(14, bo_model::Alignment::Left, true), 9);
}

/// The last row of a merge is divided at the page end: its first part grows with the merged
/// text to the end of the page although its own next paragraph has no room.
#[test]
fn the_first_part_of_a_row_grows_with_merged_text() {
    let (n, _) = page_lines();
    let mut blocks = merged_table(n - 6, 12, 2, 4);
    let Some(Block::Table(t)) = blocks.last_mut() else {
        unreachable!()
    };
    t.props.fixed_layout = true;
    // One line, then a paragraph of two lines that stay together.
    let mut two = para("RR aaaaaaaaaaaaaaaa bbbbbbbbbbbb", Vec::new());
    two.props.widow_control = Some(true);
    t.rows[1].cells[1].blocks = vec![plain("R1.1"), Block::Paragraph(two)];
    let l = lay(blocks, 15);
    let shown = starts(&l, "M").iter().filter(|m| m.0 == 0).count();
    assert_eq!(shown, 6);
    assert_eq!(starts(&l, "RR")[0].0, 1);
}

/// The bottom border of every row needs its width at a page end, not only the last row's
/// (measured, layout round 18: borders of 0.5 to 3 pt).
#[test]
fn a_row_needs_room_for_its_bottom_border() {
    let (n, over) = page_lines();
    // The row after the table's first one starts on the first page only with 1.5 pt more
    // than its lines: three borders.
    for (spare, page) in [(1.0f32, 1), (1.6, 0)] {
        let mut blocks = merged_table(n - 4, 1, 2, 1);
        let Some(Block::Table(t)) = blocks.last_mut() else {
            unreachable!()
        };
        t.rows[0].cells[0].props.v_merge = None;
        t.rows[1].cells[0].props.v_merge = None;
        let all = Some(bo_model::Border::single(4));
        t.props.borders = Some(bo_model::Borders {
            top: all.clone(),
            left: all.clone(),
            bottom: all.clone(),
            right: all.clone(),
            inside_h: all.clone(),
            inside_v: all,
        });
        let Some(Block::Paragraph(p)) = blocks.first_mut() else {
            unreachable!()
        };
        p.props.space_after = Some(Twips::from_pt(24.0 + over - spare));
        let l = lay(blocks, 15);
        assert_eq!(starts(&l, "R1.1")[0].0, page, "{spare}");
    }
}

/// A justified line of East Asian text without spaces spreads its characters; one with
/// other text between them only the space around that, by the same part of each.
#[test]
fn justified_east_asian_text_fills_the_line() {
    let line = |text: &str| {
        let mut p = para(text, Vec::new());
        p.props.align = Some(bo_model::Alignment::Justify);
        let page = Section::new(Vec::new()).page;
        let width = page.width.0 - page.margin_left.0 - page.margin_right.0;
        p.props.indent_right = Some(Twips(width - 65 * 20));
        let l = lay(vec![Block::Paragraph(p)], 15);
        let at: Vec<f32> = l.pages[0].lines[0].carets.iter().map(|c| c.1).collect();
        at.windows(2).map(|w| w[1] - w[0]).collect::<Vec<f32>>()
    };
    // Ten characters of 6 pt in 65 pt: nine gaps.
    let even = line(&"重".repeat(20));
    assert!(
        even[..9].iter().all(|w| near(*w, 6.0 + 5.0 / 9.0)),
        "{even:?}"
    );
}

/// The first line needs its whole height above a top-and-bottom object, the room of its
/// multiple line spacing included, or both go to the next page.
#[test]
fn a_line_above_an_object_needs_its_spacing_too() {
    let (n, over) = page_lines();
    // Ten lines of room; the object leaves `above` points of them.
    for (above, page) in [(14.0f32, 1), (19.0, 0)] {
        let room = 120.0 + over;
        let b = text_box(
            (0.0, 60.0),
            (140.0, room - above),
            Wrap::TopAndBottom,
            false,
        );
        let mut blocks = after(n - 10, "body", b);
        let Some(Block::Paragraph(p)) = blocks.last_mut() else {
            unreachable!()
        };
        // Courier New 10 pt: 11.3 pt a line, half as much again between them.
        p.props.line_spacing = Some(LineSpacing::Auto(360));
        let l = lay(blocks, 15);
        assert_eq!(
            (shape(&l).0, starts(&l, "body")[0].0),
            (page, page),
            "{above}"
        );
    }
}

/// §17.6.17: the empty paragraph that only holds a section break stays on a full page
/// (measured in modes 11 to 15); one with text goes on to the next.
#[test]
fn a_section_mark_never_starts_a_page() {
    let pages = |lines: usize, mark: &str, mode: u16| {
        let mut blocks = vec![plain("x"); lines];
        blocks.push(plain(mark));
        let doc = Document {
            sections: vec![Section::new(blocks), Section::new(vec![plain("next")])],
            compat_mode: Some(mode),
            ..Document::default()
        };
        layout_document(&doc, &mut fonts(), &mut LayoutCache::new())
            .unwrap()
            .pages
            .len()
    };
    let full = (1..200)
        .find(|n| lay(vec![plain("x"); n + 1], 15).pages.len() == 2)
        .unwrap();
    for mode in [11, 14, 15] {
        assert_eq!(pages(full - 1, "mark", mode), 2);
        assert_eq!(pages(full, "mark", mode), 3);
        assert_eq!(pages(full, "", mode), 2, "mode {mode}");
    }
}

/// Two sections of `a` and `b` columns, five and three lines long; the second line of a
/// section in `notes` has a footnote of `long` lines.
fn sections_with_notes(
    (a, b): (u16, u16),
    kind: SectionBreak,
    notes: [bool; 2],
    long: usize,
    mode: u16,
) -> LayoutDocument {
    let mut doc = Document {
        compat_mode: Some(mode),
        ..Document::default()
    };
    for (s, (cols, count)) in [(a, 5), (b, 3)].into_iter().enumerate() {
        let mut blocks = vec![plain(["a", "b"][s]); count];
        if notes[s] {
            let id = i32::try_from(s).unwrap() + 1;
            let mut p = para(["a", "b"][s], Vec::new());
            p.runs[0].content.push(RunContent::FootnoteRef(id));
            blocks[1] = Block::Paragraph(p);
            doc.footnotes.insert(id, vec![plain("n"); long]);
        }
        let mut sec = Section::new(blocks);
        sec.columns = Columns::equal(cols, Twips(400));
        sec.break_type = kind;
        doc.sections.push(sec);
    }
    layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap()
}

/// (page, left edge) of the lines with `text`, of the body or of the notes.
fn places(l: &LayoutDocument, text: &str, note: bool) -> Vec<(usize, f32)> {
    let mut out = Vec::new();
    for (i, p) in l.pages.iter().enumerate() {
        for line in &p.lines {
            let same = matches!(line.source, LineSource::Note { .. }) == note;
            if same
                && line
                    .fragments
                    .first()
                    .is_some_and(|f| f.text.starts_with(text))
            {
                out.push((i, line.fragments[0].x.round()));
            }
        }
    }
    out
}

/// §17.18.77 continuous: before compatibility mode 15 a section whose page has footnotes
/// ends that page, its columns filled one after the other; from mode 15 the next section
/// follows on the page (measured, 4 × 16 pairs of sections in modes 11, 12, 14 and 15).
#[test]
fn footnotes_end_the_page_of_a_section_before_mode_15() {
    for cols in [(1, 1), (1, 2), (2, 1), (2, 3)] {
        let page = |notes, mode| {
            let l = sections_with_notes(cols, SectionBreak::Continuous, notes, 1, mode);
            places(&l, "b", false)[0].0
        };
        for mode in [11, 14, 15] {
            assert_eq!(page([false, false], mode), 0, "{cols:?} {mode}");
            assert_eq!(page([false, true], mode), 0, "{cols:?} {mode}");
            let next = usize::from(mode < 15);
            assert_eq!(page([true, false], mode), next, "{cols:?} {mode}");
        }
    }
}

/// §17.18.77 nextColumn: only into a section of as many columns; else the next page.
#[test]
fn a_next_column_section_needs_the_same_columns() {
    for mode in [14, 15] {
        for (cols, page) in [
            ((2, 2), 0),
            ((3, 3), 0),
            ((2, 3), 1),
            ((3, 2), 1),
            ((1, 2), 1),
        ] {
            let l = sections_with_notes(cols, SectionBreak::NextColumn, [true, false], 1, mode);
            let (a, b) = (places(&l, "a", false), places(&l, "b", false));
            // The first section is not balanced.
            assert!(a.iter().all(|p| *p == a[0]), "{cols:?} {mode}");
            assert_eq!(b[0].0, page, "{cols:?} {mode}");
            assert_eq!(b[0].1 > a[0].1 + 10.0, page == 0, "{cols:?} {mode}");
        }
    }
}

/// From mode 15 all notes of a page flow through the columns of the section with the first
/// one (27 pairs of sections measured).
#[test]
fn notes_take_the_columns_of_the_first_note() {
    let columns = |cols, notes| {
        let l = sections_with_notes(cols, SectionBreak::Continuous, notes, 4, 15);
        let mut x: Vec<f32> = places(&l, "n", true).iter().map(|p| p.1).collect();
        x.dedup();
        x.len()
    };
    assert_eq!(columns((2, 1), [true, true]), 2);
    assert_eq!(columns((1, 2), [true, true]), 1);
    assert_eq!(columns((1, 2), [false, true]), 2);
}

/// Before mode 15 the notes of a column stand under it.
#[test]
fn notes_stand_under_their_column_before_mode_15() {
    let mut doc = Document {
        compat_mode: Some(14),
        ..Document::default()
    };
    let mut blocks = vec![plain("a"); 90];
    for (id, at) in [(1, 0), (2, 70)] {
        let mut p = para("a", Vec::new());
        p.runs[0].content.push(RunContent::FootnoteRef(id));
        blocks[at] = Block::Paragraph(p);
        doc.footnotes.insert(id, vec![plain("n"); 3]);
    }
    let mut sec = Section::new(blocks);
    sec.columns = Columns::equal(2, Twips(400));
    doc.sections = vec![sec];
    let l = layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap();
    let (a, n) = (places(&l, "a", false), places(&l, "n", true));
    assert_eq!(n.len(), 6);
    assert_eq!((n[0], n[2]), (a[0], a[0]));
    assert_eq!((n[3], n[5]), (a[89], a[89]));
    assert!(a[89].1 > a[0].1);
}

/// Before mode 15 the notes under a column stand on its bottom, also when the last lines of a
/// note went on to the next column.
#[test]
fn parted_notes_stand_on_the_bottom_of_their_column() {
    let mut bottoms = Vec::new();
    let mut parted = 0;
    for at in 20..60 {
        let mut blocks = vec![plain("a"); 90];
        let mut p = para("a", Vec::new());
        p.runs[0].content.push(RunContent::FootnoteRef(1));
        blocks[at] = Block::Paragraph(p);
        let mut sec = Section::new(blocks);
        sec.columns = Columns::equal(2, Twips(400));
        let mut doc = Document {
            sections: vec![sec],
            compat_mode: Some(14),
            ..Document::default()
        };
        doc.footnotes.insert(1, vec![plain(&"note ".repeat(200))]);
        let l = layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap();
        let middle = doc.sections[0].page.width.to_pt() / 2.0;
        let notes = l.pages[0]
            .lines
            .iter()
            .filter(|n| matches!(n.source, LineSource::Note { .. }));
        let (left, right): (Vec<_>, Vec<_>) =
            notes.partition(|n| n.fragments.first().is_some_and(|f| f.x < middle));
        if let Some(last) = left.last() {
            bottoms.push(last.baseline);
            parted += usize::from(!right.is_empty());
        }
    }
    assert!(parted > 1 && parted < bottoms.len(), "{parted}");
    assert!(bottoms.iter().all(|b| near(*b, bottoms[0])), "{bottoms:?}");
}

/// The body text keeps clear of the wrapped objects of its page's header, tables and pages
/// without that header not at all (§17.10.5; 48 cases measured in modes 11, 14 and 15).
#[test]
fn body_text_flows_around_the_objects_of_the_header() {
    for (wrap, mode, moved) in [
        (Wrap::Square, 14, (true, false)),
        (Wrap::Square, 15, (true, false)),
        (Wrap::TopAndBottom, 14, (false, true)),
        (Wrap::None, 15, (false, false)),
    ] {
        let object = |wrap| text_box((0.0, 0.0), (100.0, 90.0), wrap, false);
        let mut sec = Section::new(vec![plain("body"); 90]);
        sec.page.header = Twips(720);
        sec.page.margin_top = Twips(1440);
        sec.title_page = true;
        sec.headers.first = Some(vec![Block::Paragraph(para("head", vec![object(wrap)]))]);
        sec.headers.default = Some(vec![plain("head")]);
        let doc = Document {
            sections: vec![sec],
            compat_mode: Some(mode),
            ..Document::default()
        };
        let l = layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap();
        let at = starts(&l, "body");
        let next = at.iter().find(|p| p.0 == 1).unwrap();
        // The object reaches from 36 to 126 pt, the text starts at 72 pt.
        assert_eq!(at[0].2 > next.2 + 50.0, moved.0, "{wrap:?} {mode}");
        assert_eq!(at[0].1 > next.1 + 50.0, moved.1, "{wrap:?} {mode}");
        assert!(near(at[8].2, next.2), "{wrap:?} {mode}");
    }
}

/// §17.18.77 oddPage: the page left blank before the section shows no header.
#[test]
fn a_blank_page_has_no_header() {
    let mut first = Section::new(vec![plain("one")]);
    first.headers.default = Some(vec![plain("head")]);
    let mut second = Section::new(vec![plain("two")]);
    second.break_type = SectionBreak::OddPage;
    let doc = Document {
        sections: vec![first, second],
        ..Document::default()
    };
    let l = layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap();
    let lines: Vec<usize> = l.pages.iter().map(|p| p.lines.len()).collect();
    assert_eq!(lines, [2, 0, 2]);
}

/// §17.4.84 vMerge: where the page ends between two rows of a merged cell, the cell is
/// closed by a line like the cells beside it.
#[test]
fn a_merged_cell_is_closed_at_the_page_end() {
    let (n, _) = page_lines();
    let mut blocks = merged_table(n - 7, 2, 5, 3);
    let Some(Block::Table(t)) = blocks.last_mut() else {
        unreachable!()
    };
    t.props.borders = Some(bo_model::Borders::all(&bo_model::Border::single(4)));
    for r in &mut t.rows {
        r.props.cant_split = true;
    }
    let l = lay(blocks, 15);
    let under = |page: usize| -> Vec<(f32, f32)> {
        let rules = l.pages[page].items.iter().filter_map(|it| match it {
            PageItem::Rule { x1, y1, x2, y2, .. } if near(*y1, *y2) => Some((*x1, *y1)),
            _ => None,
        });
        let all: Vec<_> = rules.collect();
        let low = all.iter().fold(0.0f32, |m, r| m.max(r.1));
        all.into_iter().filter(|r| near(r.1, low)).collect()
    };
    assert!(starts(&l, "R2").iter().all(|p| p.0 == 1));
    let ends = under(0);
    assert_eq!(ends.len(), 2, "{ends:?}");
    assert_ne!(ends[0].0, ends[1].0);
}

/// §17.18.37 `exact`: text higher than its row is cut off at the row's end.
#[test]
fn text_of_a_row_of_exact_height_is_cut_off() {
    let mut blocks = merged_table(1, 1, 1, 4);
    let Some(Block::Table(t)) = blocks.last_mut() else {
        unreachable!()
    };
    t.rows[0].props.height = Some((Twips(600), bo_model::HeightRule::Exact));
    let l = lay(blocks, 15);
    let row = starts(&l, "R0");
    let end = row[0].1 + 30.0;
    assert!(near(starts(&l, "E")[0].1, end));
    for (k, (_, top, _)) in row.iter().enumerate() {
        let mut lines = l.pages[0].lines.iter();
        let line = lines.find(|l| near(l.top, *top) && l.clip.is_some());
        assert_eq!(line.is_some(), k >= 2, "line {k}");
        if let Some([_, y, _, h]) = line.and_then(|l| l.clip) {
            assert!(near(y + h, end));
        }
    }
}

/// §20.4.3.7 `largest`: from compatibility mode 15 on the larger side is that of the whole
/// line, before it that of what the other objects leave (64 pairs of objects measured).
#[test]
fn the_larger_side_counts_the_whole_line() {
    let width = {
        let p = bo_model::PageSetup::default();
        p.width.to_pt() - p.margin_left.to_pt() - p.margin_right.to_pt()
    };
    // The first gap (40 pt) is narrower than the one on the right (more than 60 pt), the
    // left side of the second object wider than its right one.
    let second = (width - 100.0) / 2.0 + 20.0;
    let start = |mode| {
        let mut objects = vec![
            text_box((0.0, 0.0), (second - 40.0, 60.0), Wrap::Square, false),
            text_box((second, 0.0), (100.0, 60.0), Wrap::Square, false),
        ];
        objects[1].anchor.as_mut().unwrap().wrap_text = WrapText::Largest;
        let l = lay(vec![Block::Paragraph(para("aa bb cc", objects))], mode);
        let left = bo_model::PageSetup::default().margin_left.to_pt();
        starts(&l, "aa")[0].2 - left
    };
    assert!(near(start(15), second - 40.0), "{}", start(15));
    assert!(near(start(14), second + 100.0), "{}", start(14));
}

/// Lines pushed down by an object with text only above and below it are broken for the
/// place they get, not for the one beside the object they left.
#[test]
fn pushed_lines_are_broken_where_they_stand() {
    let objects = vec![
        text_box((0.0, 0.0), (200.0, 40.0), Wrap::Square, false),
        text_box((250.0, 0.0), (100.0, 80.0), Wrap::TopAndBottom, false),
    ];
    let l = lay(vec![Block::Paragraph(para("aa bb cc", objects))], 15);
    let page = bo_model::PageSetup::default();
    let (_, top, left) = starts(&l, "aa")[0];
    assert!(near(left, page.margin_left.to_pt()), "{left}");
    assert!(near(top, page.margin_top.to_pt() + 80.0), "{top}");
}

fn spaced(mut p: Paragraph, before: f32, after: f32) -> Block {
    p.props.space_before = Some(Twips((before * 20.0) as i32));
    p.props.space_after = Some(Twips((after * 20.0) as i32));
    Block::Paragraph(p)
}

/// An object is placed from the space after the paragraph above; the last line there stands
/// beside it when they meet, before compatibility mode 15 also when it starts in that space
/// (layout round 19).
#[test]
fn object_in_the_spacing_catches_the_line_above() {
    let left = bo_model::PageSetup::default().margin_left.to_pt();
    for (mode, after, before, y, caught) in [
        (14, 10.0, 0.0, -1.0, true),
        (14, 10.0, 0.0, 1.0, false),
        (14, 4.0, 10.0, -1.0, true),
        (15, 10.0, 0.0, -5.0, false),
        (15, 0.0, 10.0, -1.0, true),
        (15, 6.0, 6.0, -3.0, false),
        (15, 4.0, 10.0, -5.0, true),
        (15, 4.0, 10.0, -3.0, false),
    ] {
        let object = text_box((0.0, y), (100.0, 40.0), Wrap::Square, false);
        let l = lay(
            vec![
                plain("first"),
                spaced(para("above", Vec::new()), 0.0, after),
                spaced(para("body", vec![object]), before, 0.0),
            ],
            mode,
        );
        let x = |w: &str| starts(&l, w)[0].2;
        assert!(near(x("first"), left) && near(x("body"), left + 100.0));
        let at = if caught { left + 100.0 } else { left };
        assert!(near(x("above"), at), "{mode} {after} {before} {y}");
        let above = starts(&l, "above")[0].1;
        let top = shape(&l).2;
        // Its own area does not push it aside.
        assert!(near(shape(&l).1, left), "{mode} {after} {before} {y}");
        assert!(
            near(top, above + 12.0 + after + y),
            "{mode} {after} {before} {y}"
        );
    }
}

/// The space before that exceeds the space after above belongs to the first line: an object
/// beside that space stands beside the line, one text does not flow beside takes the line
/// with the space below itself (layout round 19).
#[test]
fn space_before_belongs_to_the_first_line() {
    let left = bo_model::PageSetup::default().margin_left.to_pt();
    for mode in [14, 15] {
        // The object belongs to the line above (12 pt high) and ends `y` + 8 below its top.
        for (after, before, y, beside) in [
            (0.0, 12.0, 3.0, false),
            (0.0, 12.0, 5.0, true),
            (12.0, 0.0, 15.0, false),
            (6.0, 12.0, 9.0, false),
            (6.0, 12.0, 11.0, true),
        ] {
            let object = text_box((0.0, y), (100.0, 8.0), Wrap::Square, false);
            let l = lay(
                vec![
                    plain("first"),
                    spaced(para("above", vec![object]), 0.0, after),
                    spaced(para("body", Vec::new()), before, 0.0),
                    plain("next"),
                ],
                mode,
            );
            let at = if beside { left + 100.0 } else { left };
            let got = starts(&l, "body")[0].2;
            assert!(near(got, at), "{mode} {after} {before} {y}");
            assert!(near(starts(&l, "next")[0].2, left));
        }
        for y in [8.0, 16.0, 24.0, 32.0] {
            let object = text_box((0.0, y), (100.0, 8.0), Wrap::TopAndBottom, false);
            let l = lay(
                vec![
                    plain("above"),
                    spaced(para("body", vec![object]), 40.0, 0.0),
                    plain("next"),
                ],
                mode,
            );
            let above = starts(&l, "above")[0].1;
            let body = starts(&l, "body")[0].1;
            assert!(near(shape(&l).2, above + 12.0 + y), "{mode} {y}");
            assert!(near(body, above + 12.0 + y + 8.0 + 40.0), "{mode} {y}");
            assert!(near(starts(&l, "next")[0].1, body + 12.0));
        }
    }
}

/// Before compatibility mode 15 a paragraph keeps its space before after its own page break,
/// less the space after above; from then on wrapped objects stay below the top margin
/// (layout round 19).
#[test]
fn page_top_by_compatibility_mode() {
    let top = bo_model::PageSetup::default().margin_top.to_pt();
    for (mode, space, y) in [(14, 12.0, -10.0), (15, 0.0, 0.0)] {
        let mut body = para("body", Vec::new());
        body.props.page_break_before = Some(true);
        let l = lay(
            vec![
                spaced(para("above", Vec::new()), 0.0, 8.0),
                spaced(body, 20.0, 0.0),
            ],
            mode,
        );
        let (page, at, _) = starts(&l, "body")[0];
        assert!(page == 1 && near(at, top + space), "{mode} {at}");
        let object = text_box((0.0, -10.0), (100.0, 30.0), Wrap::Square, false);
        let l = lay(vec![Block::Paragraph(para("body", vec![object]))], mode);
        assert!(near(shape(&l).2, top + y), "{mode}");
        let object = text_box((0.0, -10.0), (100.0, 30.0), Wrap::None, false);
        let l = lay(vec![Block::Paragraph(para("body", vec![object]))], mode);
        assert!(near(shape(&l).2, top - 10.0), "{mode}");
    }
}

/// An object goes to the next page with its paragraph (layout round 19).
#[test]
fn object_goes_with_its_paragraph() {
    let top = bo_model::PageSetup::default().margin_top.to_pt();
    let (n, _) = page_lines();
    for mode in [14, 15] {
        for wrap in [Wrap::None, Wrap::Square] {
            let mut blocks: Vec<Block> = (0..n).map(|_| plain("pppp")).collect();
            let object = text_box((0.0, 5.0), (100.0, 40.0), wrap, false);
            blocks.push(spaced(para("body", vec![object]), 20.0, 0.0));
            let l = lay(blocks, mode);
            assert_eq!(starts(&l, "body")[0].0, 1, "{mode}");
            let s = shape(&l);
            assert!(s.0 == 1 && near(s.2, top + 5.0), "{mode} {s:?}");
        }
    }
}

/// Before compatibility mode 15 the space after belongs to a paragraph's last line beside an
/// object: the line stands beside what starts in it, and both must fit on the page (layout
/// round 19).
#[test]
fn space_after_belongs_to_the_last_line_beside_an_object() {
    let left = bo_model::PageSetup::default().margin_left.to_pt();
    for (mode, y, beside) in [(14, 14.0, true), (14, 23.0, false), (15, 14.0, false)] {
        let object = text_box((0.0, y), (100.0, 40.0), Wrap::Square, false);
        let l = lay(
            vec![
                spaced(para("body", vec![object]), 0.0, 10.0),
                plain("next"),
                plain("next"),
            ],
            mode,
        );
        let at = if beside { left + 100.0 } else { left };
        assert!(near(starts(&l, "body")[0].2, at), "{mode} {y}");
    }
    let (n, rest) = page_lines();
    for (mode, height, page) in [
        (14, n as f32 * 12.0, 1),
        (14, 24.0, 0),
        (15, n as f32 * 12.0, 0),
    ] {
        let object = text_box((0.0, 0.0), (100.0, height), Wrap::Square, false);
        let mut blocks = vec![Block::Paragraph(para("pppp", vec![object]))];
        blocks.extend((2..n).map(|_| plain("pppp")));
        blocks.push(spaced(para("last", Vec::new()), 0.0, rest + 5.0));
        blocks.push(plain("next"));
        let l = lay(blocks, mode);
        assert_eq!(starts(&l, "last")[0].0, page, "{mode} {height}");
    }
}

/// A one-cell table 200 pt wide without cell margins.
fn one_cell(blocks: Vec<Block>) -> Block {
    Block::Table(bo_model::Table {
        grid: vec![Twips(4000)],
        rows: vec![bo_model::Row {
            cells: vec![bo_model::Cell {
                blocks,
                ..bo_model::Cell::default()
            }],
            ..bo_model::Row::default()
        }],
        props: bo_model::TableProps {
            fixed_layout: true,
            cell_margin: Some((Twips(0), Twips(0))),
            ..bo_model::TableProps::default()
        },
        ..bo_model::Table::default()
    })
}

/// The text of a table cell flows around the objects anchored in it, also above the anchor;
/// the row holds them (layout round 19).
#[test]
fn cell_text_flows_around_its_objects() {
    for mode in [14, 15] {
        let lay_cell = |wrap: Wrap, align: Option<&str>, y: f32| {
            let mut object = text_box((0.0, y), (60.0, 40.0), wrap, false);
            if let Some(a) = &mut object.anchor {
                a.h_align = align.map(Into::into);
            }
            let l = lay(
                vec![
                    one_cell(vec![
                        plain("first"),
                        Block::Paragraph(para("body", vec![object])),
                        plain("last"),
                    ]),
                    plain("after"),
                ],
                mode,
            );
            let at = |w: &str| {
                let s = starts(&l, w)[0];
                (s.1, s.2)
            };
            (at("first"), at("body"), at("last"), at("after"), shape(&l))
        };
        let (first, body, last, after, object) = lay_cell(Wrap::None, None, 0.0);
        let left = first.1;
        assert!(near(body.1, left) && near(last.1, left) && near(object.2, body.0));
        assert!(near(after.0, last.0 + 12.0), "no room for it in the row");

        let (first, body, last, after, object) = lay_cell(Wrap::Square, None, 0.0);
        assert!(near(first.1, left), "{mode}");
        assert!(near(body.1, left + 60.0) && near(last.1, left + 60.0));
        assert!(
            near(after.0, object.2 + 40.0),
            "{mode} {after:?} {object:?}"
        );

        // Six points up: the line above stands beside it too.
        let (first, body, _, _, object) = lay_cell(Wrap::Square, None, -6.0);
        assert!(near(first.1, left + 60.0) && near(body.1, left + 60.0));
        assert!(near(object.2, body.0 - 6.0), "{mode}");

        let (_, body, _, _, object) = lay_cell(Wrap::Square, Some("right"), 0.0);
        assert!(
            near(body.1, left) && near(object.1, left + 140.0),
            "{mode} {object:?}"
        );

        let (first, body, last, _, object) = lay_cell(Wrap::TopAndBottom, None, 0.0);
        assert!(near(object.2, first.0 + 12.0));
        assert!(near(body.0, object.2 + 40.0) && near(last.0, body.0 + 12.0));
    }
}

/// From compatibility mode 15 on the text of a header flows around its own objects, which are
/// placed from the top of the space before as in the body (layout round 19).
#[test]
fn header_text_flows_around_its_objects() {
    let left = bo_model::PageSetup::default().margin_left.to_pt();
    for (wrap, mode, x, y) in [
        (Wrap::None, 14, 0.0, 20.0),
        (Wrap::None, 15, 0.0, 20.0),
        (Wrap::Square, 14, 0.0, 20.0),
        (Wrap::Square, 15, 60.0, 20.0),
        (Wrap::TopAndBottom, 14, 0.0, 20.0),
        (Wrap::TopAndBottom, 15, 0.0, 44.0),
    ] {
        let object = text_box((0.0, 0.0), (60.0, 24.0), wrap, false);
        let mut sec = Section::new(vec![plain("body")]);
        sec.page.header = Twips(720);
        sec.page.margin_top = Twips(2880);
        sec.headers.default = Some(vec![spaced(para("head", vec![object]), 20.0, 0.0)]);
        let doc = Document {
            sections: vec![sec],
            compat_mode: Some(mode),
            ..Document::default()
        };
        let l = layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap();
        let head = l.pages[0]
            .lines
            .iter()
            .find(|l| l.fragments.iter().any(|f| f.text.starts_with("head")))
            .unwrap();
        assert!(near(shape(&l).2, 36.0), "{wrap:?} {mode}");
        assert!(near(head.fragments[0].x, left + x), "{wrap:?} {mode}");
        assert!(near(head.top, 36.0 + y), "{wrap:?} {mode} {}", head.top);
    }
}

/// So it does around those placed from the page or the top margin (layout round 19).
#[test]
fn header_text_flows_around_objects_of_the_page() {
    let left = bo_model::PageSetup::default().margin_left.to_pt();
    for (relative, y) in [("page", 40.0), ("topMargin", 40.0), ("margin", -104.0)] {
        for (mode, x) in [(14, 0.0), (15, 60.0)] {
            let mut object = text_box((0.0, y), (60.0, 24.0), Wrap::Square, false);
            if let Some(a) = &mut object.anchor {
                a.v_relative = relative.into();
            }
            let mut sec = Section::new(vec![plain("body")]);
            sec.page.header = Twips(720);
            sec.page.margin_top = Twips(2880);
            sec.headers.default = Some(vec![
                plain("head"),
                Block::Paragraph(para("under", vec![object])),
            ]);
            let doc = Document {
                sections: vec![sec],
                compat_mode: Some(mode),
                ..Document::default()
            };
            let l = layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap();
            assert!(near(shape(&l).2, 40.0), "{relative} {mode}");
            for (word, top) in [("head", 36.0), ("under", 48.0)] {
                let line = l.pages[0]
                    .lines
                    .iter()
                    .find(|l| l.fragments.iter().any(|f| f.text.starts_with(word)))
                    .unwrap();
                let at = (line.fragments[0].x, line.top);
                assert!(near(at.0, left + x) && near(at.1, top), "{relative} {mode}");
            }
        }
    }
}

/// At the top of a page: an object placed further down catches the lines of the paragraph the
/// page starts with, and a line pushed below an object gets the space before the page top
/// dropped (layout round 19).
#[test]
fn objects_at_the_top_of_a_page() {
    let left = bo_model::PageSetup::default().margin_left.to_pt();
    let top = bo_model::PageSetup::default().margin_top.to_pt();
    for mode in [14, 15] {
        let mut first = para("first", Vec::new());
        first.props.page_break_before = Some(true);
        let object = text_box((0.0, -12.0), (100.0, 30.0), Wrap::Square, false);
        let l = lay(
            vec![
                plain("before"),
                Block::Paragraph(first),
                Block::Paragraph(para("body", vec![object])),
            ],
            mode,
        );
        let s = shape(&l);
        assert!(
            s.0 == 1 && near(s.1, left) && near(s.2, top),
            "{mode} {s:?}"
        );
        for w in ["first", "body"] {
            let at = starts(&l, w)[0];
            assert!(at.0 == 1 && near(at.2, left + 100.0), "{mode} {w} {at:?}");
        }
        assert!(near(starts(&l, "before")[0].2, left));

        let (n, _) = page_lines();
        let mut blocks: Vec<Block> = (0..n).map(|_| plain("pppp")).collect();
        let object = text_box((0.0, 5.0), (100.0, 40.0), Wrap::TopAndBottom, false);
        blocks.push(spaced(para("body", vec![object]), 20.0, 0.0));
        let l = lay(blocks, mode);
        let at = starts(&l, "body")[0];
        assert!(at.0 == 1 && near(at.1, top + 65.0), "{mode} {at:?}");
    }
}

/// Text pushed down by an object of a later paragraph takes the objects it does not flow
/// around with it (layout round 19).
#[test]
fn objects_without_wrapping_follow_their_paragraph() {
    let top = bo_model::PageSetup::default().margin_top.to_pt();
    for mode in [14, 15] {
        let band = text_box((0.0, -12.0), (100.0, 40.0), Wrap::TopAndBottom, false);
        let free = text_box((0.0, 0.0), (100.0, 20.0), Wrap::None, false);
        let l = lay(
            vec![
                plain("first"),
                plain("above"),
                Block::Paragraph(para("body", vec![band, free])),
            ],
            mode,
        );
        assert!(near(starts(&l, "above")[0].1, top + 52.0), "{mode}");
        let body = starts(&l, "body")[0].1;
        let mut tops: Vec<f32> = l.pages[0]
            .items
            .iter()
            .filter_map(|i| match i {
                PageItem::Shape { y, .. } => Some(*y),
                _ => None,
            })
            .collect();
        tops.sort_by(f32::total_cmp);
        assert!(near(tops[0], top + 12.0), "{mode} {tops:?}");
        assert!(
            tops.iter().any(|y| near(*y, body)),
            "{mode} {tops:?} {body}"
        );
    }
}

/// Rows at the foot of a page (layout round 19): a row of five lines with room for three, its
/// second cell of one line in the middle, then a plain row.
fn split_table(heading: bool, tall: usize, mode: u16) -> LayoutDocument {
    let mut t = bo_model::Table::simple(2, 2, Twips(4000));
    t.rows[0].props.header = heading;
    t.rows[0].cells[0].blocks = (0..tall).map(|i| plain(&format!("a{i}"))).collect();
    t.rows[0].cells[1].blocks = vec![plain("v")];
    t.rows[0].cells[1].props.v_align = Some(bo_model::CellVAlign::Center);
    t.rows[1].cells[0].blocks = vec![plain("y")];
    t.rows[1].cells[1].blocks = vec![plain("y")];
    let mut blocks: Vec<Block> = (0..page_lines().0 - 3).map(|_| plain("pppp")).collect();
    blocks.push(Block::Table(t));
    lay(blocks, mode)
}

/// §17.4.84 vAlign: a cell is aligned within the part of its row that a page shows.
#[test]
fn a_cell_is_centred_in_the_first_part_of_its_row() {
    for mode in [14, 15] {
        let l = split_table(false, 5, mode);
        let first = starts(&l, "a0")[0];
        assert_eq!((first.0, starts(&l, "a3")[0].0), (0, 1), "{mode}");
        let v = starts(&l, "v")[0];
        assert_eq!(v.0, 0);
        assert!(near(v.1, first.1 + 12.0), "{mode} {v:?} {first:?}");
    }
}

/// §17.4.78 tblHeader: a heading row is not split at the foot of a page; one taller than a
/// page is, from the top of the next.
#[test]
fn a_heading_row_goes_on_whole() {
    let top = bo_model::PageSetup::default().margin_top.to_pt();
    for mode in [14, 15] {
        let l = split_table(true, 5, mode);
        for word in ["a0", "a4", "y"] {
            assert_eq!(starts(&l, word)[0].0, 1, "{mode} {word}");
        }
        assert!(starts(&l, "a0")[0].1 < top + 1.0, "{mode}");
        let l = split_table(true, page_lines().0 + 9, mode);
        assert_eq!(starts(&l, "a0")[0].0, 1, "{mode}");
        let last = format!("a{}", page_lines().0 + 8);
        assert_eq!(starts(&l, &last)[0].0, 2, "{mode}");
    }
}

/// From compatibility mode 15 on the text of a footer flows around the objects placed by the
/// page, from the place the footer has without them (layout round 20).
#[test]
fn footer_text_flows_around_objects_of_the_page() {
    let setup = bo_model::PageSetup::default();
    let (left, height) = (setup.margin_left.to_pt(), setup.height.to_pt());
    // Two lines of 12 pt above a footer distance of 36 pt.
    let top = height - 36.0 - 24.0;
    let beside = |relative: &str| match relative {
        "bottomMargin" => top - (height - 144.0),
        _ => top,
    };
    for relative in ["page", "bottomMargin"] {
        for (wrap, mode, x, y) in [
            (Wrap::Square, 14, 0.0, 0.0),
            (Wrap::Square, 15, 60.0, 0.0),
            (Wrap::TopAndBottom, 14, 0.0, 0.0),
            (Wrap::TopAndBottom, 15, 0.0, 24.0),
        ] {
            let mut object = text_box((0.0, beside(relative)), (60.0, 24.0), wrap, false);
            if let Some(a) = &mut object.anchor {
                a.v_relative = relative.into();
            }
            let mut sec = Section::new(vec![plain("body")]);
            sec.page.footer = Twips(720);
            sec.page.margin_bottom = Twips(2880);
            sec.footers.default = Some(vec![
                plain("foot"),
                Block::Paragraph(para("under", vec![object])),
            ]);
            let doc = Document {
                sections: vec![sec],
                compat_mode: Some(mode),
                ..Document::default()
            };
            let l = layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap();
            for (word, at) in [("foot", top), ("under", top + 12.0)] {
                let line = l.pages[0]
                    .lines
                    .iter()
                    .find(|l| l.fragments.iter().any(|f| f.text.starts_with(word)))
                    .unwrap();
                let got = (line.fragments[0].x, line.top);
                assert!(
                    near(got.0, left + x) && near(got.1, at + y),
                    "{relative} {wrap:?} {mode} {got:?}"
                );
            }
        }
    }
}

/// From compatibility mode 15 on a line keeps the distances above and below from a tight wrap's
/// polygon too: beside a slope the text starts that much further out (layout round 20).
#[test]
fn a_tight_wrap_keeps_its_distance_below_a_slope() {
    let start = |mode: u16| {
        let mut object = text_box((0.0, 0.0), (90.0, 90.0), Wrap::Tight, false);
        if let Some(a) = &mut object.anchor {
            a.polygon = Some([0, 0, 21_600, 21_600]);
            a.polygon_points = vec![(0, 0), (21_600, 21_600), (0, 21_600)];
            a.dist = [4.0, 4.0, 0.0, 0.0].map(Emu::from_pt);
        }
        let l = lay(vec![Block::Paragraph(para("body", vec![object]))], mode);
        starts(&l, "body")[0].2
    };
    let left = bo_model::PageSetup::default().margin_left.to_pt();
    // The line is 12 pt high and the slope one to one.
    assert!(near(start(14), left + 12.0), "{}", start(14));
    assert!(near(start(15), left + 16.0), "{}", start(15));
}

/// A line, then a section of two columns with paragraphs of `lines` lines, then a line of a
/// third section with `next` before it: the lines in the first column, and how far below the
/// first section the third one starts.
fn evened(
    head: usize,
    lines: &[usize],
    (before, after): (i32, i32),
    next: i32,
    mode: u16,
) -> (usize, f32, LayoutDocument) {
    let spaced = |text: &str, n: usize, before: i32, after: i32| {
        let mut p = para(text, Vec::new());
        for _ in 1..n {
            p.runs[0].content.push(RunContent::LineBreak);
            p.runs[0].content.push(RunContent::Text(text.into()));
        }
        p.props.space_before = Some(Twips(before * 20));
        p.props.space_after = Some(Twips(after * 20));
        p.props.widow_control = Some(false);
        Block::Paragraph(p)
    };
    let mut columns = Section::new(
        lines
            .iter()
            .map(|n| spaced("p", *n, before, after))
            .collect(),
    );
    columns.columns = Columns::equal(2, Twips(400));
    columns.break_type = SectionBreak::Continuous;
    let mut last = Section::new(vec![spaced("h", 1, next, 0)]);
    last.break_type = SectionBreak::Continuous;
    let doc = Document {
        sections: vec![Section::new(vec![plain("c"); head]), columns, last],
        compat_mode: Some(mode),
        ..Document::default()
    };
    let l = layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap();
    let p = starts(&l, "p");
    let left = p.iter().filter(|q| near(q.2, p[0].2)).count();
    let top = starts(&l, "c")[head - 1].1 + 12.0;
    let below = starts(&l, "h")[0].1 - top;
    (left, below, l)
}

/// §17.18.77 continuous: how high the columns become, and where the next section starts
/// (measured, 1183 sections of two and three columns in modes 14 and 15).
#[test]
fn evened_columns_grow_by_lines_and_keep_their_space_after() {
    for (lines, spacing, next, mode, left, below) in [
        (&[4, 4, 4][..], (0, 6), 10, 15, 6, 88.0),
        (&[4, 4, 4], (0, 6), 10, 14, 6, 85.0),
        (&[3, 3, 5, 4], (12, 8), 24, 15, 7, 136.0),
        (&[3, 3, 5, 4], (12, 8), 24, 14, 8, 148.0),
    ] {
        let got = evened(1, lines, spacing, next, mode);
        assert_eq!(got.0, left, "{lines:?} {mode}");
        assert!(near(got.1, below), "{lines:?} {mode}: {}", got.1);
    }
}

/// The space between two paragraphs parted by the end of a column is there again when both
/// come into one column.
#[test]
fn evened_columns_keep_the_space_between_paragraphs() {
    let (full, _) = page_lines();
    for room in 6..20 {
        let (_, _, l) = evened(full - room, &[1; 6], (0, 6), 0, 15);
        let p = starts(&l, "p");
        for q in p.windows(2).filter(|q| near(q[0].2, q[1].2)) {
            assert!(near(q[1].1 - q[0].1, 18.0), "{room}: {p:?}");
        }
    }
}
