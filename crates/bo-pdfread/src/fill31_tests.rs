//! Filling: formats, ranges, choices, marks, calculations, defaults, Tab order; everything
//! read again from the saved file.
use super::fmt::{notation, rule, Rule};
use super::{FillError, Pressed};
use crate::{FieldKind, FormField, PdfDocument};

fn build(objs: &[String]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objs.len() + 1
        )
        .as_bytes(),
    );
    out
}

/// A page with `fields` (their entries; boxes stand one under the other unless given), objects
/// 4 on; `form` adds to the AcroForm, `page` to the page.
fn form(fields: &[&str], form: &str, page: &str) -> PdfDocument {
    let refs: Vec<String> = (4..fields.len() + 4).map(|i| format!("{i} 0 R")).collect();
    let refs = refs.join(" ");
    let mut objs = vec![
        format!("<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [{refs}] /DA (/Helv 11 Tf 0 0 1 rg) {form} >> >>"),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [{refs}] {page} >>"),
    ];
    for (i, f) in fields.iter().enumerate() {
        let y = 700 - 30 * i;
        let rect = if f.contains("/Rect") {
            String::new()
        } else {
            format!("/Rect [100 {y} 300 {}]", y + 20)
        };
        objs.push(format!("<< /Subtype /Widget {rect} /P 3 0 R {f} >>"));
    }
    open(build(&objs))
}

fn open(bytes: Vec<u8>) -> PdfDocument {
    PdfDocument::open(bytes, crate::standard_fonts()).expect("pdf")
}

fn again(d: &mut PdfDocument) -> PdfDocument {
    open(d.save_full(crate::SaveOptions::default()).expect("save"))
}

fn field(d: &PdfDocument, name: &str) -> FormField {
    d.form_fields()
        .into_iter()
        .find(|f| f.name == name)
        .expect("field")
}

/// Text the page shows.
fn shown(d: &mut PdfDocument) -> String {
    let p = d.render(0, crate::RenderOptions::default()).expect("page");
    crate::TextLayer::new(p.chars).text()
}

fn js(key: &str, script: &str) -> String {
    let s = script
        .replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)");
    format!("/{key} << /S /JavaScript /JS ({s}) >>")
}

fn formatted(call: &str) -> Rule {
    rule(call, "")
}

#[test]
fn numbers_are_stored_plain_and_shown_in_the_fields_style() {
    let us = formatted("AFNumber_Format(2, 0, 0, 0, \"$\", true);");
    assert_eq!(us.store("1,234.5").as_deref(), Some("1234.5"));
    assert_eq!(us.show("1234.5").0, "$1,234.50");
    assert_eq!(us.show("-1234567.895").0, "-$1,234,567.90");
    assert_eq!(us.store("12a"), None);
    assert_eq!(us.store("1,23,4"), None);
    assert_eq!(us.store("").as_deref(), Some(""));
    let vn = formatted("AFNumber_Format(0, 2, 0, 0, \" \\u20ab\", false);");
    assert_eq!(vn.store("1.500.000").as_deref(), Some("1500000"));
    assert_eq!(vn.show("1500000").0, "1.500.000 \u{20ab}");
    // A point of three digits groups; before one digit it is the key pad's decimal mark.
    assert_eq!(vn.store("1.500").as_deref(), Some("1500"));
    assert_eq!(vn.store("1500.5").as_deref(), Some("1500.5"));
    assert_eq!(vn.edit("1500.5"), "1500,5");
    assert_eq!(vn.store(&vn.edit("1.234")).as_deref(), Some("1.234"));
    let red = formatted("AFNumber_Format(1, 1, 3, 0, \"\", true);");
    assert_eq!(red.show("-5"), ("(5.0)".into(), true));
    assert_eq!(red.show("-0.01"), ("0.0".into(), false));
    let pc = formatted("AFPercent_Format(1, 0);");
    assert_eq!(pc.show("0.155").0, "15.5%");
    assert_eq!(pc.store("15.5 %").as_deref(), Some("0.155"));
}

