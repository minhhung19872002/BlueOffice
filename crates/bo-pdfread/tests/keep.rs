//! One change, a save (an update of the file or a new file) and everything else is still there:
//! the object graph from the trailer is compared before and after.
mod common;

use bo_pdfread::{
    AnnotKind, FieldKind, NewAnnot, OutlineItem, PdfDocument, RenderOptions, SaveOptions,
};
use common::panels;
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::collections::{BTreeMap, HashMap};

fn open(b: &[u8]) -> PdfDocument {
    PdfDocument::open(b.to_vec(), bo_pdfread::standard_fonts()).expect("opens")
}

/// Every value reachable from the trailer, by the path it is first met on. An object met again
/// is written as that path, so object numbers do not matter.
struct Graph<'a> {
    doc: &'a Document,
    met: HashMap<ObjectId, String>,
    out: BTreeMap<String, String>,
}

impl Graph<'_> {
    fn dict(&mut self, d: &Dictionary, path: &str) {
        let mut keys: Vec<_> = d.iter().collect();
        keys.sort_by(|a, b| a.0.cmp(b.0));
        // Pages before the rest: paths of pages then do not depend on who mentions them.
        keys.sort_by_key(|k| k.0 != b"Pages" && k.0 != b"Kids");
        for (k, v) in keys {
            let k = String::from_utf8_lossy(k);
            // How a stream is packed is not content.
            if !matches!(&*k, "Length" | "Filter" | "DecodeParms") {
                self.value(v, &format!("{path}/{k}"));
            }
        }
    }

    fn value(&mut self, o: &Object, path: &str) {
        let text = match o {
            Object::Reference(id) => {
                if let Some(p) = self.met.get(id) {
                    format!("= {p}")
                } else {
                    self.met.insert(*id, path.to_owned());
                    if let Ok(o) = self.doc.get_object(*id) {
                        self.value(o, path);
                        return;
                    }
                    "missing".into()
                }
            }
            Object::Dictionary(d) => {
                self.dict(d, path);
                "dictionary".into()
            }
            Object::Stream(s) => {
                self.dict(&s.dict, path);
                let data = s
                    .decompressed_content()
                    .unwrap_or_else(|_| s.content.clone());
                format!("stream {}", String::from_utf8_lossy(&data))
            }
            Object::Array(a) => {
                for (i, v) in a.iter().enumerate() {
                    self.value(v, &format!("{path}/{i}"));
                }
                format!("array of {}", a.len())
            }
            Object::String(s, _) => format!("({})", String::from_utf8_lossy(s)),
            Object::Name(n) => format!("/{}", String::from_utf8_lossy(n)),
            Object::Integer(i) => format!("{i}"),
            Object::Real(r) => format!("{r}"),
            o => format!("{o:?}"),
        };
        self.out.insert(path.to_owned(), text);
    }
}

fn graph(bytes: &[u8]) -> BTreeMap<String, String> {
    let doc = Document::load_mem(bytes).expect("loads");
    let mut g = Graph {
        doc: &doc,
        met: HashMap::new(),
        out: BTreeMap::new(),
    };
    for k in [&b"Root"[..], b"Info"] {
        if let Ok(v) = doc.trailer.get(k) {
            g.value(v, &String::from_utf8_lossy(k));
        }
    }
    g.out
}

/// The pages by themselves, without what a new page tree or a turn changes. What they inherit
/// is taken from their parents (§7.7.3.4).
fn page_graphs(bytes: &[u8]) -> BTreeMap<String, String> {
    let doc = Document::load_mem(bytes).expect("loads");
    let mut g = Graph {
        doc: &doc,
        met: HashMap::new(),
        out: BTreeMap::new(),
    };
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    for (i, id) in pages.iter().enumerate() {
        g.met.insert(*id, format!("page {i}"));
    }
    for (i, id) in pages.iter().enumerate() {
        let mut d = doc.get_dictionary(*id).expect("page").clone();
        let mut up = d.get(b"Parent").and_then(Object::as_reference).ok();
        while let Some(p) = up.and_then(|p| doc.get_dictionary(p).ok()) {
            for k in [&b"Resources"[..], b"MediaBox", b"CropBox"] {
                if let (false, Ok(v)) = (d.has(k), p.get(k)) {
                    d.set(k.to_vec(), v.clone());
                }
            }
            up = p.get(b"Parent").and_then(Object::as_reference).ok();
        }
        d.remove(b"Parent");
        d.remove(b"Rotate");
        g.dict(&d, &format!("page {i}"));
    }
    g.out
}

