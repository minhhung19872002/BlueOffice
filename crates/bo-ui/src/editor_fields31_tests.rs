//! Field Properties: unchanged values stay exact, and the options added in round 31.
use super::*;
use crate::editor_tests::window;
use bo_pdfread::NewFieldKind;

/// A window with one field of `kind` drawn on the first page.
fn with_field(kind: NewFieldKind, options: &[&str]) -> (EditorWindow, FormField) {
    let mut w = window(1);
    let options: Vec<String> = options.iter().map(|s| (*s).to_owned()).collect();
    w.doc_edit(|d| {
        d.add_field(&bo_pdfread::NewField {
            kind,
            page: 0,
            name: "f".into(),
            tooltip: String::new(),
            rect: [100.0, 100.0, 240.0, 160.0],
            options: options.clone(),
            required: false,
            read_only: false,
        })
    })
    .expect("drawn");
    let f = only(&w);
    (w, f)
}

fn only(w: &EditorWindow) -> FormField {
    w.view()
        .expect("view")
        .doc()
        .form_fields()
        .into_iter()
        .next()
        .expect("field")
}

fn props(w: &EditorWindow) -> FieldProps {
    w.view().expect("view").doc().field_props(&only(w))
}

fn set(w: &mut EditorWindow, id: &'static str, v: Val) {
    w.form8.last_mut().expect("dialog").0.set(id, v);
}

#[test]
fn values_the_lists_do_not_have_stay() {
    let (mut w, f) = with_field(NewFieldKind::Text, &[]);
    let mut p = props(&w);
    p.font_size = 11.5;
    p.text_color = [0.123, 0.0, 0.0];
    p.thickness = 1;
    p.border_color = Some([0.3, 0.3, 0.3]);
    p.format = FieldFormat::Number {
        decimals: 3,
        sep: 2,
        currency: "VND ".into(),
        parens: false,
        red: false,
    };
    w.doc_edit(|d| d.set_field_props(&f, &p)).expect("written");
    let was = props(&w);
    w.open_field_props11(&only(&w));
    set(&mut w, "tooltip", Val::Text("tip".into()));
    assert!(w.fprops11_button("close"));
    let now = props(&w);
    assert_eq!(
        now,
        FieldProps {
            tooltip: "tip".into(),
            ..was.clone()
        }
    );
    // Another part of the format changed: the currency stays with it.
    w.open_field_props11(&only(&w));
    set(&mut w, "dec", Val::Pick(0));
    assert!(w.fprops11_button("close"));
    let FieldFormat::Number {
        decimals, currency, ..
    } = props(&w).format
    else {
        panic!("a number");
    };
    assert_eq!((decimals, currency.as_str()), (0, "VND "));
}

#[test]
fn a_date_format_of_the_file_is_in_the_list() {
    let (mut w, f) = with_field(NewFieldKind::Text, &[]);
    let mut p = props(&w);
    p.format = FieldFormat::Date("dd/mm/yyyy".into());
    w.doc_edit(|d| d.set_field_props(&f, &p)).expect("written");
    w.open_field_props11(&only(&w));
    set(&mut w, "tab", Val::Pick(4));
    assert!(w.fprops11_button("tab"));
    let (form, _) = w.form8.last().expect("dialog");
    let k = form.pick("dfmt");
    let shown = form.ctls.iter().any(|c| {
        matches!(c, Ctl::ListBox { id: "dfmt", items, .. } if items.get(k - 1).is_some_and(|s| s == "dd/mm/yyyy"))
    });
    assert!(shown);
    // The first entry can still be chosen.
    set(&mut w, "dfmt", Val::Pick(1));
    assert!(w.fprops11_button("close"));
    assert_eq!(props(&w).format, FieldFormat::Date("m/d".into()));
}

