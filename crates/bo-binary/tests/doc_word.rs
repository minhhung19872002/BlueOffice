//! `.doc` files written by the reference word processor from texts of our own
//! (`tests/data/doc-*.doc`, no personal data), one per kind of content.
#![allow(clippy::unwrap_used)]

use bo_binary::{read_doc_lost, DocLost};
use bo_model::{
    Alignment, Block, Color, Document, DropCap, Emu, HalfPoints, HeightRule, Image, NumFormat,
    RunContent, Table, TableWidth, TextAnchor, Twips, Underline, VMerge, VertAlign, Wrap,
};

fn open(name: &str) -> (Document, Vec<DocLost>) {
    let path = format!("{}/tests/data/{name}.doc", env!("CARGO_MANIFEST_DIR"));
    let (doc, lost) = read_doc_lost(&std::fs::read(path).unwrap()).unwrap();
    (doc, lost.into_iter().collect())
}

/// The reader has nothing to tell it leaves out.
#[test]
fn all_of_these_is_read() {
    for name in [
        "doc-tables",
        "doc-headers",
        "doc-notes",
        "doc-fields",
        "doc-lists",
        "doc-pictures",
        "doc-changes",
        "doc-styles",
        "doc-shapes",
        "doc-drawings",
        "doc-group",
        "doc-objects",
        "doc-form",
        "doc-equations",
        "doc-rows",
    ] {
        assert_eq!(open(name).1, [], "{name}");
    }
}

fn table(blocks: &[Block]) -> &Table {
    let mut tables = blocks.iter().filter_map(|b| match b {
        Block::Table(t) => Some(t),
        _ => None,
    });
    tables.next().expect("a table")
}

fn text(blocks: &[Block]) -> String {
    let lines: Vec<String> = (blocks.iter().filter_map(Block::as_paragraph))
        .map(bo_model::Paragraph::plain_text)
        .collect();
    lines.join("|")
}

#[test]
fn a_table_with_merged_cells_and_one_inside() {
    let (doc, _) = open("doc-tables");
    let blocks = &doc.sections[0].blocks;
    assert!(matches!(
        blocks[..3],
        [Block::Paragraph(_), Block::Table(_), Block::Paragraph(_)]
    ));
    let t = table(blocks);
    assert_eq!(t.props.align, Some(Alignment::Center));
    assert_eq!(t.grid, [1200, 2400, 1800].map(Twips));
    assert!(t.props.borders.as_ref().unwrap().inside_v.is_some());
    let spans = |r: usize| Vec::from_iter(t.rows[r].cells.iter().map(|c| c.props.grid_span));
    assert_eq!(
        [spans(0), spans(1), spans(2)],
        [vec![2, 1], vec![1; 3], vec![1; 3]]
    );
    // Rows with merged cells carry sprmTFCantSplit90, which says nothing about the row.
    assert!(t.rows.iter().all(|r| !r.props.cant_split));
    let first = &t.rows[0].cells[0];
    assert_eq!(text(&first.blocks), "Ô 1.1|Ô 1.2");
    assert_eq!(first.props.width, Some(TableWidth::Dxa(Twips(3600))));
    let orange = Color {
        r: 0xFF,
        g: 0xC0,
        b: 0,
    };
    assert_eq!(first.props.shading, Some(orange));
    assert!(t.rows[0].props.header && !t.rows[1].props.header);
    assert_eq!(
        t.rows[1].props.height,
        Some((Twips(600), HeightRule::AtLeast))
    );
    assert_eq!(t.rows[1].cells[0].props.v_merge, Some(VMerge::Restart));
    assert_eq!(t.rows[2].cells[0].props.v_merge, Some(VMerge::Continue));
    assert_eq!(text(&t.rows[2].cells[2].blocks), "Ô 3.3");
    let inner = table(&t.rows[2].cells[1].blocks);
    let words = Vec::from_iter(inner.rows[0].cells.iter().map(|c| text(&c.blocks)));
    assert_eq!(words, ["trong 1", "trong 2"]);
}