#[test]
fn dates_and_times_are_read_in_the_order_of_their_pattern() {
    let d = formatted("AFDate_FormatEx(\"dd/mm/yyyy\");");
    for typed in [
        "5/6/2026",
        "05-06-26",
        "5 June 2026",
        "5 th\u{e1}ng 6 n\u{103}m 2026",
        "05062026",
        "2026-06-05",
    ] {
        assert_eq!(d.store(typed).as_deref(), Some("05/06/2026"), "{typed}");
    }
    for wrong in ["31/2/2026", "13/13/2026", "hello", "5/6/2026/7", "5"] {
        assert_eq!(d.store(wrong), None, "{wrong}");
    }
    assert_eq!(d.store("29/2/2024").as_deref(), Some("29/02/2024"));
    let long = formatted("AFDate_FormatEx(\"dddd, mmmm d, yyyy\");");
    let v = long.store("12/26/2026").expect("date");
    assert_eq!(v, "Saturday, December 26, 2026");
    assert_eq!(long.show(&v).0, v);
    let t = formatted("AFTime_Format(1);");
    assert_eq!(t.store("13:05").as_deref(), Some("1:05 pm"));
    assert_eq!(t.store("1:05 pm").as_deref(), Some("1:05 pm"));
    assert_eq!(t.store("12:00 am").as_deref(), Some("12:00 am"));
    assert_eq!(t.store("25:00"), None);
}

#[test]
fn special_formats_and_masks_take_only_what_fits() {
    let phone = formatted("AFSpecial_Format(2);");
    assert_eq!(phone.store("091 234-5678").as_deref(), Some("0912345678"));
    assert_eq!(phone.show("0912345678").0, "(091) 234-5678");
    assert_eq!(phone.store("12345"), None);
    assert!(!phone.takes("12345678901"));
    let mask = rule("", "AFSpecial_KeystrokeEx(\"AA-999\");");
    assert_eq!(mask.store("VN123").as_deref(), Some("VN-123"));
    assert!(mask.takes("VN-1") && !mask.takes("V1"));
    assert_eq!(mask.store("VN-12"), None);
    assert!(!formatted("AFNumber_Format(2,0,0,0,\"\",true)").takes("1.2.3"));
}

#[test]
fn notation_reads_names_numbers_and_brackets() {
    let v = |n: &str| match n {
        "a" => 2.0,
        "b.c" => 3.0,
        "so-luong" => 4.0,
        _ => 0.0,
    };
    assert_eq!(notation("a + b.c * 2", &v), Some(8.0));
    assert_eq!(notation("(a + b.c) * -so\\-luong / 10", &v), Some(-2.0));
    assert_eq!(notation("a / nothing", &v), None);
    assert_eq!(notation("a +", &v), None);
    assert_eq!(notation(&"(".repeat(5000), &v), None);
}

#[test]
fn formats_ranges_and_vietnamese_survive_saving() {
    let mut d = form(
        &[
            &format!(
                "/FT /Tx /T (tien) /AA << {} >>",
                js("F", "AFNumber_Format(2, 2, 0, 0, \"\", true);")
            ),
            "/FT /Tx /T (ten) /RV (<p>old</p>) /V (old)",
            &format!(
                "/FT /Tx /T (tuoi) /AA << {} >>",
                js("V", "AFRange_Validate(true, 18, true, 60);")
            ),
            "/FT /Tx /T (khoa) /Ff 1 /V (x)",
        ],
        "",
        "",
    );
    let f = field(&d, "tien");
    d.fill_text(&f, "1234567,5").expect("fits");
    assert!(matches!(d.fill_text(&f, "abc"), Err(FillError::Format(e)) if e == "1.234,50"));
    let name = "Nguy\u{1ec5}n Th\u{1ecb} \u{1ea4}nh";
    d.fill_text(&field(&d, "ten"), name).expect("fits");
    let age = field(&d, "tuoi");
    assert_eq!(
        d.fill_text(&age, "17"),
        Err(FillError::Range(Some(18.0), Some(60.0)))
    );
    d.fill_text(&age, "18").expect("fits");
    assert!(d.fill_text(&field(&d, "khoa"), "y").is_err());
    let mut d = again(&mut d);
    assert_eq!(field(&d, "tien").value, "1234567.5");
    assert_eq!(d.typed_value(&field(&d, "tien")), "1234567,5");
    assert_eq!(field(&d, "ten").value, name);
    assert_eq!(field(&d, "tuoi").value, "18");
    let page = shown(&mut d);
    assert!(page.contains("1.234.567,50"), "{page}");
    assert!(
        page.replace(' ', "").contains(&name.replace(' ', "")),
        "{page}"
    );
}