#[test]
fn choices_have_export_values_and_a_default() {
    let (mut w, _) = with_field(NewFieldKind::Combo, &["Hue"]);
    w.open_field_props11(&only(&w));
    set(&mut w, "item", Val::Text("Hanoi".into()));
    set(&mut w, "export", Val::Text("hn".into()));
    assert!(w.fprops11_button("optAdd"));
    set(&mut w, "opts", Val::Pick(2));
    assert!(w.fprops11_button("optUp"));
    assert!(w.fprops11_button("optDefault"));
    assert!(w.fprops11_button("close"));
    let p = props(&w);
    assert_eq!(p.options, ["Hanoi", "Hue"]);
    assert_eq!(p.exports, ["hn", "Hue"]);
    assert_eq!(p.default_value, "hn");
}

#[test]
fn mark_style_and_unison() {
    let (mut w, _) = with_field(NewFieldKind::Radio, &[]);
    w.open_field_props11(&only(&w));
    assert_eq!(w.form8.last().expect("dialog").0.pick("mark"), 1);
    set(&mut w, "mark", Val::Pick(5));
    set(&mut w, "unison", Val::Pick(1));
    assert!(w.fprops11_button("close"));
    let p = props(&w);
    assert_eq!((p.mark, p.unison), (5, true));
}

#[test]
fn a_button_takes_a_picture_layout_and_captions() {
    let (mut w, _) = with_field(NewFieldKind::Button, &["Go"]);
    w.open_field_props11(&only(&w));
    assert!(w.fprops11_button("picChoose"));
    assert!(w.take_requests().iter().any(|r| matches!(
        r,
        ReaderRequest::PickFile { purpose, .. } if purpose == "fieldPicture31"
    )));
    let png = crate::editor_tests::png2x2();
    w.file_picked("fieldPicture31", std::path::Path::new("a.png"), &png);
    assert!(matches!(
        w.form8.last(),
        Some((f, FormWhat::FieldProps11)) if f.pick("layout") == 1
    ));
    set(&mut w, "layout", Val::Pick(2));
    set(&mut w, "light", Val::Pick(3));
    set(&mut w, "capDown", Val::Text("Now".into()));
    assert!(w.fprops11_button("close"));
    let p = props(&w);
    assert_eq!((p.layout, p.highlight), (2, 3));
    assert_eq!((p.caption.as_str(), p.caption_down.as_str()), ("Go", "Now"));
    let has = |w: &EditorWindow| w.view().expect("view").doc().has_button_picture(&only(w));
    assert!(has(&w));
    // One step back: no picture, the old layout.
    assert!(w.view_mut().expect("view").doc_mut().undo());
    assert!(!has(&w));
    assert_eq!(props(&w).layout, 0);
    // Put back, then removed in the dialog.
    assert!(w.view_mut().expect("view").doc_mut().redo());
    w.open_field_props11(&only(&w));
    assert!(w.fprops11_button("picRemove"));
    assert!(w.fprops11_button("close"));
    assert!(!has(&w));
}

#[test]
fn a_sum_takes_more_fields_than_fit_and_keeps_their_order() {
    let mut w = window(1);
    for i in 0..30 {
        let y = 20.0 + 20.0 * i as f32;
        w.doc_edit(|d| {
            d.add_field(&bo_pdfread::NewField {
                kind: NewFieldKind::Text,
                page: 0,
                name: format!("n{i}"),
                tooltip: String::new(),
                rect: [100.0, y, 200.0, y + 15.0],
                options: Vec::new(),
                required: false,
                read_only: false,
            })
        })
        .expect("drawn");
    }
    w.open_field_props11(&only(&w));
    set(&mut w, "calc", Val::Pick(1));
    set(&mut w, "cfields", Val::Text("n25, n3".into()));
    assert!(w.fprops11_button("pick"));
    // The 28th name: the edited field itself is not offered.
    set(&mut w, "all", Val::Pick(28));
    assert!(w.fprops11_button("pickAdd"));
    set(&mut w, "sel", Val::Pick(2));
    assert!(w.fprops11_button("pickRemove"));
    assert!(w.fprops11_button("ok"));
    assert_eq!(
        w.form8.last().expect("dialog").0.text("cfields"),
        "n25, n28"
    );
}
