use super::*;
use crate::tests::build_pdf;
use crate::{RenderOptions, TextLayer};

/// A page of 300 x 200 points, shown turned by `rotate`, with red text at (40, 150), a comment
/// that prints and one that does not.
fn doc(rotate: u16) -> PdfDocument {
    let text = "1 0 0 rg BT /F1 20 Tf 40 150 Td (Hello) Tj ET";
    let content = format!("<< /Length {} >>\nstream\n{text}\nendstream", text.len());
    let page = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Rotate {rotate} /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> /Annots [6 0 R 7 0 R] >>"
    );
    let note = |flags: u32, form: u32| {
        format!(
            "<< /Type /Annot /Subtype /Square /Rect [200 20 260 60] /F {flags} /AP << /N {form} 0 R >> >>"
        )
    };
    let look = |t: &str| {
        let s = format!("BT /F1 9 Tf 2 10 Td ({t}) Tj ET");
        format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 60 40] /Resources << /Font << /F1 5 0 R >> >> \
             /Length {} >>\nstream\n{s}\nendstream",
            s.len()
        )
    };
    let b = build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        &page,
        &content,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        &note(4, 8),
        &note(0, 9),
        &look("printed"),
        &look("onscreen"),
    ]);
    PdfDocument::open(b, crate::standard_fonts()).expect("opens")
}

fn item(dest: [f32; 4]) -> SheetItem {
    SheetItem {
        dest,
        ..SheetItem::default()
    }
}

/// Text of the only sheet and where its first letter stands.
fn printed(d: &PdfDocument, how: &Imposition) -> (String, [f32; 2], PdfDocument) {
    let out = d.imposed(how).expect("written");
    let mut n = PdfDocument::open(out, crate::standard_fonts()).expect("opens");
    let p = n.render(0, RenderOptions::default()).expect("renders");
    let at = p.chars.first().map_or([0.0; 2], |c| c.origin);
    (TextLayer::new(p.chars).text(), at, n)
}

fn close(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < 0.1 && (a[1] - b[1]).abs() < 0.1
}

#[test]
fn printed_pages_keep_their_text() {
    let d = doc(0);
    let mut how = Imposition {
        paper: (600.0, 800.0),
        sheets: vec![vec![item([0.0, 0.0, 600.0, 400.0])]],
        title: "Báo cáo".into(),
        ..Imposition::default()
    };
    let (t, at, n) = printed(&d, &how);
    assert!(
        t.contains("Hello") && t.contains("printed") && !t.contains("onscreen"),
        "{t}"
    );
    // Twice as large: 40 from the left, 50 from the top of the page.
    assert!(close(at, [80.0, 100.0]), "{at:?}");
    let i = n.page_info(0).expect("page");
    assert_eq!((i.width, i.height), (600.0, 800.0));
    assert_eq!(n.annotations().len(), 0);
    // Without comments, and in grey.
    how.what = PrintWhat::Document;
    how.grey = true;
    let (t, _, _) = printed(&d, &how);
    assert!(t.contains("Hello") && !t.contains("printed"), "{t}");
    // The document is as it was.
    assert_eq!(d.annotations().len(), 2);
}

#[test]
fn turned_and_cut_pages_go_to_their_place() {
    // Shown turned: 200 wide, 300 high; the text's start is 150 from the left, 40 from the top.
    let d = doc(90);
    let how = |i: SheetItem| Imposition {
        paper: (400.0, 400.0),
        sheets: vec![vec![i]],
        ..Imposition::default()
    };
    let (_, at, _) = printed(&d, &how(item([10.0, 20.0, 200.0, 300.0])));
    assert!(close(at, [160.0, 60.0]), "{at:?}");
    // A quarter more on the paper, where down the page runs to the left; read upright again.
    let (_, at, _) = printed(
        &d,
        &how(SheetItem {
            turn: true,
            ..item([0.0, 0.0, 300.0, 200.0])
        }),
    );
    assert!(close(at, [150.0, 140.0]), "{at:?}");
    // The part from (100, 0) on, twice as large, with a label.
    let (t, at, _) = printed(
        &d,
        &how(SheetItem {
            clip: Some([100.0, 0.0, 100.0, 100.0]),
            label: Some("1 (1, 2)".into()),
            border: true,
            cut_marks: true,
            ..item([0.0, 0.0, 200.0, 200.0])
        }),
    );
    assert!(close(at, [100.0, 80.0]), "{at:?}");
    assert!(t.contains("1 (1, 2)"), "{t}");
}
