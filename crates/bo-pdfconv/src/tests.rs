//! Pages written with plain operators, and what is made of them.
use crate::{analyse, cells, to_docx, to_pptx, to_xlsx, Block, Document, Mark, Para, Table};
use bo_opc::{Limits, Package};
use bo_pdfread::{standard_fonts, PdfDocument};
use std::fmt::Write as _;

/// A4 pages with these contents; F1 Times, F2 Times bold, F3 Times italic.
fn pdf(pages: &[String]) -> PdfDocument {
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!(
            "<< /Type /Pages /Count {} /Kids [{}] >>",
            pages.len(),
            (0..pages.len()).fold(String::new(), |mut s, i| {
                let _ = write!(s, "{} 0 R ", 6 + 2 * i);
                s
            })
        ),
    ];
    for name in ["Times-Roman", "Times-Bold", "Times-Italic"] {
        objs.push(format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>"
        ));
    }
    for (i, c) in pages.iter().enumerate() {
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents {} 0 R \
             /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R >> >> >>",
            7 + 2 * i
        ));
        objs.push(format!("<< /Length {} >>\nstream\n{c}\nendstream", c.len()));
    }
    let mut out = "%PDF-1.7\n".to_owned();
    let mut at = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        at.push(out.len());
        let _ = write!(out, "{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let xref = out.len();
    let _ = write!(out, "xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
    for a in at {
        let _ = writeln!(out, "{a:010} 00000 n ");
    }
    let _ = write!(
        out,
        "trailer << /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF",
        objs.len() + 1
    );
    PdfDocument::open(out.into_bytes(), standard_fonts()).expect("opens")
}

fn found(pages: &[String]) -> Document {
    analyse(&mut pdf(pages), true, &mut |_| true).expect("analysed")
}

/// `text` in font `f` with its baseline `y` points above the bottom.
fn at(f: &str, size: f32, x: f32, y: f32, text: &str) -> String {
    format!("BT /{f} {size} Tf {x} {y} Td ({text}) Tj ET\n")
}

fn blocks(d: &Document) -> Vec<&Block> {
    let zones = d.pages.iter().flat_map(|p| &p.zones);
    zones.flat_map(|z| z.columns.iter().flatten()).collect()
}

fn paras(d: &Document) -> Vec<&Para> {
    let all = blocks(d).into_iter();
    all.filter_map(|b| match b {
        Block::Para(p) => Some(p),
        _ => None,
    })
    .collect()
}

fn tables(d: &Document) -> Vec<&Table> {
    let all = blocks(d).into_iter();
    all.filter_map(|b| match b {
        Block::Table(t) => Some(t),
        _ => None,
    })
    .collect()
}

fn part(file: &[u8], name: &str) -> String {
    let p = Package::read(file, &Limits::default()).expect("a package");
    let name = format!("/{name}");
    let data = &p.part(&name).unwrap_or_else(|| panic!("no {name}")).data;
    String::from_utf8_lossy(data).into_owned()
}

/// Lines of text 14 points apart.
fn lines(y: f32, l: &[&str]) -> String {
    (0_u8..)
        .zip(l)
        .map(|(i, t)| at("F1", 12.0, 72.0, y - 14.0 * f32::from(i), t))
        .collect()
}

const FIRST: [&str; 3] = [
    "The committee met in the spring and looked at each of the reports that had been",
    "sent in by the offices of the north and the south, and found that most of them",
    "were complete.",
];

#[test]
fn lines_become_paragraphs() {
    let page = lines(760.0, &FIRST) + &lines(704.0, &["A second paragraph stands alone."]);
    let d = found(&[page]);
    let p = paras(&d);
    assert_eq!(p.len(), 2, "{p:#?}");
    assert_eq!(p[0].text(), FIRST.join(" "));
    assert_eq!(p[0].lines, 3);
    let xml = part(&to_docx(&d).expect("docx"), "word/document.xml");
    assert!(xml.contains("complete."));
    assert_eq!(
        xml.matches("<w:p>").count() + xml.matches("<w:p ").count(),
        2
    );
}

#[test]
fn a_hyphen_at_the_line_end_and_looks_of_words_are_kept() {
    let page = at("F1", 12.0, 72.0, 760.0, "Plain and ")
        + &at("F2", 12.0, 122.0, 760.0, "bold")
        + &at("F3", 12.0, 147.0, 760.0, "slanted")
        + &at("F1", 12.0, 186.0, 760.0, "words.");
    let d = found(&[page]);
    let p = paras(&d);
    assert_eq!(p.len(), 1);
    let look = |t: &str| {
        let r = p[0].runs.iter().find(|r| r.text.contains(t)).expect(t);
        (r.style.bold, r.style.italic)
    };
    assert_eq!(look("Plain"), (false, false));
    assert_eq!(look("bold"), (true, false));
    assert_eq!(look("slanted"), (false, true));
}

/// A grid of lines at `xs` × `ys`.
fn grid(xs: &[f32], ys: &[f32]) -> String {
    let mut s = "0.7 w\n".to_owned();
    let (l, r) = (xs[0], xs[xs.len() - 1]);
    let (t, b) = (ys[0], ys[ys.len() - 1]);
    for y in ys {
        let _ = writeln!(s, "{l} {y} m {r} {y} l S");
    }
    for x in xs {
        let _ = writeln!(s, "{x} {t} m {x} {b} l S");
    }
    s
}

#[test]
fn a_ruled_grid_is_a_table_with_merged_cells() {
    // The last row has no line between its first two columns.
    let xs = [72.0, 200.0, 330.0, 460.0];
    let mut page = grid(&xs, &[700.0, 680.0, 660.0]);
    page +=
        "72 660 m 72 640 l S 330 660 m 330 640 l S 460 660 m 460 640 l S 72 640 m 460 640 l S\n";
    for (r, row) in [
        ["Name", "Pieces", "Price"],
        ["Pump", "2", "1.250,50"],
        ["Total", "", "2.501,00"],
    ]
    .iter()
    .enumerate()
    {
        for (c, t) in row.iter().enumerate().filter(|t| !t.1.is_empty()) {
            #[allow(clippy::cast_precision_loss)]
            let y = 686.0 - 20.0 * r as f32;
            page += &at("F1", 11.0, xs[c] + 5.0, y, t);
        }
    }
    let d = found(&[page]);
    let t = tables(&d);
    assert_eq!(t.len(), 1, "{:#?}", blocks(&d));
    assert_eq!((t[0].xs.len(), t[0].rows.len()), (4, 3));
    let total = t[0]
        .cells
        .iter()
        .find(|c| c.text() == "Total")
        .expect("total");
    assert_eq!((total.at, total.span), ((0, 2), (2, 1)));
    let xml = part(&to_docx(&d).expect("docx"), "word/document.xml");
    assert!(xml.contains(r#"<w:gridSpan w:val="2"/>"#));
    // The same in cells: numbers are numbers, the merged range is one.
    let sheet = part(&to_xlsx(&d).expect("xlsx"), "xl/worksheets/sheet1.xml");
    assert!(sheet.contains("<v>1250.50</v>"), "{sheet}");
    assert!(sheet.contains("<mergeCell "));
    assert!(cells(&d).iter().any(|c| c.2 == "Pump"));
}

#[test]
fn a_table_goes_on_over_the_page() {
    let xs = [72.0, 260.0, 460.0];
    let page = |from: usize| {
        let mut s = String::new();
        let ys: Vec<f32> = (0_u8..32).map(|i| 740.0 - 20.0 * f32::from(i)).collect();
        s += &grid(&xs, &ys);
        s += &at("F2", 11.0, 77.0, 726.0, "Item");
        s += &at("F2", 11.0, 265.0, 726.0, "Remark");
        for (i, y) in ys.iter().enumerate().skip(1).take(30) {
            s += &at("F1", 11.0, 77.0, y - 14.0, &format!("Row {}", from + i));
        }
        s
    };
    let d = found(&[page(0), page(30)]);
    let t = tables(&d);
    assert_eq!(t.len(), 1);
    // One head, repeated by the word processor.
    assert_eq!((t[0].rows.len(), t[0].head), (61, 1));
}

#[test]
fn repeated_lines_are_header_and_footer() {
    let page = |n: u32| {
        at("F3", 10.0, 72.0, 806.0, "Contract 27/2026")
            + &lines(740.0, &FIRST)
            + &at("F1", 10.0, 280.0, 30.0, &format!("Page {n} of 3"))
    };
    let d = found(&[page(1), page(2), page(3)]);
    let docx = to_docx(&d).expect("docx");
    assert!(part(&docx, "word/header_default.xml").contains("Contract 27/2026"));
    let foot = part(&docx, "word/footer_default.xml");
    assert!(foot.contains("PAGE") && foot.contains("NUMPAGES"), "{foot}");
    assert!(!part(&docx, "word/document.xml").contains("Contract 27/2026"));
}

#[test]
fn two_columns_are_read_one_after_the_other() {
    let col = |x: f32, w: &str| -> String {
        (0_u8..12)
            .map(|i| {
                let end = if i == 11 { "with." } else { "with" };
                let t = format!("{w} {i} goes on here in this column {end}");
                at("F1", 11.0, x, 700.0 - 13.0 * f32::from(i), &t)
            })
            .collect()
    };
    let d = found(&[col(72.0, "left") + &col(320.0, "right")]);
    let zone = d.pages[0].zones.iter().find(|z| z.columns.len() == 2);
    let text = |b: &[Block]| -> String {
        let all = b.iter();
        all.filter_map(|b| match b {
            Block::Para(p) => Some(p.text()),
            _ => None,
        })
        .collect()
    };
    let z = zone.expect("two columns");
    assert!(text(&z.columns[0]).contains("left 11") && !text(&z.columns[0]).contains("right"));
    assert!(text(&z.columns[1]).starts_with("right 0"));
}

#[test]
fn bullets_and_numbers_are_lists() {
    let mut page = lines(760.0, &FIRST);
    for (i, t) in (0_u8..).zip(["First thing", "Second thing"]) {
        let y = 700.0 - 15.0 * f32::from(i);
        page += &at("F1", 12.0, 80.0, y, "\\225");
        page += &at("F1", 12.0, 98.0, y, t);
        page += &at("F1", 12.0, 80.0, y - 60.0, &format!("{}.", i + 1));
        page += &at("F1", 12.0, 98.0, y - 60.0, t);
    }
    let d = found(&[page]);
    let p = paras(&d);
    let marks: Vec<_> = p.iter().filter_map(|p| p.mark.as_ref()).collect();
    assert_eq!(marks.len(), 4, "{p:#?}");
    assert!(matches!(marks[0], Mark::Bullet(_)));
    assert!(matches!(marks[3], Mark::Number { value: 2, .. }));
    assert_eq!(p.iter().filter(|p| p.text() == "Second thing").count(), 2);
}

#[test]
fn slides_have_boxes_and_tables() {
    let page = at("F2", 30.0, 72.0, 760.0, "Plan of the year")
        + &grid(&[72.0, 260.0, 460.0], &[600.0, 575.0, 550.0])
        + &at("F1", 14.0, 80.0, 582.0, "Goal")
        + &at("F1", 14.0, 268.0, 582.0, "Month")
        + &at("F1", 14.0, 80.0, 557.0, "Opening")
        + &at("F1", 14.0, 268.0, 557.0, "June");
    let d = analyse(&mut pdf(&[page]), false, &mut |_| true).expect("analysed");
    let slide = part(&to_pptx(&d).expect("pptx"), "ppt/slides/slide1.xml");
    assert!(slide.contains("Plan of the year"));
    assert!(
        slide.contains("<a:tbl>") && slide.contains("Goal"),
        "{slide}"
    );
}

#[test]
fn empty_and_broken_pages_give_files_too() {
    for page in [
        "",
        "BT /F9 12 Tf (x",
        "q 0 0 0 0 0 0 cm BT /F1 1e9 Tf (y) Tj ET",
    ] {
        let d = found(&[page.to_owned()]);
        for f in [to_docx(&d), to_xlsx(&d), to_pptx(&d)] {
            assert!(f.expect("a file").starts_with(b"PK"));
        }
    }
    // Stopped by the user.
    assert!(analyse(&mut pdf(&[String::new()]), true, &mut |_| false).is_err());
}

#[test]
fn text_beside_two_rows_of_boxes_is_one_cell() {
    let mut page = "0.5 w\n72 700 m 520 700 l S\n72 640 m 520 640 l S\n".to_owned();
    for x in [400, 430, 460, 490] {
        let _ = write!(page, "{x} 676 30 24 re S\n{x} 640 30 24 re S\n");
    }
    page += &lines_at(
        690.0,
        &[
            "Enter the number in the box",
            "next to this text and",
            "sign.",
        ],
    );
    let d = found(&[page]);
    let t = tables(&d);
    assert_eq!(t.len(), 1, "{:#?}", blocks(&d));
    let first: Vec<String> = t[0].cells.iter().map(crate::Cell::text).collect();
    let whole = "Enter the number in the box next to this text and sign.";
    assert!(
        first.iter().any(|c| c.replace('\n', " ") == whole),
        "{first:?}"
    );
}

fn lines_at(y: f32, l: &[&str]) -> String {
    (0_u8..)
        .zip(l)
        .map(|(i, t)| at("F1", 11.0, 76.0, y - 16.0 * f32::from(i), t))
        .collect()
}

#[test]
fn a_wide_margin_at_the_binding_is_no_indent() {
    let page = |x: f32| -> String {
        let line = |i: u8| {
            at(
                "F1",
                12.0,
                x,
                760.0 - 24.0 * f32::from(i),
                "A line by itself.",
            )
        };
        (0..12).map(line).collect()
    };
    let d = found(&[page(72.0), page(130.0), page(72.0), page(130.0)]);
    for p in paras(&d) {
        assert!(p.indent.0.abs() < 2.0, "{p:?}");
    }
    // A note in that margin is not squeezed between the edge and the text.
    let noted = page(130.0) + &at("F1", 8.0, 72.0, 700.0, "Date of it");
    let d = found(&[page(72.0), noted, page(72.0), page(130.0)]);
    let note = |b: &&Block| matches!(b, Block::Table(t) if t.xs[1] - t.xs[0] < 30.0);
    assert!(!blocks(&d).iter().any(note), "{:#?}", blocks(&d));
}

#[test]
fn a_rule_with_mitred_ends_stays() {
    let page = lines(760.0, &FIRST)
        + "0.6 g 72 700 400 0.75 re f 0.9 g 72 699.25 400 0.75 re f\n\
           472 700.75 m 472 699.25 l 471.25 700 l f 0.6 g 72 700.75 m 72 699.25 l 72.75 700 l f 0 g\n"
        + &lines(670.0, &["What comes under it."]);
    let d = found(&[page]);
    assert!(
        blocks(&d).iter().any(|b| matches!(b, Block::Rule(..))),
        "{:#?}",
        blocks(&d)
    );
}

#[test]
fn a_sheet_row_has_room_for_all_lines_of_its_cells() {
    let page = grid(&[72.0, 300.0, 500.0], &[700.0, 658.0, 630.0])
        + &at("F2", 16.0, 80.0, 685.0, "Head")
        + &at("F1", 12.0, 80.0, 673.0, "second")
        + &at("F1", 12.0, 80.0, 661.0, "third")
        + &at("F1", 12.0, 310.0, 640.0, "x");
    let d = found(&[page]);
    let xml = part(&to_xlsx(&d).expect("xlsx"), "xl/worksheets/sheet1.xml");
    let high = |s: &str| s.split('"').next().and_then(|n| n.parse::<f32>().ok());
    let rows: Vec<f32> = xml.split(" ht=\"").skip(1).filter_map(high).collect();
    assert!(rows.iter().any(|h| *h > 50.0), "{rows:?}");
}

#[test]
fn the_gap_after_the_number_of_a_title_stays() {
    let page = at("F2", 14.0, 72.0, 760.0, "2")
        + &at("F2", 14.0, 93.0, 760.0, "Method and sources")
        + &lines(
            730.0,
            &["12 offices sent in their reports in the spring of this year."],
        );
    let d = found(&[page]);
    let p = paras(&d);
    assert_eq!(p[0].text(), "2\tMethod and sources", "{p:#?}");
    assert!(p[0].heading > 0);
    let (x, right) = p[0].tabs[0];
    assert!((x - 21.0).abs() < 1.5 && !right, "{x}");
    // An ordinary number is not set apart.
    assert!(p[1].text().starts_with("12 offices"));
    let xml = part(&to_docx(&d).expect("docx"), "word/document.xml");
    assert_eq!(xml.matches("<w:tab/>").count(), 1);
}

#[test]
fn a_field_keeps_its_frame() {
    let mut doc = pdf(&[at("F1", 12.0, 72.0, 760.0, "Name:")]);
    doc.add_field(&bo_pdfread::NewField {
        kind: bo_pdfread::NewFieldKind::Text,
        page: 0,
        rect: [110.0, 70.0, 260.0, 88.0],
        name: "who".into(),
        tooltip: String::new(),
        options: Vec::new(),
        required: false,
        read_only: false,
    })
    .expect("adds");
    let d = analyse(&mut doc, true, &mut |_| true).expect("analysed");
    let xml = part(&to_docx(&d).expect("docx"), "word/document.xml");
    assert_eq!(xml.matches("<w:bdr ").count(), 1, "{xml}");
    // Room to write in, as wide as the field.
    let wide = xml.matches('\u{2003}').count();
    assert!((10..16).contains(&wide), "{wide}");
}

#[test]
fn bold_lines_of_a_scan_are_bold() {
    let text = |hidden: bool| {
        let look = |f: &'static str| if hidden { "F1" } else { f };
        let mut s = String::from(if hidden { "3 Tr\n" } else { "" });
        s.push_str(&at(look("F2"), 12.0, 72.0, 760.0, "2 Method and sources"));
        for (y, t) in [(740.0, FIRST[0]), (726.0, FIRST[1]), (712.0, FIRST[2])] {
            s.push_str(&at("F1", 12.0, 72.0, y, t));
        }
        s
    };
    // The picture of a page, over the same text unpainted.
    let mut plain = pdf(&[text(false)]);
    let page = crate::page::drawn(&mut plain, 0).expect("drawn");
    let png = bo_raster::render_page(&page.list, plain.fonts(), 200.0 / 72.0)
        .expect("picture")
        .encode_png()
        .expect("png");
    let mut scan = pdf(&[text(true)]);
    scan.add_image(0, [0.0, 0.0, 595.0, 842.0], bo_pdfread::NewImage(&png))
        .expect("adds");
    let d = analyse(&mut scan, true, &mut |_| true).expect("analysed");
    let p = paras(&d);
    assert!(p[0].text().starts_with("2 Method"), "{p:#?}");
    assert!(p[0].runs.iter().all(|r| r.style.bold), "{p:#?}");
    assert!(p[0].heading > 0);
    let rest = p[1..].iter().flat_map(|p| &p.runs);
    assert!(rest.clone().count() > 0);
    for r in rest {
        assert!(!r.style.bold, "{:?}", r.text);
    }
}
