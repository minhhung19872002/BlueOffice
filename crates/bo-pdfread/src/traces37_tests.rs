//! Nothing that was deleted is left in a saved file: a page, comment, field, attached file,
//! bookmark, property, text or layer, each in a file that had it before.
use super::with_property;
use crate::forms_tests::all_bytes;
use crate::tests::build_pdf;
use crate::{standard_fonts, AnnotKind, NewAnnot, PdfDocument};

fn open(b: Vec<u8>) -> PdfDocument {
    PdfDocument::open(b, standard_fonts()).expect("opens")
}

fn has(file: &[u8], what: &str) -> bool {
    all_bytes(file)
        .windows(what.len())
        .any(|w| w == what.as_bytes())
}

/// A file with a secret of each kind. `signed`: with a signed field too.
fn sample(signed: bool) -> Vec<u8> {
    let stream =
        |d: &str, s: &str| format!("<< {d} /Length {} >>\nstream\n{s}\nendstream", s.len());
    let say = |t: &str, y: u32| format!("BT /F1 12 Tf 20 {y} Td ({t}) Tj ET\n");
    let res = "/Resources << /Font << /F1 12 0 R >> /Properties << /a 16 0 R >> >>";
    let sig = "<< /Type /Annot /Subtype /Widget /FT /Sig /T (Sign) /Rect [1 1 2 2] /P 4 0 R \
               /V << /Type /Sig /Filter /X /ByteRange [0 1 2 3] /Contents <00> >> >>";
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [7 0 R 20 0 R] >> /Outlines 8 0 R \
         /Names << /EmbeddedFiles << /Names [(ATTNAME.txt) 11 0 R] >> >> /Metadata 13 0 R \
         /StructTreeRoot 14 0 R /OCProperties << /OCGs [16 0 R] /D << >> >> >>"
            .to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 5 0 R {res} \
             /Annots [6 0 R 17 0 R 7 0 R] /Thumb 18 0 R >>"
        ),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 10 0 R {res} \
             /Annots [20 0 R] >>"
        ),
        stream(
            "",
            &format!(
                "{}{}/OC /a BDC {} EMC",
                say("PLAINTEXT", 200),
                say("TEXTSECRET", 150),
                say("LAYERTEXT", 100)
            ),
        ),
        "<< /Type /Annot /Subtype /Text /Rect [10 10 30 30] /Contents (NOTESECRET) /T (Me) >>".to_owned(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (FIELDNAME) /V (FIELDVALUE) \
         /Rect [50 10 90 30] /P 3 0 R >>"
            .to_owned(),
        "<< /Type /Outlines /First 9 0 R /Last 19 0 R /Count 2 >>".to_owned(),
        "<< /Title (MARKSECRET) /Parent 8 0 R /Next 19 0 R /Dest [3 0 R /Fit] >>".to_owned(),
        stream("", &say("PAGESECRET", 200)),
        "<< /Type /Filespec /F (ATTNAME.txt) /EF << /F 21 0 R >> >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        stream(
            "/Type /Metadata /Subtype /XML",
            "<r pdf:Keywords='WORDSECRET'><dc:title><rdf:Alt><rdf:li>TITLESECRET</rdf:li></rdf:Alt></dc:title></r>",
        ),
        "<< /Type /StructTreeRoot /K 15 0 R >>".to_owned(),
        "<< /Type /StructElem /S /Form /P 14 0 R /K [<< /Type /OBJR /Obj 7 0 R >> \
         << /Type /OBJR /Obj 6 0 R >>] >>"
            .to_owned(),
        "<< /Type /OCG /Name (LAYERNAME) >>".to_owned(),
        "<< /Type /Annot /Subtype /Text /Rect [10 10 30 30] /Contents (An answer) /IRT 6 0 R >>".to_owned(),
        stream(
            "/Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray",
            "THUMBSECRET",
        ),
        "<< /Title (Kept) /Parent 8 0 R /Prev 9 0 R /Dest [3 0 R /Fit] >>".to_owned(),
        if signed { sig.to_owned() } else { "null".to_owned() },
        stream("/Type /EmbeddedFile", "FILESECRET"),
    ];
    let refs: Vec<&str> = objs.iter().map(String::as_str).collect();
    let mut d = open(build_pdf(&refs));
    d.set_info("Title", "TITLESECRET").expect("title");
    d.save().expect("saves")
}

