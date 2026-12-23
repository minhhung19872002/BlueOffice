//! Form fields drawn from their dictionaries (ISO 32000-2 §12.7.4.3).
use crate::forms::{FieldKind, FormField};
use crate::tests::build_pdf;
use crate::{PdfDocument, RenderExtra, RenderOptions};

const BORDER: &str = "/MK << /BC [0 0 0] >> /BS << /W 1 /S /S >>";
const HELV: &str = "/DA (/Helv 12 Tf 0 g)";

/// One page with the given widgets (dictionary bodies), none with an appearance.
fn form(need: bool, widgets: &[String]) -> PdfDocument {
    let ids: Vec<String> = (0..widgets.len())
        .map(|i| format!("{} 0 R", i + 5))
        .collect();
    let ids = ids.join(" ");
    let mut objects = vec![
        format!(
            "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [{ids}] {} \
             /DR << /Font << /Helv 4 0 R >> >> >> >>",
            if need { "/NeedAppearances true" } else { "" }
        ),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Annots [{ids}] >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    ];
    objects.extend(
        widgets
            .iter()
            .map(|w| format!("<< /Type /Annot /Subtype /Widget /F 4 /P 3 0 R {w} >>")),
    );
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    open(build_pdf(&refs))
}

fn open(bytes: Vec<u8>) -> PdfDocument {
    PdfDocument::open(bytes, crate::standard_fonts()).expect("opens")
}

fn page(doc: &mut PdfDocument, extra: RenderExtra) -> (String, usize) {
    let p = doc
        .render_extra(0, RenderOptions::default(), extra)
        .expect("renders");
    let text = p.chars.iter().map(|c| c.text.as_str()).collect();
    (text, p.list.commands.len())
}

fn plain(doc: &mut PdfDocument) -> (String, usize) {
    page(doc, RenderExtra::default())
}

fn field(doc: &PdfDocument, name: &str) -> FormField {
    doc.form_fields()
        .into_iter()
        .find(|f| f.name == name)
        .expect("the field")
}

#[test]
fn fields_without_an_appearance_are_drawn_on_screen_and_in_print() {
    let mut doc = form(
        false,
        &[
            format!("/FT /Tx /T (name) /V (Ann) /Rect [20 250 200 270] {BORDER} {HELV}"),
            format!("/FT /Tx /T (empty) /Rect [20 220 200 240] {BORDER} {HELV}"),
            format!("/FT /Ch /Ff 131072 /T (combo) /V (g) /Opt [[(r) (Red)] [(g) (Green)]] /Rect [20 190 200 210] {BORDER} {HELV}"),
            format!("/FT /Ch /T (list) /V (Two) /Opt [(One) (Two) (Three)] /Rect [20 120 200 180] {BORDER} {HELV}"),
            format!("/FT /Btn /Ff 65536 /T (send) /Rect [20 90 100 110] /MK << /BG [.7 .7 .7] /CA (Send) >> {HELV}"),
        ],
    );
    let (text, count) = plain(&mut doc);
    // The combo box shows the option's text, not its export value.
    assert_eq!(text, "AnnGreenOneTwoThreeSend");
    let printing = RenderExtra {
        printing: true,
        ..RenderExtra::default()
    };
    assert_eq!(page(&mut doc, printing), (text.clone(), count));
    // On screen the combo box gets its button (frame, two edges, face, arrow), with or without a tint.
    let screen = RenderExtra {
        no_zoom: 1.0,
        ..RenderExtra::default()
    };
    assert_eq!(page(&mut doc, screen), (text, count + 5));
}

#[test]
fn text_outside_the_form_font_is_drawn_as_outlines() {
    let vi = "/V <FEFF0054006900EA0301006E0067>";
    let rest = format!("/Rect [20 250 200 270] {HELV}");
    let mut doc = form(false, &[format!("/FT /Tx /T (a) {vi} {rest}")]);
    let (text, count) = plain(&mut doc);
    assert_eq!(text, "");
    let mut none = form(false, &[format!("/FT /Tx /T (a) {rest}")]);
    assert!(count > plain(&mut none).1, "{count}");
}