#[test]
fn choices_store_export_values_and_lists_take_several_rows() {
    let mut d = form(
        &[
            "/FT /Ch /T (tinh) /Ff 393216 /Opt [[(HN) (Ha Noi)] [(HCM) (Sai Gon)]] /V (HN)",
            "/FT /Ch /T (mau) /Ff 2097152 /Opt [(Red) (Green) (Blue)] /Rect [100 500 200 560]",
        ],
        "",
        "",
    );
    let c = field(&d, "tinh");
    assert!(d.fill_traits(&c).editable);
    assert_eq!(d.typed_value(&c), "Ha Noi");
    d.fill_text(&c, "Sai Gon").expect("option");
    let l = field(&d, "mau");
    assert!(d.fill_traits(&l).several);
    d.fill_rows(&l, &[2, 0]).expect("rows");
    let mut d = again(&mut d);
    assert_eq!(field(&d, "tinh").value, "HCM");
    assert!(shown(&mut d).contains("Sai Gon"));
    assert_eq!(d.chosen_rows(&field(&d, "mau")), [0, 2]);
    d.fill_text(&field(&d, "tinh"), "Hu\u{1ebf}")
        .expect("own text");
    assert_eq!(field(&again(&mut d), "tinh").value, "Hu\u{1ebf}");
}

fn mark(name: &str, state: &str, y: u32, more: &str) -> String {
    format!("/FT /Btn /T ({name}) /AS /Off /AP << /N << /{state} 3 0 R /Off 3 0 R >> >> /Rect [100 {y} 112 {}] {more}", y + 12)
}

#[test]
fn check_boxes_of_one_name_choose_between_their_states() {
    let mut d = form(
        &[&mark("sex", "M", 600, ""), &mark("sex", "F", 580, "")],
        "",
        "",
    );
    let on = |d: &PdfDocument| -> Vec<bool> { d.form_fields().iter().map(|f| f.checked).collect() };
    let f = d.form_fields();
    d.fill_mark(&f[0], true).expect("on");
    assert_eq!(on(&d), [true, false]);
    d.fill_mark(&f[1], true).expect("on");
    assert_eq!(on(&d), [false, true]);
    let mut d = again(&mut d);
    assert_eq!(on(&d), [false, true]);
    assert_eq!(field(&d, "sex").value, "F");
    let f = d.form_fields();
    d.fill_mark(&f[1], false).expect("off");
    assert_eq!(on(&d), [false, false]);
}

#[test]
fn calculations_read_formats_groups_marks_and_notation() {
    let mut d = form(
        &[
            &format!(
                "/FT /Tx /T (gia) /AA << {} >>",
                js("F", "AFNumber_Format(2, 2, 0, 0, \"\", true);")
            ),
            "/FT /Tx /T (sl) /V (3)",
            &format!(
                "/FT /Tx /T (tong) /Ff 1 /AA << {} {} >>",
                js("F", "AFNumber_Format(2, 2, 0, 0, \"\", true);"),
                js("C", "/** BVCALC gia * sl + phi EVCALC **/ event.value = 1;")
            ),
            &format!(
                "/FT /Tx /T (cong) /AA << {} >>",
                js(
                    "C",
                    "AFSimple_Calculate(\"SUM\", new Array (\"tong\", \"phi\"));"
                )
            ),
            &mark("phi", "10", 500, ""),
        ],
        "/CO [6 0 R 7 0 R]",
        "",
    );
    d.fill_text(&field(&d, "gia"), "1.234,5").expect("fits");
    d.fill_mark(&field(&d, "phi"), true).expect("on");
    assert_eq!(d.recalculate(), Ok(2));
    assert_eq!(d.recalculate(), Ok(0));
    let mut d = again(&mut d);
    assert_eq!(field(&d, "tong").value, "3713.5");
    assert_eq!(field(&d, "cong").value, "3723.5");
    assert!(shown(&mut d).contains("3.713,50"), "{}", shown(&mut d));
}

#[test]
fn a_group_of_fields_is_summed_whole() {
    // `hang` has two fields below it.
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 7 0 R] /CO [7 0 R] >> >>"
            .to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [5 0 R 6 0 R 7 0 R] >>"
            .to_owned(),
        "<< /T (hang) /FT /Tx /Kids [5 0 R 6 0 R] >>".to_owned(),
    ];
    for (n, v, y) in [("a", 5, 700), ("b", 7, 660)] {
        objs.push(format!(
            "<< /Subtype /Widget /Parent 4 0 R /T ({n}) /V ({v}) /Rect [100 {y} 200 {}] >>",
            y + 20
        ));
    }
    objs.push(format!(
        "<< /Subtype /Widget /FT /Tx /T (tong) /Rect [100 600 200 620] /AA << {} >> >>",
        js("C", "AFSimple_Calculate(\"SUM\", new Array (\"hang\"));")
    ));
    let mut d = open(build(&objs));
    d.recalculate().expect("sum");
    assert_eq!(field(&d, "tong").value, "12");
}

