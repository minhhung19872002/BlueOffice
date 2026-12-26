//! What the Properties dialog does not change stays in the file as it was.
use super::*;
use crate::forms::FormField;
use crate::standard_fonts;
use crate::tests::build_pdf;

/// A drop-down with export values and foreign actions, a push button with a picture, a radio
/// group in unison, and a text field with its own font and a chained action.
fn rich_pdf() -> Vec<u8> {
    build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [5 0 R 6 0 R 7 0 R 12 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /MyFont 11 0 R >> >> >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Annots [5 0 R 6 0 R 8 0 R 9 0 R 12 0 R] >>",
        "<< /Type /XObject /Subtype /Form /BBox [0 0 10 10] /Length 24 >>\nstream\n1 0 0 rg 0 0 10 10 re f \nendstream",
        "<< /FT /Ch /Ff 131072 /T (City) /Opt [[(hue) (Hue)] [(hn) (Hanoi)]] /V (hn) /Subtype /Widget /Rect [160 250 280 270] /P 3 0 R /F 4 /AA 10 0 R >>",
        "<< /FT /Btn /Ff 65536 /T (Pic) /Subtype /Widget /Rect [20 150 80 210] /P 3 0 R /F 4 /MK 13 0 R /DA (/Helv 10 Tf 0 g) /AP << /N 4 0 R >> /A << /S /Movie /T (x) >> >>",
        "<< /FT /Btn /Ff 33603584 /T (Way) /V /Up /DV /Up /Kids [8 0 R 9 0 R] >>",
        "<< /Parent 7 0 R /Subtype /Widget /Rect [20 100 34 114] /P 3 0 R /F 4 /AS /Up /MK << /CA (l) >> /AP << /N << /Up 4 0 R /Off 4 0 R >> >> >>",
        "<< /Parent 7 0 R /Subtype /Widget /Rect [50 100 64 114] /P 3 0 R /F 4 /AS /Off /MK << /CA (l) >> /AP << /N << /Down 4 0 R /Off 4 0 R >> >> >>",
        "<< /PO << /S /JavaScript /JS (open\\(\\);) >> /Bl << /S /Rendition /N (r) >> /Fo << /S /URI /URI (https://example.com/) /Next [<< /S /Trans >> << /S /ResetForm /Flags 1 >>] >> >>",
        "<< /Type /Font /Subtype /TrueType /BaseFont /Vera >>",
        "<< /FT /Tx /T (Own) /Subtype /Widget /Rect [20 20 120 40] /P 3 0 R /F 4 /DA (/MyFont 11.5 Tf 0 1 1 0 k) /BS << /W 5 /S /D /D [6 2] >> /MK << /BC [0 0 1] >> >>",
        "<< /CA (Go) /TP 2 /I 4 0 R /IF << /SW /A >> >>",
    ])
}

fn open() -> PdfDocument {
    PdfDocument::open(rich_pdf(), standard_fonts()).expect("opens")
}

fn all(doc: &PdfDocument, name: &str) -> Vec<FormField> {
    doc.form_fields()
        .into_iter()
        .filter(|f| f.name == name)
        .collect()
}

fn one(doc: &PdfDocument, name: &str) -> FormField {
    all(doc, name).remove(0)
}

fn dict(doc: &PdfDocument, id: lopdf::ObjectId) -> Dictionary {
    doc.doc.get_dictionary(id).expect("dictionary").clone()
}

fn sub(doc: &PdfDocument, d: &Dictionary, key: &[u8]) -> Dictionary {
    get(&doc.doc, d, key)
        .and_then(|o| o.as_dict().ok())
        .expect("entry")
        .clone()
}

/// Move a field and change its tooltip: neither touches anything else.
fn nudge(doc: &mut PdfDocument, name: &str, k: usize) {
    let f = all(doc, name).remove(k);
    let mut p = doc.field_props(&f);
    p.rect = [p.rect[0] + 5.0, p.rect[1], p.rect[2] + 5.0, p.rect[3]];
    p.tooltip = "tip".into();
    doc.set_field_props(&f, &p).expect("written");
}

