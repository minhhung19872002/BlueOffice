//! What was cut, deleted or replaced does not stay in the saved file: its parts, theirs in turn
//! (the workbook of a chart) and their relationships go. What the file had unused before stays
//! (ADR-0005), and the document in memory still has everything for undo.
// Test helpers may unwrap: a panic is the desired failure mode here.
#![allow(clippy::unwrap_used)]

use bo_docx::{read_docx, write_docx};
use bo_model::{Block, Document, RunContent};
use bo_opc::{Limits, Package};

fn corpus(name: &str) -> Vec<u8> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/corpus/doc/");
    std::fs::read(format!("{dir}{name}")).unwrap()
}

fn package(bytes: &[u8]) -> Package {
    Package::read(bytes, &Limits::default()).unwrap()
}

/// Content parts of `p`: pictures, charts, diagrams, embedded files and what belongs to them.
fn content(p: &Package) -> Vec<String> {
    let dirs = ["media", "charts", "diagrams", "embeddings", "ink"];
    let mut out: Vec<String> = (p.parts().iter())
        .map(|p| p.name.clone())
        .filter(|n| dirs.iter().any(|d| n.starts_with(&format!("/word/{d}/"))))
        .collect();
    out.sort();
    out
}

/// Every relationship of the package leads to a part that is there.
fn sound(p: &Package) {
    let types = p.content_types().unwrap();
    for (n, _) in &types.overrides {
        assert!(p.part(n).is_some(), "content type of {n}");
    }
    for part in p.parts() {
        for r in p.relationships(&part.name).unwrap() {
            let to = bo_opc::resolve_target(&part.name, &r.target);
            let there = r.mode == bo_opc::TargetMode::External || p.part(&to).is_some();
            assert!(there, "{} -> {to}", part.name);
        }
    }
}

/// Take the objects for which `gone` holds out of the paragraphs of the body.
fn delete(d: &mut Document, mut gone: impl FnMut(usize) -> bool) -> usize {
    let mut n = 0;
    for s in &mut d.sections {
        for b in &mut s.blocks {
            let Block::Paragraph(p) = b else { continue };
            for r in &mut p.runs {
                r.content.retain(|c| {
                    let object = matches!(c, RunContent::Image(_));
                    n += usize::from(object);
                    !object || !gone(n - 1)
                });
            }
        }
    }
    n
}

#[test]
fn deleted_objects_leave_no_parts() {
    for name in [
        "images-02-anchored-wrap.docx",
        "r13-22-smartart.docx",
        "r13-23-bieu-do.docx",
        "r14-19-ole-embedded-sheet.docx",
        "smartart-02-process.docx",
    ] {
        let bytes = corpus(name);
        let before = content(&package(&bytes));
        assert!(!before.is_empty(), "{name}");
        let read = read_docx(&bytes).unwrap();
        let mut d = read.clone();
        assert!(delete(&mut d, |_| true) > 0, "{name}");
        let saved = package(&write_docx(&d).unwrap());
        assert_eq!(content(&saved), Vec::<String>::new(), "{name}");
        sound(&saved);
        // Undo after saving: everything is back.
        let again = package(&write_docx(&read).unwrap());
        assert_eq!(content(&again), before, "{name}");
        // Put back in the document that was saved without it.
        d.sections = read.sections.clone();
        let back = package(&write_docx(&d).unwrap());
        assert_eq!(content(&back), before, "{name}");
        sound(&back);
    }
}

#[test]
fn the_objects_left_keep_theirs() {
    let bytes = corpus("r13-23-bieu-do.docx");
    let mut d = read_docx(&bytes).unwrap();
    assert_eq!(delete(&mut d, |n| n == 1), 3);
    let saved = package(&write_docx(&d).unwrap());
    let left = content(&saved);
    let charts = |l: &[String]| {
        (l.iter())
            .filter(|n| n.starts_with("/word/charts/chart") && n.ends_with(".xml"))
            .count()
    };
    assert_eq!(charts(&left), 2, "{left:?}");
    let books = left.iter().filter(|n| n.contains("/embeddings/")).count();
    assert_eq!(books, 2, "{left:?}");
    sound(&saved);
}

#[test]
fn a_replaced_picture_goes() {
    let bytes = corpus("images-02-anchored-wrap.docx");
    let mut d = read_docx(&bytes).unwrap();
    let old = d.media.values().next().unwrap().as_ref().clone();
    let name = "/word/media/new.png".to_owned();
    d.media.insert(name.clone(), std::sync::Arc::new(old));
    for b in d.sections.iter_mut().flat_map(|s| &mut s.blocks) {
        let Block::Paragraph(p) = b else { continue };
        for c in p.runs.iter_mut().flat_map(|r| &mut r.content) {
            if let RunContent::Image(i) = c {
                i.media.clone_from(&name);
            }
        }
    }
    let saved = package(&write_docx(&d).unwrap());
    assert_eq!(content(&saved), [name]);
    sound(&saved);
}

#[test]
fn parts_unused_or_unknown_when_read_stay() {
    let mut p = package(&corpus("images-02-anchored-wrap.docx"));
    p.put_part("/word/media/never.png", b"x".to_vec());
    p.put_part("/custom/blob.bin", b"y".to_vec());
    let mut d = read_docx(&p.write().unwrap()).unwrap();
    delete(&mut d, |_| true);
    let saved = package(&write_docx(&d).unwrap());
    assert!(saved.part("/custom/blob.bin").is_some());
    assert!(saved.part("/word/media/never.png").is_some());
    assert!(saved.part("/word/media/image1.png").is_none());
}
