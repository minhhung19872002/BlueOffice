//! Autotag Document and the Reading Order editor on hand-built pages.
use crate::pagetags20::PageTags;
use crate::tests::build_pdf;
use crate::{standard_fonts, PdfDocument, RenderOptions, SaveOptions, Verdict};

fn stream(s: &str) -> String {
    format!("<< /Length {} >>\nstream\n{s}\nendstream", s.len())
}

fn text(font: &str, size: u32, x: u32, y: u32, s: &str) -> String {
    format!("BT /{font} {size} Tf {x} {y} Td ({s}) Tj ET\n")
}

const LONG: &str = "The committee read the report line by line and agreed on every one of";

/// Two pages: running head and page number, headings, a paragraph of three lines, a list, a
/// ruled table with a bold first row, a picture with a caption, and a link.
fn sample() -> PdfDocument {
    let mut c = text("F1", 9, 60, 770, "Annual report");
    c += &text("F2", 20, 60, 720, "Results");
    c += &text("F1", 11, 60, 690, LONG);
    c += &text("F1", 11, 60, 676, LONG);
    c += &text("F1", 11, 60, 662, "its points.");
    c += &text("F1", 11, 60, 630, "\\225 Gutters");
    c += &text("F1", 11, 60, 614, "\\225 Tiles");
    c += "0.5 w 60 540 300 40 re S 60 560 m 360 560 l S 200 540 m 200 580 l S\n";
    c += &text("F2", 11, 64, 566, "Item");
    c += &text("F2", 11, 204, 566, "State");
    c += &text("F1", 11, 64, 546, "Roof");
    c += &text("F1", 11, 204, 546, "Sound");
    c += "q 200 0 0 100 60 410 cm /Im1 Do Q\n";
    c += &text("F1", 11, 60, 395, "Figure 1 The roof");
    c += &text("F1", 9, 300, 30, "1");
    let two = text("F1", 9, 60, 770, "Annual report")
        + &text("F2", 14, 60, 720, "Outlook")
        + &text("F1", 11, 60, 690, LONG)
        + &text("F1", 9, 300, 30, "2");
    let page = |c: u32, more: &str| {
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents {c} 0 R {more} \
             /Resources << /Font << /F1 7 0 R /F2 8 0 R >> /XObject << /Im1 9 0 R >> >> >>"
        )
    };
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
        page(5, "/Annots [10 0 R 11 0 R]"),
        page(6, ""),
        stream(&c),
        stream(&two),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
            .into(),
        "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 \
         /ColorSpace /DeviceGray /Length 1 >>\nstream\n\x40\nendstream"
            .into(),
        "<< /Type /Annot /Subtype /Link /Rect [60 610 120 625] /A << /S /URI /URI (x:y) >> >>"
            .into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (roof) /TU (State of the roof) \
         /Rect [300 390 400 405] >>"
            .into(),
    ];
    let refs: Vec<&str> = objs.iter().map(String::as_str).collect();
    PdfDocument::open(build_pdf(&refs), standard_fonts()).expect("opens")
}

/// "kind text" with two spaces per level.
fn outline(p: &PageTags) -> Vec<String> {
    p.items
        .iter()
        .map(|t| {
            format!("{}{} {}", "  ".repeat(t.depth), t.kind, t.text)
                .trim_end()
                .to_owned()
        })
        .collect()
}

fn letters(d: &mut PdfDocument, page: usize) -> Vec<(String, [i32; 2])> {
    let p = d.render(page, RenderOptions::default()).expect("page");
    #[allow(clippy::cast_possible_truncation)]
    p.chars
        .iter()
        .map(|c| (c.text.clone(), c.origin.map(|v| (v * 10.0).round() as i32)))
        .collect()
}

