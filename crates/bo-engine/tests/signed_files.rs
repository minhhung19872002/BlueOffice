//! Signed files saved again (ECMA-376 Part 2, §12): byte for byte without a change, and without
//! their signatures after one.
#![allow(clippy::unwrap_used)]

use bo_engine::sheet::SheetEngine;
use bo_engine::Engine;
use bo_opc::signatures::signed;
use bo_sign::ooxml::verify_ooxml;
use bo_sign::pdf::SignOptions;
use serde_json::{json, Value};

fn corpus(name: &str) -> Vec<u8> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus");
    std::fs::read(dir.join(name)).unwrap()
}

fn sign(bytes: &[u8]) -> Vec<u8> {
    let signer = bo_sign::testing::self_signed(&mut rand::thread_rng(), "Test");
    let out = bo_sign::sign_document(bytes, &signer, &SignOptions::default(), None).unwrap();
    assert!(signed(&out) && verify_ooxml(&out).is_ok());
    out
}

/// No trace of a signature, and the rest of the package is there.
fn clean(out: &[u8], file: &[u8]) {
    assert!(!signed(out));
    let pkg = bo_opc::Package::read(out, &bo_opc::Limits::default()).unwrap();
    for p in pkg.parts() {
        assert!(!p.name.contains("_xmlsignatures"), "{}", p.name);
        let text = String::from_utf8_lossy(&p.data);
        assert!(!text.contains("digital-signature"), "{}", p.name);
    }
    let before = bo_opc::Package::read(file, &bo_opc::Limits::default()).unwrap();
    for p in before.parts() {
        let gone = p.name.contains("_xmlsignatures");
        assert!(gone || pkg.part(&p.name).is_some(), "{} is lost", p.name);
    }
}

#[test]
fn documents() {
    let file = sign(&corpus("doc/text-01-run-props.docx"));
    let mut e = Engine::with_bundled_fonts();
    e.open(&file, "a.docx").unwrap();
    let same = e.save_docx().unwrap() == file;
    assert!(same);
    let cmd = |e: &mut Engine, c: Value| {
        let r: Value = serde_json::from_str(&e.command_json(&c.to_string()).unwrap()).unwrap();
        assert!(r.get("error").is_none(), "{r}");
    };
    cmd(&mut e, json!({ "cmd": "insertText", "text": "x" }));
    clean(&e.save_docx().unwrap(), &file);
    cmd(&mut e, json!({ "cmd": "undo" }));
    assert!(e.save_docx().unwrap() == file, "as it was signed again");
    // Another variant is another file.
    e.set_save_format("dotx").unwrap();
    assert!(!signed(&e.save_docx().unwrap()));
}

#[test]
fn workbooks() {
    for name in ["values-2.xlsx", "comments-1.xlsx"] {
        let file = sign(&corpus(&format!("sheet/{name}")));
        let mut e = SheetEngine::new();
        e.open(&file, name).unwrap();
        assert!(e.save("xlsx", 0).unwrap() == file, "{name}");
        e.set_input(0, 40, 3, "x").unwrap();
        clean(&e.save("xlsx", 0).unwrap(), &file);
    }
}

#[test]
fn a_clock_is_no_change() {
    let mut e = SheetEngine::new();
    e.new_workbook("a.xlsx").unwrap();
    e.set_input(0, 0, 0, "=RAND()").unwrap();
    let file = sign(&e.save("xlsx", 0).unwrap());
    let mut e = SheetEngine::new();
    e.open(&file, "a.xlsx").unwrap();
    e.recalculate().unwrap();
    let same = e.save("xlsx", 0).unwrap() == file;
    assert!(same);
}

#[test]
fn presentations() {
    let file = sign(&corpus("slide/slide-text-bullets.pptx"));
    let mut e = Engine::with_bundled_fonts();
    e.open(&file, "a.pptx").unwrap();
    let same = e.save_pptx().unwrap() == file;
    assert!(same);
    e.slide_command_json(&json!({ "cmd": "duplicateSlide", "index": 0 }).to_string())
        .unwrap();
    clean(&e.save_pptx().unwrap(), &file);
}
