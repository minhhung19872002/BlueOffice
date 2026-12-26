//! Filling a form with mouse and keyboard, then saving and opening it again.
use crate::reader_tests::Fixed;
use crate::reader_window::ReaderWindow;
use crate::{Input, Key, Mods};
use bo_pdfread::{FormField, PdfDocument};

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
    let n = objs.len() + 1;
    out.extend_from_slice(
        format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    out
}

/// Fields one under the other: number `i` has its box 40 + 30 i points below the top.
fn window(fields: &[&str], form: &str) -> ReaderWindow {
    let refs: Vec<String> = (4..fields.len() + 4).map(|i| format!("{i} 0 R")).collect();
    let refs = refs.join(" ");
    let mut objs = vec![
        format!("<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [{refs}] {form} >> >>"),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [{refs}] >>"),
    ];
    for (i, f) in fields.iter().enumerate() {
        let y = 732 - 30 * i;
        objs.push(format!(
            "<< /Subtype /Widget /Rect [100 {y} 300 {}] /P 3 0 R {f} >>",
            y + 20
        ));
    }
    let doc = PdfDocument::open(build(&objs), bo_pdfread::standard_fonts()).expect("pdf");
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.0), &Fixed);
    let (width, height) = (1400.0, 1100.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    w.open(doc, "test.pdf", None);
    w
}

fn press(w: &mut ReaderWindow, x: f32, y: f32) {
    let v = w.view().expect("view");
    let r = v.page_rect(0).expect("page");
    let s = v.px_per_pt();
    let (x, y) = (r[0] + x * s, r[1] + y * s);
    let shift = false;
    w.handle(
        Input::Press {
            x,
            y,
            count: 1,
            shift,
        },
        &Fixed,
    );
    w.handle(Input::Release { x, y }, &Fixed);
}

/// Press field number `i`.
fn click(w: &mut ReaderWindow, i: usize) {
    press(w, 150.0, 50.0 + 30.0 * i as f32);
}

fn typed(w: &mut ReaderWindow, s: &str) {
    for c in s.chars() {
        w.handle(Input::Text(c.to_string()), &Fixed);
    }
}

fn key(w: &mut ReaderWindow, k: Key) {
    w.handle(Input::Key(k, Mods::default()), &Fixed);
}

fn field(w: &ReaderWindow, name: &str) -> FormField {
    let all = w.view().expect("view").doc().form_fields();
    all.into_iter().find(|f| f.name == name).expect("field")
}

fn value(w: &ReaderWindow, name: &str) -> String {
    field(w, name).value
}

fn js(key: &str, script: &str) -> String {
    let s = script.replace('(', "\\(").replace(')', "\\)");
    format!("/{key} << /S /JavaScript /JS ({s}) >>")
}

fn number(name: &str, more: &str) -> String {
    let f = js("F", "AFNumber_Format(0, 2, 0, 0, \"\", true);");
    format!("/FT /Tx /T ({name}) /AA << {f} {more} >>")
}

#[test]
fn an_invoice_is_typed_tabbed_calculated_saved_and_opened_again() {
    let sum = js("C", "/** BVCALC gia * sl EVCALC **/ event.value = 1;");
    let date = js("F", "AFDate_FormatEx(\"dd/mm/yyyy\");");
    let mut w = window(
        &[
            "/FT /Tx /T (ten)",
            &number("gia", ""),
            &number("sl", ""),
            &format!("/FT /Tx /T (ngay) /AA << {date} >>"),
            &number("tong", &sum),
        ],
        "/CO [8 0 R]",
    );
    click(&mut w, 0);
    // As an input method sends it: letters with loose marks are joined.
    w.handle(
        Input::Text("Nguye\u{302}\u{303}n A\u{301}nh".into()),
        &Fixed,
    );
    key(&mut w, Key::Tab);
    typed(&mut w, "1.500.00x0");
    key(&mut w, Key::Tab);
    typed(&mut w, "3");
    key(&mut w, Key::Tab);
    typed(&mut w, "5/6/26");
    key(&mut w, Key::Tab);
    assert_eq!(
        w.eleven.focus.as_ref().map(|f| f.name.as_str()),
        Some("tong")
    );
    let bytes = w
        .view_mut()
        .expect("view")
        .doc_mut()
        .save_full(bo_pdfread::SaveOptions::default())
        .expect("saves");
    let doc = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("opens");
    w.open(doc, "again.pdf", None);
    assert_eq!(value(&w, "ten"), "Nguy\u{1ec5}n \u{c1}nh");
    assert_eq!(value(&w, "gia"), "1500000");
    assert_eq!(value(&w, "tong"), "4500000");
    assert_eq!(value(&w, "ngay"), "05/06/2026");
}