#[test]
fn the_layout_becomes_headings_lists_tables_and_figures() {
    let mut d = sample();
    let p = d.propose_tags(true).expect("read");
    let long = format!("{LONG} {LONG} its points.");
    assert_eq!(
        outline(&p[0]),
        [
            "Artifact Annual report".to_owned(),
            "Artifact 1".into(),
            "H1 Results".into(),
            format!("P {long}"),
            "L".into(),
            "  LI".into(),
            "    Lbl \u{2022}".into(),
            "    LBody Gutters".into(),
            "  LI".into(),
            "    Lbl \u{2022}".into(),
            "    LBody Tiles".into(),
            "Table".into(),
            "  TR".into(),
            "    TH Item".into(),
            "    TH State".into(),
            "  TR".into(),
            "    TD Roof".into(),
            "    TD Sound".into(),
            "Figure".into(),
            "Caption Figure 1 The roof".into(),
            "Form State of the roof".into(),
        ]
    );
    assert_eq!(p[1].items[2].kind, "H2", "the smaller of two heading sizes");
    assert!(d.structure().is_empty(), "a proposal changes nothing");
}

#[test]
fn applied_tags_can_be_read_back_saved_and_undone() {
    let mut d = sample();
    let before = (letters(&mut d, 0), letters(&mut d, 1));
    let p = d.propose_tags(true).expect("read");
    d.apply_page_tags(&p, true).expect("applied");
    assert_eq!(
        (letters(&mut d, 0), letters(&mut d, 1)),
        before,
        "same page"
    );
    let bytes = d.save_full(SaveOptions::default()).expect("saved");
    let mut e = PdfDocument::open(bytes, standard_fonts()).expect("opens again");
    assert!(e.doc_info().tagged);
    let back = e.page_tags(0).expect("page").expect("tags");
    let want: Vec<String> = outline(&p[0])
        .into_iter()
        .filter(|l| !l.starts_with("Artifact") && !l.starts_with("Form"))
        .collect();
    let mut got = outline(&back);
    // The link took over the text below it.
    let link = got
        .iter()
        .position(|l| l.trim_start() == "Link Tiles")
        .expect("link");
    got.remove(link);
    got[link - 1] += " Tiles";
    assert_eq!(got.pop().as_deref(), Some("Form"));
    assert_eq!(got, want);
    let (_, loose) = e.tagged_text(0).expect("page");
    let art = "Annual report1".chars().filter(|c| *c != ' ').count();
    assert_eq!(
        loose, art,
        "only the running head and the number are decoration"
    );
    let check = e.check_accessibility();
    let of = |k: &str| check.iter().find(|f| f.key == k).expect("checked").verdict;
    for k in [
        "isTagged",
        "content",
        "annotations",
        "tabs",
        "headers",
        "headings",
        "rows",
    ] {
        assert_eq!(of(k), Verdict::Pass, "{k}");
    }
    assert_eq!(
        of("figures"),
        Verdict::Fail,
        "no alternate text was made up"
    );
    assert_eq!(of("order"), Verdict::Look);
    assert!(d.undo());
    assert!(d.structure().is_empty() && !d.doc_info().tagged);
    assert_eq!(letters(&mut d, 0), before.0);
}

#[test]
fn a_proposal_can_be_corrected() {
    let mut d = sample();
    let mut p = d.propose_tags(false).expect("read").remove(0);
    let at = |p: &PageTags, k: &str| p.items.iter().position(|t| t.kind == k).expect("there");
    let i = at(&p, "H1");
    p.set_kind(i, "P");
    assert_eq!(p.items[i].kind, "P");
    let i = at(&p, "Table");
    p.set_kind(i, "P");
    let now = outline(&p);
    assert!(now.contains(&"P Item".into()) && !now.contains(&"Table".into()));
    // Back as a table from its area.
    let r = [55.0, 218.0, 365.0, 262.0];
    let i = p.take_area(r, "Table").expect("a table");
    assert_eq!(p.end_of(i) - i, 7);
    assert!(!outline(&p).contains(&"P Item".into()));
    let i = at(&p, "Figure");
    assert_eq!(p.move_item(i, true), Some(i - 7), "before the table");
    assert_eq!(p.choices(at(&p, "TR") + 1), ["TH", "TD"]);
    let i = at(&p, "Figure");
    p.set_kind(i, "Artifact");
    p.set_kind(at(&p, "Caption"), "L");
    assert!(outline(&p).contains(&"    LBody Figure 1 The roof".into()));
}

