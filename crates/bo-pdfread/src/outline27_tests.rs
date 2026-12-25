//! Bookmarks written in place, on a file made for it: colours, styles, a script, a file to
//! open, chained actions, destinations by name (name tree and `/Dests`), `/SE`, entries of
//! ours nobody knows, an open and a closed branch.
use super::*;
use crate::edit::object_map;
use crate::standard_fonts;
use std::collections::BTreeMap;

pub(crate) const FILE: &[u8] = include_bytes!("../testdata/page-references.pdf");

fn open(bytes: Vec<u8>) -> PdfDocument {
    PdfDocument::open(bytes, standard_fonts()).expect("opens")
}

fn doc() -> PdfDocument {
    open(FILE.to_vec())
}

/// Entries of every bookmark but its place in the tree, by title.
fn kept(d: &PdfDocument) -> BTreeMap<String, String> {
    fn walk(d: &PdfDocument, list: &[OutlineItem], out: &mut BTreeMap<String, String>) {
        for it in list {
            let mut e = d
                .doc
                .get_dictionary(it.id.expect("object"))
                .expect("entry")
                .clone();
            for k in ["Title", "Parent", "Prev", "Next", "First", "Last", "Count"] {
                e.remove(k.as_bytes());
            }
            let mut e: Vec<String> = e
                .iter()
                .map(|(k, v)| format!("{} {v:?}", String::from_utf8_lossy(k)))
                .collect();
            e.sort();
            out.insert(it.title.clone(), format!("{e:?} open {}", it.open));
            walk(d, &it.children, out);
        }
    }
    let mut out = BTreeMap::new();
    walk(d, &d.outline(), &mut out);
    out
}

fn changed(a: &BTreeMap<ObjectId, Object>, d: &PdfDocument) -> Vec<u32> {
    let b = object_map(d);
    b.iter()
        .filter(|(k, v)| a.get(k) != Some(v))
        .map(|(k, _)| k.0)
        .collect()
}

#[test]
fn colours_styles_and_the_closed_branch_are_read() {
    let o = doc().outline();
    assert_eq!(o.len(), 6);
    assert_eq!(
        (o[0].color, o[0].bold, o[0].italic),
        (Some([1.0, 0.0, 0.0]), true, true)
    );
    assert_eq!(
        (o[1].open, o[1].children.len(), o[3].open),
        (false, 2, true)
    );
    // By name, through the name tree and through /Dests.
    assert!(matches!(
        o[2].target,
        Some(LinkTarget::Page { index: 2, .. })
    ));
    assert!(matches!(
        o[5].target,
        Some(LinkTarget::Page { index: 4, .. })
    ));
}

#[test]
fn writing_the_same_list_changes_nothing() {
    let mut d = doc();
    let before = object_map(&d);
    let o = d.outline();
    d.set_outline(&o).expect("written");
    assert_eq!(changed(&before, &d), [0_u32; 0]);
    assert!(!d.can_undo());
}

#[test]
fn renaming_touches_one_object() {
    let mut d = doc();
    let (before, all) = (object_map(&d), kept(&d));
    let mut o = d.outline();
    o[1].children[0].title = "Hai a".into();
    d.set_outline(&o).expect("written");
    assert_eq!(changed(&before, &d), [37]);
    let mut now = kept(&open(d.save().expect("saves")));
    let v = now.remove("Hai a").expect("renamed");
    now.insert("Two a".into(), v);
    assert_eq!(now, all);
    assert!(d.undo());
    assert_eq!(object_map(&d), before);
}