#[test]
fn a_value_that_does_not_fit_is_told_and_can_be_put_right() {
    let mut w = window(
        &[&format!(
            "/FT /Tx /T (tuoi) /V (20) /AA << {} >>",
            js("V", "AFRange_Validate(true, 18, true, 60);")
        )],
        "",
    );
    click(&mut w, 0);
    key(&mut w, Key::Backspace);
    key(&mut w, Key::Enter);
    assert!(w.dialog.is_some());
    assert_eq!(value(&w, "tuoi"), "20");
    // The message closes, the text is still there.
    key(&mut w, Key::Enter);
    assert!(w.dialog.is_none());
    assert_eq!(w.eleven.edit.as_ref().map(|e| e.text.as_str()), Some("2"));
    typed(&mut w, "5");
    key(&mut w, Key::Enter);
    assert_eq!(value(&w, "tuoi"), "25");
}

/// The list of a combo box covers the fields below it: choosing there does not fill them.
#[test]
fn an_open_list_keeps_its_clicks() {
    let mut w = window(
        &[
            "/FT /Ch /T (set) /Ff 131072 /Opt [(Hanoi) (Hue) (Danang) (Saigon)]",
            "/FT /Btn /T (ok) /AS /Off /AP << /N << /Yes 3 0 R /Off 3 0 R >> >>",
            "/FT /Tx /T (name)",
        ],
        "",
    );
    let below = field(&w, "ok").rect;
    let below = w.view().expect("view").doc_rect_to_window(0, below);
    let below = below.expect("shown");
    let mut over = 0;
    for (i, city) in ["Hanoi", "Hue", "Danang", "Saigon"].iter().enumerate() {
        press(&mut w, 296.0, 50.0);
        let r = w.menu.as_ref().expect("list").0.row_rect(i);
        let (x, y) = (r[0] + 40.0, r[1] + r[3] / 2.0);
        over += i32::from(y > below[1] && y < below[1] + below[3]);
        let (count, shift) = (1, false);
        w.handle(Input::Press { x, y, count, shift }, &Fixed);
        w.handle(Input::Release { x, y }, &Fixed);
        assert_eq!(value(&w, "set"), *city);
        assert!(w.menu.is_none() && !field(&w, "ok").checked);
        assert!(w.tabs4.field_dialog.is_none());
    }
    assert!(over > 0, "no row was over the field below");
}

#[test]
fn a_combo_box_takes_its_own_text_and_finds_options_by_letters() {
    let opt = "/Opt [[(h) (Hanoi)] [(s) (Saigon)] [(d) (Danang)] [(so) (Sonla)]]";
    let mut w = window(
        &[
            &format!("/FT /Ch /T (own) /Ff 393216 {opt}"),
            &format!("/FT /Ch /T (set) /Ff 131072 {opt} /V (h)"),
        ],
        "",
    );
    click(&mut w, 0);
    assert!(w.menu.is_none(), "typed in, not opened");
    typed(&mut w, "Hue");
    key(&mut w, Key::Enter);
    assert_eq!(value(&w, "own"), "Hue");
    // Its button opens the list; the option's export value is stored.
    press(&mut w, 296.0, 50.0);
    let field = w
        .view()
        .expect("view")
        .doc_rect_to_window(0, field(&w, "own").rect);
    let list = w.menu.as_ref().expect("list").0.rect();
    let field = field.expect("shown");
    assert!((list[2] - field[2]).abs() < 1.5, "{list:?} {field:?}");
    assert!(
        (list[1] - field[1] - field[3]).abs() < 2.5,
        "{list:?} {field:?}"
    );
    // Its rows stand in the field's letters, not in the window's.
    let mut rec = crate::reader_tests::Rec::default();
    w.paint(&mut rec);
    assert!(!rec.texts.iter().any(|t| t == "Hanoi"));
    key(&mut w, Key::Escape);
    click(&mut w, 0);
    key(&mut w, Key::Down);
    assert_eq!(value(&w, "own"), "h");
    key(&mut w, Key::Down);
    assert_eq!(value(&w, "own"), "s");
    key(&mut w, Key::Tab);
    typed(&mut w, "s");
    assert_eq!(value(&w, "set"), "s");
    typed(&mut w, "s");
    assert_eq!(value(&w, "set"), "so");
    key(&mut w, Key::Home);
    assert_eq!(value(&w, "set"), "h");
}