#[test]
fn a_tagged_page_keeps_what_was_not_changed() {
    let mut d = sample();
    let p = d.propose_tags(false).expect("read");
    d.apply_page_tags(&p, true).expect("applied");
    let old = outline(&d.page_tags(0).expect("page").expect("tags"));
    let same = d.page_tags(0).expect("page").expect("tags");
    let content = d.virtual_content(0).expect("content");
    d.apply_page_tags(&[same], false).expect("applied");
    assert_eq!(
        d.virtual_content(0).expect("content"),
        content,
        "no byte changed"
    );
    let mut p = d.page_tags(0).expect("page").expect("tags");
    assert_eq!(outline(&p), old);
    // The last line of the paragraph becomes a note, the heading level changes.
    p.take_area([55.0, 125.0, 300.0, 142.0], "Note")
        .expect("text inside");
    p.set_kind(0, "H2");
    d.apply_page_tags(&[p], false).expect("applied");
    let now = d.page_tags(0).expect("page").expect("tags");
    let now = outline(&now);
    assert_eq!(now[0], "H2 Results");
    assert_eq!(now[1], format!("P {LONG} {LONG}"));
    assert_eq!(now[2], "Note its points.");
    assert_eq!(now[3..], old[2..]);
    let (_, loose) = d.tagged_text(0).expect("page");
    assert_eq!(loose, "Annualreport1".len());
    assert!(d.undo());
    let back = d.page_tags(0).expect("page").expect("tags");
    assert_eq!(outline(&back), old);
}

#[test]
fn areas_are_read_in_the_order_given() {
    let mut d = sample();
    let mut p = d.propose_tags(false).expect("read").remove(0);
    let table = [50.0, 215.0, 370.0, 265.0];
    let head = [50.0, 60.0, 300.0, 90.0];
    assert_eq!(p.order_areas(&[table, head]), 2);
    let o = outline(&p);
    let find = |s: &str| o.iter().position(|l| l == s).expect("there");
    assert!(find("Table") < find("H1 Results"));
    assert_eq!(
        o.last().map(String::as_str),
        Some("Caption Figure 1 The roof")
    );
}

#[test]
fn fields_get_elements_and_a_page_can_be_cleared() {
    let mut d = sample();
    let p = d.propose_tags(false).expect("read");
    d.apply_page_tags(&p, true).expect("applied");
    assert_eq!(d.untagged_fields(), 1);
    let (list, n) = d.propose_field_tags().expect("fields");
    assert_eq!((list.len(), n), (1, 1));
    d.apply_page_tags(&list, false).expect("applied");
    assert_eq!(d.untagged_fields(), 0);
    let kinds =
        |d: &PdfDocument| -> Vec<String> { d.structure().into_iter().map(|n| n.kind).collect() };
    assert_eq!(kinds(&d).iter().filter(|k| *k == "Form").count(), 1);
    d.clear_page_tags(0).expect("cleared");
    assert_eq!(kinds(&d), ["Document", "Link", "Form", "H2", "P"]);
    let (text, _) = d.tagged_text(0).expect("page");
    assert!(text.is_empty());
}

#[test]
fn columns_are_read_one_after_the_other() {
    let b = |x: f32, y: f32| [x, y, x + 200.0, y + 10.0];
    let mut boxes = vec![[50.0, 20.0, 500.0, 40.0]];
    for k in 0..5_u8 {
        boxes.push(b(50.0, 60.0 + 14.0 * f32::from(k)));
        boxes.push(b(300.0, 60.0 + 14.0 * f32::from(k)));
    }
    boxes.push([50.0, 200.0, 500.0, 210.0]);
    let got = crate::layout20::reading_order(&boxes, 10.0);
    assert_eq!(got, [0, 1, 3, 5, 7, 9, 2, 4, 6, 8, 10, 11]);
}

/// A page of `c` alone.
fn one_page(c: &str) -> PdfDocument {
    let content = stream(c);
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> >>",
        &content,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>",
    ];
    PdfDocument::open(build_pdf(&objs), standard_fonts()).expect("opens")
}