#[test]
fn need_appearances_replaces_the_stored_ones_except_buttons_and_formatted_values() {
    let widgets = |extra: &str| {
        vec![format!(
            "/FT /Tx /T (a) /V (new) /Rect [20 250 200 270] {HELV} {extra} /AP << /N 6 0 R >>"
        )]
    };
    let build = |need: bool, extra: &str| {
        let w = widgets(extra);
        let ids = "/Fields [5 0 R]";
        let need = if need { "/NeedAppearances true" } else { "" };
        let content = "BT /Helv 12 Tf 2 5 Td (old) Tj ET";
        open(build_pdf(&[
            &format!("<< /Type /Catalog /Pages 2 0 R /AcroForm << {ids} {need} /DR << /Font << /Helv 4 0 R >> >> >> >>"),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Annots [5 0 R] >>",
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            &format!("<< /Type /Annot /Subtype /Widget /F 4 {} >>", w[0]),
            &format!("<< /Type /XObject /Subtype /Form /BBox [0 0 180 20] /Resources << /Font << /Helv 4 0 R >> >> /Length {} >>\nstream\n{content}\nendstream", content.len()),
        ]))
    };
    assert_eq!(plain(&mut build(false, "")).0, "old");
    assert_eq!(plain(&mut build(true, "")).0, "new");
    // A format script's result is only in the stored appearance.
    let format = "/AA << /F << /S /JavaScript /JS (AFNumber_Format\\(2,0,0,0,\"\",true\\);) >> >>";
    assert_eq!(plain(&mut build(true, format)).0, "old");
}

#[test]
fn check_boxes_and_radio_buttons_without_states_can_be_chosen() {
    let mut doc = form(
        false,
        &[
            format!("/FT /Btn /T (agree) /Rect [20 250 40 270] {BORDER}"),
            format!("/FT /Btn /T (done) /V /Yes /AS /Yes /Rect [60 250 80 270] {BORDER}"),
        ],
    );
    // Drawn ticked, so the first click has to clear it.
    let f = field(&doc, "done");
    assert!(f.checked && !field(&doc, "agree").checked);
    let ticked = plain(&mut doc).1;
    doc.set_field_checked(&f, false).expect("clears");
    assert!(!field(&doc, "done").checked);
    assert_eq!(plain(&mut doc).1, ticked - 1);
    assert!(doc.undo());
    let before = plain(&mut doc).1;
    let f = field(&doc, "agree");
    doc.set_field_checked(&f, true).expect("checks");
    assert!(field(&doc, "agree").checked);
    assert_eq!(plain(&mut doc).1, before + 1);
    let saved = doc.save().expect("saves");
    let mut again = open(saved);
    assert!(field(&again, "agree").checked);
    assert_eq!(plain(&mut again).1, before + 1);
    let f = field(&again, "agree");
    again.set_field_checked(&f, false).expect("clears");
    assert_eq!(plain(&mut again).1, before);
}

#[test]
fn flattening_keeps_values_that_had_no_appearance() {
    let mut doc = form(
        false,
        &[format!(
            "/FT /Tx /T (name) /V (Ann) /Rect [20 250 200 270] {BORDER} {HELV}"
        )],
    );
    assert_eq!(doc.flatten_form().expect("flattens"), 1);
    assert_eq!(doc.form_fields().len(), 0);
    assert_eq!(plain(&mut doc).0, "Ann");
}

#[test]
fn filling_keeps_the_border_and_reset_clears_the_value() {
    let mut doc = form(
        false,
        &[format!(
            "/FT /Tx /T (name) /Rect [20 250 200 270] {BORDER} {HELV}"
        )],
    );
    let empty = plain(&mut doc).1;
    let f = field(&doc, "name");
    doc.set_field_text(&f, "Huế").expect("fills");
    let (text, count) = plain(&mut doc);
    assert_eq!(text, "Huế");
    assert!(count > empty);
    doc.reset_form().expect("resets");
    assert_eq!(plain(&mut doc), (String::new(), empty));
}

