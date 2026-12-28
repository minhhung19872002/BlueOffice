use super::super::tests::{button, reader, texts, Folder};
use crate::editor_form8::Val;
use crate::reader_tests::Fixed;
use crate::{Input, Key, Mods, ReaderWindow};

/// "zebra" on the page, on a layer in a hidden one, and on one that shows.
fn sample() -> Vec<u8> {
    let c = "BT /F 24 Tf 60 700 Td (zebra one) Tj ET \
             /OC /a BDC /OC /b BDC BT /F 24 Tf 60 600 Td (zebra two giraffe) Tj ET EMC EMC \
             /OC /c BDC BT /F 24 Tf 60 500 Td (zebra three) Tj ET EMC";
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R 6 0 R 7 0 R] \
         /D << /OFF [5 0 R 6 0 R] /Order [5 0 R 6 0 R 7 0 R] >> >> >>"
            .to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << \
         /Font << /F << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> \
         /Properties << /a 5 0 R /b 8 0 R /c 7 0 R >> >> >>"
            .to_owned(),
        format!("<< /Length {} >>\nstream\n{c}\nendstream", c.len()),
        "<< /Type /OCG /Name (Off) >>".to_owned(),
        "<< /Type /OCG /Name (Off too) >>".to_owned(),
        "<< /Type /OCG /Name (On) >>".to_owned(),
        "<< /Type /OCMD /OCGs [6 0 R] >>".to_owned(),
    ];
    crate::editor_round7_tests::build(&objs)
}

fn next(w: &mut ReaderWindow) {
    let mods = Mods::default();
    w.handle(Input::Key(Key::F(3), mods), &Fixed);
}

fn asked(w: &mut ReaderWindow) -> bool {
    texts(w).iter().any(|t| t.contains("on a hidden layer"))
}

fn marked(w: &ReaderWindow) -> Vec<bool> {
    let rects = w.view().expect("view").hit_rects(0);
    rects.iter().map(|r| r.1).collect()
}

#[test]
fn words_on_a_hidden_layer_are_found_and_the_layer_is_offered() {
    let folder = Folder::new("veil37");
    let mut w = reader(sample(), &folder);
    w.view_mut()
        .expect("view")
        .find_start("zebra", false, false);
    assert!(!asked(&mut w));
    next(&mut w);
    assert!(asked(&mut w));
    // No: nothing is marked, and it is not asked again for these words.
    assert_eq!(marked(&w), [false, false]);
    button(&mut w, "cancel");
    assert!(!asked(&mut w) && w.view().expect("view").selection().is_none());
    for _ in 0..3 {
        next(&mut w);
        assert!(!asked(&mut w));
    }
    // Yes: both layers around the words show, with the words marked.
    let v = w.view_mut().expect("view");
    v.find_start("giraffe", false, false);
    w.ask_veiled37();
    assert!(asked(&mut w));
    button(&mut w, "ok");
    assert!(!asked(&mut w));
    let v = w.view().expect("view");
    assert!(v.selection().is_some());
    assert!(v.doc().layers().iter().all(|l| l.on));
    assert_eq!(marked(&w), [true]);
}

#[test]
fn not_to_be_asked_again_is_kept() {
    let folder = Folder::new("veil38");
    let mut w = reader(sample(), &folder);
    let ask = |w: &mut ReaderWindow| {
        let v = w.view_mut().expect("view");
        v.find_start("giraffe", false, false);
        w.ask_veiled37();
        asked(w)
    };
    assert!(ask(&mut w));
    let (form, _) = w.ids25.dlg.last_mut().expect("asks");
    form.set("never", Val::Pick(1));
    button(&mut w, "cancel");
    let kept = w.take_requests().into_iter().find_map(|r| match r {
        crate::ReaderRequest::SavePreferences(t) => Some(t),
        _ => None,
    });
    let kept = kept.expect("kept");
    let mut w = reader(sample(), &folder);
    w.set_preferences(&kept);
    assert!(!ask(&mut w));
}
