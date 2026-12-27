//! Round 38: text in forms on a hidden layer, turning a page without the page tree, comments and
//! fields that come along with a page laid on as a layer.
use crate::tests::build_pdf;
use crate::{standard_fonts, Anchor, LayerImport, LayerTo, PdfDocument, RenderOptions};

fn doc(objs: &[&str]) -> PdfDocument {
    PdfDocument::open(build_pdf(objs), standard_fonts()).expect("opens")
}

fn stream(dict: &str, s: &str) -> String {
    format!("<< {dict} /Length {} >>\nstream\n{s}\nendstream", s.len())
}

const FONT: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>";

#[test]
fn text_in_forms_of_a_hidden_layer_is_noted_not_drawn() {
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 200 200]";
    let outer = stream(
        &format!("{form} /OC 7 0 R /Resources << /XObject << /In 6 0 R >> >>"),
        "/In Do",
    );
    let inner = stream(
        &format!("{form} /Resources << /Font << /F 8 0 R >> >>"),
        "BT /F 12 Tf 20 100 Td (deep) Tj ET 0 0 9 9 re f",
    );
    let page = stream("", "/Out Do");
    let mut d = doc(&[
        "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [7 0 R] /D << /OFF [7 0 R] >> >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R \
         /Resources << /XObject << /Out 5 0 R >> >> >>",
        &page,
        &outer,
        &inner,
        "<< /Type /OCG /Name (Off) >>",
        FONT,
    ]);
    let look = |d: &mut PdfDocument| {
        let p = d.render(0, RenderOptions::default()).expect("renders");
        let veiled = p.chars.iter().filter(|c| c.veil.is_some()).count();
        let paints = |c: &&bo_render::Command| {
            use bo_render::Command as C;
            matches!(c, C::Glyphs { .. } | C::Path { .. })
        };
        let drawn = p.list.commands.iter().filter(paints).count();
        (p.chars.len(), veiled, drawn)
    };
    assert_eq!(look(&mut d), (4, 4, 0));
    d.set_layer_on(0, true);
    let (all, veiled, drawn) = look(&mut d);
    assert_eq!((all, veiled), (4, 0));
    assert!(drawn > 0);
}

#[test]
fn a_turned_page_is_the_only_object_that_changes() {
    let mut d = doc(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 200 100] /Rotate 90 >>",
        "<< /Type /Page /Parent 2 0 R >>",
        "<< /Type /Page /Parent 2 0 R >>",
    ]);
    let shape = |d: &PdfDocument, i| d.page_info(i).map(|p| (p.rotate, p.width, p.height));
    d.rotate_pages(&[1], 1).expect("turns");
    assert_eq!(shape(&d, 0), Some((90, 100.0, 200.0)));
    assert_eq!(shape(&d, 1), Some((180, 200.0, 100.0)));
    assert!(!d.has_structural_edits());
    assert!(d.undo());
    assert_eq!(shape(&d, 1), Some((90, 100.0, 200.0)));
    assert!(d.redo());
    d.rotate_pages(&[1], -1).expect("turns");
    d.rotate_pages(&[1], -2).expect("turns");
    let saved = d.save().expect("saves");
    assert_eq!(saved.windows(5).filter(|w| w == b"%%EOF").count(), 2);
    let d = PdfDocument::open(saved, standard_fonts()).expect("opens");
    assert_eq!(shape(&d, 0), Some((90, 100.0, 200.0)));
    assert_eq!(shape(&d, 1), Some((270, 100.0, 200.0)));
}

/// 100 × 100 points: a square comment, one more on a hidden layer, a filled field without a
/// look of its own.
fn source() -> PdfDocument {
    let look = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 20 20]",
        "0 0 20 20 re f",
    );
    let hidden = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 20 20]",
        "1 1 7 7 re f",
    );
    doc(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [8 0 R] /DA (/Helv 0 Tf 0 g) >> \
         /OCProperties << /OCGs [9 0 R] /D << /OFF [9 0 R] >> >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [4 0 R 5 0 R 8 0 R] >>",
        "<< /Type /Annot /Subtype /Square /Rect [10 10 30 30] /AP << /N 6 0 R >> >>",
        "<< /Type /Annot /Subtype /Square /Rect [40 10 60 30] /OC 9 0 R /AP << /N 7 0 R >> >>",
        &look,
        &hidden,
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (f) /V (value) /Rect [10 50 90 70] >>",
        "<< /Type /OCG /Name (Off) >>",
    ])
}