#[test]
fn automatic_sizes_and_list_rows() {
    let doc = form(
        false,
        &[
            format!("/FT /Tx /T (auto) /V (Right) /Rect [20 250 170 270] {BORDER} /DA (/Helv 0 Tf 0 g)"),
            format!("/FT /Tx /T (long) /V (A value that is much too long for this box) /Rect [20 220 120 240] {BORDER} /DA (/Helv 0 Tf 0 g)"),
            format!("/FT /Ch /T (list) /TI 1 /Opt [(One) (Two) (Three)] /Rect [20 120 200 180] {BORDER} {HELV}"),
            format!("/FT /Tx /Ff 4096 /T (multi) /V (One long line that has to wrap) /Rect [20 20 100 80] {BORDER} /DA (/Helv 0 Tf 0 g)"),
        ],
    );
    // The inner height / 1.15 (measured on the reference), or less so that the text fits.
    let size = doc.field_text_size(&field(&doc, "auto"));
    assert!((size - 18.0 / 1.15).abs() < 0.01, "{size}");
    let long = doc.field_text_size(&field(&doc, "long"));
    assert!((4.0..8.0).contains(&long), "{long}");
    assert!((doc.field_text_size(&field(&doc, "multi")) - 12.0).abs() < 0.01);
    let list = field(&doc, "list");
    assert_eq!(list.kind, FieldKind::List);
    // The first visible row is /TI; rows are 1.115 em high.
    assert_eq!(doc.field_row_at(&list, 5.0), 1);
    assert_eq!(doc.field_row_at(&list, 20.0), 2);
}

#[test]
fn a_long_value_is_laid_out_quickly() {
    let long = "x".repeat(200_000);
    let mut doc = form(
        true,
        &[format!(
            "/FT /Tx /Ff 4096 /T (a) /V ({long}) /Rect [20 20 280 280] /DA (/Helv 0 Tf 0 g)"
        )],
    );
    let t = std::time::Instant::now();
    plain(&mut doc);
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
}

#[test]
fn every_field_to_fill_or_sign_gets_a_highlight() {
    let mut doc = form(
        false,
        &[
            "/FT /Tx /T (name) /Rect [20 250 200 270]".into(),
            "/FT /Sig /T (sign) /Rect [20 220 200 240]".into(),
            "/FT /Sig /T (signed) /V << /Type /Sig >> /Rect [20 190 200 210]".into(),
            "/FT /Btn /Ff 65536 /T (send) /Rect [20 160 200 180]".into(),
        ],
    );
    let count = plain(&mut doc).1;
    let tinted = RenderExtra {
        field_tint: Some(bo_render::Rgba(221, 228, 255, 255)),
        ..RenderExtra::default()
    };
    // One group with both.
    assert_eq!(page(&mut doc, tinted).1, count + 4);
}

fn colours(doc: &mut PdfDocument, extra: RenderExtra) -> Vec<(u8, u8, u8)> {
    use bo_render::{Command, Paint};
    let p = doc
        .render_extra(0, RenderOptions::default(), extra)
        .expect("renders");
    let mut out = Vec::new();
    for c in &p.list.commands {
        match c {
            Command::FillRect { color, .. }
            | Command::Path {
                fill: Some(Paint::Solid { color }),
                ..
            } => out.push((color.0, color.1, color.2)),
            _ => {}
        }
    }
    out
}