/// What of `before` is gone or different in `after`, except under the paths `may`.
fn lost(before: &[u8], after: &[u8], may: &[&str]) -> Vec<String> {
    let (a, b) = (graph(before), graph(after));
    a.iter()
        .filter(|(k, v)| b.get(*k) != Some(v))
        .filter(|(k, _)| {
            !may.iter().any(|m| {
                m.strip_suffix('$')
                    .map_or_else(|| k.starts_with(m), |m| m == *k)
            })
        })
        .map(|(k, v)| {
            let short = |s: &str| s.chars().take(60).collect::<String>();
            let now = b.get(k).map_or("nothing".into(), |s| short(s));
            format!("{k}: {} -> {now}", short(v))
        })
        .collect()
}

type Change = (&'static str, fn(&mut PdfDocument), &'static [&'static str]);

fn field<'a>(d: &'a [bo_pdfread::FormField], name: &str) -> &'a bo_pdfread::FormField {
    d.iter().find(|f| f.name == name).expect("field")
}

fn highlight(d: &mut PdfDocument) {
    d.add_annotation(&NewAnnot {
        kind: AnnotKind::Highlight,
        page: 0,
        rects: vec![[10.0, 10.0, 90.0, 24.0]],
        color: [255, 237, 0],
        author: "T".into(),
        contents: "new".into(),
    })
    .expect("added");
}

fn changes() -> Vec<Change> {
    vec![
        ("add a comment", highlight, &["Root/Pages/Kids/0/Annots$"]),
        (
            "change a comment",
            |d| {
                let list = d.annotations();
                let a = list.iter().find(|a| a.contents == "first").expect("it");
                d.set_annotation_contents(a, "second").expect("set");
            },
            &[
                "Root/Pages/Kids/0/Annots/0/Contents",
                "Root/Pages/Kids/0/Annots/0/M",
                "Root/Pages/Kids/0/Annots/0/RC",
            ],
        ),
        (
            "colour a drawing",
            |d| {
                let list = d.annotations();
                let a = list.iter().find(|a| a.contents == "drawn").expect("it");
                d.set_annotation_color(a, [255, 0, 0]).expect("set");
            },
            &[
                "Root/Pages/Kids/1/Kids/1/Annots/0/C",
                "Root/Pages/Kids/1/Kids/1/Annots/0/M",
            ],
        ),
        (
            "fill a text field",
            |d| {
                let f = d.form_fields();
                d.set_field_text(field(&f, "name"), "Nguyễn Văn Á")
                    .expect("set");
            },
            &["Root/Pages/Kids/0/Annots/3/V"],
        ),
        (
            "tick a box",
            |d| {
                let f = d.form_fields();
                d.set_field_checked(field(&f, "agree"), true).expect("set");
            },
            &[
                "Root/Pages/Kids/0/Annots/4/V",
                "Root/Pages/Kids/0/Annots/4/AS",
            ],
        ),
        (
            "choose from a list",
            |d| {
                let f = d.form_fields();
                assert!(matches!(field(&f, "city").kind, FieldKind::Combo));
                d.set_field_text(field(&f, "city"), "hue").expect("set");
            },
            &["Root/Pages/Kids/1/Kids/0/Annots/1/V"],
        ),
        (
            "rename a bookmark",
            |d| {
                let mut o: Vec<OutlineItem> = d.outline();
                o[0].title = "Changed".into();
                d.set_outline(&o).expect("set");
            },
            &["Root/Outlines/First/Title"],
        ),
        (
            "attach a file",
            |d| {
                let f = ("c.txt".into(), b"c".to_vec(), "new".into());
                d.embed_files(&[f]).expect("added");
            },
            &["Root/Names/EmbeddedFiles/Names$"],
        ),
        (
            "detach a file",
            |d| d.remove_embedded_file(1).expect("removed"),
            &["Root/Names/EmbeddedFiles/Names"],
        ),
        (
            "turn a page",
            |d| d.rotate_pages(&[2], 1).expect("turned"),
            // The page tree is written anew; `page_graphs` compares the pages.
            &["Root/Pages/"],
        ),
        (
            "set the title",
            |d| d.set_info("Title", "Other").expect("set"),
            &["Info/Title", "Info/ModDate", "Root/Metadata$"],
        ),
    ]
}