#[test]
fn export_values_and_foreign_actions_stay() {
    let mut doc = open();
    nudge(&mut doc, "City", 0);
    let d = dict(&doc, one(&doc, "City").widget);
    let opt = d.get(b"Opt").and_then(Object::as_array).expect("options");
    assert_eq!(opt[0].as_array().expect("pair").len(), 2, "{opt:?}");
    let aa = sub(&doc, &d, b"AA");
    assert!(aa.has(b"PO") && aa.has(b"Bl"), "{aa:?}");
    let next = sub(&doc, &aa, b"Fo");
    assert_eq!(
        next.get(b"Next")
            .and_then(Object::as_array)
            .map(Vec::len)
            .ok(),
        Some(2)
    );
}

#[test]
fn a_button_keeps_its_picture_when_moved_and_recoloured() {
    let mut doc = open();
    nudge(&mut doc, "Pic", 0);
    let d = dict(&doc, one(&doc, "Pic").widget);
    let mk = sub(&doc, &d, b"MK");
    assert!(mk.has(b"I") && mk.has(b"IF") && mk.has(b"TP"), "{mk:?}");
    assert!(d.has(b"A"), "an action we do not know");
    // Moved only: the drawing is the file's own.
    let n =
        |doc: &PdfDocument, d: &Dictionary| sub(doc, d, b"AP").get(b"N").cloned().expect("look");
    assert_eq!(n(&doc, &d), Object::Reference((4, 0)));
    let f = one(&doc, "Pic");
    let mut p = doc.field_props(&f);
    p.fill_color = Some([0.0, 1.0, 0.0]);
    doc.set_field_props(&f, &p).expect("written");
    // Redrawn: the picture is one of the new drawing's resources.
    let d = dict(&doc, one(&doc, "Pic").widget);
    let new = n(&doc, &d).as_reference().expect("own look");
    assert_ne!(new, (4, 0));
    let form = doc.doc.get_object(new).and_then(Object::as_stream);
    let form = form.expect("form").clone();
    let res = sub(&doc, &form.dict, b"Resources");
    let pictures = sub(&doc, &res, b"XObject");
    assert!(pictures
        .iter()
        .any(|(_, o)| *o == Object::Reference((4, 0))));
}

#[test]
fn radio_buttons_keep_unison_and_the_groups_default() {
    let mut doc = open();
    nudge(&mut doc, "Way", 1);
    let f = one(&doc, "Way");
    let d = dict(&doc, f.field);
    assert_eq!(d.get(b"Ff").and_then(Object::as_i64).ok(), Some(33_603_584));
    assert_eq!(
        d.get(b"DV").and_then(Object::as_name).ok(),
        Some(b"Up".as_slice())
    );
}

#[test]
fn own_font_colour_and_border_stay() {
    let mut doc = open();
    nudge(&mut doc, "Own", 0);
    let f = one(&doc, "Own");
    let d = dict(&doc, f.widget);
    let da = |d: &Dictionary| obj_text(d.get(b"DA").expect("text style"));
    assert_eq!(da(&d), "/MyFont 11.5 Tf 0 1 1 0 k");
    let bs = sub(&doc, &d, b"BS");
    assert_eq!(bs.get(b"W").and_then(Object::as_float).ok(), Some(5.0));
    assert_eq!(
        bs.get(b"D").and_then(Object::as_array).map(Vec::len).ok(),
        Some(2)
    );
    // One part changed: the others keep their exact values.
    let mut p = doc.field_props(&f);
    p.font_size = 9.0;
    doc.set_field_props(&f, &p).expect("written");
    let d = dict(&doc, one(&doc, "Own").widget);
    assert_eq!(da(&d), "/MyFont 9 Tf 0 1 1 0 k");
}

#[test]
fn the_text_style_of_a_button_is_written() {
    let mut doc = open();
    let f = one(&doc, "Pic");
    let mut p = doc.field_props(&f);
    p.font_size = 20.0;
    p.font = "Courier".into();
    doc.set_field_props(&f, &p).expect("written");
    let q = doc.field_props(&one(&doc, "Pic"));
    assert_eq!((q.font_size, q.font.as_str()), (20.0, "Courier"));
}