#[test]
fn the_highlight_tints_fields_with_their_own_background() {
    let mut doc = form(
        true,
        &[
            "/FT /Tx /T (fill) /Rect [20 250 200 270] /MK << /BG [1 1 .8] >>".into(),
            "/FT /Tx /T (bev) /Rect [20 220 200 240] /MK << /BG [.749 .749 .749] >>".into(),
        ],
    );
    let tinted = RenderExtra {
        field_tint: Some(bo_render::Rgba(221, 228, 255, 255)),
        ..RenderExtra::default()
    };
    let c = colours(&mut doc, tinted);
    // Measured on the reference.
    assert!(c.contains(&(221, 228, 204)), "{c:?}");
    assert!(c.contains(&(157, 164, 191)), "{c:?}");
    let c = colours(&mut doc, RenderExtra::default());
    assert!(
        c.contains(&(255, 255, 204)) && !c.contains(&(221, 228, 255)),
        "{c:?}"
    );
}

#[test]
fn the_combo_button_sits_inside_the_border() {
    use bo_render::Command;
    let combo = |h: f32, w: u32| {
        let mut doc = form(
            true,
            &[format!(
                "/FT /Ch /Ff 131072 /T (c) /Rect [20 100 200 {}] /MK << /BC [0 0 0] >> /BS << /W {w} >> {HELV}",
                100.0 + h
            )],
        );
        let extra = RenderExtra {
            field_tint: Some(bo_render::Rgba(221, 228, 255, 255)),
            ..RenderExtra::default()
        };
        let p = doc
            .render_extra(0, RenderOptions::default(), extra)
            .expect("renders");
        // The button's black box: right edge and width.
        let boxes: Vec<(f32, f32)> = p
            .list
            .commands
            .iter()
            .filter_map(|c| match c {
                Command::FillRect { x, w, .. } if (w - 9.0).abs() < 0.01 => Some((x + w, *w)),
                Command::Path { segs, .. } => {
                    let xs: Vec<f32> = segs
                        .iter()
                        .filter_map(|s| match s {
                            bo_render::PathSeg::M(x, _) | bo_render::PathSeg::L(x, _) => Some(*x),
                            _ => None,
                        })
                        .collect();
                    let a = xs.iter().copied().fold(f32::MAX, f32::min);
                    let b = xs.iter().copied().fold(f32::MIN, f32::max);
                    ((b - a - 9.0).abs() < 0.01).then_some((b, b - a))
                }
                _ => None,
            })
            .collect();
        boxes.first().map(|b| b.0.round() as i32)
    };
    // Measured: 1 pt and 3 pt borders, fields high enough or not.
    assert_eq!(combo(20.0, 1), Some(199));
    assert_eq!(combo(50.0, 3), Some(197));
    assert_eq!(combo(8.0, 1), Some(200));
    assert_eq!(combo(12.0, 3), Some(200));
}

#[test]
fn a_faded_comment_keeps_its_opacity_when_its_colour_changes() {
    let mut doc = form(true, &["/FT /Tx /T (a) /Rect [20 250 200 270]".into()]);
    let new = crate::NewAnnot {
        kind: crate::AnnotKind::Underline,
        page: 0,
        rects: vec![[20.0, 100.0, 120.0, 112.0]],
        color: [255, 0, 0],
        author: String::new(),
        contents: String::new(),
    };
    doc.add_annotation_with(&new, 0.5).expect("adds");
    let stroke = |doc: &mut PdfDocument| {
        let p = doc
            .render_extra(0, RenderOptions::default(), RenderExtra::default())
            .expect("renders");
        p.list.commands.iter().find_map(|c| match c {
            bo_render::Command::Path {
                stroke: Some(s), ..
            } if s.color.3 < 255 => Some(s.color),
            bo_render::Command::Line { color, .. } if color.3 < 255 => Some(*color),
            _ => None,
        })
    };
    let c = stroke(&mut doc).expect("line");
    assert!(c.0 == 255 && c.3.abs_diff(128) < 2, "{c:?}");
    let a = doc
        .annotations()
        .into_iter()
        .find(|a| a.kind == crate::AnnotKind::Underline)
        .expect("comment");
    doc.set_annotation_color(&a, [0, 0, 255]).expect("changes");
    let c = stroke(&mut doc).expect("line");
    assert!(c.2 == 255 && c.3.abs_diff(128) < 2, "{c:?}");
}