#[test]
fn a_list_of_several_rows_keeps_them_all() {
    let mut w = window(
        &["/FT /Ch /T (l) /Ff 2097152 /DA (/Helv 6 Tf 0 g) /Opt [(a) (b) (c) (d)]"],
        "",
    );
    let rows = |w: &ReaderWindow| {
        let doc = w.view().expect("view").doc();
        doc.chosen_rows(&field(w, "l"))
    };
    press(&mut w, 150.0, 44.0);
    press(&mut w, 150.0, 51.0);
    assert_eq!(rows(&w), [0, 1]);
    // The place moves with Ctrl, Space turns its row on.
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    w.handle(Input::Key(Key::Down, ctrl), &Fixed);
    w.handle(Input::Key(Key::Down, ctrl), &Fixed);
    typed(&mut w, " ");
    assert_eq!(rows(&w), [0, 1, 3]);
    key(&mut w, Key::Up);
    assert_eq!(rows(&w).len(), 1);
}

#[test]
fn marks_radio_groups_and_boxes_of_one_field() {
    let mark = |state: &str| format!("/Parent 7 0 R /AS /Off /AP << /N << /{state} 3 0 R >> >>");
    // Objects 4 to 6 are the buttons of field 7.
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [7 0 R] >> >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [4 0 R 5 0 R 6 0 R] >>"
            .to_owned(),
    ];
    for (i, s) in ["a", "b", "c"].iter().enumerate() {
        let y = 732 - 30 * i;
        let m = mark(s);
        objs.push(format!(
            "<< /Subtype /Widget /Rect [100 {y} 300 {}] {m} >>",
            y + 20
        ));
    }
    objs.push("<< /FT /Btn /Ff 32768 /T (r) /Kids [4 0 R 5 0 R 6 0 R] >>".to_owned());
    let doc = PdfDocument::open(build(&objs), bo_pdfread::standard_fonts()).expect("pdf");
    let mut w = window(&["/FT /Tx /T (x)"], "");
    w.open(doc, "radio.pdf", None);
    click(&mut w, 0);
    assert_eq!(value(&w, "r"), "a");
    key(&mut w, Key::Down);
    assert_eq!(value(&w, "r"), "b");
    key(&mut w, Key::Up);
    key(&mut w, Key::Up);
    assert_eq!(value(&w, "r"), "c");
    // Without NoToggleToOff the chosen button clears.
    click(&mut w, 2);
    assert_eq!(value(&w, "r"), "Off");
}

#[test]
fn tab_leaves_a_field_that_has_two_boxes() {
    let mut w = window(&["/FT /Tx /T (a)", "/FT /Tx /T (b)", "/FT /Tx /T (a)"], "");
    let at = |w: &ReaderWindow| w.eleven.focus.as_ref().map(|f| f.rect[1]);
    click(&mut w, 0);
    typed(&mut w, "both");
    let first = at(&w);
    key(&mut w, Key::Tab);
    key(&mut w, Key::Tab);
    // The other box of the same name shows the value.
    assert_eq!(
        w.eleven.edit.as_ref().map(|e| e.text.as_str()),
        Some("both")
    );
    key(&mut w, Key::Tab);
    assert_eq!(at(&w), first);
}

#[test]
fn buttons_reset_the_form_and_hidden_fields_are_not_pressed() {
    let mut w = window(
        &[
            "/FT /Tx /T (a) /V (now) /DV (before)",
            "/FT /Btn /T (go) /Ff 65536 /A << /S /ResetForm >>",
            "/FT /Tx /T (hidden) /F 2",
            "/FT /Btn /T (run) /Ff 65536 /A << /S /JavaScript /JS (x) >>",
        ],
        "",
    );
    click(&mut w, 1);
    assert_eq!(value(&w, "a"), "before");
    click(&mut w, 2);
    assert!(w.eleven.edit.is_none());
    click(&mut w, 3);
    assert!(w.dialog.is_some(), "told that scripts are not run");
}

#[test]
fn a_value_is_shown_though_the_calculation_after_it_fails() {
    let mut w = window(&["/FT /Tx /T (a)"], "");
    let f = field(&w, "a");
    let stamp = |w: &ReaderWindow| w.view().expect("view").stamp33(0);
    let before = stamp(&w);
    let kept = w.fill_then33(
        &f,
        |d| d.fill_text(&f, "7"),
        |_| Err("no calculation".to_owned()),
    );
    assert!(kept, "the value was taken");
    assert_eq!(value(&w, "a"), "7");
    assert!(w.view().expect("view").modified());
    assert_ne!(stamp(&w), before, "drawn again");
}