#[test]
fn comments_and_fields_come_along_as_they_look() {
    let target = || {
        doc(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
        ])
    };
    let mut how = LayerImport {
        from: 0,
        page: 0,
        to: LayerTo::New {
            name: "Plan".into(),
            group: None,
        },
        angle: 0.0,
        scale: 1.0,
        relative: true,
        across: (0.0, Anchor::Center),
        along: (0.0, Anchor::Center),
        opacity: 1.0,
        behind: false,
    };
    let mut d = target();
    d.import_layer(&mut source(), &how).expect("imports");
    assert_eq!(d.annotations(), []);
    assert_eq!(d.form_fields().len(), 0);
    let p = d.render(0, RenderOptions::default()).expect("renders");
    let said: String = p.chars.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(said, "value");
    let all = crate::forms_tests::all_bytes(&d.save().expect("saves"));
    let has = |what: &[u8]| all.windows(what.len()).any(|w| w == what);
    assert!(has(b"0 0 20 20 re"));
    assert!(!has(b"1 1 7 7 re"), "what a hidden layer holds stays out");
    // With the layers of the page, the hidden comment comes along hidden.
    how.to = LayerTo::Copy;
    let mut d = target();
    d.import_layer(&mut source(), &how).expect("imports");
    let layers: Vec<bool> = d.layers().iter().map(|l| l.on).collect();
    assert_eq!(layers, [false]);
    let all = crate::forms_tests::all_bytes(&d.save().expect("saves"));
    assert!(all.windows(12).any(|w| w == b"1 1 7 7 re f"));
}

fn note(d: &mut PdfDocument, author: &str, text: &str) {
    d.add_annotation(&crate::NewAnnot {
        kind: crate::AnnotKind::Note,
        page: 0,
        rects: vec![[20.0, 20.0, 40.0, 40.0]],
        contents: text.into(),
        author: author.into(),
        color: [255, 220, 0],
    })
    .expect("note");
}

fn said(d: &PdfDocument) -> Vec<(String, String)> {
    let mut v: Vec<_> = d
        .annotations()
        .into_iter()
        .map(|a| (a.author, a.contents))
        .collect();
    v.sort();
    v
}

#[test]
fn reviewers_exchange_new_changed_and_deleted_comments() {
    let base = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] >>",
    ];
    let (mut an, mut bo) = (doc(&base), doc(&base));
    note(&mut an, "An", "one");
    note(&mut an, "An", "two");
    let (first, n) = an.publish_comments("An", None).expect("file");
    assert_eq!(n, 2);
    let got = bo.receive_comments(&first).expect("taken in");
    assert_eq!((got.added, got.changed, got.removed), (2, 0, 0));
    let again = bo.receive_comments(&first).expect("taken in");
    assert_eq!(again, crate::Received::default());
    let one = |d: &PdfDocument, text: &str| {
        let all = d.annotations();
        all.into_iter().find(|a| a.contents == text).expect("there")
    };
    // Bo answers the second one; An changes the first and deletes the second.
    let two = one(&bo, "two");
    bo.reply_to_annotation(&two, "Bo", "why?").expect("reply");
    let (reply, n) = bo.publish_comments("Bo", None).expect("file");
    assert_eq!(n, 1);
    assert_eq!(an.receive_comments(&reply).expect("taken in").added, 1);
    let a = one(&an, "one");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    an.set_annotation_contents(&a, "one!").expect("changed");
    let two = one(&an, "two");
    an.delete_comment_thread(&two).expect("deleted");
    let (second, n) = an.publish_comments("An", Some(&first)).expect("file");
    assert_eq!(n, 1);
    let got = bo.receive_comments(&second).expect("taken in");
    assert_eq!((got.added, got.changed, got.removed), (0, 1, 1));
    assert_eq!(said(&bo), [("An".to_owned(), "one!".to_owned())]);
    // One step back for all of it.
    assert!(bo.undo());
    assert_eq!(said(&bo).len(), 3);
    // Bo's reply is still in the file put out before: it does not come back without its comment.
    assert_eq!(an.receive_comments(&reply).expect("taken in").added, 0);
    assert_eq!(said(&an).len(), 1);
    assert!(an.receive_comments(b"%PDF-1.4").is_err());
}
