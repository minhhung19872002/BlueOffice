//! Files made by the editing functions, for checking with other programs: with
//! `BO_WRITE_R31=<folder>` each is written there.
use crate::field_props::FieldProps;
use crate::objects::NewImage;
use crate::tests::build_pdf;
use crate::{
    standard_fonts, text_blocks, AnnotKind, LabelStyle, LinkTarget, NewAnnot, NewField,
    NewFieldKind, OutlineItem, PdfDocument, SaveOptions,
};

/// Write `bytes` as `name` when a folder is given.
pub(crate) fn keep(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("BO_WRITE_R31") {
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).expect("written");
    }
}

/// Three pages with a line of text each.
fn three() -> PdfDocument {
    let page = |c: usize| {
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents {c} 0 R /Resources << /Font << /F 9 0 R >> >> >>")
    };
    let text = |k: usize| {
        let s = format!("BT /F 14 Tf 30 200 Td (Page number {k} of three) Tj ET");
        format!("<< /Length {} >>\nstream\n{s}\nendstream", s.len())
    };
    let bytes = build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>",
        &page(6),
        &page(7),
        &page(8),
        &text(1),
        &text(2),
        &text(3),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    ]);
    PdfDocument::open(bytes, standard_fonts()).expect("opens")
}

fn png() -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, 8, 8);
    e.set_color(png::ColorType::Rgb);
    let mut w = e.write_header().expect("header");
    w.write_image_data(&[90; 192]).expect("data");
    drop(w);
    out
}

/// The document after an incremental save and rewritten whole, each opened again.
fn both(d: &mut PdfDocument, name: &str) {
    let n = d.page_count();
    let added = d.save().expect("saves");
    keep(&format!("{name}-added.pdf"), &added);
    let whole = d.save_full(SaveOptions::default()).expect("saves");
    keep(&format!("{name}-whole.pdf"), &whole);
    let packed = SaveOptions {
        object_streams: true,
        ..SaveOptions::default()
    };
    let packed = d.save_full(packed).expect("saves");
    keep(&format!("{name}-packed.pdf"), &packed);
    for b in [added, whole, packed] {
        let d = PdfDocument::open(b, standard_fonts()).expect("opens");
        assert_eq!(d.page_count(), n);
    }
}

#[test]
fn typed_text_moved_pages_and_bookmarks() {
    let mut d = three();
    let objects = d.page_objects(0).expect("objects");
    let b = text_blocks(&objects).remove(0);
    let mut e = d.begin_block_edit(0, &b).expect("starts");
    for c in " sửa chữ tiếng Việt".chars() {
        e.text.push(c);
        e.style_of.push(e.style_of[0]);
        d.block_edit_update(&mut e).expect("updates");
    }
    d.end_block_edit(&e);
    d.move_pages(&[0], 2).expect("moves");
    d.set_page_labels(0, 1, LabelStyle::RomanLower, "", 1)
        .expect("labels");
    let mark = |title: &str, index| OutlineItem {
        title: title.into(),
        target: Some(LinkTarget::Page { index, top: None }),
        ..OutlineItem::default()
    };
    let mut first = mark("Mục một", 0);
    first.children = vec![mark("Mục con", 1)];
    d.set_outline(&[first, mark("Mục hai", 2)])
        .expect("bookmarks");
    d.add_link(
        0,
        [10.0, 10.0, 60.0, 30.0],
        &LinkTarget::Page {
            index: 2,
            top: None,
        },
    )
    .expect("link");
    both(&mut d, "pages");
}