#[test]
fn reset_gives_the_default_values_back_in_one_step() {
    let mut d = form(
        &[
            "/FT /Tx /T (a) /V (new) /DV (first)",
            "/FT /Tx /T (b) /V (new)",
            &mark("c", "Yes", 600, "/V /Off /DV /Yes"),
            "/FT /Btn /T (go) /Ff 65536 /A << /S /ResetForm /Fields [(a)] /Flags 1 >>",
        ],
        "",
        "",
    );
    let go = field(&d, "go");
    // All but `a`.
    assert_eq!(d.press_button(&go), Some(Pressed::Done));
    assert_eq!(field(&d, "a").value, "new");
    assert_eq!(field(&d, "b").value, "");
    d.reset_to_defaults(None).expect("reset");
    assert_eq!(field(&d, "a").value, "first");
    assert!(field(&d, "c").checked);
    assert!(d.undo());
    assert_eq!(field(&d, "a").value, "new");
}

#[test]
fn tab_goes_by_rows_and_skips_what_is_not_seen() {
    let at = |n: &str, x: u32, y: u32, more: &str| {
        format!(
            "/FT /Tx /T ({n}) /Rect [{x} {y} {} {}] {more}",
            x + 80,
            y + 20
        )
    };
    let d = form(
        &[
            &at("r2", 100, 600, ""),
            &at("r1b", 300, 702, ""),
            &at("r1a", 100, 700, ""),
            &at("hid", 500, 700, "/F 2"),
            &at("ro", 200, 700, "/Ff 1"),
        ],
        "",
        "/Tabs /R",
    );
    let names: Vec<String> = d.fill_order().into_iter().map(|f| f.name).collect();
    assert_eq!(names, ["r1a", "r1b", "r2"]);
    assert_eq!(field(&d, "ro").kind, FieldKind::Text);
}

#[test]
fn the_frame_of_a_field_is_known() {
    let d = form(
        &[
            "/FT /Tx /T (a) /Rect [100 700 200 720] /MK << /BC [1 0 0] >> /BS << /W 2 >>",
            "/FT /Tx /T (b) /Rect [100 600 200 620] /MK << /BC [0] >>",
            "/FT /Tx /T (c) /Rect [100 500 200 520] /BS << /W 2 >>",
        ],
        "",
        "",
    );
    let frame = |n: &str| d.field_frame(&field(&d, n));
    assert_eq!(frame("a"), Some(([255, 0, 0], 2.0)));
    assert_eq!(frame("b"), Some(([0; 3], 1.0)));
    assert_eq!(frame("c"), None);
}

#[test]
fn a_reset_or_hide_behind_another_trigger_keeps_to_its_fields() {
    for (at, end) in [("/A", ""), ("/AA << /U", ">>"), ("/AA << /D", ">>")] {
        let button = |name: &str, action: &str| {
            format!("/FT /Btn /T ({name}) /Ff 65536 {at} << {action} >> {end}")
        };
        let mut d = form(
            &[
                "/FT /Tx /T (a) /V (new) /DV (first)",
                "/FT /Tx /T (b) /V (new) /DV (first)",
                &button("one", "/S /ResetForm /Fields [(a)]"),
                &button("but", "/S /ResetForm /Fields [(a)] /Flags 1"),
                &button("away", "/S /Hide /T [(a) (b)]"),
            ],
            "",
            "",
        );
        let press = |d: &mut PdfDocument, name: &str| {
            let b = field(d, name);
            assert_eq!(d.press_button(&b), Some(Pressed::Done), "{at} {name}");
        };
        press(&mut d, "one");
        assert_eq!(field(&d, "a").value, "first", "{at}");
        assert_eq!(field(&d, "b").value, "new", "{at}: not named");
        assert!(d.undo());
        press(&mut d, "but");
        assert_eq!(field(&d, "a").value, "new", "{at}: left out");
        assert_eq!(field(&d, "b").value, "first", "{at}");
        press(&mut d, "away");
        for name in ["a", "b"] {
            assert_eq!(d.field_props(&field(&d, name)).visibility, 1, "{at} {name}");
        }
    }
}