type Case = (&'static str, &'static [&'static str], fn(&mut PdfDocument));

const CASES: [Case; 9] = [
    ("page", &["PAGESECRET"], |d| {
        d.delete_pages(&[1]).expect("page");
    }),
    ("comment", &["NOTESECRET"], |d| {
        let a = d.annotations();
        let a = a.iter().find(|a| a.contents == "NOTESECRET").expect("note");
        d.delete_annotation(a).expect("deleted");
    }),
    ("comment text", &["NOTESECRET"], |d| {
        let a = d.annotations();
        let a = a.iter().find(|a| a.contents == "NOTESECRET").expect("note");
        d.set_annotation_contents(a, "New").expect("changed");
    }),
    ("field", &["FIELDNAME", "FIELDVALUE"], |d| {
        let f = d.form_fields();
        let f: Vec<_> = f.into_iter().filter(|f| f.name == "FIELDNAME").collect();
        d.delete_fields(&f).expect("deleted");
    }),
    ("attachment", &["ATTNAME", "FILESECRET"], |d| {
        let a = d.attachments();
        d.remove_attachment(&a[0]).expect("deleted");
    }),
    ("bookmark", &["MARKSECRET"], |d| {
        let mut o = d.outline();
        o.remove(0);
        d.set_outline(&o).expect("bookmarks");
    }),
    ("property", &["TITLESECRET", "WORDSECRET"], |d| {
        d.set_info("Title", "").expect("title");
        d.set_info("Keywords", "").expect("keywords");
    }),
    ("text", &["TEXTSECRET", "THUMBSECRET"], |d| {
        let o = d.page_objects(0).expect("objects");
        let id = o
            .iter()
            .position(|o| format!("{o:?}").contains("TEXTSECRET"));
        d.delete_objects(0, &[id.expect("text")]).expect("deleted");
    }),
    ("layer", &["LAYERNAME", "LAYERTEXT"], |d| {
        d.delete_layer(0).expect("deleted");
    }),
];

#[test]
fn nothing_deleted_is_in_the_saved_file() {
    let file = sample(false);
    for (what, secrets, delete) in CASES {
        let mut d = open(file.clone());
        delete(&mut d);
        assert!(!d.keeps_deleted());
        let copy = d.snapshot().expect("copies");
        let out = d.save().expect("saves");
        for s in secrets {
            assert!(has(&file, s), "{what}: {s} is not in the sample");
            assert!(!has(&out, s) && !has(&copy, s), "{what}: {s} is left");
        }
        assert!(has(&out, "PLAINTEXT"), "{what}");
        // Undo brings it back, and what is saved then has all of it again.
        while d.undo() {}
        let back = d.save().expect("saves again");
        for s in secrets.iter().filter(|s| **s != "THUMBSECRET") {
            assert!(has(&back, s), "{what}: {s} did not come back");
        }
        // But for the pictures of the pages, which the saved file left out.
        if secrets.contains(&"THUMBSECRET") {
            assert!(!has(&back, "THUMBSECRET"), "{what}");
        }
        let (a, b) = (open(back), open(file.clone()));
        assert_eq!(a.page_count(), b.page_count(), "{what}");
        assert_eq!(a.annotations().len(), b.annotations().len(), "{what}");
        assert_eq!(a.attachments().len(), b.attachments().len(), "{what}");
        assert_eq!(a.form_fields().len(), b.form_fields().len(), "{what}");
    }
}

#[test]
fn what_is_only_added_is_appended() {
    let file = sample(false);
    let mut d = open(file.clone());
    let color = [0, 0, 255];
    d.add_caret(0, [50.0, 40.0, 58.0, 52.0], color, "Me", "seen")
        .expect("comment");
    let one = d.save().expect("saves");
    assert!(one.starts_with(&file));
    // Added and taken back before a save: the file never had it.
    d.add_caret(0, [80.0, 40.0, 88.0, 52.0], color, "Me", "twice")
        .expect("comment");
    let a = d.annotations();
    let a = a.iter().find(|a| a.contents == "twice").expect("comment");
    d.delete_annotation(a).expect("deleted");
    assert!(d.save().expect("saves").starts_with(&one));
    // Undone after the save: gone from the file too.
    while d.undo() {}
    let out = d.save().expect("saves");
    assert!(!has(&out, "seen") && has(&out, "NOTESECRET"));
}

#[test]
fn a_signed_file_is_appended_to_and_says_so() {
    let file = sample(true);
    for (what, secrets, delete) in &CASES[1..] {
        let mut d = open(file.clone());
        assert!(!d.keeps_deleted());
        delete(&mut d);
        assert!(d.keeps_deleted(), "{what}");
        let out = d.save().expect("saves");
        assert!(out.starts_with(&file), "{what}");
        assert!(has(&out, secrets[0]) && !d.keeps_deleted(), "{what}");
    }
}

#[test]
fn a_typeface_left_out_comes_back_with_the_text_that_needs_it() {
    let mut d = open(sample(false));
    let (f, _) = d.embed_text(crate::fallback::SANS, "Ầ").expect("face");
    d.changed.push(f);
    // Nothing uses it yet: the file written anew has no such face.
    d.delete_pages(&[1]).expect("page");
    d.save().expect("saves");
    assert!(d.edit.absent.contains(&f));
    d.add_annotation(&NewAnnot {
        kind: AnnotKind::TextBox,
        page: 0,
        rects: vec![[20.0, 20.0, 120.0, 60.0]],
        color: [0, 0, 0],
        author: "Me".into(),
        contents: "Ầ".into(),
    })
    .expect("text box");
    let a = d.annotations();
    let a = a.iter().find(|a| a.contents == "Ầ").expect("box");
    d.set_annotation_contents(a, "Ầ").expect("written");
    let out = open(d.save().expect("saves"));
    let faces = out.doc.objects.values().filter(|o| {
        o.as_dict()
            .is_ok_and(|d| d.has(b"FontFile2") || d.has(b"FontFile3"))
    });
    assert_eq!(faces.count(), 1);
}

#[test]
fn properties_in_metadata_are_replaced_or_taken_out() {
    let x = "<a pdf:Keywords = 'k1' n=\"1\"><dc:title>\n<b>T</b></dc:title><dc:title/><dc:titles>s</dc:titles></a>";
    assert_eq!(
        with_property(x, "dc:title", "<i>N</i>", "N"),
        "<a pdf:Keywords = 'k1' n=\"1\"><dc:title><i>N</i></dc:title><dc:title><i>N</i></dc:title><dc:titles>s</dc:titles></a>"
    );
    assert_eq!(
        with_property(x, "pdf:Keywords", "", ""),
        "<a  n=\"1\"><dc:title>\n<b>T</b></dc:title><dc:title/><dc:titles>s</dc:titles></a>"
    );
    assert_eq!(with_property("<a/><dc:title", "dc:title", "", ""), "<a/>");
}
