//! A drawing changed in place equals one made in full.
use crate::tests::build_pdf;
use crate::{standard_fonts, text_blocks, PdfDocument, RenderExtra, RenderOptions};

/// Two paragraphs, a rule and a note.
fn page() -> PdfDocument {
    let text = "BT /F1 10 Tf 12 TL 20 170 Td (The quick brown fox jumps over) Tj \
                T* (the lazy dog and keeps on running) Tj T* (to the end.) Tj ET \
                0 0 1 RG 20 120 m 200 120 l S \
                BT /F1 10 Tf 20 60 Td (Another paragraph) Tj ET";
    let doc = build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 220] /Contents 4 0 R /Annots [6 0 R] \
         /Resources << /Font << /F1 5 0 R >> >> >>",
        &format!("<< /Length {} >>\nstream\n{text}\nendstream", text.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        "<< /Type /Annot /Subtype /Square /Rect [200 20 240 50] /C [1 0 0] >>",
    ]);
    PdfDocument::open(doc, standard_fonts()).expect("opens")
}

/// What a viewer passes: notes keep their size on screen.
fn look() -> (RenderOptions, RenderExtra) {
    let extra = RenderExtra {
        no_zoom: 0.75,
        ..RenderExtra::default()
    };
    (RenderOptions::default(), extra)
}

#[test]
fn each_key_changes_the_drawing_in_place() {
    let mut doc = page();
    let (opts, extra) = look();
    let objs = doc.page_objects(0).expect("objects");
    let b = text_blocks(&objs).remove(0);
    let mut e = doc.begin_block_edit(0, &b).expect("starts");
    e.insert(3, "x");
    doc.block_edit_update(&mut e).expect("updates");
    let mut p = doc.render_extra(0, opts, extra).expect("draws");
    // Letters, wrapping into another line, a new line, a letter of another font, deleting.
    let steps = [
        "a",
        "b ",
        "ccc ",
        "dddddddd ",
        "\n",
        "e",
        "\u{1EC7}",
        " ",
        "ffff ",
        "gg",
    ];
    let mut at = 40;
    for k in 0..steps.len() + 4 {
        if let Some(s) = steps.get(k) {
            at = e.insert(at, s);
        } else {
            e.remove(5, 12);
        }
        doc.block_edit_update(&mut e).expect("updates");
        let serial = doc.typed_drawing().expect("a drawing to change");
        assert!(
            doc.retype(0, (opts, extra), serial, &mut p.list, &mut p.chars),
            "step {k}"
        );
        let mut again =
            PdfDocument::open(doc.save().expect("saves"), standard_fonts()).expect("opens");
        let full = again.render_extra(0, opts, extra).expect("draws");
        let shown = |c: &[crate::TextChar]| -> Vec<(String, [i32; 2])> {
            let at = |c: &crate::TextChar| c.origin.map(|v| (v * 100.0).round() as i32);
            c.iter().map(|c| (c.text.clone(), at(c))).collect()
        };
        assert_eq!(p.list.commands.len(), full.list.commands.len(), "step {k}");
        assert_eq!(shown(&p.chars), shown(&full.chars), "step {k}");
        // The same document drawn from the start gives the very same commands.
        let kept = std::mem::take(&mut doc.typing);
        let full = doc.render_extra(0, opts, extra).expect("draws");
        doc.typing = kept;
        assert_eq!(p.list.commands, full.list.commands, "step {k}");
        assert_eq!(p.chars, full.chars, "step {k}");
    }
    doc.end_block_edit(&e);
    assert!(doc.typed_drawing().is_none());
}

#[test]
fn an_older_drawing_or_other_settings_are_refused() {
    let mut doc = page();
    let (opts, extra) = look();
    let objs = doc.page_objects(0).expect("objects");
    let b = text_blocks(&objs).remove(0);
    let mut e = doc.begin_block_edit(0, &b).expect("starts");
    e.insert(3, "x");
    doc.block_edit_update(&mut e).expect("updates");
    let mut old = doc.render_extra(0, opts, extra).expect("draws");
    let first = doc.typed_drawing().expect("named");
    let mut now = doc.render_extra(0, opts, extra).expect("draws");
    let second = doc.typed_drawing().expect("named");
    assert_ne!(first, second);
    assert!(!doc.retype(0, (opts, extra), first, &mut old.list, &mut old.chars));
    now = doc.render_extra(0, opts, extra).unwrap_or(now);
    let last = doc.typed_drawing().expect("named");
    let other = RenderExtra {
        no_zoom: 0.5,
        ..extra
    };
    assert!(!doc.retype(0, (opts, other), last, &mut now.list, &mut now.chars));
    doc.end_block_edit(&e);
}