#[test]
fn several_actions_of_one_trigger_all_stay() {
    let mut doc = open();
    let f = one(&doc, "Own");
    let mut p = doc.field_props(&f);
    p.actions = [
        FieldActionKind::GoTo(0),
        FieldActionKind::ResetForm,
        FieldActionKind::WebLink("https://example.com/".into()),
    ]
    .map(|kind| FieldAction {
        trigger: "U".into(),
        kind,
    })
    .to_vec();
    doc.set_field_props(&f, &p).expect("written");
    assert_eq!(doc.field_props(&one(&doc, "Own")).actions, p.actions);
}

#[test]
fn renaming_the_state_of_a_chosen_button_keeps_it_chosen() {
    let mut doc = open();
    let f = one(&doc, "Way");
    let mut p = doc.field_props(&f);
    p.export_value = "North".into();
    doc.set_field_props(&f, &p).expect("written");
    let f = one(&doc, "Way");
    assert!(f.checked);
    let d = dict(&doc, f.field);
    for key in [b"V".as_slice(), b"DV"] {
        assert_eq!(
            d.get(key).and_then(Object::as_name).ok(),
            Some(b"North".as_slice())
        );
    }
}

#[test]
fn texts_in_script_calls_are_read_as_the_script_means_them() {
    let a = call_args(
        r#"AFNumber_Format( 2 ,0, 0, 0, "\u20AC ", true);"#,
        "AFNumber_Format",
    );
    assert_eq!(a.expect("call"), ["2", "0", "0", "0", "\u{20ac} ", "true"]);
    let mask = FieldFormat::Special(4, "9\"9\\9".into());
    let (show, key) = format_scripts(&mask);
    assert_eq!(format_from_js(&show, &key), mask);
}

/// A button whose picture is only in its drawing: red ground, a clipped 2 x 1 image, a caption.
/// With `how` 1 the image is in a form of its own, with 2 it is inline (§8.9.7).
fn drawn_button(how: u8) -> PdfDocument {
    let stream = |dict: &str, s: &str| {
        let n = s.len();
        format!("<< {dict} /Length {n} >>\nstream\n{s}\nendstream")
    };
    let image = stream(
        "/Type /XObject /Subtype /Image /Width 2 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray",
        "ab",
    );
    let ground = "1 0 0 rg 0 0 60 40 re f";
    let show = "q 10 10 20 20 re W n 40 0 0 20 10 10 cm /Pic Do Q";
    let text = "BT /F 9 Tf 0 g 30 5 Td (Go) Tj ET";
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 60 40]";
    let show = if how == 2 {
        "q 10 10 20 20 re W n 40 0 0 20 10 10 cm BI /W 2 /H 1 /BPC 8 /CS /G ID ab EI Q"
    } else {
        show
    };
    let (whole, part) = if how == 1 {
        (
            stream(
                &format!("{form} /Resources << /XObject << /Fm 7 0 R >> >>"),
                &format!("{ground} /Fm Do {text}"),
            ),
            stream(
                &format!("{form} /Resources << /XObject << /Pic 5 0 R >> >>"),
                &format!("{ground} {show}"),
            ),
        )
    } else {
        (
            stream(
                &format!("{form} /Resources << /XObject << /Pic 5 0 R >> >>"),
                &format!("{ground} {show} {text}"),
            ),
            "null".to_owned(),
        )
    };
    let bytes = build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] /DA (/Helv 0 Tf 0 g) >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Annots [4 0 R] >>",
        "<< /FT /Btn /Ff 65536 /T (Pic) /Subtype /Widget /Rect [20 100 80 140] /P 3 0 R /F 4 /MK << /CA (Go) /BG [1 0 0] /TP 1 >> /DA (/Helv 10 Tf 0 g) /AP << /N 6 0 R >> >>",
        &image,
        &whole,
        &part,
    ]);
    PdfDocument::open(bytes, standard_fonts()).expect("opens")
}