/// An update of the file, and a new file, each after one change.
#[test]
fn one_change_keeps_the_rest() {
    let mut bad = Vec::new();
    for packed in [false, true] {
        let mut src = panels();
        if packed {
            let o = SaveOptions {
                object_streams: true,
                ..SaveOptions::default()
            };
            let full = open(&src).save_full(o).expect("packed");
            for l in lost(&src, &full, &[]) {
                bad.push(format!("packing: {l}"));
            }
            src = full;
        }
        for (name, change, may) in changes() {
            for full in [false, true] {
                let mut d = open(&src);
                change(&mut d);
                let out = if full {
                    d.save_full(SaveOptions::default())
                } else {
                    d.save()
                }
                .expect("saved");
                if name == "turn a page" {
                    assert_eq!(page_graphs(&src), page_graphs(&out), "pages");
                }
                for l in lost(&src, &out, may) {
                    // The same object, first met elsewhere.
                    if name == "turn a page" && l.contains(": = Root/Pages") {
                        continue;
                    }
                    // The look of the field names the same font, which is met there first.
                    if name.starts_with("choose from") && l.contains("/Font/") {
                        continue;
                    }
                    // Pictures of the pages would show what was replaced.
                    let replaced = ["change a", "fill a", "tick a", "choose from"];
                    if l.contains("/Thumb") && replaced.iter().any(|r| name.starts_with(r)) {
                        continue;
                    }
                    bad.push(format!("{name} (packed {packed}, full {full}): {l}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} lost:\n{}", bad.len(), bad.join("\n"));
}

/// What the panels show, for changes that move pages about.
fn shown(d: &PdfDocument) -> Vec<String> {
    fn marks(list: &[OutlineItem], out: &mut Vec<String>) {
        for o in list {
            let page = o.target.as_ref().map(|t| format!("{t:?}"));
            out.push(format!(
                "mark {} {page:?} {:?} {}",
                o.title, o.color, o.bold
            ));
            marks(&o.children, out);
        }
    }
    let mut out = Vec::new();
    marks(&d.outline(), &mut out);
    for a in d.annotations() {
        out.push(format!(
            "note {} {:?} {} {}",
            a.page, a.kind, a.author, a.contents
        ));
    }
    for f in d.form_fields() {
        out.push(format!("field {} {} {:?}", f.page, f.name, f.value));
    }
    for l in d.layers() {
        out.push(format!(
            "layer {} {} {} {}",
            l.label, l.depth, l.on, l.locked
        ));
    }
    for a in d.attachments() {
        out.push(format!("file {} {:?}", a.name, d.attachment_bytes(&a)));
    }
    out
}

/// Pages turned over, a page moved there and back, one put in and taken out: the panels show
/// what they did, and so does the file.
type Edit = fn(&mut PdfDocument);

#[test]
fn page_changes_keep_the_panels() {
    let src = panels();
    let first = shown(&open(&src));
    let there_and_back: [(&str, Edit); 4] = [
        ("reverse twice", |d| {
            d.reverse_pages(&[0, 1, 2]).expect("once");
            d.reverse_pages(&[0, 1, 2]).expect("twice");
        }),
        ("move and back", |d| {
            d.move_pages(&[0], 3).expect("to the end");
            d.move_pages(&[2], 0).expect("back");
        }),
        ("a blank page in and out", |d| {
            d.insert_blank_page(1, 200.0, 200.0).expect("in");
            d.delete_pages(&[1]).expect("out");
        }),
        ("a copy in and out", |d| {
            d.duplicate_pages(&[0]).expect("in");
            d.delete_pages(&[1]).expect("out");
        }),
    ];
    for (name, f) in there_and_back {
        let mut d = open(&src);
        f(&mut d);
        assert_eq!(shown(&d), first, "{name}");
        let out = d.save().expect("saved");
        let again = open(&out);
        assert_eq!(shown(&again), first, "{name}, saved");
        let may = [
            // The page tree is written anew, with what pages inherited put on them.
            "Root/Pages/",
            "Root/PageLabels",
            "Root/StructTreeRoot/ParentTreeNextKey",
            // These lead to pages, whose paths changed.
            "Root/AcroForm",
        ];
        let gone = lost(&src, &out, &may);
        let gone: Vec<_> = gone
            .iter()
            .filter(|l| !l.contains(": = Root/Pages"))
            .collect();
        assert!(gone.is_empty(), "{name}: {gone:#?}");
    }
}

/// A file with junk before its header: offsets count from the header, in the update too.
#[test]
fn an_update_after_junk_before_the_header() {
    let mut src = b"junk from a mail gateway\r\n\r\n".to_vec();
    src.extend_from_slice(&panels());
    let mut d = open(&src);
    highlight(&mut d);
    let mut d = open(&d.save().expect("saved"));
    assert!(d.annotations().iter().any(|a| a.contents == "new"));
    highlight(&mut d);
    let d = open(&d.save().expect("saved again"));
    assert_eq!(
        d.annotations()
            .iter()
            .filter(|a| a.contents == "new")
            .count(),
        2
    );
}

/// A file whose cross-reference table is damaged and whose objects sit in object streams: the
/// objects are found, and the first save writes all of them.
#[test]
fn a_repaired_packed_file_keeps_its_objects() {
    let o = SaveOptions {
        object_streams: true,
        ..SaveOptions::default()
    };
    let packed = open(&panels()).save_full(o).expect("packed");
    let at = packed
        .windows(9)
        .rposition(|w| w == b"startxref")
        .expect("startxref");
    let mut broken = packed[..at].to_vec();
    broken.extend_from_slice(b"startxref\n7\n%%EOF\n");
    let mut d = open(&broken);
    let first = shown(&open(&panels()));
    assert_eq!(shown(&d), first);
    highlight(&mut d);
    let out = d.save().expect("saved");
    let d = open(&out);
    assert_eq!(shown(&d).len(), first.len() + 1);
    assert_eq!(
        lost(&panels(), &out, &["Root/Pages/Kids/0/Annots$"]),
        Vec::<String>::new()
    );
}

/// Numbers are written as they were read: a scale of 1/2048 is not 0.0005.
#[test]
fn small_numbers_are_kept() {
    let src = common::page_with(
        "",
        "/Annots[5 0 R]",
        "",
        "",
        vec![(
            5,
            b"<</Type/Annot/Subtype/Square/Rect[10 10 90 90]/Contents(a)/BOTest[0.00048828125 1234.5678 -0.00001]>>"
                .to_vec(),
        )],
    );
    let mut d = open(&src);
    let a = d.annotations();
    d.set_annotation_contents(&a[0], "b").expect("set");
    let gone = lost(&src, &d.save().expect("saved"), &[]);
    assert!(!gone.iter().any(|l| l.contains("BOTest")), "{gone:?}");
}

/// A black and white scan at 600 dots per inch (35 million pixels) is drawn, sampled down.
#[test]
fn a_large_scan_is_drawn() {
    let (w, h) = (4960_usize, 7016_usize);
    let row = w.div_ceil(8);
    let mut data = vec![0xff_u8; row * h];
    // The lower half is black.
    data[row * (h / 2)..].fill(0);
    let src = common::page(
        "/XObject<</X 5 0 R>>",
        "612 0 0 792 0 0 cm /X Do",
        vec![(
            5,
            common::flate(
                &format!(
                    "/Subtype/Image/Width {w}/Height {h}/ColorSpace/DeviceGray/BitsPerComponent 1"
                ),
                &data,
            ),
        )],
    );
    let mut d = open(&src);
    let p = d.render(0, RenderOptions::default()).expect("drawn");
    let img = p.images.values().next().expect("a picture");
    assert!(img.width >= 2000, "{}", img.width);
    let px = |x: u32, y: u32| img.pixels[4 * (y * img.width + x) as usize];
    assert_eq!(px(img.width / 2, img.height / 4), 255);
    assert_eq!(px(img.width / 2, img.height * 3 / 4), 0);
}

/// A protected file whose `/Encrypt` dictionary stands in the trailer, opened with its
/// password: a comment is added by an update, and the file opens with the password again.
#[test]
fn an_update_of_a_protected_file_opens_again() {
    let mut d = open(&panels());
    d.set_password("mở", "chủ").expect("protected");
    let whole = d.save().expect("saved");
    // The dictionary moved from its object into the trailer.
    let find = |b: &[u8], w: &[u8]| b.windows(w.len()).rposition(|x| x == w);
    let at = find(&whole, b"/Encrypt ").expect("reference");
    let end = at + find(&whole[at..at + 24], b" R").expect("its end") + 2;
    let id = String::from_utf8_lossy(&whole[at + 9..end - 2]).into_owned();
    let head = format!("\n{id} obj");
    let from = find(&whole, head.as_bytes()).expect("object") + head.len();
    let len = whole[from..]
        .windows(6)
        .position(|w| w == b"endobj")
        .expect("endobj");
    let mut direct = whole[..at + 8].to_vec();
    direct.extend_from_slice(&whole[from..from + len]);
    direct.extend_from_slice(&whole[end..]);
    // No object of that number any more.
    let number = from - head.len() + 1;
    direct[number..number + head.len() - 7].fill(b' ');
    let password = |b: Vec<u8>| {
        PdfDocument::open_with_password(b, bo_pdfread::standard_fonts(), "mở").expect("opens")
    };
    for src in [whole.clone(), direct] {
        let mut d = password(src.clone());
        highlight(&mut d);
        let out = d.save().expect("saved");
        assert!(out.starts_with(&src), "an update");
        assert!(PdfDocument::needs_password(&out));
        let mut d = password(out);
        assert!(d.annotations().iter().any(|a| a.contents == "new"));
        assert!(d.annotations().iter().any(|a| a.contents == "first"));
        highlight(&mut d);
        let d = password(d.save().expect("saved again"));
        assert_eq!(
            d.annotations()
                .iter()
                .filter(|a| a.contents == "new")
                .count(),
            2
        );
    }
}