#[test]
fn headers_and_footers_of_each_section() {
    let (doc, _) = open("doc-headers");
    assert!(doc.even_and_odd_headers);
    let [one, two] = &doc.sections[..] else {
        panic!("two sections");
    };
    assert!(one.title_page);
    let words = |b: &Option<Vec<Block>>| b.as_deref().map(text);
    let (h, f) = (&one.headers, &one.footers);
    assert_eq!(words(&h.default).as_deref(), Some("Đầu trang lẻ"));
    assert_eq!(words(&h.first).as_deref(), Some("Đầu trang đầu"));
    assert_eq!(words(&h.even).as_deref(), Some("Đầu trang chẵn"));
    assert_eq!(words(&f.default).as_deref(), Some("Chân trang lẻ"));
    // The header goes on, the footer is another.
    assert_eq!(two.headers.default, None);
    assert_eq!(
        words(&two.footers.default).as_deref(),
        Some("Chân phần hai")
    );
    assert!(two.page.width > two.page.height && one.page.width < one.page.height);
    assert_eq!((one.columns.count, two.columns.count), (1, 2));
}

#[test]
fn notes_at_the_foot_and_at_the_end() {
    let (doc, _) = open("doc-notes");
    let refs = |n: usize| -> Vec<RunContent> {
        let p = doc.sections[0].blocks[n].as_paragraph().unwrap();
        let items = p.runs.iter().flat_map(|r| r.content.clone());
        items
            .filter(|c| matches!(c, RunContent::FootnoteRef(_) | RunContent::EndnoteRef(_)))
            .collect()
    };
    assert_eq!(refs(0), [RunContent::FootnoteRef(1)]);
    assert_eq!(refs(1), [RunContent::FootnoteRef(2)]);
    assert_eq!(
        refs(2),
        [RunContent::EndnoteRef(1), RunContent::FootnoteRef(3)]
    );
    let words = Vec::from_iter(doc.footnotes.values().map(|b| text(b).trim().to_owned()));
    assert_eq!(words, ["Chú thích một", "Chú thích hai", "* Dấu riêng"]);
    // Its mark is typed too.
    let end = text(&doc.endnotes[&1]);
    assert_eq!(end.trim(), "* Chú thích cuối tài liệu");
    let first = doc.footnotes[&1][0].as_paragraph().unwrap();
    assert_eq!(first.runs[0].content, [RunContent::NoteMark]);
}

fn items(p: &bo_model::Paragraph) -> Vec<&RunContent> {
    p.runs.iter().flat_map(|r| &r.content).collect()
}