#[test]
fn fields_of_every_kind_with_a_picture_button() {
    let mut d = three();
    let kinds = [
        NewFieldKind::Text,
        NewFieldKind::Check,
        NewFieldKind::Radio,
        NewFieldKind::Combo,
        NewFieldKind::List,
        NewFieldKind::Button,
    ];
    for (k, kind) in (0_u8..).zip(kinds) {
        let y = 20.0 + 40.0 * f32::from(k);
        d.add_field(&NewField {
            kind,
            page: 0,
            rect: [150.0, y, 250.0, y + 30.0],
            name: format!("Field{k}"),
            tooltip: "gợi ý".into(),
            options: vec!["Một".into(), "Hai".into()],
            required: false,
            read_only: false,
        })
        .expect("adds");
    }
    for f in d.form_fields() {
        let p = d.field_props(&f);
        let p = FieldProps {
            fill_color: Some([0.8, 1.0, 0.8]),
            layout: if f.name == "Field5" { 4 } else { p.layout },
            ..p
        };
        let png = png();
        let picture = (f.name == "Field5").then_some(NewImage(&png));
        d.set_field_props_picture(&f, &p, picture).expect("written");
    }
    let f = d.form_fields().remove(0);
    d.set_field_text(&f, "Tiếng Việt").expect("fills");
    both(&mut d, "fields");
}

#[test]
fn comments_clips_and_redaction() {
    let mut d = three();
    d.add_annotation(&NewAnnot {
        kind: AnnotKind::Note,
        page: 1,
        rects: vec![[20.0, 20.0, 40.0, 40.0]],
        color: [255, 220, 0],
        author: "An".into(),
        contents: "ghi chú".into(),
    })
    .expect("adds");
    let a = d.annotations().remove(0);
    d.reply_to_annotation(&a, "Bình", "trả lời").expect("reply");
    let xfdf = d.export_xfdf_threads("a.pdf");
    let mut to = three();
    assert_eq!(to.import_comment_threads(xfdf.as_bytes()), Ok(2));
    to.add_image(0, [20.0, 140.0, 120.0, 240.0], NewImage(&png()))
        .expect("adds");
    let objects = to.page_objects(0).expect("objects");
    let i = objects
        .iter()
        .position(|o| o.kind == crate::ObjectKind::Image);
    to.clip_objects(0, &[i.expect("image")], [40.0, 160.0, 90.0, 200.0])
        .expect("clips");
    to.apply_redactions(2, &[[20.0, 80.0, 80.0, 110.0]])
        .expect("redacts");
    both(&mut to, "comments");
}

/// The ranges of object numbers the cross-reference stream of `b` lists, its own number, and
/// `/Size`.
fn listed(b: &[u8]) -> (Vec<(u32, u32)>, u32, u32) {
    let s = String::from_utf8_lossy(b);
    let at = s.rfind("startxref").expect("startxref");
    let from: usize = s[at + 9..]
        .split_whitespace()
        .next()
        .expect("offset")
        .parse()
        .expect("offset");
    let head = String::from_utf8_lossy(&b[from..(from + 4096).min(b.len())]).into_owned();
    let after = |k: &str| head[head.find(k).expect("key") + k.len()..].to_owned();
    let number = |s: &str| -> u32 {
        let d: String = s
            .trim_start()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        d.parse().expect("number")
    };
    let index = after("/Index[");
    let index: Vec<u32> = index[..index.find(']').expect("end")]
        .split_whitespace()
        .map(number)
        .collect();
    let ranges = index.chunks(2).map(|c| (c[0], c[1])).collect();
    (ranges, number(&head), number(&after("/Size")))
}

#[test]
fn a_packed_file_lists_every_object_and_opens_elsewhere() {
    let mut d = three();
    for k in 0..400_usize {
        let y = 10.0 + (k % 28) as f32 * 10.0;
        let target = LinkTarget::Uri(format!("https://example.com/{k}"));
        d.add_link(k % 3, [10.0, y, 60.0, y + 8.0], &target)
            .expect("link");
    }
    let opts = SaveOptions {
        object_streams: true,
        ..SaveOptions::default()
    };
    let bytes = d.save_full(opts).expect("saves");
    keep("many-packed.pdf", &bytes);
    let (ranges, own, size) = listed(&bytes);
    let last = ranges.last().map(|(a, n)| a + n - 1);
    assert_eq!((last, size), (Some(own), own + 1), "{ranges:?}");
    let d = PdfDocument::open(bytes, standard_fonts()).expect("opens");
    let mut d = d;
    let mut links = 0;
    for p in 0..3 {
        let page = d.render(p, crate::RenderOptions::default());
        links += page.expect("draws").links.len();
    }
    assert_eq!(links, 400);
}
