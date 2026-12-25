use super::*;
use crate::standard_fonts;

fn folio() -> PdfDocument {
    let page = crate::edit_tests::pages_pdf(1);
    let mut d = PdfDocument::open(page, standard_fonts()).expect("opens");
    d.make_portfolio().expect("made");
    d
}

fn file(n: &str) -> (String, Vec<u8>, String) {
    (
        n.to_owned(),
        n.as_bytes().to_vec(),
        "D:20260102030405Z".to_owned(),
    )
}

fn again(d: &mut PdfDocument) -> PdfDocument {
    PdfDocument::open(d.save().expect("saves"), standard_fonts()).expect("opens")
}

fn names(d: &PdfDocument) -> Vec<(u32, String)> {
    let f = d.folio_files().into_iter().map(|f| f.folder);
    f.zip(d.embedded_files().into_iter().map(|f| f.name))
        .collect()
}

#[test]
fn keys_name_the_folder() {
    assert_eq!(split_key("<12>a.pdf"), (12, "a.pdf"));
    for plain in ["a.pdf", "<x>a.pdf", "<3", "<-1>a", ""] {
        assert_eq!(split_key(plain), (0, plain));
    }
}

#[test]
fn folders_hold_files_and_go_with_them() {
    let now = "D:20261225120000Z";
    let mut d = folio();
    d.embed_files(&[file("a.txt")]).expect("embedded");
    let one = d.add_folio_folder(0, "Bản vẽ", now).expect("made");
    let two = d.add_folio_folder(0, "Other", now).expect("made");
    let deep = d.add_folio_folder(one, "Deep", now).expect("made");
    assert_eq!((one, two, deep), (1, 2, 3));
    // The same name may stand in several folders.
    d.embed_in(&[file("a.txt"), file("b.txt")], one, now)
        .expect("embedded");
    d.embed_in(&[file("c.txt")], deep, now).expect("embedded");
    let mut r = again(&mut d);
    let tree: Vec<_> = r
        .folio_folders()
        .into_iter()
        .map(|f| (f.id, f.parent, f.name, f.created))
        .collect();
    let day = "2026-12-25 12:00".to_owned();
    assert_eq!(
        tree,
        [
            (1, 0, "Bản vẽ".to_owned(), day.clone()),
            (3, 1, "Deep".to_owned(), day.clone()),
            (2, 0, "Other".to_owned(), day)
        ]
    );
    let all = names(&r);
    for want in [(0, "a.txt"), (1, "a.txt"), (1, "b.txt"), (3, "c.txt")] {
        assert!(
            all.contains(&(want.0, want.1.to_owned())),
            "{want:?} {all:?}"
        );
    }
    let k = all.iter().position(|f| f.0 == 3).expect("there");
    assert_eq!(r.embedded_file_bytes(k), Ok(b"c.txt".to_vec()));
    r.describe_embedded_file(k, "ghi chú").expect("described");
    r.describe_folio_folder(2, "x").expect("described");
    let mut r = again(&mut r);
    assert_eq!(r.embedded_files()[k].description, "ghi chú");
    assert_eq!(r.folio_folders()[2].description, "x");
    r.remove_folio_folder(1).expect("removed");
    assert_eq!(names(&r), [(0, "a.txt".to_owned())]);
    assert_eq!(r.folio_folders().len(), 1);
    // The next number is a free one, and undo brings the folder back.
    r.undo();
    assert_eq!(names(&r).len(), 4);
    assert!(r.remove_folio_folder(9).is_err());
    assert!(r.add_folio_folder(9, "x", "").is_err());
}

#[test]
fn a_ring_of_folders_ends() {
    let mut d = folio();
    d.add_folio_folder(0, "a", "").expect("made");
    d.add_folio_folder(0, "b", "").expect("made");
    d.begin("ring");
    d.patch(|p| {
        let all = p.folders();
        let mut last = p.dict(all[2].0).expect("folder").clone();
        last.set("Next", Object::Reference(all[1].0));
        last.set("Child", Object::Reference(all[0].0));
        p.put(all[2].0, Object::Dictionary(last));
    });
    d.commit();
    assert_eq!(d.folio_folders().len(), 2);
}

#[test]
fn the_view_is_kept() {
    let mut d = folio();
    assert_eq!(d.folio_view(), Some(FolioView::Details));
    for v in [FolioView::Layout, FolioView::Cover, FolioView::Details] {
        d.set_folio_view(v).expect("set");
        assert_eq!(again(&mut d).folio_view(), Some(v));
    }
    let page = crate::edit_tests::pages_pdf(1);
    let mut plain = PdfDocument::open(page, standard_fonts()).expect("opens");
    assert!(plain.set_folio_view(FolioView::Layout).is_err());
}

#[test]
fn contents_are_replaced_and_run_over_pages() {
    let line = |k: usize| ContentsLine {
        depth: k % 3,
        text: format!("Tệp {k} {}", "dài ".repeat(k % 40)),
        folder: k.is_multiple_of(5),
    };
    let mut d = folio();
    let many: Vec<_> = (0..70).map(line).collect();
    d.write_folio_contents("Mục lục", &many).expect("written");
    assert_eq!(d.page_count(), 4);
    d.write_folio_contents("Mục lục", &many[..3])
        .expect("written");
    let mut r = again(&mut d);
    assert_eq!(r.page_count(), 2);
    let page = r.render(1, crate::RenderOptions::default()).expect("draws");
    let said = crate::TextLayer::new(page.chars).text();
    assert!(said.contains("Mục lục") && said.contains("Tệp 2"), "{said}");
    d.undo();
    assert_eq!(d.page_count(), 4);
}

#[test]
fn clashing_field_names_are_told() {
    let form = include_bytes!("../testdata/page-references.pdf").to_vec();
    let d = PdfDocument::open(form.clone(), standard_fonts()).expect("opens");
    assert!(d.field_names_clash(&form, None));
    assert!(!d.field_names_clash(&form, Some(&[])));
    assert!(!folio().field_names_clash(&form, None));
    assert!(!d.field_names_clash(b"no pdf", None));
}