#[test]
fn fields_links_and_bookmarks() {
    let (doc, _) = open("doc-fields");
    let p = |n: usize| doc.sections[0].blocks[n].as_paragraph().unwrap();
    let field = |p: &bo_model::Paragraph, code: &str| {
        (items(p).into_iter()).any(|c| {
            matches!(c, RunContent::Field { instr, cached, .. }
                if instr.starts_with(code) && !cached.is_empty())
        })
    };
    assert!(field(p(0), "PAGE"), "{:?}", items(p(0)));
    let link = p(1).runs.iter().find(|r| r.props.link.is_some()).unwrap();
    assert_eq!(
        link.props.link.as_deref(),
        Some("https://example.com/a#phan-1")
    );
    assert_eq!(
        link.props.link_extra.as_ref().unwrap().tip.as_deref(),
        Some("Mở ra")
    );
    assert_eq!(p(1).plain_text(), "Mở trang này");
    let marks: Vec<&str> = (items(p(2)).into_iter())
        .filter_map(|c| match c {
            RunContent::Markup(r) => Some(&*r.xml),
            _ => None,
        })
        .collect();
    assert!(
        marks[0].contains(r#"w:name="dich""#) && marks[1].starts_with("<w:bookmarkEnd"),
        "{marks:?}"
    );
    assert!(field(p(3), r"REF dich \h"), "{:?}", items(p(3)));
    assert_eq!(p(3).runs[0].props.link.as_deref(), Some("#dich"));
}

#[test]
fn lists_are_numbering() {
    let (doc, _) = open("doc-lists");
    let p = |n: usize| doc.sections[0].blocks[n].as_paragraph().unwrap();
    let nums: Vec<_> = (0..7).map(|n| p(n).props.num).collect();
    let ilvl = |n: usize| nums[n].map(|r| r.ilvl);
    assert_eq!([0, 1, 2, 3].map(ilvl), [0, 1, 1, 0].map(Some));
    let one = nums[0].unwrap().num_id;
    assert!(nums[..4].iter().all(|r| r.unwrap().num_id == one));
    assert_eq!(nums[5], None);
    assert_ne!(nums[6].unwrap().num_id, one);
    let level = |n: usize| {
        let r = nums[n].unwrap();
        let num = doc.numbering.nums.iter().find(|x| x.id == r.num_id);
        let id = num.unwrap().abstract_id;
        let list = doc.numbering.abstracts.iter().find(|a| a.id == id);
        &list.unwrap().levels[usize::from(r.ilvl)]
    };
    assert_eq!(level(0).format, NumFormat::Decimal);
    assert_eq!(level(1).format, NumFormat::LowerLetter);
    assert!(level(0).text.starts_with("%1") && level(1).text.starts_with("%2"));
    assert_eq!(level(4).format, NumFormat::Bullet);
    // The words have no number of their own.
    assert_eq!(p(0).plain_text(), "Điều thứ nhất");
}

#[test]
fn pictures_in_the_line() {
    let (doc, _) = open("doc-pictures");
    let picture = |n: usize| {
        let p = doc.sections[0].blocks[n].as_paragraph().unwrap();
        (items(p).into_iter())
            .find_map(|c| match c {
                RunContent::Image(i) => Some(&**i),
                _ => None,
            })
            .unwrap()
    };
    let (png, jpeg) = (picture(0), picture(1));
    assert_eq!(png.media, "/word/media/image1.png");
    assert!(doc.media[&png.media].starts_with(b"\x89PNG"));
    // 80 × 40 pt, to the tenth of a percent it is stored in.
    assert!((png.width.0 - 80 * 12_700).abs() < 1_300, "{}", png.width.0);
    assert!(
        (png.height.0 - 40 * 12_700).abs() < 1_300,
        "{}",
        png.height.0
    );
    assert_eq!(png.description, "Ô màu xanh");
    assert_eq!(png.crop, None);
    assert!(doc.media[&jpeg.media].starts_with(b"\xFF\xD8"));
    let [left, top, right, bottom] = jpeg.crop.unwrap();
    assert!(left > 0 && [top, right, bottom] == [0; 3]);
}

#[test]
fn comments_and_tracked_changes() {
    let (doc, _) = open("doc-changes");
    let p = |n: usize| doc.sections[0].blocks[n].as_paragraph().unwrap();
    let [comment] = &doc.comments[..] else {
        panic!("one comment");
    };
    assert_eq!(text(&comment.blocks), "Ý kiến góp ý");
    assert!(comment.date.is_some() && !comment.author.is_empty());
    let marks: Vec<_> = (items(p(1)).into_iter())
        .filter(|c| {
            matches!(
                c,
                RunContent::CommentStart(_) | RunContent::CommentEnd(_) | RunContent::CommentRef(_)
            )
        })
        .collect();
    let id = comment.id;
    assert_eq!(
        marks,
        [
            &RunContent::CommentStart(id),
            &RunContent::CommentEnd(id),
            &RunContent::CommentRef(id)
        ]
    );
    let run = |n: usize, of: fn(&bo_model::RunProps) -> bool| {
        let runs = p(n).runs.iter().filter(|r| of(&r.props));
        runs.map(bo_model::Run::plain_text).collect::<String>()
    };
    assert_eq!(run(0, |r| r.del.is_some()).trim(), "cũ");
    assert_eq!(run(1, |r| r.ins.is_some()).trim(), "Mới");
    let bold = p(0).runs.iter().find(|r| r.props.change.is_some()).unwrap();
    assert_eq!(bold.props.bold, Some(true));
    assert_ne!(bold.props.change.as_ref().unwrap().old.bold, Some(true));
    assert!(bold.props.change.as_ref().unwrap().info.date.is_some());
}

/// A paragraph has the name of its style, and only what differs from it.
#[test]
fn styles_and_what_is_said_besides() {
    let hex = |c| Color::from_hex(c).unwrap();
    let (doc, _) = open("doc-styles");
    let blocks = &doc.sections[0].blocks;
    let paras: Vec<_> = blocks.iter().filter_map(Block::as_paragraph).collect();
    assert_eq!(paras[0].props.style.as_deref(), Some("Heading1"));
    assert_eq!(paras[0].props.outline_level, None);

    let own = paras[1].props.style.as_deref().unwrap();
    assert_eq!(paras[1].props.align, Some(Alignment::Right));
    assert_eq!(paras[1].props.shading, None);
    let mut styles = doc.styles.styles.iter();
    let style = styles.find(|s| s.id == own).unwrap();
    assert_eq!(style.name, "Khung riêng");
    assert_eq!(style.based_on.as_deref(), Some("Normal"));
    assert_eq!(style.rpr.font.as_deref(), Some("Arial"));
    assert_eq!(style.rpr.size, Some(HalfPoints(26)));
    assert_eq!(style.ppr.shading, Some(hex("FFFFCC")));
    assert!(style.ppr.borders.is_some());
    assert_eq!(style.ppr.keep_next, Some(true));
    assert_eq!(style.ppr.space_after, Some(Twips(120)));

    let run = |k: usize, text: &str| {
        let mut runs = paras[k].runs.iter();
        let found = runs.find(|r| r.plain_text().contains(text));
        &found.unwrap_or_else(|| panic!("{text}")).props
    };
    assert_eq!(run(2, "Đậm").style.as_deref(), Some("Strong"));
    let wavy = run(2, "nghiêng");
    assert_eq!(wavy.italic, Some(true));
    assert_eq!(wavy.underline, Some(Underline::Wave));
    assert_eq!(wavy.underline_color, Some(hex("FF0000")));
    assert_eq!(run(2, "trên").vert_align, Some(VertAlign::Superscript));
    let small = run(2, "dưới");
    assert_eq!(
        (small.small_caps, small.spacing),
        (Some(true), Some(Twips(40)))
    );
    assert_eq!(small.highlight, Some(hex("FFFF00")));

    let tabs = paras[3].props.tabs.as_deref().unwrap();
    assert_eq!(tabs.len(), 1);
    assert_eq!(tabs[0].pos, Twips(4000));
    assert_eq!(paras[3].props.keep_lines, Some(true));
    assert_eq!(paras[3].props.widow_control, Some(false));
    assert_eq!(run(4, "\u{f0fe}").font.as_deref(), Some("Wingdings"));

    let mut frames = paras.iter().filter_map(|p| p.props.frame.as_ref());
    let frame = frames.next().unwrap();
    assert_eq!((frame.drop_cap, frame.lines), (DropCap::Drop, 2));
    let last = paras
        .iter()
        .rev()
        .find(|p| p.plain_text().contains("Tiếng Việt"));
    let lang = last.unwrap().runs[0].props.lang.as_ref().unwrap();
    assert_eq!(lang.val.as_deref(), Some("vi-VN"));
}

fn images(blocks: &[Block]) -> Vec<&Image> {
    let mut out = Vec::new();
    for p in blocks.iter().filter_map(Block::as_paragraph) {
        for c in p.runs.iter().flat_map(|r| &r.content) {
            if let RunContent::Image(i) = c {
                out.push(i.as_ref());
            }
        }
    }
    out
}

#[test]
fn shapes_beside_the_text() {
    use text as text_of;
    let (doc, _) = open("doc-drawings");
    let all = images(&doc.sections[0].blocks);
    let named = |name: &str| -> &Image {
        let of = |i: &&&Image| i.label.as_ref().is_some_and(|l| l.name == name);
        all.iter().find(of).unwrap_or_else(|| panic!("{name}"))
    };
    let pt = |v: f64| Emu((v * 12_700.0).round() as i64);
    let place = |i: &Image| {
        let a = i.anchor.as_ref().unwrap();
        (a.x, a.y, i.width, i.height)
    };
    assert_eq!(all.len(), 9);

    let i = named("Khung xoay");
    assert_eq!(place(i), (pt(-22.05), pt(1.5), pt(120.0), pt(40.0)));
    assert_eq!(i.description, "Mô tả khung");
    let a = i.anchor.as_ref().unwrap();
    assert_eq!((a.wrap, a.behind), (Wrap::Tight, false));
    assert_eq!((&*a.h_relative, &*a.v_relative), ("column", "paragraph"));
    let s = i.shape.as_ref().unwrap();
    assert_eq!((&*s.preset, s.anchor), ("rect", TextAnchor::Center));
    assert_eq!(s.fill.unwrap().to_hex(), "FF6633");
    let l = s.line.as_ref().unwrap();
    assert_eq!((l.width, &*l.color.to_hex()), (Emu(28_575), "008000"));
    assert_eq!(l.dash.as_deref(), Some("dash"));
    assert_eq!(text_of(s.text.as_ref().unwrap()), "Chữ xoay");

    let s = all.iter().filter_map(|i| i.shape.as_ref());
    let line = s.clone().find(|s| s.preset == "line").unwrap();
    assert_eq!(line.fill, None);
    let ends = line.style.as_ref().unwrap().line_format.as_ref().unwrap();
    assert_eq!(ends.head, None);
    assert_eq!(ends.tail.as_ref().unwrap().kind, "triangle");

    let s = named("Vòng").shape.as_ref().unwrap();
    assert_eq!(s.preset, "ellipse");
    let alpha = s.style.as_ref().unwrap().fill_alpha.unwrap();
    assert!((alpha - 50_000).abs() < 300, "{alpha}");
    let s = named("Mũi tên").shape.as_ref().unwrap();
    assert_eq!(s.preset, "can");

    let i = named("Tam giác");
    assert_eq!((i.width, i.height), (pt(100.0), pt(60.0)));
    let s = i.shape.as_ref().unwrap();
    let points = s.style.as_ref().unwrap().cust_geom.as_ref().unwrap();
    assert_eq!(points.matches("<a:lnTo>").count(), 3, "{points}");

    let art = named("Nghệ thuật").shape.as_ref().unwrap();
    let text = art.art.as_ref().unwrap().text.as_ref().unwrap();
    assert_eq!((&*text.text, &*text.font), ("Chữ nghệ thuật", "Arial"));

    // A text that goes on in a second box.
    let mut linked: Vec<_> = (all.iter())
        .filter_map(|i| i.shape.as_ref())
        .filter(|s| s.text_link.is_some())
        .collect();
    linked.sort_by_key(|s| s.text_link.as_ref().unwrap().seq);
    assert_eq!(linked.len(), 2);
    let ids = [0, 1].map(|k| linked[k].text_link.clone().unwrap());
    assert_eq!((ids[0].id, ids[0].seq, ids[1].seq), (ids[1].id, 0, 1));
    let text = text_of(linked[0].text.as_ref().unwrap());
    assert_eq!(text, "Chữ chảy từ hộp này sang hộp kia");
    assert_eq!(linked[1].text.as_deref(), Some(&[][..]));

    let i = named("Ảnh nền");
    assert!(doc.media[&i.media].starts_with(b"\x89PNG"));
    let a = i.anchor.as_ref().unwrap();
    assert_eq!((a.wrap, a.behind), (Wrap::None, true));
    assert!(i.crop.is_some_and(|c| c[0] > 0 && c[2] == 0));

    let header = doc.sections[0].headers.default.as_ref().unwrap();
    let header = images(header);
    let a = header[0].anchor.as_ref().unwrap();
    assert_eq!(a.h_align.as_deref(), Some("right"));
    assert_eq!((&*a.h_relative, &*a.v_relative), ("page", "page"));
    assert_eq!((a.wrap, a.y), (Wrap::TopAndBottom, pt(20.0)));
}

#[test]
fn a_group_is_a_tree_of_shapes() {
    let (doc, _) = open("doc-group");
    let all = images(&doc.sections[0].blocks);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].anchor, None);
    assert_eq!(all[0].width, Emu(8504 * 635));
    let xml = std::str::from_utf8(&doc.media[&all[0].media]).unwrap();
    assert_eq!(xml.matches("<dsp:sp ").count(), 4);
    assert_eq!(xml.matches("<a:blip ").count(), 1);
    assert!(xml.contains(r#"prst="homePlate""#) && xml.contains(r#"prst="chevron""#));
    assert!(xml.contains("<a:t>Tiếp nhận</a:t>"), "{xml}");
}

/// Two charts in the line, each an object of a spreadsheet program.
#[test]
fn objects_of_other_programs() {
    let (doc, _) = open("doc-objects");
    let all = images(&doc.sections[0].blocks);
    let objects: Vec<_> = all.iter().filter_map(|i| i.ole.as_ref()).collect();
    assert_eq!(objects.len(), 2);
    for o in objects {
        assert_eq!((&*o.prog_id, o.icon), ("Excel.Chart.8", false));
        assert!(o.package.ends_with(".bin"));
        let file = bo_binary::read_xls(&doc.media[&o.package]).unwrap();
        assert_ne!(file.sheets.len(), 0);
    }
    // The picture stands without the field around it.
    let runs = doc.paragraphs().flat_map(|p| &p.runs);
    let codes = runs
        .flat_map(|r| &r.content)
        .filter(|c| matches!(c, RunContent::Opaque(x) if x.xml.contains("EMBED")));
    assert_eq!(codes.count(), 0);
}

/// A form: its first section is protected, the last one is not.
#[test]
fn a_protected_form() {
    let (doc, _) = open("doc-form");
    let p = doc.protection.as_ref().unwrap();
    assert!(p.forms_enforced());
    let open: Vec<bool> = doc.sections.iter().map(|s| s.form_unprotected).collect();
    assert_eq!(open, [false, true]);
    assert!(!doc.track_revisions && !doc.pages.mirror_margins && !doc.hyphenation.auto);
    assert_eq!(doc.default_tab_stop, Some(bo_model::Twips(720)));
}

/// Equations are pictures in the value of a QUOTE field whose code is that picture too.
#[test]
fn equations_are_pictures_without_a_field() {
    let (doc, _) = open("doc-equations");
    assert_eq!(images(&doc.sections[0].blocks).len(), 3);
    let opaque = (doc.paragraphs().flat_map(|p| &p.runs))
        .flat_map(|r| &r.content)
        .filter(|c| matches!(c, RunContent::Opaque(_)));
    assert_eq!(opaque.count(), 0);
}

#[test]
fn inserted_and_deleted_rows_and_a_changed_page() {
    let (doc, _) = open("doc-rows");
    let section = &doc.sections[0];
    let rows = &table(&section.blocks).rows;
    let by = |m: &Option<bo_model::RevMark>| m.as_ref().map(|m| m.info.author.clone());
    let marks = Vec::from_iter(rows.iter().map(|r| (by(&r.props.ins), by(&r.props.del))));
    let (an, binh) = (Some("Nguyễn Văn An".into()), Some("Trần Thị Bình".into()));
    assert_eq!(
        marks,
        [(None, None), (an, None), (None, binh), (None, None)]
    );
    // Somebody formatted the last row; the file does not say what it was before.
    let formatted = Vec::from_iter(rows.iter().map(|r| r.props.change.is_some()));
    assert_eq!(formatted, [false, false, false, true]);
    // The page was turned.
    let old = section.change.as_ref().unwrap();
    assert_eq!(old.info.date.as_deref(), Some("2026-11-07T08:00:00Z"));
    assert!(section.page.width > section.page.height);
    assert_eq!(
        (old.page.width, old.page.height),
        (section.page.height, section.page.width)
    );
}

/// 36 arrows of 540 000 × 270 000 EMU, nine angles with each way of mirroring; the names say
/// what the word processor shows (`r30h1v0`: 30°, mirrored left to right).
#[test]
fn turned_and_mirrored_shapes() {
    let (doc, lost) = open("doc-turned");
    assert_eq!(lost, []);
    let shapes = images(&doc.sections[0].blocks);
    assert_eq!(shapes.len(), 36);
    for (n, i) in shapes.iter().enumerate() {
        let shape = i.shape.as_ref().unwrap();
        let (h, v) = (u8::from(shape.flip_h), u8::from(shape.flip_v));
        let shown = format!("r{}h{h}v{v}", i.rotation / 60_000);
        assert_eq!(i.label.as_ref().unwrap().name, shown);
        // Twips in the file.
        assert!((i.width.0 - 540_000).abs() < 1300, "{shown} {}", i.width.0);
        assert!(
            (i.height.0 - 270_000).abs() < 1300,
            "{shown} {}",
            i.height.0
        );
        let at = i.anchor.as_ref().unwrap();
        let x = i64::try_from(n % 9).unwrap() * 600_000;
        assert!((at.x.0 - x).abs() < 1300, "{shown} {}", at.x.0);
    }
}

/// A paragraph made a heading while changes are tracked: it is one, and was none.
#[test]
fn a_style_given_as_a_tracked_change() {
    let (doc, _) = open("doc-restyled");
    let paras = Vec::from_iter(doc.paragraphs());
    let heading = &paras[2].props;
    assert_eq!(heading.style.as_deref(), Some("Heading1"));
    let change = heading.change.as_ref().unwrap();
    assert_ne!(change.old.style.as_deref(), Some("Heading1"));
    assert_ne!(paras[3].props.style.as_deref(), Some("Heading1"));
}

/// What stands under a footnote that goes on on the next page.
#[test]
fn the_notice_of_a_footnote_that_goes_on() {
    let (doc, _) = open("doc-notice");
    let notice = doc.continuation_notice.as_ref().unwrap();
    let p = notice[0].as_paragraph().unwrap();
    assert_eq!(p.plain_text(), "(xem tiếp trang sau)");
    assert_eq!(p.props.align, Some(Alignment::Right));
    assert_eq!(p.runs[0].props.italic, Some(true));
    // The usual one is empty.
    assert!(open("doc-notes").0.continuation_notice.is_none());
}