/// The clip and place of the only picture on the page, and the colours of its filled paths.
fn seen(doc: &mut PdfDocument) -> (Vec<String>, String) {
    use bo_render::Command;
    let page = doc.render(0, crate::RenderOptions::default());
    let list = page.expect("draws").list.commands;
    let images: Vec<String> = list
        .iter()
        .filter(|c| matches!(c, Command::Image { .. }))
        .map(|c| format!("{c:?}"))
        .collect();
    let rest: Vec<String> = list
        .iter()
        .filter(|c| !matches!(c, Command::Image { .. }))
        .map(|c| format!("{c:?}"))
        .collect();
    (images, rest.concat())
}

/// The place alone; an inline image gets another name when it becomes an object.
fn place(images: &[String]) -> Vec<String> {
    let cut = |s: &String| s.split(", image").next().unwrap_or_default().to_owned();
    images.iter().map(cut).collect()
}

#[test]
fn a_picture_that_is_only_drawn_stays_when_the_button_is_recoloured() {
    for how in 0..3 {
        let mut doc = drawn_button(how);
        let was = place(&seen(&mut doc).0);
        assert_eq!(was.len(), 1);
        // More than once: the picture is not worn away by new drawings.
        for k in 0..12_u8 {
            let f = one(&doc, "Pic");
            assert!(doc.has_button_picture(&f));
            let mut p = doc.field_props(&f);
            p.fill_color = Some([0.0, 1.0, f32::from(k) / 16.0]);
            doc.set_field_props(&f, &p).expect("written");
        }
        let bytes = doc.save().expect("saves");
        crate::outside31_tests::keep(&format!("button-{how}.pdf"), &bytes);
        let mut doc = PdfDocument::open(bytes, standard_fonts());
        let doc = doc.as_mut().expect("opens");
        let (now, rest) = seen(doc);
        assert_eq!(place(&now), was, "{how}");
        assert!(!rest.contains("Rgba(255, 0, 0"), "the old ground: {rest}");
        assert!(rest.contains("Rgba(0, 255, 175"), "the new ground: {rest}");
        // Taken away on purpose it is gone.
        let f = one(doc, "Pic");
        let p = doc.field_props(&f);
        doc.set_field_props_picture(&f, &p, None).expect("written");
        assert!(!doc.has_button_picture(&one(doc, "Pic")));
        assert_eq!(seen(doc).0.len(), 0);
    }
}

/// A push button whose drawing paints its picture with paths: ground, bevel, frame, a green
/// arrow (one filled path, one stroke), a gradient in a small clip, and the caption.
fn vector_button(art: &str) -> PdfDocument {
    let s = format!(
        "1 0 0 rg 0 0 60 40 re f 1 1 1 rg 1 1 m 1 39 l 59 39 l 57 37 l 3 37 l 3 3 l f \
         q 2 w 0 0 1 RG 1 1 58 38 re s Q {art} BT /F 9 Tf 0 g 30 5 Td (Go) Tj ET"
    );
    let n = s.len();
    let bytes = build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] /DA (/Helv 0 Tf 0 g) >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Annots [4 0 R] >>",
        "<< /FT /Btn /Ff 65536 /T (Pic) /Subtype /Widget /Rect [20 100 80 140] /P 3 0 R /F 4 /BS << /W 2 /S /B >> /MK << /CA (Go) /BG [1 0 0] /BC [0 0 1] >> /DA (/Helv 10 Tf 0 g) /AP << /N 5 0 R >> >>",
        &format!("<< /Type /XObject /Subtype /Form /BBox [0 0 60 40] /Resources << /Shading << /Sh << /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 60 0] /Function << /FunctionType 2 /Domain [0 1] /C0 [1 1 0] /C1 [0 1 1] /N 1 >> >> >> >> /Length {n} >>\nstream\n{s}\nendstream"),
    ]);
    PdfDocument::open(bytes, standard_fonts()).expect("opens")
}