#[test]
fn headings_centred_over_wide_columns_make_a_table() {
    // As a web page prints a table without borders.
    let rows = text("F2", 12, 190, 636, "Item")
        + &text("F2", 12, 422, 636, "State")
        + &text("F1", 12, 90, 622, "Roof")
        + &text("F1", 12, 324, 622, "Sound");
    let p = one_page(&rows).propose_tags(false).expect("read");
    let kinds: Vec<&str> = p[0].items.iter().map(|t| t.kind.as_str()).collect();
    assert_eq!(kinds, ["Table", "TR", "TH", "TH", "TR", "TD", "TD"]);
    // Headings over two columns of running text are none.
    let mut c = text("F2", 12, 60, 700, "North") + &text("F2", 12, 320, 700, "South");
    for (x, y) in [
        (60, 686),
        (320, 686),
        (60, 672),
        (320, 672),
        (60, 658),
        (320, 658),
    ] {
        c += &text("F1", 11, x, y, "The committee read the report line by line");
    }
    let p = one_page(&c).propose_tags(false).expect("read");
    assert!(p[0].items.iter().all(|t| t.kind != "Table"));
}

#[test]
fn cells_captions_and_form_areas() {
    let mut d = sample();
    let mut p = d.propose_tags(false).expect("read").remove(0);
    // The two cells of the first row become one over both columns.
    let row = [55.0, 218.0, 365.0, 240.0];
    let at = p.take_area(row, "Cell").expect("cells");
    assert_eq!(p.items[at].text, "Item State");
    let cells = p
        .items
        .iter()
        .filter(|t| matches!(t.kind.as_str(), "TH" | "TD"));
    assert_eq!(cells.count(), 3);
    assert_eq!(p.items[at].span, (2, 1));
    assert_eq!(
        p.take_area([50.0, 60.0, 300.0, 90.0], "Cell"),
        None,
        "no table there"
    );
    // Picture and the line under it: a figure with its caption inside.
    let i = p
        .take_area([55.0, 285.0, 300.0, 412.0], "FigureCaption")
        .expect("content");
    let o = outline(&p);
    assert_eq!(o[i..i + 2], ["Figure", "  Caption Figure 1 The roof"]);
    assert_eq!(o.iter().filter(|l| l.contains("Caption")).count(), 1);
    // Text as a form field printed on the page.
    let i = p
        .take_area([50.0, 60.0, 300.0, 90.0], "Form")
        .expect("content");
    assert_eq!(outline(&p)[i], "Form Results");
    // Decoration has no element to be read back.
    let shown = |p: &PageTags| {
        let mut o = outline(p);
        o.retain(|l| !l.starts_with("Artifact"));
        o
    };
    let want = shown(&p);
    d.apply_page_tags(&[p], true).expect("applied");
    let mut p = d.page_tags(0).expect("page").expect("tags");
    let link = |l: &String| l.replace("LBody Tiles", "LBody").trim() == "Link Tiles";
    let now: Vec<String> = shown(&p).into_iter().filter(|l| !link(l)).collect();
    assert_eq!(now.len(), want.len());
    let span = |p: &PageTags| {
        p.items
            .iter()
            .find(|t| t.text.starts_with("Item"))
            .map(|t| t.span)
    };
    assert_eq!(span(&p), Some((2, 1)), "written and read");
    // Also in a file that has its tags: the whole table as one cell.
    p.take_area([55.0, 218.0, 365.0, 262.0], "Cell")
        .expect("cells");
    d.apply_page_tags(&[p], false).expect("applied");
    let p = d.page_tags(0).expect("page").expect("tags");
    assert_eq!(span(&p), Some((2, 2)));
    assert!(outline(&p).contains(&"    TH Item State Roof Sound".into()));
}

#[test]
fn figures_are_described_or_made_decoration_in_one_step() {
    let mut d = sample();
    let p = d.propose_tags(false).expect("read");
    d.apply_page_tags(&p, true).expect("applied");
    let figure = |d: &PdfDocument| d.structure().into_iter().find(|n| n.kind == "Figure");
    let f = figure(&d).expect("figure");
    d.describe_figures(&[(f, "The roof".into())], &[])
        .expect("described");
    let f = figure(&d).expect("figure");
    assert_eq!(f.alt.as_deref(), Some("The roof"));
    d.describe_figures(&[], &[f]).expect("decoration");
    assert!(figure(&d).is_none());
    assert!(d.undo());
    assert_eq!(figure(&d).and_then(|f| f.alt).as_deref(), Some("The roof"));
}