#[test]
fn moving_adding_and_deleting_keep_the_other_entries() {
    let mut d = doc();
    let mut all = kept(&d);
    let mut o = d.outline();
    let script = o.remove(4);
    o[1].children.insert(0, script);
    o.insert(
        0,
        OutlineItem {
            title: "New".into(),
            target: Some(LinkTarget::Page {
                index: 5,
                top: None,
            }),
            ..OutlineItem::default()
        },
    );
    o[4].children.clear();
    d.set_outline(&o).expect("written");
    let d = open(d.save().expect("saves"));
    let mut now = kept(&d);
    assert!(now.remove("New").is_some());
    all.remove("Four a");
    // The branch lost its only child: nothing is left to be open.
    let four = all.get_mut("Four open").expect("entry");
    *four = four.replace("open true", "open false");
    assert_eq!(now, all);
    let count = |title: &str| {
        let id = d.outline().iter().find(|i| i.title == title)?.id?;
        d.doc
            .get_dictionary(id)
            .ok()?
            .get(b"Count")
            .ok()?
            .as_i64()
            .ok()
    };
    assert_eq!((count("Two closed"), count("Four open")), (Some(-3), None));
    let root = d
        .doc
        .catalog()
        .expect("catalog")
        .get(b"Outlines")
        .expect("outline");
    let root = resolve(&d.doc, root).as_dict().expect("root");
    assert_eq!(root.get(b"Count").and_then(Object::as_i64).ok(), Some(6));
    assert!(root.has(b"BoKept"));
}

#[test]
fn a_copied_bookmark_keeps_its_look_and_action() {
    let mut d = doc();
    let mut o = d.outline();
    let copy = o[1].clone();
    o.push(copy);
    d.set_outline(&o).expect("written");
    let o = open(d.save().expect("saves")).outline();
    assert_eq!(o.len(), 7);
    assert_eq!(o[6], o[1]);
    assert_ne!(o[6].id, o[1].id);
    assert_eq!(
        d.outline_action(o[6].children[0].id.expect("id")),
        Some(FieldActionKind::OpenFile("readme.txt".into()))
    );
}

#[test]
fn entries_of_another_file_become_new_objects() {
    let mut d = open(crate::edit_tests::pages_pdf(6));
    let o: Vec<OutlineItem> = doc()
        .outline()
        .into_iter()
        .map(OutlineItem::detached)
        .collect();
    d.set_outline(&o).expect("written");
    let now = open(d.save().expect("saves")).outline();
    assert_eq!(
        (now[0].color, now[0].bold, now[1].children.len()),
        (Some([1.0, 0.0, 0.0]), true, 2)
    );
}

#[test]
fn colour_style_and_action_are_set() {
    let mut d = doc();
    let mut o = d.outline();
    o[0].color = None;
    o[0].italic = false;
    o[2].color = Some([0.0, 0.5, 1.0]);
    o[2].bold = true;
    d.set_outline(&o).expect("written");
    let five = o[5].id.expect("id");
    d.set_outline_action(
        five,
        Some(&FieldActionKind::WebLink("https://example.com/".into())),
    )
    .expect("set");
    let d = open(d.save().expect("saves"));
    let now = d.outline();
    assert_eq!(
        (now[0].color, now[0].bold, now[0].italic),
        (None, true, false)
    );
    assert_eq!(
        (now[2].color, now[2].bold, now[2].italic),
        (Some([0.0, 0.5, 1.0]), true, true)
    );
    assert_eq!(
        now[5].target,
        Some(LinkTarget::Uri("https://example.com/".into()))
    );
    // The second action of the chain and the structure element are still there.
    let e = d.doc.get_dictionary(now[5].id.expect("id")).expect("entry");
    assert!(
        e.has(b"SE")
            && resolve(&d.doc, e.get(b"A").expect("action"))
                .as_dict()
                .expect("a")
                .has(b"Next")
    );
}

#[test]
fn a_new_target_replaces_only_that_destination() {
    let mut d = doc();
    let mut o = d.outline();
    o[2].target = Some(LinkTarget::Page {
        index: 0,
        top: None,
    });
    let before = object_map(&d);
    d.set_outline(&o).expect("written");
    assert_eq!(changed(&before, &d), [33]);
    assert_eq!(d.outline()[3].target, o[3].target);
}
