use super::*;
use crate::paragraph_push::PushMode;
use crate::tests::build_pdf;
use crate::{standard_fonts, text_blocks, PdfDocument};

/// The price table of the round 40 pictures, small: a title close above, two header rows, a row
/// across all columns and rows of two-line cells; `borders` draws the lines.
fn table_pdf(borders: &str) -> Vec<u8> {
    let mut c = String::from(borders);
    let mut say = |x: i32, y: i32, t: &str| {
        c.push_str(&format!("BT /F1 10 Tf {x} {y} Td ({t}) Tj ET\n"));
    };
    say(90, 272, "PRICE LIST IN DETAIL");
    for (x, t) in [(23, "No"), (45, "Name of goods"), (125, "What is asked")] {
        say(x, 246, t);
    }
    say(23, 226, "I");
    say(45, 226, "Part one: servers and all that goes with them");
    for (k, y) in [206, 176, 146].into_iter().enumerate() {
        say(23, y - 6, &format!("{}", k + 1));
        say(45, y - 6, "Rack");
        say(125, y, "At least: proof of");
        say(125, y - 12, "origin for each");
    }
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_owned(),
        format!("<< /Length {} >>\nstream\n{c}\nendstream", c.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    let refs: Vec<&str> = objs.iter().map(String::as_str).collect();
    build_pdf(&refs)
}

const COLUMNS: [i32; 4] = [20, 42, 122, 222];
const ROWS: [i32; 6] = [262, 240, 220, 188, 158, 128];

/// Each side of each cell as a thin filled box (as browsers do).
fn filled() -> String {
    let mut s = String::new();
    for y in ROWS {
        for x in COLUMNS.windows(2) {
            s.push_str(&format!("{} {y} {} .75 re f\n", x[0], x[1] - x[0]));
        }
    }
    for y in ROWS.windows(2) {
        for x in COLUMNS {
            if y[0] != 240 || x != 122 {
                s.push_str(&format!("{x} {} .75 {} re f\n", y[1], y[0] - y[1]));
            }
        }
    }
    s
}

/// The whole net as one stroked path, the outside a box.
fn stroked() -> String {
    let mut s = String::from("20 128 202 134 re ");
    for y in &ROWS[1..5] {
        s.push_str(&format!("20 {y} m 222 {y} l "));
    }
    s.push_str("42 128 m 42 262 l 122 128 m 122 220 l 122 240 m 122 262 l S\n");
    s
}

/// The boxes of all lines and whether the inside of `b` is crossed by one.
fn crossed(lines: &RuledLines, b: [f32; 4]) -> bool {
    lines
        .across
        .iter()
        .any(|l| l[0] > b[1] + 1.0 && l[0] < b[3] - 1.0 && l[1] < b[2] - 1.0 && l[2] > b[0] + 1.0)
        || lines.down.iter().any(|l| {
            l[0] > b[0] + 1.0 && l[0] < b[2] - 1.0 && l[1] < b[3] - 1.0 && l[2] > b[1] + 1.0
        })
}

#[test]
fn no_frame_crosses_a_ruled_line() {
    for (how, borders) in [("filled", filled()), ("stroked", stroked())] {
        let mut doc = PdfDocument::open(table_pdf(&borders), standard_fonts()).expect("opens");
        let objs = doc.page_objects(0).expect("objects");
        let lines = RuledLines::of(&objs);
        assert!(lines.across.len() >= 6 && lines.down.len() >= 4, "{how}");
        let blocks = text_blocks(&objs);
        // The title, three heads, two of the row across, three cells in each of three rows.
        assert_eq!(blocks.len(), 15, "{how}: {blocks:#?}");
        for b in &blocks {
            assert!(!crossed(&lines, b.bbox), "{how}: {:?}", b.text);
            let mut e = doc.begin_block_edit(0, b).expect("starts");
            doc.block_edit_push(&mut e, PushMode::Box).expect("push");
            let f = e.frame();
            assert!(!crossed(&lines, f), "{how}: {:?} {f:?}", b.text);
            doc.end_block_edit(&e);
        }
        // Both lines of a cell stay one paragraph.
        let cells = blocks.iter().filter(|b| b.lines == 2).count();
        assert_eq!(cells, 3, "{how}");
    }
}

#[test]
fn a_line_under_words_does_not_part_them() {
    let r = |across: &[[f32; 3]]| RuledLines {
        across: across.to_vec(),
        down: Vec::new(),
    };
    let above = [20.0, 100.0, 200.0, 112.0];
    let below = [20.0, 114.0, 180.0, 126.0];
    // Under the words of the upper line, and only a part of the way.
    assert!(!r(&[[111.0, 20.0, 200.0]]).between_texts(above, below, 10.0));
    assert!(!r(&[[113.0, 20.0, 90.0]]).between_texts(above, below, 10.0));
    assert!(r(&[[113.0, 20.0, 200.0]]).between_texts(above, below, 10.0));
    // In two pieces.
    let two = [[113.0, 10.0, 90.0], [113.0, 90.5, 210.0]];
    assert!(r(&two).between_texts(above, below, 10.0));
}