#[test]
fn a_picture_of_paths_stays_when_the_button_is_recoloured() {
    let art = "q 0 0.5 0 rg 0 0.25 0 RG 3 w 1 0 0 1 10 10 cm 0 5 m 12 5 l 12 0 l 22 10 l 12 20 l 12 15 l 0 15 l h f \
               0 -3 m 22 -3 l S q 2 2 4 4 re W n /Sh sh Q Q";
    let mut doc = vector_button(art);
    let green = |rest: &str| {
        (
            rest.matches("Rgba(0, 128, 0").count(),
            rest.matches("Rgba(0, 64, 0").count(),
            rest.matches("Gradient").count(),
        )
    };
    let was = green(&seen(&mut doc).1);
    assert!(was.0 == 1 && was.1 == 1 && was.2 >= 1, "{was:?}");
    for k in 0..4_u8 {
        let f = one(&doc, "Pic");
        assert!(doc.has_button_picture(&f), "{k}");
        let mut p = doc.field_props(&f);
        p.fill_color = Some([0.0, 1.0, f32::from(k) / 4.0]);
        p.border_color = Some([0.0, 1.0, 1.0]);
        doc.set_field_props(&f, &p).expect("written");
    }
    let bytes = doc.save().expect("saves");
    crate::outside31_tests::keep("button-paths.pdf", &bytes);
    let mut doc = PdfDocument::open(bytes, standard_fonts()).expect("opens");
    let rest = seen(&mut doc).1;
    assert_eq!(green(&rest), was, "{rest}");
    assert!(!rest.contains("Rgba(255, 0, 0"), "the old ground: {rest}");
    assert!(!rest.contains("Rgba(0, 0, 255"), "the old frame: {rest}");
    assert!(rest.contains("Rgba(0, 255, 191"), "the new ground: {rest}");
    let f = one(&doc, "Pic");
    let p = doc.field_props(&f);
    doc.set_field_props_picture(&f, &p, None).expect("written");
    assert!(!doc.has_button_picture(&one(&doc, "Pic")));
    assert_eq!(green(&seen(&mut doc).1), (0, 0, 0));
}

#[test]
fn ground_and_frame_alone_are_no_picture() {
    for art in [
        "",
        // Rounded ground, a gradient over all of it, a line along the bottom.
        "0 8 m 0 3 3 0 8 0 c 52 0 l 57 0 60 3 60 8 c 60 32 l 60 37 57 40 52 40 c 8 40 l 3 40 0 37 0 32 c h B",
        "q 0 0 60 40 re W n /Sh sh Q",
        "0 1 m 60 1 l S",
    ] {
        let doc = vector_button(art);
        assert!(!doc.has_button_picture(&one(&doc, "Pic")), "{art}");
    }
    // What this crate draws itself, in every border style.
    for style in 0..5_u8 {
        let mut doc = vector_button("");
        let f = one(&doc, "Pic");
        let mut p = doc.field_props(&f);
        p.line_style = style;
        for thickness in 0..4_u8 {
            p.thickness = thickness;
            doc.set_field_props(&f, &p).expect("written");
            let f = one(&doc, "Pic");
            assert!(!doc.has_button_picture(&f), "{style} {thickness}");
        }
    }
}

#[test]
fn a_caption_drawn_as_shapes_is_no_picture() {
    let mut doc = PdfDocument::open(rich_pdf(), standard_fonts()).expect("opens");
    doc.add_field(&crate::NewField {
        kind: crate::NewFieldKind::Button,
        page: 0,
        name: "New".into(),
        tooltip: String::new(),
        rect: [100.0, 100.0, 240.0, 160.0],
        options: vec!["Go".into()],
        required: false,
        read_only: false,
    })
    .expect("added");
    let f = one(&doc, "New");
    assert!(!doc.has_button_picture(&f));
    // Another caption: the old one does not stay under it.
    let mut p = doc.field_props(&f);
    p.caption = "Run".into();
    p.fill_color = Some([0.0, 1.0, 0.0]);
    doc.set_field_props(&f, &p).expect("written");
    let f = one(&doc, "New");
    assert!(!doc.has_button_picture(&f));
    let ap = sub(&doc, &dict(&doc, f.widget), b"AP");
    let form = get(&doc.doc, &ap, b"N").and_then(|o| o.as_stream().ok());
    let res = sub(&doc, &form.expect("drawing").dict, b"Resources");
    assert!(!res.has(b"XObject"), "{res:?}");
}
